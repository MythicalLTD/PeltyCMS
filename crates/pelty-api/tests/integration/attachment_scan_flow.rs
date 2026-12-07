//! Ticket attachment malware-scan hook: reject infected, allow clean, mark unscanned.
use crate::common::*;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::{routing::post, Json, Router};
use http_body_util::BodyExt;
use pelty_database::general_settings as gs;
use serde_json::{json, Value};
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};
use tower::ServiceExt;

/// Both tests mutate `general_settings.support` scan fields.
static SCAN_SETTINGS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn upload(app: &axum::Router, s: &Sess, name: &str, data: &[u8]) -> (StatusCode, Value) {
    let req = Request::builder()
        .method("POST")
        .uri(format!("/api/v1/tickets/attachments?filename={name}"))
        .header("content-type", "text/plain")
        .header("cookie", s.cookie.as_str())
        .header("x-csrf-token", s.csrf.as_str())
        .body(Body::from(data.to_vec()))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let st = res.status();
    let b = res.into_body().collect().await.unwrap().to_bytes();
    (st, serde_json::from_slice(&b).unwrap_or(Value::Null))
}

#[tokio::test]
async fn attachment_scan_webhook_reject_allow_and_unscanned() {
    let _lock = SCAN_SETTINGS.lock().await;
    let (app, state) = app().await;
    let cust = sess(&app, &state, "customer").await;
    let mut g = gs::load(&state.pool).await.unwrap();
    let before = g.clone();

    let hits = Arc::new(AtomicUsize::new(0));
    let seen = hits.clone();
    let mock = Router::new().route(
        "/scan",
        post(move |body: axum::body::Bytes| {
            let seen = seen.clone();
            async move {
                seen.fetch_add(1, Ordering::SeqCst);
                let text = String::from_utf8_lossy(&body);
                if text.contains("EICAR") {
                    (StatusCode::OK, Json(json!({"status": "infected"})))
                } else if text.contains("CLEANFILE") {
                    (StatusCode::OK, Json(json!({"status": "clean"})))
                } else {
                    (
                        StatusCode::SERVICE_UNAVAILABLE,
                        Json(json!({"error": "down"})),
                    )
                }
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(listener, mock).await.unwrap();
    });

    // Disabled: skipped, no webhook call.
    g.support.attachment_scan_enabled = false;
    g.support.attachment_scan_webhook = format!("http://{addr}/scan");
    g.support.attachment_scan_command = String::new();
    gs::save(&state.pool, &g).await.unwrap();
    let (st, body) = upload(&app, &cust, "off.txt", b"CLEANFILE").await;
    assert_eq!(st, StatusCode::OK, "{body}");
    assert_eq!(body["scan_status"], "skipped");
    assert_eq!(hits.load(Ordering::SeqCst), 0);

    // Enabled: reject infected payload.
    g.support.attachment_scan_enabled = true;
    gs::save(&state.pool, &g).await.unwrap();
    let (st, body) = upload(&app, &cust, "bad.txt", b"EICAR-TEST-STRING").await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"]["code"], "error.attachment_infected");
    assert_eq!(hits.load(Ordering::SeqCst), 1);

    // Enabled: allow clean payload.
    let (st, body) = upload(&app, &cust, "good.txt", b"CLEANFILE ok").await;
    assert_eq!(st, StatusCode::OK, "{body}");
    assert_eq!(body["scan_status"], "clean");
    assert_eq!(hits.load(Ordering::SeqCst), 2);

    // Enabled: scanner error → accept as unscanned.
    let (st, body) = upload(&app, &cust, "maybe.txt", b"unknown payload").await;
    assert_eq!(st, StatusCode::OK, "{body}");
    assert_eq!(body["scan_status"], "unscanned");
    assert_eq!(hits.load(Ordering::SeqCst), 3);

    // Enabled with no hook configured → unscanned without calling webhook.
    g.support.attachment_scan_webhook = String::new();
    gs::save(&state.pool, &g).await.unwrap();
    let before_hits = hits.load(Ordering::SeqCst);
    let (st, body) = upload(&app, &cust, "nohook.txt", b"CLEANFILE").await;
    assert_eq!(st, StatusCode::OK, "{body}");
    assert_eq!(body["scan_status"], "unscanned");
    assert_eq!(hits.load(Ordering::SeqCst), before_hits);

    gs::save(&state.pool, &before).await.unwrap();
    server.abort();
}

#[tokio::test]
async fn attachment_scan_command_reject_and_allow() {
    let _lock = SCAN_SETTINGS.lock().await;
    let (app, state) = app().await;
    let cust = sess(&app, &state, "customer").await;
    let mut g = gs::load(&state.pool).await.unwrap();
    let before = g.clone();

    let script =
        std::env::temp_dir().join(format!("pelty-att-scan-stub-{}.sh", std::process::id()));
    std::fs::write(
        &script,
        "#!/bin/sh\ngrep -q EICAR \"$1\" && exit 1\nexit 0\n",
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(&script).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&script, perms).unwrap();
    }

    g.support.attachment_scan_enabled = true;
    g.support.attachment_scan_webhook = String::new();
    g.support.attachment_scan_command = format!("{} {{file}}", script.display());
    gs::save(&state.pool, &g).await.unwrap();

    let (st, body) = upload(&app, &cust, "virus.txt", b"contains EICAR marker").await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"]["code"], "error.attachment_infected");

    let (st, body) = upload(&app, &cust, "ok.txt", b"harmless log line").await;
    assert_eq!(st, StatusCode::OK, "{body}");
    assert_eq!(body["scan_status"], "clean");

    gs::save(&state.pool, &before).await.unwrap();
    let _ = std::fs::remove_file(&script);
}
