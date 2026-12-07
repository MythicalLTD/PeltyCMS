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

    let before = call(
        &app,
        "GET",
        "/api/v1/admin/contact-messages",
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(before.status, StatusCode::OK);
    let honeypot_before = before.body["metrics"]["honeypot_discards"]
        .as_i64()
        .unwrap_or(0);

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
    assert_eq!(
        r.body["metrics"]["honeypot_discards"].as_i64().unwrap(),
        honeypot_before + 1
    );
}

#[tokio::test]
async fn contact_form_is_rate_limited_per_ip_and_email() {
    let (app, state) = app_with(1000).await;
    let admin = sess(&app, &state, "admin").await;
    let before = call(
        &app,
        "GET",
        "/api/v1/admin/contact-messages",
        None,
        &admin.h(),
    )
    .await;
    let rate_before = before.body["metrics"]["rate_limited"].as_i64().unwrap_or(0);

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

    let after = call(
        &app,
        "GET",
        "/api/v1/admin/contact-messages",
        None,
        &admin.h(),
    )
    .await;
    assert!(
        after.body["metrics"]["rate_limited"].as_i64().unwrap() >= rate_before + 2,
        "minute rate limits should bump admin metrics: {:?}",
        after.body["metrics"]
    );
}

#[tokio::test]
async fn contact_form_hourly_caps_per_ip_and_email() {
    let (app, state) = app_with(1000).await;
    let admin = sess(&app, &state, "admin").await;
    let ip = "198.51.100.77";
    let email = format!("hourly-{}@pelty.test", uuid::Uuid::new_v4());

    // Seed 10 prior IP hits so the next request trips CONTACT_IP_PER_HOUR.
    for i in 0..10 {
        sqlx::query(
            "INSERT INTO contact_messages (name, email, subject, body, ip, status)
             VALUES ($1, $2, 'seed', 'seed', $3, 'new')",
        )
        .bind(format!("Seed {i}"))
        .bind(format!("seed-ip-{i}-{}@pelty.test", uuid::Uuid::new_v4()))
        .bind(ip)
        .execute(&state.pool)
        .await
        .unwrap();
    }
    let r = call_from(
        &app,
        ip,
        "POST",
        "/api/v1/public/contact",
        Some(json!({
            "name": "Ana",
            "email": format!("fresh-ip-{}@pelty.test", uuid::Uuid::new_v4()),
            "message": "blocked by hourly ip"
        })),
        &[],
    )
    .await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS, "{:?}", r.body);
    assert_eq!(r.body["error"]["code"], "error.rate_limited");

    // Seed 5 prior email hits (different IPs) so CONTACT_EMAIL_PER_HOUR trips.
    for i in 0..5 {
        sqlx::query(
            "INSERT INTO contact_messages (name, email, subject, body, ip, status)
             VALUES ($1, $2, 'seed', 'seed', $3, 'new')",
        )
        .bind(format!("Seed {i}"))
        .bind(&email)
        .bind(format!("203.0.113.{}", 20 + i))
        .execute(&state.pool)
        .await
        .unwrap();
    }
    let r = call_from(
        &app,
        "203.0.113.90",
        "POST",
        "/api/v1/public/contact",
        Some(json!({
            "name": "Ana",
            "email": email,
            "message": "blocked by hourly email"
        })),
        &[],
    )
    .await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS, "{:?}", r.body);
    assert_eq!(r.body["error"]["code"], "error.rate_limited");

    let metrics = call(
        &app,
        "GET",
        "/api/v1/admin/contact-messages",
        None,
        &admin.h(),
    )
    .await;
    assert!(
        metrics.body["metrics"]["rate_limited"].as_i64().unwrap() >= 2,
        "hourly caps should bump admin metrics: {:?}",
        metrics.body["metrics"]
    );
    assert!(metrics.body["metrics"]["new"].as_i64().unwrap() >= 15);
}
