use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier, password_hash::SaltString};
use axum::http::HeaderMap;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs::{self, File},
    io::{Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::Path,
    sync::RwLock,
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
pub struct CredentialStore {
    password: String,
    token: String,
}
impl CredentialStore {
    pub fn token(&self) -> &str {
        &self.token
    }
}

pub struct Credentials {
    password: String,
    token: RwLock<String>,
}
impl Credentials {
    pub fn from_store(store: CredentialStore) -> Self {
        Self {
            password: store.password,
            token: RwLock::new(store.token),
        }
    }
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
                token: RwLock::new(token.clone()),
            },
            password,
            token,
        )
    }
    pub fn to_store(&self) -> CredentialStore {
        CredentialStore {
            password: self.password.clone(),
            token: self.token.read().unwrap().clone(),
        }
    }
    pub fn token(&self) -> String {
        self.token.read().unwrap().clone()
    }
    pub fn replace_token(&self, new: String) {
        *self.token.write().unwrap() = new;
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
        let token = self.token.read().unwrap();
        header(h, "authorization")
            .strip_prefix("Bearer ")
            .is_some_and(|s| {
                s.len() == 64
                    && (bool::from(s.as_bytes().ct_eq(token.as_bytes()))
                        || bool::from(hash(s).as_bytes().ct_eq(token.as_bytes())))
            })
    }
}

pub fn load_store(path: &str) -> Result<CredentialStore, &'static str> {
    toml::from_str(&fs::read_to_string(path).map_err(|_| "Cannot read hash file")?)
        .map_err(|_| "Invalid hash file")
}

pub struct RotateError {
    pub message: String,
    pub not_writable: bool,
}
impl std::fmt::Display for RotateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::fmt::Debug for RotateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(self, f)
    }
}
impl std::error::Error for RotateError {}

fn io_rotate_err(context: &str, e: std::io::Error) -> RotateError {
    let not_writable = matches!(
        e.kind(),
        std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem
    );
    RotateError {
        message: format!("{context}: {e}"),
        not_writable,
    }
}

pub fn rotate_token_file(cred_path: &Path) -> Result<String, RotateError> {
    use std::os::unix::io::AsRawFd;

    let lock =
        File::open(cred_path).map_err(|e| io_rotate_err("Cannot open credentials file", e))?;
    if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX) } != 0 {
        return Err(RotateError {
            message: "Cannot acquire file lock".into(),
            not_writable: false,
        });
    }

    let content = fs::read_to_string(cred_path)
        .map_err(|e| io_rotate_err("Cannot read credentials file", e))?;
    let mut store: CredentialStore = toml::from_str(&content).map_err(|e| RotateError {
        message: format!("Invalid credentials file: {e}"),
        not_writable: false,
    })?;

    let new_token = random();
    store.token = new_token.clone();

    let dir = cred_path.parent().ok_or_else(|| RotateError {
        message: "No parent directory".into(),
        not_writable: false,
    })?;
    let tmp_path = dir.join(".credentials.tmp");
    let serialized = toml::to_string(&store).map_err(|e| RotateError {
        message: format!("Cannot serialize credentials: {e}"),
        not_writable: false,
    })?;

    let mut tmp = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp_path)
        .map_err(|e| io_rotate_err("Cannot create temp file", e))?;
    tmp.write_all(serialized.as_bytes())
        .map_err(|e| io_rotate_err("Cannot write temp file", e))?;
    tmp.sync_all()
        .map_err(|e| io_rotate_err("Cannot sync temp file", e))?;
    drop(tmp);

    fs::rename(&tmp_path, cred_path)
        .map_err(|e| io_rotate_err("Cannot replace credentials file", e))?;

    Ok(new_token)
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
