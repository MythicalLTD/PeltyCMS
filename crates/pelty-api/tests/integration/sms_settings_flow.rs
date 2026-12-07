use crate::common;
use axum::http::StatusCode;
use common::*;
use pelty_payments::http::MockTransport;
use serde_json::json;
use std::sync::Arc;

#[tokio::test]
async fn sms_settings_twilio_http_and_customer_alert() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let staff = sess(&app, &st, "staff").await;
    let url = "/api/v1/admin/settings/sms";
    assert_eq!(
        call(&app, "GET", url, None, &staff.h()).await.status,
        StatusCode::FORBIDDEN
    );

    let bad = call(
        &app,
        "PUT",
        url,
        Some(json!({
            "enabled": true,
            "provider": "twilio",
            "twilio_account_sid": "ACtest",
            "twilio_from": "not-a-phone",
            "twilio_auth_token": "tok"
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(bad.body["error"]["code"], "error.sms_invalid");

    let mock = Arc::new(MockTransport::new());
    mock.push(201, r#"{"sid":"SMtest"}"#);
    st.set_http(mock.clone());

    let r = call(
        &app,
        "PUT",
        url,
        Some(json!({
            "enabled": true,
            "provider": "twilio",
            "twilio_account_sid": "ACsid",
            "twilio_from": "+15551234567",
            "twilio_api_base": "https://sms.example",
            "twilio_auth_token": "Sup3r-Secret-Token"
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["twilio_auth_token_set"], true);
    assert_eq!(r.body["source"], "twilio");
    assert!(!r.body.to_string().contains("Sup3r-Secret-Token"));
    let raw: serde_json::Value =
        sqlx::query_scalar("SELECT value FROM system_settings WHERE key = 'sms.provider'")
            .fetch_one(&st.pool)
            .await
            .unwrap();
    assert!(
        !raw.to_string().contains("Sup3r-Secret-Token"),
        "token sealed at rest"
    );
    assert_eq!(st.active_sms().name(), "twilio");

    let to = "+40712345678";
    let r = call(
        &app,
        "POST",
        "/api/v1/admin/settings/sms/test",
        Some(json!({ "to": to })),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["ok"], true, "{:?}", r.body);
    assert_eq!(r.body["provider"], "twilio");
    let reqs = mock.requests();
    assert_eq!(reqs.len(), 1, "{reqs:?}");
    assert!(reqs[0].url.contains("/Accounts/ACsid/Messages.json"));
    assert!(reqs[0].body.contains("To=%2B40712345678"));
    assert!(reqs[0].body.contains("From=%2B15551234567"));

    // Switch to generic HTTP gateway.
    mock.push(200, "{}");
    let r = call(
        &app,
        "PUT",
        url,
        Some(json!({
            "enabled": true,
            "provider": "http",
            "http_url": "https://gateway.example/sms",
            "http_auth": "Bearer mock-key",
            "twilio_account_sid": "ACsid",
            "twilio_from": "+15551234567"
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["source"], "http");
    assert_eq!(r.body["http_auth_set"], true);

    let alice = sess(&app, &st, "customer").await;
    let phone = format!("+4071{}", &uuid::Uuid::new_v4().simple().to_string()[..7]);
    let r = call(
        &app,
        "PUT",
        "/api/v1/client/profile",
        Some(json!({ "phone": phone, "first_name": "Ana" })),
        &alice.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let cid: uuid::Uuid = sqlx::query_scalar(
        "SELECT c.id FROM customers c JOIN users u ON u.id = c.owner_user_id WHERE u.email = $1",
    )
    .bind(&alice.email)
    .fetch_one(&st.pool)
    .await
    .unwrap();

    mock.push(200, "{}");
    pelty_api::sms::notify_customer(
        &st,
        cid,
        "service_suspended",
        &[
            ("service", "VPS"),
            ("reason", "overdue"),
            ("link", "https://example.test/i/1"),
        ],
    )
    .await
    .unwrap();
    let n = drain_jobs(&st, "sms.send", &phone).await;
    assert!(n >= 1, "expected sms.send job");
    let reqs = mock.requests();
    let last = reqs.last().expect("http sms");
    assert_eq!(last.url, "https://gateway.example/sms");
    let body: serde_json::Value = serde_json::from_str(&last.body).unwrap();
    assert_eq!(body["to"], phone);
    assert!(
        body["body"].as_str().unwrap().contains("VPS"),
        "{:?}",
        body["body"]
    );
    assert!(last
        .headers
        .iter()
        .any(|(k, v)| k == "Authorization" && v == "Bearer mock-key"));

    let logged: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM sms_log WHERE recipient = $1 AND template = 'service_suspended' AND status = 'sent'",
    )
    .bind(&phone)
    .fetch_one(&st.pool)
    .await
    .unwrap();
    assert_eq!(logged, 1, "sms_log row for delivered alert");
    let log_api = call(
        &app,
        "GET",
        &format!("/api/v1/admin/sms-log?q={}", &phone[1..6]),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(log_api.status, StatusCode::OK, "{:?}", log_api.body);
    assert!(log_api.body["total"].as_i64().unwrap() >= 1);

    // Disable falls back to log.
    let r = call(
        &app,
        "PUT",
        url,
        Some(json!({
            "enabled": false,
            "provider": "http",
            "http_url": "https://gateway.example/sms",
            "clear_http_auth": true
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(r.body["http_auth_set"], false);
    assert_eq!(r.body["source"], "log");
    assert_eq!(st.active_sms().name(), "log");

    sqlx::query("DELETE FROM system_settings WHERE key = 'sms.provider'")
        .execute(&st.pool)
        .await
        .unwrap();
}
