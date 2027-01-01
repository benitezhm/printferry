use crate::config::*;
use serde::Serialize;
use std::{
    process::Stdio,
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
    time::timeout,
};

// Drain both pipes while writing. Dropping the child on any limit kills it.
async fn run(path: &str, args: &[&str], input: &[u8]) -> Option<String> {
    timeout(Duration::from_secs(8), async {
        let mut child = Command::new("/usr/bin/prlimit")
            .args(["--as=134217728", "--cpu=6", "--", path])
            .args(args)
            .env_clear()
            .env("LC_ALL", "C")
            .env("HOME", "/nonexistent")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .ok()?;
        let mut stdin = child.stdin.take()?;
        let mut stdout = child.stdout.take()?.take(65537);
        let mut stderr = child.stderr.take()?.take(4097);
        let mut out = vec![];
        let mut err = vec![];
        let (_, _, _, status) = tokio::try_join!(
            async move {
                stdin.write_all(input).await?;
                drop(stdin);
                Ok(())
            },
            stdout.read_to_end(&mut out),
            stderr.read_to_end(&mut err),
            child.wait()
        )
        .ok()?;
        if !status.success() || out.len() > 65536 || !err.is_empty() {
            return None;
        }
        String::from_utf8(out).ok()
    })
    .await
    .ok()
    .flatten()
}

pub async fn validate(pdf: &[u8], _paper: Paper, limit: usize) -> Result<usize, &'static str> {
    validate_structure(pdf, limit).await
}

pub async fn validate_structure(pdf: &[u8], limit: usize) -> Result<usize, &'static str> {
    if !pdf.starts_with(b"%PDF-") || !pdf.trim_ascii_end().ends_with(b"%%EOF") {
        return Err("Choose a complete PDF file.");
    }
    let info = run(
        "/usr/bin/pdfinfo",
        &["-f", "1", "-l", &limit.to_string(), "-"],
        pdf,
    )
    .await
    .ok_or("Cannot inspect PDF. Check the file and pdfinfo installation.")?;
    let lines: Vec<Vec<_>> = info
        .lines()
        .map(|l| l.split_whitespace().collect())
        .collect();
    let pages: Vec<_> = lines
        .iter()
        .filter_map(|l| match l[..] {
            ["Pages:", n] => n.parse::<usize>().ok(),
            _ => None,
        })
        .collect();
    let [count] = pages[..] else {
        return Err("Invalid PDF page count.");
    };
    if !(1..=limit).contains(&count) {
        return Err("PDF exceeds the page limit.");
    }
    if !lines.iter().any(|l| l == &["Encrypted:", "no"])
        || lines.iter().any(|l| {
            matches!(l.first(), Some(&"Encrypted:" | &"JavaScript:")) && l.get(1) != Some(&"no")
        })
    {
        return Err("Use an unencrypted PDF without scripts.");
    }
    Ok(count)
}

