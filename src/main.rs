mod auth;
mod jobs;
use auth::*;
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Request, State},
    http::{HeaderMap, StatusCode as Code, header},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use printferry::{config::Config, printing::*};
use serde_json::{Value, json};
use std::{
    fs,
    io::{IsTerminal, Write},
    net::Ipv4Addr,
    os::unix::fs::OpenOptionsExt,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::Semaphore;

struct App<A> {
    cfg: Config,
    auth: Arc<Credentials>,
    access: Mutex<Access>,
    adapter: A,
    demo: bool,
    upload: Arc<Semaphore>,
    inspect: Semaphore,
    login: Arc<Semaphore>,
    jobs: Mutex<Vec<jobs::Entry>>,
    cred_path: Option<PathBuf>,
}
type Shared<A> = Arc<App<A>>;
type Error = (Code, Json<Value>);
fn error(status: Code, code: &str, message: &str) -> Error {
    (status, Json(json!({"error":code,"message":message})))
}
fn busy() -> Error {
    error(
        Code::TOO_MANY_REQUESTS,
        "busy",
        "Service busy. Wait before trying again.",
    )
}
fn unauthorized() -> Error {
    error(
        Code::UNAUTHORIZED,
        "unauthorized",
        "Sign in with a valid credential.",
    )
}
async fn guard<A: Adapter + 'static>(
    State(s): State<Shared<A>>,
    req: Request,
    next: Next,
) -> Response {
    let path = req.uri().path();
    let check = (|| {
        let mut access = s.access.lock().unwrap();
        let h = req.headers();
        if path.starts_with("/api/") {
            if !s.auth.bearer(h) {
                return Err(unauthorized());
            }
        } else if path.starts_with("/ui/") {
            let login = path == "/ui/login";
            let csrf = if login {
                "login".to_string()
            } else {
                access.csrf(h).ok_or_else(unauthorized)?
            };
            if matches!(req.method().as_str(), "POST" | "DELETE")
                && (header(h, "origin") != s.cfg.origin || header(h, "x-csrf-token") != csrf)
            {
                return Err(error(
                    Code::FORBIDDEN,
                    "csrf",
                    "Reload the page from the configured origin.",
                ));
            }
            if login && !access.allow("login", 8) {
                return Err(busy());
            }
        }
        if (path.starts_with("/api/") || path.starts_with("/ui/")) && !access.allow("requests", 240)
        {
            return Err(busy());
        }
        if path == "/ui/inspect" && !access.allow("inspections", 30) {
            return Err(busy());
        }
        if path.ends_with("/jobs") && req.method() == "POST" && !access.allow("uploads", 30) {
            return Err(busy());
        }
        if path == "/ui/token/rotate" && !access.allow("rotate", 3) {
            return Err(busy());
        }
        Ok(())
    })();
    let mut res = match check {
        Err(e) => e.into_response(),
        Ok(()) => match tokio::time::timeout(Duration::from_secs(60), next.run(req)).await {
            Ok(r) => r,
            Err(_) => error(
                Code::GATEWAY_TIMEOUT,
                "unknown",
                "Request timed out. Check jobs before printing again.",
            )
            .into_response(),
        },
    };
    for (k, v) in [
        ("cache-control", "no-store"),
        ("x-content-type-options", "nosniff"),
        ("referrer-policy", "no-referrer"),
        (
            "content-security-policy",
            "default-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'; object-src 'none'",
        ),
    ] {
        res.headers_mut().insert(k, v.parse().unwrap());
    }
    res
}
fn set_cookie(cfg: &Config, id: &str) -> Response {
    let age = if id.is_empty() { 0 } else { 28800 };
    let secure = if cfg.origin.starts_with("https://") {
        "; Secure"
    } else {
        ""
    };
    (
        [(
            header::SET_COOKIE,
            format!("pf={id}; HttpOnly; SameSite=Strict; Path=/; Max-Age={age}{secure}"),
        )],
        Json(json!({"ok":true})),
    )
        .into_response()
}
async fn login<A: Adapter>(
    State(s): State<Shared<A>>,
    h: HeaderMap,
    password: String,
) -> Result<Response, Error> {
    let permit = s.login.clone().try_acquire_owned().map_err(|_| busy())?;
    let auth = s.auth.clone();
    if !tokio::task::spawn_blocking(move || {
        let _permit = permit;
        auth.check(&password)
    })
    .await
    .unwrap_or(false)
    {
        return Err(unauthorized());
    }
    let mut access = s.access.lock().unwrap();
    access.csrf(&h);
    access.sessions.remove(cookie(&h));
    if access.sessions.len() >= 32 {
        return Err(busy());
    }
    let id = random();
    access
        .sessions
        .insert(id.clone(), (std::time::Instant::now(), random()));
    Ok(set_cookie(&s.cfg, &id))
}
async fn logout<A: Adapter>(State(s): State<Shared<A>>, h: HeaderMap) -> Response {
    s.access.lock().unwrap().sessions.remove(cookie(&h));
    set_cookie(&s.cfg, "")
}
async fn token<A: Adapter>(State(s): State<Shared<A>>) -> Json<Value> {
    Json(json!({"token": s.auth.token()}))
}
async fn rotate<A: Adapter>(State(s): State<Shared<A>>) -> Result<Json<Value>, Error> {
    let new_token = if let Some(path) = &s.cred_path {
        rotate_token_file(path).map_err(|e| {
            let hint = if e.not_writable {
                format!(
                    "{}. If using systemd, move credentials to the StateDirectory — \
                     see docs/operations.md § Private deployment checklist.",
                    e.message
                )
            } else {
                e.message
            };
            error(Code::INTERNAL_SERVER_ERROR, "rotation_failed", &hint)
        })?
    } else {
        random()
    };

    s.auth.replace_token(new_token.clone());

    let message = if s.cred_path.is_none() {
        "Token replaced in memory only (demo mode). It will reset on restart."
    } else {
        "Token replaced. Run setup again on each computer: uvx --from \"git+https://github.com/benitezhm/printferry@main#subdirectory=mcp\" printferry-mcp setup <url>"
    };

    Ok(Json(json!({
        "token": new_token,
        "message": message,
    })))
}
async fn home<A: Adapter>(State(s): State<Shared<A>>, h: HeaderMap) -> Html<String> {
    let csrf = s.access.lock().unwrap().csrf(&h);
    Html(
        include_str!("../assets/index.html")
            .replace(
                "@content",
                if csrf.is_some() {
                    include_str!("../assets/print.html")
                } else {
                    include_str!("../assets/login.html")
                },
            )
            .replace("@csrf", csrf.as_deref().unwrap_or("login"))
            .replace("@mode", if s.demo { "Demo mode" } else { "Connected" })
            .replace("@demo", if s.demo { "true" } else { "false" })
            .replace("@max", &s.cfg.max_copies.to_string())
            .replace("@size", &s.cfg.max_mib.to_string())
            .replace("@pages", &s.cfg.max_pages.to_string())
            .replace("@url", &s.cfg.origin),
    )
}
fn make_app<A: Adapter + 'static>(
    cfg: Config,
    auth: Credentials,
    adapter: A,
    demo: bool,
    cred_path: Option<PathBuf>,
) -> Shared<A> {
    Arc::new(App {
        cfg,
        auth: Arc::new(auth),
        access: Mutex::default(),
        adapter,
        demo,
        upload: Arc::new(Semaphore::new(1)),
        inspect: Semaphore::new(2),
        login: Arc::new(Semaphore::new(1)),
        jobs: Mutex::default(),
        cred_path,
    })
}
fn router<A: Adapter + 'static>(s: Shared<A>) -> Router {
    let limit = s.cfg.max_mib * 1024 * 1024 + 16384;
    let routes = Router::new()
        .route("/printers", get(jobs::printers::<A>))
        .route(
            "/jobs",
            get(jobs::list::<A>)
                .post(jobs::submit::<A>)
                .delete(jobs::clear::<A>),
        )
        .route("/jobs/{id}", get(jobs::one::<A>));
    Router::new()
        .route("/", get(home::<A>))
        .route("/healthz", get(|| async { "ok" }))
        .route("/readyz", get(jobs::ready::<A>))
        .route(
            "/app.css",
            get(|| async {
                (
                    [
                        (header::CONTENT_TYPE, "text/css"),
                        (header::CACHE_CONTROL, "no-cache"),
                    ],
                    include_str!("../assets/app.css"),
                )
            }),
        )
        .route(
            "/app.js",
            get(|| async {
                (
                    [
                        (header::CONTENT_TYPE, "text/javascript"),
                        (header::CACHE_CONTROL, "no-cache"),
                    ],
                    include_str!("../assets/app.js"),
                )
            }),
        )
        .route(
            "/ui/login",
            post(login::<A>).layer(DefaultBodyLimit::max(256)),
        )
        .route("/ui/logout", post(logout::<A>))
        .route("/ui/token", get(token::<A>))
        .route("/ui/token/rotate", post(rotate::<A>))
        .nest("/api/v1", routes.clone())
        .route("/ui/inspect", post(jobs::inspect::<A>))
        .nest("/ui", routes)
        .layer(DefaultBodyLimit::max(limit))
        .layer(middleware::from_fn_with_state(s.clone(), guard::<A>))
        .with_state(s)
}

