use serde::{Deserialize, Serialize};
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub origin: String,
    pub port: u16,
    pub max_mib: usize,
    pub max_pages: usize,
    pub max_copies: u8,
    pub printers: Vec<Printer>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Printer {
    pub id: String,
    pub name: String,
    pub presets: Vec<Preset>,
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    pub id: String,
    pub paper: Paper,
    pub media: String,
}
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq)]
pub enum Paper {
    #[serde(rename = "100 × 150 mm")]
    Label,
    #[serde(rename = "4 × 6 in")]
    Shipping,
    A6,
    #[serde(rename = "102.3 × 152 mm")]
    Carrier,
    A4,
}
impl Paper {
    pub fn points(self) -> (f32, f32) {
        match self {
            Self::Label => (283.465, 425.197),
            Self::Shipping => (288., 432.),
            Self::A6 => (297.638, 419.528),
            Self::Carrier => (290., 431.),
            Self::A4 => (595.276, 841.89),
        }
    }
    pub fn mm(self) -> (f32, f32) {
        let (w, h) = self.points();
        (w * 25.4 / 72.0, h * 25.4 / 72.0)
    }
}
fn safe(s: &str) -> bool {
    s.len() <= 100
        && s.starts_with(|c: char| c.is_ascii_alphanumeric())
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-.".contains(&c))
}
impl Config {
    pub fn parse(input: &str) -> Result<Self, &'static str> {
        let c: Self = toml::from_str(input).map_err(|_| "Invalid TOML configuration")?;
        let https = c.origin.strip_prefix("https://").is_some_and(|host| {
            !host.is_empty()
                && host
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b".-:".contains(&b))
        });
        if !(https || c.origin == format!("http://127.0.0.1:{}", c.port))
            || c.port == 0
            || !(1..=16).contains(&c.max_mib)
            || !(1..=50).contains(&c.max_pages)
            || !(1..=50).contains(&c.max_copies)
            || !(1..=8).contains(&c.printers.len())
        {
            return Err("Invalid origin, port or limits");
        }
        for (i, p) in c.printers.iter().enumerate() {
            if !safe(&p.id)
                || p.name.trim().is_empty()
                || p.name.len() > 64
                || c.printers[..i]
                    .iter()
                    .any(|q| q.id.eq_ignore_ascii_case(&p.id))
                || !(1..=8).contains(&p.presets.len())
            {
                return Err("Invalid printer");
            }
            for (j, s) in p.presets.iter().enumerate() {
                if !safe(&s.id) || !safe(&s.media) || p.presets[..j].iter().any(|t| t.id == s.id) {
                    return Err("Invalid preset");
                }
            }
        }
        Ok(c)
    }
}
