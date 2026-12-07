//! Timed client-area announcement banners (WHMCS-style): admin CRUD, schedule
//! windows, and the signed-in client active list.
use crate::common;
use axum::http::StatusCode;
use common::*;
use serde_json::json;
use time::{Duration, OffsetDateTime};

fn window(start: Duration, end: Duration) -> (String, String) {
    let now = OffsetDateTime::now_utc();
    (
        (now + start)
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap(),
        (now + end)
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap(),
    )
}

#[tokio::test]
async fn client_announcements_crud_schedule_and_active() {
    let (app, state) = app().await;
    let admin = sess(&app, &state, "admin").await;
    let cust = sess(&app, &state, "customer").await;
    let tag = uuid::Uuid::new_v4().simple().to_string()[..8].to_string();

    assert_eq!(
        call(
            &app,
            "GET",
            "/api/v1/admin/client-announcements",
            None,
            &cust.h()
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(
            &app,
            "POST",
            "/api/v1/admin/client-announcements",
            Some(json!({"title": "x", "body": "y", "starts_at": "2026-01-01T00:00:00Z", "ends_at": "2026-01-02T00:00:00Z"})),
            &cust.h()
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(
            &app,
            "GET",
            "/api/v1/client/announcements/active",
            None,
            &[]
        )
        .await
        .status,
        StatusCode::UNAUTHORIZED
    );

    let (starts, ends) = window(Duration::hours(-1), Duration::hours(2));
    let body = json!({
        "title": format!("Live {tag}"),
        "body": "Scheduled maintenance tonight.",
        "tone": "warning",
        "link_url": "/status",
        "starts_at": starts,
        "ends_at": ends,
        "enabled": true,
        "dismissible": true,
        "sort_order": 1,
    });

    let bad = json!({
        "title": "x",
        "body": "y",
        "tone": "purple",
        "starts_at": starts,
        "ends_at": ends,
    });
    assert_eq!(
        call(
            &app,
            "POST",
            "/api/v1/admin/client-announcements",
            Some(bad),
            &admin.h()
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );

    let r = call(
        &app,
        "POST",
        "/api/v1/admin/client-announcements",
        Some(body),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let id = r.body["id"].as_str().unwrap().to_string();
    assert_eq!(r.body["tone"], "warning");
    assert_eq!(r.body["link_url"], "/status");

    let (future_start, future_end) = window(Duration::hours(3), Duration::hours(5));
    let r = call(
        &app,
        "POST",
        "/api/v1/admin/client-announcements",
        Some(json!({
            "title": format!("Soon {tag}"),
            "body": "Coming up.",
            "tone": "info",
            "starts_at": future_start,
            "ends_at": future_end,
            "enabled": true,
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let future_id = r.body["id"].as_str().unwrap().to_string();

    let list = call(
        &app,
        "GET",
        "/api/v1/admin/client-announcements",
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(list.status, StatusCode::OK);
    let items = list.body["items"].as_array().unwrap();
    assert!(items.iter().any(|i| i["id"] == id));
    assert!(items.iter().any(|i| i["id"] == future_id));

    let active = call(
        &app,
        "GET",
        "/api/v1/client/announcements/active",
        None,
        &cust.h(),
    )
    .await;
    assert_eq!(active.status, StatusCode::OK, "{:?}", active.body);
    let active_ids: Vec<&str> = active.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| i["id"].as_str())
        .collect();
    assert!(
        active_ids.contains(&id.as_str()),
        "live window missing: {:?}",
        active.body
    );
    assert!(
        !active_ids.contains(&future_id.as_str()),
        "future window should be hidden: {:?}",
        active.body
    );

    let (past_start, past_end) = window(Duration::hours(-5), Duration::hours(-2));
    let r = call(
        &app,
        "PUT",
        &format!("/api/v1/admin/client-announcements/{id}"),
        Some(json!({
            "title": format!("Ended {tag}"),
            "body": "Done.",
            "tone": "success",
            "starts_at": past_start,
            "ends_at": past_end,
            "enabled": true,
            "dismissible": false,
            "sort_order": 0,
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["tone"], "success");
    assert_eq!(r.body["dismissible"], false);

    let active = call(
        &app,
        "GET",
        "/api/v1/client/announcements/active",
        None,
        &cust.h(),
    )
    .await;
    let active_ids: Vec<&str> = active.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| i["id"].as_str())
        .collect();
    assert!(!active_ids.contains(&id.as_str()));

    let r = call(
        &app,
        "DELETE",
        &format!("/api/v1/admin/client-announcements/{id}"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(
        call(
            &app,
            "DELETE",
            &format!("/api/v1/admin/client-announcements/{id}"),
            None,
            &admin.h()
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );

    let _ = call(
        &app,
        "DELETE",
        &format!("/api/v1/admin/client-announcements/{future_id}"),
        None,
        &admin.h(),
    )
    .await;
}
