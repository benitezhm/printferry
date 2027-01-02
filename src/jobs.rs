use super::*;
use axum::extract::{Multipart, Path, multipart::MultipartError};
use axum::response::IntoResponse;
use printferry::config::Paper;
use sha2::{Digest, Sha256};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

pub struct Entry {
    key: String,
    digest: [u8; 32],
    receipt: Arc<Receipt>,
    preset: String,
    copies: u8,
    pages: usize,
    created: u64,
}
impl Entry {
    fn view(&self, demo: bool) -> Value {
        let number = self.receipt.number;
        json!({
            "id": self.receipt.title,
            "queue": self.receipt.queue,
            "preset": self.preset,
            "copies": self.copies,
            "pages": self.pages,
            "created": self.created,
            "demo": demo,
            "submission": if number == 0 {"unknown"} else {"accepted"},
            "job_number": (number != 0).then_some(number),
            "status": Status::Unknown
        })
    }
}
pub async fn ready<A: Adapter>(State(s): State<Shared<A>>) -> Code {
    if ["/usr/bin/pdfinfo", "/usr/bin/prlimit"]
        .iter()
        .all(|p| std::path::Path::new(p).is_file())
        && (s.demo
            || ["/usr/bin/lp", "/usr/bin/lpstat", "/usr/bin/ipptool"]
                .iter()
                .all(|p| std::path::Path::new(p).is_file()))
    {
        Code::OK
    } else {
        Code::SERVICE_UNAVAILABLE
    }
}
pub async fn printers<A: Adapter>(State(s): State<Shared<A>>) -> Result<Json<Value>, Error> {
    let _permit = s.inspect.try_acquire().map_err(|_| busy())?;
    let mut data = vec![];
    for p in &s.cfg.printers {
        let mut item = json!(p);
        item["availability"] = json!(s.adapter.availability(&p.id).await);
        for preset in item["presets"].as_array_mut().into_iter().flatten() {
            if let Some(paper_str) = preset["paper"].as_str()
                && let Ok(paper) = serde_json::from_value::<Paper>(json!(paper_str))
            {
                let (w, h) = paper.mm();
                preset["width_mm"] = json!((w * 10.0).round() / 10.0);
                preset["height_mm"] = json!((h * 10.0).round() / 10.0);
            }
        }
        data.push(item);
    }
    Ok(Json(
        json!({"demo":s.demo,"printers":data,"max_pages":s.cfg.max_pages,"max_mib":s.cfg.max_mib,"max_copies":s.cfg.max_copies}),
    ))
}
async fn history<A: Adapter>(s: Shared<A>, id: Option<String>) -> Result<Vec<Value>, Error> {
    let _permit = s.inspect.try_acquire().map_err(|_| busy())?;
    let items: Vec<_> = s
        .jobs
        .lock()
        .unwrap()
        .iter()
        .rev()
        .filter(|e| e.receipt.start.elapsed().as_secs() < 86400)
        .filter(|e| id.as_ref().is_none_or(|v| *v == e.receipt.title))
        .take(10)
        .map(|e| (e.view(s.demo), e.receipt.clone()))
        .collect();
    let mut result = vec![];
    let deadline = tokio::time::Instant::now() + Duration::from_secs(12);
    for (mut item, j) in items {
        if j.number != 0 {
            item["status"] = json!(
                tokio::time::timeout_at(deadline, s.adapter.status(&j))
                    .await
                    .unwrap_or(Status::Unknown)
            );
        }
        result.push(item);
    }
    Ok(result)
}
pub async fn list<A: Adapter>(State(s): State<Shared<A>>) -> Result<Json<Value>, Error> {
    Ok(Json(json!({"jobs":history(s,None).await?})))
}
pub async fn clear<A: Adapter>(State(s): State<Shared<A>>) -> Json<Value> {
    let count = {
        let mut jobs = s.jobs.lock().unwrap();
        let n = jobs.len();
        jobs.clear();
        n
    };
    Json(json!({"cleared": count}))
}
pub async fn one<A: Adapter>(
    State(s): State<Shared<A>>,
    Path(id): Path<String>,
) -> Result<Response, Error> {
    let job = history(s, Some(id))
        .await?
        .pop()
        .ok_or_else(|| error(Code::NOT_FOUND, "missing", "Job not found."))?;
    let pending = matches!(
        job.get("status").and_then(|s| s.as_str()),
        Some("queued" | "held" | "processing" | "unknown")
    );
    let mut res = Json(job).into_response();
    if pending {
        res.headers_mut()
            .insert("retry-after", "3".parse().unwrap());
    }
    Ok(res)
}
fn invalid(reason: &str) -> Error {
    error(Code::BAD_REQUEST, "invalid", reason)
}
fn too_large() -> Error {
    error(
        Code::PAYLOAD_TOO_LARGE,
        "too_large",
        "PDF exceeds the upload limit.",
    )
}
fn multipart(e: MultipartError) -> Error {
    if e.status() == Code::PAYLOAD_TOO_LARGE {
        too_large()
    } else {
        invalid("Invalid multipart upload.")
    }
}
fn unknown(id: &str) -> Error {
    (
        Code::BAD_GATEWAY,
        Json(
            json!({"error":"unknown","id":id,"message":"Submission uncertain. Check job status before printing again."}),
        ),
    )
}
pub async fn inspect<A: Adapter>(
    State(s): State<Shared<A>>,
    req: Request,
) -> Result<Json<Value>, Error> {
    let _permit = s.upload.try_acquire().map_err(|_| busy())?;
    if header(req.headers(), "content-type") != "application/pdf" {
        return Err(error(
            Code::UNSUPPORTED_MEDIA_TYPE,
            "type",
            "Choose a PDF file.",
        ));
    }
    let pdf = axum::body::to_bytes(req.into_body(), s.cfg.max_mib * 1024 * 1024)
        .await
        .map_err(|_| too_large())?;
    let papers: Vec<_> = s
        .cfg
        .printers
        .iter()
        .flat_map(|q| q.presets.iter().map(|p| p.paper))
        .collect();
    match inspect_pdf(&pdf, s.cfg.max_pages, &papers).await {
        Ok((pages, paper)) => Ok(Json(json!({"pages":pages,"paper":paper}))),
        Err(_) => {
            let pages = validate_structure(&pdf, s.cfg.max_pages)
                .await
                .map_err(invalid)?;
            Ok(Json(json!({"pages":pages})))
        }
    }
}

