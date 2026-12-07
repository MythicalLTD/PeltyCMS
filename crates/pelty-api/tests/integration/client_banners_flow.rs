//! Client-area banner manager: admin CRUD, schedule windows, client list and dismiss.
use crate::common;
use axum::http::StatusCode;
use common::*;
use serde_json::json;
use time::{Duration, OffsetDateTime};

#[tokio::test]
async fn client_banners_crud_schedule_and_dismiss() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let cust = sess(&app, &st, "customer").await;
    let other = sess(&app, &st, "customer").await;

    assert_eq!(
        call(&app, "GET", "/api/v1/admin/client-banners", None, &cust.h())
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(
            &app,
            "POST",
            "/api/v1/admin/client-banners",
            Some(json!({"title": "x", "tone": "nope"})),
            &admin.h()
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        call(
            &app,
            "POST",
            "/api/v1/admin/client-banners",
            Some(json!({"title": "x", "extra": 1})),
            &admin.h()
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );

    let now = OffsetDateTime::now_utc();
    let past = (now - Duration::hours(2))
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap();
    let future = (now + Duration::hours(2))
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap();
    let later = (now + Duration::days(1))
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap();

    let live = call(
        &app,
        "POST",
        "/api/v1/admin/client-banners",
        Some(json!({
            "title": "Scheduled maintenance",
            "body": "We will upgrade storage tonight.",
            "tone": "warning",
            "link_url": "/network-status",
            "link_label": "Status",
            "starts_at": past,
            "ends_at": later,
            "is_active": true,
            "dismissible": true,
            "sort_order": 10
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(live.status, StatusCode::OK, "{:?}", live.body);
    let live_id = live.body["banner"]["id"].as_str().unwrap().to_string();
    assert_eq!(live.body["banner"]["tone"], "warning");

    let sticky = call(
        &app,
        "POST",
        "/api/v1/admin/client-banners",
        Some(json!({
            "title": "Must acknowledge",
            "body": "Read the new terms.",
            "tone": "danger",
            "dismissible": false,
            "sort_order": 1
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(sticky.status, StatusCode::OK, "{:?}", sticky.body);
    let sticky_id = sticky.body["banner"]["id"].as_str().unwrap().to_string();

    let future_only = call(
        &app,
        "POST",
        "/api/v1/admin/client-banners",
        Some(json!({
            "title": "Future promo",
            "tone": "success",
            "starts_at": future,
            "is_active": true,
            "sort_order": 5
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(future_only.status, StatusCode::OK, "{:?}", future_only.body);
    let future_id = future_only.body["banner"]["id"]
        .as_str()
        .unwrap()
        .to_string();

    let off = call(
        &app,
        "POST",
        "/api/v1/admin/client-banners",
        Some(json!({"title": "Off", "is_active": false, "sort_order": 99})),
        &admin.h(),
    )
    .await;
    assert_eq!(off.status, StatusCode::OK, "{:?}", off.body);
    let off_id = off.body["banner"]["id"].as_str().unwrap().to_string();

    let admin_list = call(
        &app,
        "GET",
        "/api/v1/admin/client-banners",
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(admin_list.status, StatusCode::OK);
    let admin_ids: Vec<_> = admin_list.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|b| b["id"].as_str())
        .collect();
    assert!(admin_ids.contains(&live_id.as_str()));
    assert!(admin_ids.contains(&off_id.as_str()));

    let client = call(&app, "GET", "/api/v1/client/banners", None, &cust.h()).await;
    assert_eq!(client.status, StatusCode::OK, "{:?}", client.body);
    let items = client.body["items"].as_array().unwrap();
    let ids: Vec<_> = items.iter().filter_map(|b| b["id"].as_str()).collect();
    assert!(ids.contains(&live_id.as_str()), "{ids:?}");
    assert!(ids.contains(&sticky_id.as_str()), "{ids:?}");
    assert!(
        !ids.contains(&future_id.as_str()),
        "future banner must stay hidden"
    );
    assert!(
        !ids.contains(&off_id.as_str()),
        "inactive banner must stay hidden"
    );
    // Sticky sorts before live (sort_order 1 < 10).
    let pos = |id: &str| items.iter().position(|b| b["id"] == id).unwrap();
    assert!(pos(&sticky_id) < pos(&live_id));

    // Dismiss live for this customer only.
    let d = call(
        &app,
        "POST",
        &format!("/api/v1/client/banners/{live_id}/dismiss"),
        None,
        &cust.h(),
    )
    .await;
    assert_eq!(d.status, StatusCode::OK, "{:?}", d.body);
    let after = call(&app, "GET", "/api/v1/client/banners", None, &cust.h()).await;
    let after_ids: Vec<_> = after.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|b| b["id"].as_str())
        .collect();
    assert!(!after_ids.contains(&live_id.as_str()));
    assert!(after_ids.contains(&sticky_id.as_str()));

    // Other customer still sees the live banner.
    let other_list = call(&app, "GET", "/api/v1/client/banners", None, &other.h()).await;
    assert!(other_list.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|b| b["id"] == live_id));

    // Non-dismissible banner cannot be dismissed.
    assert_eq!(
        call(
            &app,
            "POST",
            &format!("/api/v1/client/banners/{sticky_id}/dismiss"),
            None,
            &cust.h()
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );

    // Update + delete.
    let upd = call(
        &app,
        "PUT",
        &format!("/api/v1/admin/client-banners/{live_id}"),
        Some(json!({
            "title": "Maintenance done",
            "body": "All clear.",
            "tone": "success",
            "is_active": true,
            "dismissible": true,
            "sort_order": 10
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(upd.status, StatusCode::OK, "{:?}", upd.body);
    assert_eq!(upd.body["banner"]["title"], "Maintenance done");

    assert_eq!(
        call(
            &app,
            "DELETE",
            &format!("/api/v1/admin/client-banners/{off_id}"),
            None,
            &admin.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    assert_eq!(
        call(
            &app,
            "DELETE",
            &format!("/api/v1/admin/client-banners/{off_id}"),
            None,
            &admin.h()
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );
}
