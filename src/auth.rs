use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier, password_hash::SaltString};
use axum::http::HeaderMap;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs::File,
    io::Read,
    time::{Duration, Instant},
};
use subtle::ConstantTimeEq;

pub fn random() -> String {
    let mut buf = [0; 32];
    File::open("/dev/urandom")
        .unwrap()
        .read_exact(&mut buf)
        .unwrap();
    buf.iter().map(|b| format!("{b:02x}")).collect()
}
pub fn hash(s: &str) -> String {
    format!("{:x}", Sha256::digest(s.as_bytes()))
}
#[derive(serde::Deserialize, serde::Serialize)]
pub struct Credentials {
    password: String,
    token: String,
}
impl Credentials {
    pub fn generate() -> (Self, String, String) {
        let password = random()[..24].to_owned();
        let token = random();
        let salt = SaltString::encode_b64(&random().as_bytes()[..24]).unwrap();
        let encoded = Argon2::default()
            .hash_password(password.as_bytes(), &salt)
            .unwrap()
            .to_string();
        (
            Self {
                password: encoded,
                token: token.clone(),
            },
            password,
            token,
        )
    }
    pub fn token(&self) -> &str {
        &self.token
    }
    pub fn check(&self, input: &str) -> bool {
        PasswordHash::new(&self.password).is_ok_and(|ph| {
            ph.algorithm.as_str() == "argon2id"
                && Argon2::default()
                    .verify_password(input.as_bytes(), &ph)
                    .is_ok()
        })
    }
    pub fn bearer(&self, h: &HeaderMap) -> bool {
        header(h, "authorization")
            .strip_prefix("Bearer ")
            .is_some_and(|s| {
                s.len() == 64
                    && if self.token.len() == 64 {
                        bool::from(s.as_bytes().ct_eq(self.token.as_bytes()))
                    } else {
                        bool::from(hash(s).as_bytes().ct_eq(self.token.as_bytes()))
                    }
            })
    }
}
pub fn header<'a>(h: &'a HeaderMap, name: &str) -> &'a str {
    h.get(name)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
}
pub fn cookie(h: &HeaderMap) -> &str {
    header(h, "cookie")
        .split(';')
        .find_map(|s| s.trim().strip_prefix("pf="))
        .unwrap_or_default()
}
#[derive(Default)]
pub struct Access {
    pub sessions: HashMap<String, (Instant, String)>,
    rates: HashMap<&'static str, (Instant, u32)>,
}
impl Access {
    pub fn allow(&mut self, group: &'static str, max: u32) -> bool {
        let rate = self.rates.entry(group).or_insert((Instant::now(), 0));
        if rate.0.elapsed() >= Duration::from_secs(60) {
            *rate = (Instant::now(), 0)
        }
        if rate.1 >= max {
            return false;
        }
        rate.1 += 1;
        true
    }
    pub fn csrf(&mut self, h: &HeaderMap) -> Option<String> {
        self.sessions
            .retain(|_, (start, _)| start.elapsed().as_secs() < 28800);
        self.sessions.get(cookie(h)).map(|(_, csrf)| csrf.clone())
    }
}