pub async fn submit<A: Adapter + 'static>(
    State(s): State<Shared<A>>,
    h: HeaderMap,
    form: Result<Multipart, axum::extract::multipart::MultipartRejection>,
) -> Result<(Code, Json<Value>), Error> {
    let permit = s.upload.clone().try_acquire_owned().map_err(|_| busy())?;
    let key = if h.contains_key("idempotency-key") {
        let k = header(&h, "idempotency-key");
        if !(1..=128).contains(&k.len()) || !k.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(invalid("Invalid Idempotency-Key."));
        }
        hash(k)
    } else {
        random()
    };
    let mut data = form.map_err(|_| invalid("Expected multipart/form-data."))?;
    let mut pdf = None;
    let mut fields = std::collections::HashMap::new();
    while let Some(mut f) = data.next_field().await.map_err(multipart)? {
        let name = f.name().unwrap_or("").to_string();
        if name == "file" && pdf.is_none() {
            if f.content_type() != Some("application/pdf") {
                return Err(error(
                    Code::UNSUPPORTED_MEDIA_TYPE,
                    "type",
                    "Choose a PDF file.",
                ));
            }
            let mut buf = Vec::new();
            while let Some(chunk) = f.chunk().await.map_err(multipart)? {
                if buf.len() + chunk.len() > s.cfg.max_mib * 1024 * 1024 {
                    return Err(too_large());
                }
                buf.extend_from_slice(&chunk);
            }
            pdf = Some(buf)
        } else if matches!(name.as_str(), "queue" | "preset" | "copies")
            && !fields.contains_key(&name)
        {
            let mut text = Vec::new();
            while let Some(chunk) = f.chunk().await.map_err(multipart)? {
                if text.len() + chunk.len() > 100 {
                    return Err(invalid("Field too long."));
                }
                text.extend_from_slice(&chunk);
            }
            fields.insert(
                name,
                String::from_utf8(text).map_err(|_| invalid("Invalid setting."))?,
            );
        } else {
            return Err(invalid("Unexpected or duplicate field."));
        }
    }
    let pdf = pdf.ok_or_else(|| invalid("Select a PDF."))?;
    let q = s
        .cfg
        .printers
        .iter()
        .find(|q| Some(&q.id) == fields.get("queue"))
        .ok_or_else(|| invalid("Choose a configured printer."))?;
    let p = q
        .presets
        .iter()
        .find(|p| Some(&p.id) == fields.get("preset"))
        .ok_or_else(|| invalid("Choose a matching paper preset."))?;
    let copies = fields
        .get("copies")
        .and_then(|v| v.parse::<u8>().ok())
        .filter(|n| (1..=s.cfg.max_copies).contains(n))
        .ok_or_else(|| invalid("Invalid copy count."))?;
    let digest = Sha256::new()
        .chain_update(format!("{}/{}/{copies}/", q.id, p.id))
        .chain_update(&pdf)
        .finalize()
        .into();
    {
        let mut jobs = s.jobs.lock().unwrap();
        jobs.retain(|e| e.receipt.start.elapsed().as_secs() < 86400);
        if let Some(e) = jobs.iter().find(|e| e.key == key) {
            if e.digest != digest {
                return Err(error(
                    Code::CONFLICT,
                    "conflict",
                    "Key already used for a different request.",
                ));
            }
            return if e.receipt.number == 0 {
                Err(unknown(&e.receipt.title))
            } else {
                Ok((Code::ACCEPTED, Json(e.view(s.demo))))
            };
        }
    }
    let pages = validate(&pdf, p.paper, s.cfg.max_pages)
        .await
        .map_err(invalid)?;
    if s.adapter.availability(&q.id).await != Availability::Accepting {
        return Err(error(
            Code::SERVICE_UNAVAILABLE,
            "unavailable",
            "Queue unavailable. Check the print system and refresh.",
        ));
    }
    let queue = q.id.clone();
    let settings = p.clone();
    let title = random();
    let id = title.clone();
    // Continue recording the outcome if the browser disconnects during lp.
    tokio::spawn(async move {
        let _permit = permit;
        let number = s
            .adapter
            .submit(&queue, &settings, copies, &title, &pdf)
            .await
            .unwrap_or(0);
        let entry = Entry {
            key,
            digest,
            receipt: Arc::new(Receipt {
                queue,
                title,
                number,
                start: Instant::now(),
            }),
            preset: settings.id,
            pages,
            copies,
            created: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
        };
        let result = if number == 0 {
            Err(unknown(&entry.receipt.title))
        } else {
            Ok((Code::ACCEPTED, Json(entry.view(s.demo))))
        };
        let mut jobs = s.jobs.lock().unwrap();
        if jobs.len() == 256 {
            jobs.remove(0);
        }
        jobs.push(entry);
        result
    })
    .await
    .map_err(|_| unknown(&id))?
}
