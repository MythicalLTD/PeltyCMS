use crate::common;
use axum::http::StatusCode;
use common::*;
use pelty_api::notify::MemoryNotify;
use serde_json::json;
use std::sync::Arc;

#[tokio::test]
async fn network_issues_public_and_admin() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let staff = sess(&app, &st, "staff").await;
    let cust = sess(&app, &st, "customer").await;
    let ah = admin.h();
    let mem = Arc::new(MemoryNotify::default());
    let mut s2 = st.clone();
    s2.notify_transport = mem.clone();
    // Outgoing webhook subscribed to status-page hooks.
    let tag = uuid::Uuid::new_v4().simple().to_string();
    let hook = call(
        &app,
        "POST",
        "/api/v1/admin/webhook-endpoints",
        Some(json!({"name": "status", "url": format!("https://hooks.example/{tag}/status"), "events": ["network_issue.*"]})),
        &ah,
    )
    .await;
    assert_eq!(hook.status, StatusCode::OK, "{:?}", hook.body);
    let hid = hook.body["endpoint"]["id"].as_str().unwrap().to_string();

    let body = json!({"title": "EU-1 packet loss", "component": "EU-1", "kind": "degraded", "priority": "high", "status": "investigating"});
    assert_eq!(
        call(
            &app,
            "POST",
            "/api/v1/admin/network-issues",
            Some(body.clone()),
            &staff.h()
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(
            &app,
            "POST",
            "/api/v1/admin/network-issues",
            Some(body.clone()),
            &cust.h()
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );
    let bad = json!({"title": "x", "kind": "boom", "priority": "high", "status": "investigating"});
    assert_eq!(
        call(
            &app,
            "POST",
            "/api/v1/admin/network-issues",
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
        "/api/v1/admin/network-issues",
        Some(body),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let id = r.body["id"].as_str().unwrap().to_string();

    // Domain event reaches the webhook endpoint (status-page hook).
    let mut created = None;
    for _ in 0..50 {
        let del = call(
            &app,
            "GET",
            &format!(
                "/api/v1/admin/webhook-deliveries?endpoint_id={hid}&event=network_issue.created"
            ),
            None,
            &ah,
        )
        .await;
        assert_eq!(del.status, StatusCode::OK, "{:?}", del.body);
        let items = del.body["items"].as_array().unwrap();
        if !items.is_empty() {
            created = Some(del.body);
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(40)).await;
    }
    let created = created.expect("network_issue.created delivery");
    let items = created["items"].as_array().unwrap();
    assert_eq!(items.len(), 1, "{:?}", created);
    assert_eq!(items[0]["payload"]["issue_id"], json!(id));
    let d0 = items[0]["id"].as_str().unwrap().to_string();
    drain_jobs(&s2, pelty_api::webhooks_out::JOB_KIND, &d0).await;

    // Public (no session) sees it and the page is not operational.
    let p = call(&app, "GET", "/api/v1/public/network-status", None, &[]).await;
    assert_eq!(p.status, StatusCode::OK);
    assert_eq!(p.body["operational"], false);
    let it = p.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["id"] == id.as_str())
        .unwrap()
        .clone();
    assert_eq!(it["kind"], "degraded");

    // Timeline update resolving it sets ends_at.
    let r = call(
        &app,
        "POST",
        &format!("/api/v1/admin/network-issues/{id}/updates"),
        Some(json!({"status": "resolved", "message": "Fixed upstream"})),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(
        call(
            &app,
            "POST",
            &format!("/api/v1/admin/network-issues/{id}/updates"),
            Some(json!({"status": "resolved", "message": " "})),
            &admin.h()
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let p = call(&app, "GET", "/api/v1/public/network-status", None, &[]).await;
    let it = p.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["id"] == id.as_str())
        .unwrap()
        .clone();
    assert_eq!(it["status"], "resolved");
    assert!(!it["ends_at"].is_null());
    assert_eq!(it["updates"][0]["message"], "Fixed upstream");

    // Edit, then delete; unknown id → 404.
    let r = call(&app, "PUT", &format!("/api/v1/admin/network-issues/{id}"), Some(json!({"title": "EU-1 loss", "kind": "outage", "priority": "low", "status": "monitoring"})), &admin.h()).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let other = uuid::Uuid::new_v4();
    assert_eq!(
        call(
            &app,
            "DELETE",
            &format!("/api/v1/admin/network-issues/{other}"),
            None,
            &admin.h()
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(
            &app,
            "DELETE",
            &format!("/api/v1/admin/network-issues/{id}"),
            None,
            &admin.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    let a = call(
        &app,
        "GET",
        "/api/v1/admin/network-issues",
        None,
        &admin.h(),
    )
    .await;
    assert!(!a.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|i| i["id"] == id.as_str()));
    let mut deleted_ok = false;
    for _ in 0..50 {
        let del = call(
            &app,
            "GET",
            &format!(
                "/api/v1/admin/webhook-deliveries?endpoint_id={hid}&event=network_issue.deleted"
            ),
            None,
            &ah,
        )
        .await;
        if del.body["items"].as_array().map(|a| a.len()).unwrap_or(0) == 1 {
            deleted_ok = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(40)).await;
    }
    assert!(deleted_ok, "network_issue.deleted delivery missing");
    assert_eq!(
        call(
            &app,
            "DELETE",
            &format!("/api/v1/admin/webhook-endpoints/{hid}"),
            None,
            &ah
        )
        .await
        .status,
        StatusCode::NO_CONTENT
    );
}
