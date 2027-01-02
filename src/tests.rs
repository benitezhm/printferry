use super::*;
use axum::body::{Body, to_bytes};
use printferry::config::Preset;
use std::os::unix::fs::PermissionsExt;
use tower::ServiceExt;

fn setup<A: Adapter + 'static>(a: A) -> (Router, String, String) {
    let mut cfg = Config::parse(include_str!("../config.example.toml")).unwrap();
    cfg.max_mib = 1;
    let (c, p, t) = Credentials::generate();
    let app = make_app(cfg, c, a, true, None);
    (router(app), p, t)
}
fn post(token: &str, key: &str, q: &str, p: &str, c: &str, mime: &str, pdf: &[u8]) -> Request {
    let mut b = String::new();
    for (field, v) in [("queue", q), ("preset", p), ("copies", c)] {
        b += &format!("--pf\r\nContent-Disposition: form-data; name=\"{field}\"\r\n\r\n{v}\r\n");
    }
    b += &format!(
        "--pf\r\nContent-Disposition: form-data; name=\"file\"; filename=\"test.pdf\"\r\nContent-Type: {mime}\r\n\r\n"
    );
    let body = [b.as_bytes(), pdf, b"\r\n--pf--\r\n"].concat();
    Request::post("/api/v1/jobs")
        .header("Authorization", format!("Bearer {token}"))
        .header("Idempotency-Key", key)
        .header("Content-Type", "multipart/form-data; boundary=pf")
        .body(Body::from(body))
        .unwrap()
}
async fn call(r: &Router, req: Request) -> (u16, Value) {
    let res = r.clone().oneshot(req).await.unwrap();
    let status = res.status().as_u16();
    let body = to_bytes(res.into_body(), 65536).await.unwrap();
    (status, serde_json::from_slice(&body).unwrap())
}
const PDF: &[u8] = include_bytes!("../fixtures/label.pdf");
const MIME: &str = "application/pdf";
#[tokio::test]
async fn validation_and_replay() {
    let (r, _, t) = setup(Demo::default());
    for (q, p, c, m, f, status) in [
        ("Bad", "label", "1", MIME, PDF, 400),
        ("Thermal", "document", "1", MIME, PDF, 400),
        ("Thermal", "label", "11", MIME, PDF, 400),
        ("Thermal", "label", "1", "text/plain", PDF, 415),
        ("Thermal", "label", "1", MIME, b"invalid", 400),
        ("Thermal", "label", "1", MIME, &vec![0; 1048577], 413),
        ("Thermal", "label", "1", MIME, &vec![0; 1100000], 413),
    ] {
        assert_eq!(call(&r, post(&t, "a", q, p, c, m, f)).await.0, status)
    }
    let send = |token: &str, c| post(token, "a", "Thermal", "label", c, MIME, PDF);
    assert_eq!(call(&r, send("", "1")).await.0, 401);
    let (a, b) = tokio::join!(call(&r, send(&t, "1")), call(&r, send(&t, "1")));
    assert_eq!((a.0, b.0), (202, 429));
    assert_eq!(call(&r, send(&t, "1")).await, a);
    assert_eq!(call(&r, send(&t, "2")).await.0, 409);
    let get = |url: String| {
        Request::get(url)
            .header("Authorization", format!("Bearer {t}"))
            .body(Body::empty())
            .unwrap()
    };
    let id = a.1["id"].as_str().unwrap();
    assert_eq!(
        call(&r, get(format!("/api/v1/jobs/{id}"))).await.1["status"],
        "queued"
    );
    assert_eq!(
        call(&r, get("/api/v1/jobs".into())).await.1["jobs"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(call(&r, get("/api/v1/jobs/foreign".into())).await.0, 404);
}
struct Failure(Availability);
impl Adapter for Failure {
    async fn availability(&self, _: &str) -> Availability {
        self.0
    }
    async fn submit(&self, _: &str, _: &Preset, _: u8, _: &str, _: &[u8]) -> Option<u32> {
        None
    }
    async fn status(&self, _: &Receipt) -> Status {
        panic!()
    }
}
#[tokio::test]
async fn ambiguous_and_stopped() {
    for (state, status) in [(Availability::Accepting, 502), (Availability::Stopped, 503)] {
        let (r, _, t) = setup(Failure(state));
        let send = || post(&t, "k", "Thermal", "label", "1", MIME, PDF);
        let a = call(&r, send()).await;
        assert_eq!(a.0, status);
        assert_eq!(call(&r, send()).await, a);
    }
}
#[tokio::test]
async fn login_and_csrf() {
    let (r, p, _) = setup(Demo::default());
    let login = |origin: &str, p: String| {
        Request::post("/ui/login")
            .header("Origin", origin)
            .header("X-CSRF-Token", "login")
            .body(Body::from(p))
            .unwrap()
    };
    let origin = "http://127.0.0.1:8787";
    assert_eq!(
        call(&r, login("https://example.org", p.clone())).await.0,
        403
    );
    assert_eq!(call(&r, login(origin, "wrong".into())).await.0, 401);
    let res = r.clone().oneshot(login(origin, p)).await.unwrap();
    let cookie = header(res.headers(), "set-cookie");
    assert!(cookie.contains("HttpOnly"));
    for (url, status) in [("/api/v1/jobs", 401), ("/ui/jobs", 200)] {
        assert_eq!(
            call(
                &r,
                Request::get(url)
                    .header("Cookie", cookie)
                    .body(Body::empty())
                    .unwrap()
            )
            .await
            .0,
            status
        )
    }
    assert_eq!(
        call(
            &r,
            Request::post("/ui/jobs")
                .header("Origin", origin)
                .header("Cookie", cookie)
                .body(Body::empty())
                .unwrap()
        )
        .await
        .0,
        403
    )
}

#[test]
fn expiry_and_throttle() {
    let mut access = Access::default();
    let mut h = HeaderMap::new();
    h.insert("cookie", "pf=example".parse().unwrap());
    access.sessions.insert(
        "example".into(),
        (
            std::time::Instant::now() - Duration::from_secs(28801),
            "expired".into(),
        ),
    );
    assert!(access.csrf(&h).is_none());
    assert!(access.allow("login", 1));
    assert!(!access.allow("login", 1));
    assert!(access.allow("uploads", 1));
}

#[test]
fn untrusted_config() {
    let input = include_str!("../config.example.toml");
    for (field, value) in [
        ("Thermal", "-d"),
        ("Office", "thermal"),
        ("Custom.4x6in", "A4 raw"),
        ("127.0.0.1", "0.0.0.0"),
        ("max_pages = 25", "max_pages = 51"),
    ] {
        assert!(Config::parse(&input.replace(field, value)).is_err())
    }
}

#[tokio::test]
async fn demo_lifecycle() {
    let demo = Demo::default();
    for (elapsed, expected) in [
        (0, Status::Queued),
        (4, Status::Processing),
        (10, Status::Completed),
    ] {
        let receipt = Receipt {
            queue: "Thermal".into(),
            title: "test".into(),
            number: 1,
            start: std::time::Instant::now() - Duration::from_secs(elapsed),
        };
        assert_eq!(demo.status(&receipt).await, expected);
    }
}

#[tokio::test]
async fn label_batches() {
    let (r, _, token) = setup(Demo::default());
    let pair = include_bytes!("../fixtures/carrier-pair.pdf");
    for (preset, pdf, pages) in [
        ("carrier", pair.as_slice(), 2),
        (
            "a6",
            include_bytes!("../fixtures/a6-batch.pdf").as_slice(),
            5,
        ),
    ] {
        let request = || post(&token, preset, "Thermal", preset, "1", MIME, pdf);
        let (code, job) = call(&r, request()).await;
        assert_eq!(code, 202);
        assert_eq!(job["pages"], pages);
        assert_eq!(job["copies"], 1);
        assert_eq!(job["job_number"], if pages == 2 { 1 } else { 2 });
        assert_eq!(call(&r, request()).await.1, job);
    }
}

#[tokio::test]
async fn inspection_is_private_bounded_and_does_not_submit() {
    let (r, p, _) = setup(Demo::default());
    let origin = "http://127.0.0.1:8787";
    let login = Request::post("/ui/login")
        .header("origin", origin)
        .header("x-csrf-token", "login")
        .body(Body::from(p))
        .unwrap();
    let res = r.clone().oneshot(login).await.unwrap();
    let cookie = header(res.headers(), "set-cookie")
        .split(';')
        .next()
        .unwrap();
    let get = |url| {
        Request::get(url)
            .header("cookie", cookie)
            .body(Body::empty())
            .unwrap()
    };
    let home = r.clone().oneshot(get("/")).await.unwrap();
    let html =
        String::from_utf8(to_bytes(home.into_body(), 65536).await.unwrap().to_vec()).unwrap();
    let csrf = html
        .split_once("data-csrf=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap();
    let inspect = |cookie: &str, csrf: &str, data: Vec<u8>| {
        Request::post("/ui/inspect")
            .header("cookie", cookie)
            .header("origin", origin)
            .header("x-csrf-token", csrf)
            .header("content-type", MIME)
            .body(Body::from(data))
            .unwrap()
    };
    assert_eq!(call(&r, inspect("", csrf, vec![])).await.0, 401);
    assert_eq!(call(&r, inspect(cookie, "", vec![])).await.0, 403);
    assert_eq!(
        call(&r, inspect(cookie, csrf, vec![0; 1048577])).await.0,
        413
    );
    assert_eq!(call(&r, inspect(cookie, csrf, vec![])).await.0, 400);
    let response = call(
        &r,
        inspect(
            cookie,
            csrf,
            include_bytes!("../fixtures/carrier-pair.pdf").to_vec(),
        ),
    )
    .await;
    assert_eq!(response, (200, json!({"paper":"102.3 × 152 mm","pages":2})));
    assert_eq!(call(&r, get("/ui/jobs")).await.1, json!({"jobs":[]}));
}

async fn session(r: &Router, password: &str) -> (String, String) {
    let origin = "http://127.0.0.1:8787";
    let login = Request::post("/ui/login")
        .header("origin", origin)
        .header("x-csrf-token", "login")
        .body(Body::from(password.to_string()))
        .unwrap();
    let res = r.clone().oneshot(login).await.unwrap();
    let cookie = header(res.headers(), "set-cookie")
        .split(';')
        .next()
        .unwrap()
        .to_string();
    let home = r
        .clone()
        .oneshot(
            Request::get("/")
                .header("cookie", &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let html =
        String::from_utf8(to_bytes(home.into_body(), 65536).await.unwrap().to_vec()).unwrap();
    let csrf = html
        .split_once("data-csrf=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap()
        .to_string();
    (cookie, csrf)
}

#[tokio::test]
async fn rotate_via_ui() {
    let (r, p, old_token) = setup(Demo::default());
    let origin = "http://127.0.0.1:8787";
    let (cookie, csrf) = session(&r, &p).await;

    // Get initial token via UI
    let (status, data) = call(
        &r,
        Request::get("/ui/token")
            .header("cookie", &cookie)
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(data["token"].as_str().unwrap(), old_token);

    // Rotate
    let (status, data) = call(
        &r,
        Request::post("/ui/token/rotate")
            .header("cookie", &cookie)
            .header("origin", origin)
            .header("x-csrf-token", &csrf)
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, 200);
    let new_token = data["token"].as_str().unwrap().to_string();
    assert!(data["message"].as_str().is_some());
    assert_ne!(new_token, old_token);

    // Old token gets 401
    assert_eq!(
        call(
            &r,
            Request::get("/api/v1/printers")
                .header("Authorization", format!("Bearer {old_token}"))
                .body(Body::empty())
                .unwrap()
        )
        .await
        .0,
        401
    );

    // New token works
    assert_eq!(
        call(
            &r,
            Request::get("/api/v1/printers")
                .header("Authorization", format!("Bearer {new_token}"))
                .body(Body::empty())
                .unwrap()
        )
        .await
        .0,
        200
    );

    // Operator password still works
    let login_res = r
        .clone()
        .oneshot(
            Request::post("/ui/login")
                .header("origin", origin)
                .header("x-csrf-token", "login")
                .body(Body::from(p))
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(header(login_res.headers(), "set-cookie").contains("pf="));
}

#[tokio::test]
async fn rotate_requires_session() {
    let (r, _, token) = setup(Demo::default());
    let origin = "http://127.0.0.1:8787";

    // No session cookie at all
    assert_eq!(
        call(
            &r,
            Request::post("/ui/token/rotate")
                .header("origin", origin)
                .header("x-csrf-token", "anything")
                .body(Body::empty())
                .unwrap()
        )
        .await
        .0,
        401
    );

    // Bearer token only (no session)
    assert_eq!(
        call(
            &r,
            Request::post("/ui/token/rotate")
                .header("Authorization", format!("Bearer {token}"))
                .header("origin", origin)
                .body(Body::empty())
                .unwrap()
        )
        .await
        .0,
        401
    );

    // Token unchanged
    assert_eq!(
        call(
            &r,
            Request::get("/api/v1/printers")
                .header("Authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap()
        )
        .await
        .0,
        200
    );
}

#[tokio::test]
async fn rotate_requires_csrf() {
    let (r, p, token) = setup(Demo::default());
    let origin = "http://127.0.0.1:8787";
    let (cookie, _csrf) = session(&r, &p).await;

    // Wrong CSRF token
    assert_eq!(
        call(
            &r,
            Request::post("/ui/token/rotate")
                .header("cookie", &cookie)
                .header("origin", origin)
                .header("x-csrf-token", "wrong-csrf")
                .body(Body::empty())
                .unwrap()
        )
        .await
        .0,
        403
    );

    // Wrong origin
    assert_eq!(
        call(
            &r,
            Request::post("/ui/token/rotate")
                .header("cookie", &cookie)
                .header("origin", "https://evil.example.com")
                .header("x-csrf-token", &_csrf)
                .body(Body::empty())
                .unwrap()
        )
        .await
        .0,
        403
    );

    // Token unchanged
    assert_eq!(
        call(
            &r,
            Request::get("/api/v1/printers")
                .header("Authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap()
        )
        .await
        .0,
        200
    );
}

#[test]
fn rotate_token_file_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("credentials.toml");
    let (cred, _p, old_token) = Credentials::generate();
    fs::write(&path, toml::to_string(&cred.to_store()).unwrap()).unwrap();

    let new_token = rotate_token_file(&path).unwrap();
    assert_ne!(new_token, old_token);
    assert_eq!(new_token.len(), 64);

    let reloaded = load_store(path.to_str().unwrap()).unwrap();
    assert_eq!(reloaded.token(), new_token);
}

#[test]
fn rotate_token_file_preserves_old_on_missing_dir() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("credentials.toml");
    let (cred, _p, old_token) = Credentials::generate();
    fs::write(&path, toml::to_string(&cred.to_store()).unwrap()).unwrap();

    // Make directory read-only so temp file creation fails
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o555)).unwrap();
    let result = rotate_token_file(&path);
    // Restore permissions for cleanup
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o755)).unwrap();

    let err = result.unwrap_err();
    assert!(err.not_writable);
    let reloaded = load_store(path.to_str().unwrap()).unwrap();
    assert_eq!(reloaded.token(), old_token);
}

#[tokio::test]
async fn live_reload_updates_token() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("credentials.toml");
    let (cred, _p, old_token) = Credentials::generate();
    fs::write(&path, toml::to_string(&cred.to_store()).unwrap()).unwrap();

    let auth = Arc::new(Credentials::from_store(
        load_store(path.to_str().unwrap()).unwrap(),
    ));
    assert_eq!(auth.token(), old_token);

    let new_token = rotate_token_file(&path).unwrap();

    // Simulate what watch_credentials does
    let reloaded = load_store(path.to_str().unwrap()).unwrap();
    auth.replace_token(reloaded.token().to_owned());
    assert_eq!(auth.token(), new_token);
}

#[test]
fn bind_rejects_loopback_and_unspecified() {
    for ip in ["0.0.0.0", "127.0.0.1", "127.0.0.2", "::", "not-an-ip"] {
        assert!(parse_bind(ip).is_err());
    }
    assert!(parse_bind("192.168.1.50").is_ok());
    assert!(parse_bind("10.0.0.1").is_ok());
    assert!(parse_bind("100.64.0.1").is_ok());
}

#[tokio::test]
async fn clear_jobs() {
    let (r, _, t) = setup(Demo::default());
    let (s, _) = call(&r, post(&t, "x", "Thermal", "label", "1", MIME, PDF)).await;
    assert_eq!(s, 202);
    assert_eq!(
        call(
            &r,
            Request::get("/api/v1/jobs")
                .header("Authorization", format!("Bearer {t}"))
                .body(Body::empty())
                .unwrap()
        )
        .await
        .1["jobs"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let (s, data) = call(
        &r,
        Request::delete("/api/v1/jobs")
            .header("Authorization", format!("Bearer {t}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(s, 200);
    assert_eq!(data["cleared"], 1);
    assert_eq!(
        call(
            &r,
            Request::get("/api/v1/jobs")
                .header("Authorization", format!("Bearer {t}"))
                .body(Body::empty())
                .unwrap()
        )
        .await
        .1["jobs"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
}