fn parse_bind(address: &str) -> Result<Ipv4Addr, &'static str> {
    let ip: Ipv4Addr = address.parse().map_err(|_| "Expected an IPv4 address")?;
    if ip.is_loopback() || ip.is_unspecified() {
        return Err("Use a private or link-local IPv4 address (not 127.x or 0.0.0.0)");
    }
    Ok(ip)
}

async fn watch_credentials(auth: Arc<Credentials>, path: PathBuf) {
    let mut last_modified = fs::metadata(&path).ok().and_then(|m| m.modified().ok());
    loop {
        tokio::time::sleep(Duration::from_secs(5)).await;
        let current = fs::metadata(&path).ok().and_then(|m| m.modified().ok());
        if current == last_modified {
            continue;
        }
        match load_store(path.to_str().unwrap_or("")) {
            Ok(store) => {
                auth.replace_token(store.token().to_owned());
            }
            Err(_) => {
                eprintln!("Warning: credentials file changed but cannot be loaded");
            }
        }
        last_modified = current;
    }
}

fn serve<A: Adapter + 'static>(
    cfg: Config,
    auth: Credentials,
    adapter: A,
    demo: bool,
    cred_path: Option<PathBuf>,
) -> (Router, Option<(Arc<Credentials>, PathBuf)>) {
    let app = make_app(cfg, auth, adapter, demo, cred_path);
    let watch = app.cred_path.clone().map(|p| (app.auth.clone(), p));
    (router(app), watch)
}

