//! Public contact form: honeypot discard and tightened per-IP / per-email limits.
use crate::common;
use axum::http::StatusCode;
use common::*;
use serde_json::json;

#[tokio::test]
async fn contact_honeypot_is_rejected_without_storing() {
    let (app, state) = app().await;
    let admin = sess(&app, &state, "admin").await;
    let tag = uuid::Uuid::new_v4().to_string();
    let email = format!("honeypot-{tag}@pelty.test");

    let r = call_from(
        &app,
        "203.0.113.10",
        "POST",
        "/api/v1/public/contact",
        Some(json!({
            "name": "Bot",
            "email": email,
            "subject": "Spam",
            "message": "Buy now",
            "website": " https://spam.example "
        })),
        &[],
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["ok"], true);

    let r = call(
        &app,
        "GET",
        "/api/v1/admin/contact-messages",
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK);
    let hit = r.body["messages"]
        .as_array()
        .unwrap()
        .iter()
        .any(|m| m["email"] == email);
    assert!(!hit, "filled honeypot must not create a contact message");
}

#[tokio::test]
async fn contact_form_is_rate_limited_per_ip_and_email() {
    let (app, _state) = app_with(1000).await;
    let ip = "198.51.100.40";
    // Per-IP minute budget is 5 (CONTACT_IP_PER_MIN).
    for i in 0..5 {
        let r = call_from(
            &app,
            ip,
            "POST",
            "/api/v1/public/contact",
            Some(json!({
                "name": "Ana",
                "email": format!("ip-ok-{i}@pelty.test"),
                "message": "Hello from a human"
            })),
            &[],
        )
        .await;
        assert_eq!(r.status, StatusCode::OK, "ip submit {i}: {:?}", r.body);
    }
    let r = call_from(
        &app,
        ip,
        "POST",
        "/api/v1/public/contact",
        Some(json!({
            "name": "Ana",
            "email": "ip-blocked@pelty.test",
            "message": "one too many"
        })),
        &[],
    )
    .await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(r.body["error"]["code"], "error.rate_limited");

    // A different IP keeps its own budget; email budget is 3/min.
    let email = format!("shared-{}@pelty.test", uuid::Uuid::new_v4());
    for i in 0..3 {
        let r = call_from(
            &app,
            &format!("198.51.100.{}", 50 + i),
            "POST",
            "/api/v1/public/contact",
            Some(json!({
                "name": "Ana",
                "email": email,
                "message": format!("msg {i}")
            })),
            &[],
        )
        .await;
        assert_eq!(r.status, StatusCode::OK, "email submit {i}: {:?}", r.body);
    }
    let r = call_from(
        &app,
        "198.51.100.99",
        "POST",
        "/api/v1/public/contact",
        Some(json!({
            "name": "Ana",
            "email": email,
            "message": "blocked by email"
        })),
        &[],
    )
    .await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(r.body["error"]["code"], "error.rate_limited");
}