pub async fn inspect_pdf(
    pdf: &[u8],
    limit: usize,
    papers: &[Paper],
) -> Result<(usize, Paper), &'static str> {
    if !pdf.starts_with(b"%PDF-") || !pdf.trim_ascii_end().ends_with(b"%%EOF") {
        return Err("Choose a complete PDF file.");
    }
    let info = run(
        "/usr/bin/pdfinfo",
        &["-box", "-f", "1", "-l", &limit.to_string(), "-"],
        pdf,
    )
    .await
    .ok_or("Cannot inspect PDF. Check the file and pdfinfo installation.")?;
    let lines: Vec<Vec<_>> = info
        .lines()
        .map(|l| l.split_whitespace().collect())
        .collect();
    let pages: Vec<_> = lines
        .iter()
        .filter_map(|l| match l[..] {
            ["Pages:", n] => n.parse::<usize>().ok(),
            _ => None,
        })
        .collect();
    let [count] = pages[..] else {
        return Err("Invalid PDF page count.");
    };
    if !(1..=limit).contains(&count) {
        return Err("PDF exceeds the page limit.");
    }
    if !lines.iter().any(|l| l == &["Encrypted:", "no"])
        || lines.iter().any(|l| {
            matches!(l.first(), Some(&"Encrypted:" | &"JavaScript:")) && l.get(1) != Some(&"no")
        })
    {
        return Err("Use an unencrypted PDF without scripts.");
    }
    let mut best: Option<(usize, Paper)> = None;
    for n in 1..=count {
        let number = n.to_string();
        let page: Vec<_> = lines
            .iter()
            .filter(|l| l.starts_with(&["Page", &number]))
            .collect();
        let mut page_match = false;
        'paper: for &paper in papers {
            for key in ["MediaBox:", "CropBox:", "rot:"] {
                let values: Vec<_> = page.iter().filter(|l| l.get(2) == Some(&key)).collect();
                let [line] = values[..] else {
                    return Err("Cannot verify page geometry.");
                };
                let (w, h) = paper.points();
                let expected: &[f32] = if key == "rot:" {
                    &[0.]
                } else {
                    &[0., 0., w, h]
                };
                if line.len() != 3 + expected.len()
                    || !line[3..]
                        .iter()
                        .zip(expected)
                        .all(|(v, t)| v.parse::<f32>().is_ok_and(|x| (x - t).abs() < 0.8))
                {
                    continue 'paper;
                }
            }
            page_match = true;
            best = Some(match best {
                Some((c, p)) if p == paper => (c + 1, p),
                Some((c, p)) => (c, p),
                None => (1, paper),
            });
            break;
        }
        if !page_match {
            return Err("No matching paper size. Use one supported portrait size for every page.");
        }
    }
    Ok(best.map(|(_, p)| (count, p)).unwrap())
}
#[derive(Serialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Availability {
    Accepting,
    Stopped,
    Unknown,
}
#[derive(Serialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Queued,
    Held,
    Processing,
    Stopped,
    Canceled,
    Aborted,
    Completed,
    Unknown,
}
pub struct Receipt {
    pub queue: String,
    pub title: String,
    pub number: u32,
    pub start: Instant,
}
pub trait Adapter: Send + Sync {
    fn availability(&self, queue: &str) -> impl Future<Output = Availability> + Send;
    fn submit(
        &self,
        queue: &str,
        preset: &Preset,
        copies: u8,
        title: &str,
        pdf: &[u8],
    ) -> impl Future<Output = Option<u32>> + Send;
    fn status(&self, job: &Receipt) -> impl Future<Output = Status> + Send;
}
#[derive(Default)]
pub struct Demo(AtomicU32);
impl Adapter for Demo {
    async fn availability(&self, _: &str) -> Availability {
        Availability::Accepting
    }
    async fn submit(&self, _: &str, _: &Preset, _: u8, _: &str, _: &[u8]) -> Option<u32> {
        Some(self.0.fetch_add(1, Ordering::Relaxed) + 1)
    }
    async fn status(&self, j: &Receipt) -> Status {
        match j.start.elapsed().as_secs() {
            0..=2 => Status::Queued,
            3..=7 => Status::Processing,
            _ => Status::Completed,
        }
    }
}
#[derive(Default)]
pub struct Cups {
    host: Option<&'static str>,
    cache: std::sync::Mutex<std::collections::HashMap<String, (Instant, Availability)>>,
}
impl Cups {
    fn host_args(&self) -> Vec<&str> {
        match self.host {
            Some(h) => vec!["-h", h],
            None => vec![],
        }
    }
}
fn acceptance(output: &str, q: &str) -> Option<u32> {
    output
        .trim()
        .strip_prefix(&format!("request id is {q}-"))?
        .split_once(' ')?
        .0
        .parse()
        .ok()
        .filter(|id: &u32| *id > 0)
}
fn job_state(output: &str, title: &str) -> Status {
    if !output.lines().any(|s| {
        s.trim() == format!("job-name (nameWithoutLanguage) = {title}")
            || s.trim() == format!("job-name (name) = {title}")
    }) {
        return Status::Unknown;
    }
    match output
        .lines()
        .find_map(|s| s.trim().strip_prefix("job-state (enum) = "))
    {
        Some("pending" | "3") => Status::Queued,
        Some("pending-held" | "4") => Status::Held,
        Some("processing" | "5") => Status::Processing,
        Some("processing-stopped" | "6") => Status::Stopped,
        Some("canceled" | "7") => Status::Canceled,
        Some("aborted" | "8") => Status::Aborted,
        Some("completed" | "9") => Status::Completed,
        _ => Status::Unknown,
    }
}
fn parse_availability(s: &str, q: &str) -> Availability {
    if s.contains(&format!("printer {q} disabled")) || s.contains(&format!("{q} not accepting")) {
        Availability::Stopped
    } else if s.contains(&format!("printer {q} ")) && s.contains(&format!("{q} accepting requests"))
    {
        Availability::Accepting
    } else {
        Availability::Unknown
    }
}
impl Adapter for Cups {
    async fn availability(&self, q: &str) -> Availability {
        {
            let cache = self.cache.lock().unwrap();
            if let Some((at, status)) = cache.get(q)
                && at.elapsed() < Duration::from_secs(15)
            {
                return *status;
            }
        }
        let mut args = self.host_args();
        args.extend(["-p", q, "-a", q]);
        let result = match run("/usr/bin/lpstat", &args, &[]).await {
            Some(s) => parse_availability(&s, q),
            None => {
                let cache = self.cache.lock().unwrap();
                if let Some((at, status)) = cache.get(q)
                    && at.elapsed() < Duration::from_secs(120)
                {
                    return *status;
                }
                Availability::Unknown
            }
        };
        self.cache
            .lock()
            .unwrap()
            .insert(q.to_owned(), (Instant::now(), result));
        result
    }
    async fn submit(&self, q: &str, p: &Preset, c: u8, t: &str, pdf: &[u8]) -> Option<u32> {
        let mut args = self.host_args();
        let copies = c.to_string();
        let media = format!("media={}", p.media);
        args.extend([
            "-d",
            q,
            "-n",
            &copies,
            "-t",
            t,
            "-o",
            &media,
            "-o",
            "print-scaling=none",
            "-o",
            "sides=one-sided",
            "-",
        ]);
        let out = run("/usr/bin/lp", &args, pdf).await?;
        acceptance(&out, q)
    }
    async fn status(&self, j: &Receipt) -> Status {
        let host = self.host.unwrap_or("localhost");
        let uri = format!("ipp://{host}/jobs/{}", j.number);
        match run(
            "/usr/bin/ipptool",
            &["-tv", &uri, "/dev/stdin"],
            include_bytes!("status.test"),
        )
        .await
        {
            Some(out) => job_state(&out, &j.title),
            None => Status::Unknown,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn geometry() {
        let pdf = include_bytes!("../fixtures/label.pdf");
        validate(pdf, Paper::Label, 1).await.unwrap();
        validate(pdf, Paper::Shipping, 25).await.unwrap();
        assert!(
            validate(b"%PDF-broken%%EOF", Paper::Label, 25)
                .await
                .is_err()
        );
        validate(include_bytes!("../fixtures/a4.pdf"), Paper::A4, 25)
            .await
            .unwrap();
        validate(include_bytes!("../fixtures/4x6.pdf"), Paper::Shipping, 25)
            .await
            .unwrap();
    }
    #[tokio::test]
    async fn page_limit() {
        let pair = include_bytes!("../fixtures/pair.pdf");
        validate(pair, Paper::Label, 2).await.unwrap();
        assert_eq!(
            validate(pair, Paper::Label, 1).await,
            Err("PDF exceeds the page limit.")
        );
    }
    #[tokio::test]
    async fn mixed_batch_accepts_different_sizes() {
        let mut pdf = include_bytes!("../fixtures/carrier-pair.pdf").to_vec();
        let width = b"290.000";
        let last = pdf.windows(width.len()).rposition(|w| w == width).unwrap();
        pdf[last..last + width.len()].copy_from_slice(b"288.000");
        validate(&pdf, Paper::Carrier, 25).await.unwrap();
    }
    #[tokio::test]
    async fn subprocess_limits() {
        assert!(run("/usr/bin/cat", &[], &[65; 65537]).await.is_none());
        assert!(run("/usr/bin/sleep", &["12"], &[]).await.is_none());
    }
    #[test]
    fn scheduler() {
        assert_eq!(
            acceptance("request id is Label-14 (1 file(s))", "Label"),
            Some(14)
        );
        assert_eq!(
            acceptance("request id is Other-14 (1 file(s))", "Label"),
            None
        );
        assert_eq!(
            job_state("job-state (enum) = completed", "abc"),
            Status::Unknown
        );
        assert_eq!(
            job_state("job-name (name) = abc\njob-state (enum) = aborted", "abc"),
            Status::Aborted
        );
    }

    #[tokio::test]
    #[ignore = "run via tests/cups.sh against the isolated null queue"]
    async fn isolated_cups() {
        let c = Cups {
            host: Some("127.0.0.1:18631"),
            cache: std::sync::Mutex::default(),
        };
        let queue = std::env::var("PF_NULL_QUEUE").expect("Use tests/cups.sh");
        assert!(queue.starts_with("PrintFerryTest"));
        let mut cfg = Config::parse(include_str!("../config.example.toml")).unwrap();
        cfg.printers[0].id = queue;
        let q = &cfg.printers[0];
        assert_eq!(
            c.availability(&format!("{}Stopped", q.id)).await,
            Availability::Stopped
        );
        assert_eq!(
            c.availability(&format!("{}Missing", q.id)).await,
            Availability::Unknown
        );
        assert_eq!(c.availability(&q.id).await, Availability::Accepting);
        let number = c
            .submit(
                &q.id,
                &q.presets[0],
                1,
                "synthetic",
                include_bytes!("../fixtures/label.pdf"),
            )
            .await
            .unwrap();
        let receipt = Receipt {
            queue: q.id.clone(),
            title: "synthetic".into(),
            number,
            start: Instant::now(),
        };
        for _ in 0..10 {
            if c.status(&receipt).await == Status::Completed {
                return;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        panic!("No matching completed job");
    }
}