#[tokio::main(worker_threads = 2)]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    if unsafe { libc::geteuid() } == 0 {
        return Err("Run as an unprivileged user".into());
    }
    let args: Vec<_> = std::env::args().skip(1).collect();
    let len = args.len();
    let (args, bind_ip) = if len >= 2 && args[len - 2] == "--bind" {
        let ip = parse_bind(&args[len - 1])?;
        (&args[..len - 2], Some(ip))
    } else {
        (&args[..], None)
    };
    let (mut cfg, auth, demo, cred_path) = match args {
        [cmd, path] if cmd == "show-token" => {
            let store = load_store(path)?;
            println!("{}", store.token());
            return Ok(());
        }
        [cmd, path] if cmd == "rotate-token" => {
            if !std::io::stdout().is_terminal() {
                return Err("Use an interactive terminal".into());
            }
            let cred_path = PathBuf::from(path);
            eprintln!("All connected agents will stop working until you give them the new token.");
            eprint!("Continue? [y/N] ");
            std::io::stderr().flush()?;
            let mut answer = String::new();
            std::io::stdin().read_line(&mut answer)?;
            if !answer.trim().eq_ignore_ascii_case("y") {
                eprintln!("Cancelled.");
                return Ok(());
            }
            let new_token = rotate_token_file(&cred_path)?;
            println!("{new_token}");
            eprintln!("Token replaced. Run setup again on each computer:");
            eprintln!(
                "  uvx --from \"git+https://github.com/benitezhm/printferry@main#subdirectory=mcp\" printferry-mcp setup <url>"
            );
            return Ok(());
        }
        [cmd, path] if cmd == "init" => {
            if !std::io::stdout().is_terminal() {
                return Err("Use an interactive terminal".into());
            }
            let (cred, p, t) = Credentials::generate();
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(path)?;
            file.write_all(toml::to_string(&cred.to_store())?.as_bytes())?;
            println!("Save once in a password manager.\nOperator password: {p}\nAPI token: {t}");
            return Ok(());
        }
        [cmd] if cmd == "--demo" => {
            if !std::io::stdout().is_terminal() {
                return Err("Use an interactive terminal or --demo HASH_FILE".into());
            }
            let (cred, p, t) = Credentials::generate();
            println!("Temporary demo password: {p}\nTemporary demo API token: {t}");
            (
                Config::parse(include_str!("../config.example.toml"))?,
                cred,
                true,
                None,
            )
        }
        [cmd, path] if cmd == "--demo" => (
            Config::parse(include_str!("../config.example.toml"))?,
            Credentials::from_store(load_store(path)?),
            true,
            Some(PathBuf::from(path)),
        ),
        [cmd, config, path] if cmd == "serve" => (
            Config::parse(&fs::read_to_string(config)?)?,
            Credentials::from_store(load_store(path)?),
            false,
            Some(PathBuf::from(path)),
        ),
        _ => {
            return Err(
                "Usage: printferry --demo [HASH_FILE] | init CRED_FILE | show-token CRED_FILE | rotate-token CRED_FILE | serve CONFIG CRED_FILE  [--bind ADDRESS]"
                    .into(),
            );
        }
    };
    let listener = if let Some(ip) = bind_ip {
        cfg.origin = format!("http://{ip}:{}", cfg.port);
        tokio::net::TcpListener::bind((ip, cfg.port)).await?
    } else {
        tokio::net::TcpListener::bind(("127.0.0.1", cfg.port)).await?
    };
    println!(
        "PrintFerry {} at {}",
        if demo { "demo" } else { "serving" },
        cfg.origin
    );
    let (app, watch) = if demo {
        serve(cfg, auth, Demo::default(), true, cred_path)
    } else {
        serve(cfg, auth, Cups::default(), false, cred_path)
    };
    if let Some((auth_ref, path)) = watch {
        tokio::spawn(watch_credentials(auth_ref, path));
    }
    axum::serve(listener, app).await?;
    Ok(())
}

#[cfg(test)]
mod tests;
