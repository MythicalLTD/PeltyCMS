//! Registrar sync scheduling settings + status counters (WHMCS-style).
use crate::common;
use axum::http::StatusCode;
use common::*;
use serde_json::json;

#[tokio::test]
async fn domain_sync_settings_and_status() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let cust = sess(&app, &st, "customer").await;

    assert_eq!(
        call(
            &app,
            "GET",
            "/api/v1/admin/settings/domain-sync",
            None,
            &cust.h()
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );

    let r = call(
        &app,
        "GET",
        "/api/v1/admin/settings/domain-sync",
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["enabled"], true);
    assert_eq!(r.body["batch_size"], 200);
    assert_eq!(r.body["stale_hours"], 20);
    assert!(r.body["never_synced"].as_i64().unwrap_or(-1) >= 0);
    assert!(r.body["due"].as_i64().unwrap_or(-1) >= 0);
    assert!(r.body["fresh"].as_i64().unwrap_or(-1) >= 0);

    let bad = call(
        &app,
        "PUT",
        "/api/v1/admin/settings/domain-sync",
        Some(json!({"enabled": true, "batch_size": 0, "stale_hours": 20})),
        &admin.h(),
    )
    .await;
    assert_eq!(
        bad.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{:?}",
        bad.body
    );

    let r = call(
        &app,
        "PUT",
        "/api/v1/admin/settings/domain-sync",
        Some(json!({"enabled": false, "batch_size": 50, "stale_hours": 48})),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["enabled"], false);
    assert_eq!(r.body["batch_size"], 50);
    assert_eq!(r.body["stale_hours"], 48);

    let r = call(
        &app,
        "GET",
        "/api/v1/admin/settings/domain-sync",
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(r.body["enabled"], false);
    assert_eq!(r.body["batch_size"], 50);
    assert_eq!(r.body["stale_hours"], 48);

    // Restore defaults so other suites are not affected if scrub misses settings.
    let r = call(
        &app,
        "PUT",
        "/api/v1/admin/settings/domain-sync",
        Some(json!({"enabled": true, "batch_size": 200, "stale_hours": 20})),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let _ = st;
}
