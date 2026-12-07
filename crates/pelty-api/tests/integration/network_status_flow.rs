use crate::common;
use axum::http::StatusCode;
use common::*;
use serde_json::json;

#[tokio::test]
async fn network_issues_public_and_admin() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let staff = sess(&app, &st, "staff").await;
    let cust = sess(&app, &st, "customer").await;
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
    assert_eq!(a.body["subscribers"], 0);
}

#[tokio::test]
async fn network_status_subscribe_confirm_and_notify() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let email = format!("status-{}@example.test", uuid::Uuid::new_v4());

    // Honeypot: pretend success, no confirm mail.
    assert_eq!(
        call(
            &app,
            "POST",
            "/api/v1/public/network-status/subscribe",
            Some(json!({"email": email, "website": "http://bot"})),
            &[]
        )
        .await
        .status,
        StatusCode::OK
    );
    let pending: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM jobs WHERE kind = 'email.send' AND payload->>'template' = 'status_subscribe_confirm' AND payload->>'to' = $1",
    )
    .bind(&email)
    .fetch_one(&st.pool)
    .await
    .unwrap();
    assert_eq!(pending, 0);

    let r = call(
        &app,
        "POST",
        "/api/v1/public/network-status/subscribe",
        Some(json!({"email": &email, "locale": "en"})),
        &[],
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let mails = mails_to(&st, &email).await;
    let confirm = mails
        .iter()
        .find(|m| m.subject.contains("status subscription") || m.text.contains("/status/confirm/"))
        .expect("confirm mail");
    let link = confirm
        .text
        .lines()
        .find(|l| l.contains("/status/confirm/"))
        .unwrap()
        .trim();
    let token = link.rsplit('/').next().unwrap();

    let look = call(
        &app,
        "GET",
        &format!("/api/v1/public/network-status/confirm/{token}"),
        None,
        &[],
    )
    .await;
    assert_eq!(look.status, StatusCode::OK);
    assert_eq!(look.body["email"], email);
    assert_eq!(look.body["confirmed"], false);
    assert_eq!(
        call(
            &app,
            "POST",
            &format!("/api/v1/public/network-status/confirm/{token}"),
            None,
            &[]
        )
        .await
        .status,
        StatusCode::OK
    );
    let admin_list = call(
        &app,
        "GET",
        "/api/v1/admin/network-issues",
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(admin_list.body["subscribers"], 1);

    // Creating an issue mails confirmed subscribers.
    let created = call(
        &app,
        "POST",
        "/api/v1/admin/network-issues",
        Some(json!({
            "title": "Edge routing",
            "component": "Edge",
            "kind": "outage",
            "priority": "critical",
            "status": "investigating",
            "description": "Packet loss on edge"
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{:?}", created.body);
    let got = mails_to(&st, &email).await;
    let update = got
        .iter()
        .find(|m| m.text.contains("Packet loss on edge") || m.subject.contains("Edge routing"))
        .expect("incident mail");
    assert!(
        update
            .list_unsubscribe
            .as_ref()
            .is_some_and(|u| u.contains("/api/v1/public/network-status/unsubscribe/")),
        "{:?}",
        update.list_unsubscribe
    );
    let unsub = update
        .list_unsubscribe
        .as_ref()
        .unwrap()
        .rsplit('/')
        .next()
        .unwrap();
    assert_eq!(
        call(
            &app,
            "GET",
            &format!("/api/v1/public/network-status/unsubscribe/{unsub}"),
            None,
            &[]
        )
        .await
        .body["email"],
        email
    );
    assert_eq!(
        call(
            &app,
            "POST",
            &format!("/api/v1/public/network-status/unsubscribe/{unsub}"),
            None,
            &[]
        )
        .await
        .status,
        StatusCode::OK
    );
    let admin_list = call(
        &app,
        "GET",
        "/api/v1/admin/network-issues",
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(admin_list.body["subscribers"], 0);
}

#[tokio::test]
async fn network_status_subscribe_edge_cases_and_admin_list() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let staff = sess(&app, &st, "staff").await;
    let email = format!("status-edge-{}@example.test", uuid::Uuid::new_v4());

    assert_eq!(
        call(
            &app,
            "POST",
            "/api/v1/public/network-status/subscribe",
            Some(json!({"email": "not-an-email", "locale": "en"})),
            &[]
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        call(
            &app,
            "GET",
            &format!(
                "/api/v1/public/network-status/confirm/{}",
                uuid::Uuid::new_v4()
            ),
            None,
            &[]
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(
            &app,
            "POST",
            &format!(
                "/api/v1/public/network-status/unsubscribe/{}",
                uuid::Uuid::new_v4()
            ),
            None,
            &[]
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(
            &app,
            "GET",
            "/api/v1/admin/network-status/subscribers",
            None,
            &staff.h()
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );

    let r = call(
        &app,
        "POST",
        "/api/v1/public/network-status/subscribe",
        Some(json!({"email": &email, "locale": "en"})),
        &[],
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);

    let pending = call(
        &app,
        "GET",
        "/api/v1/admin/network-status/subscribers",
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(pending.status, StatusCode::OK, "{:?}", pending.body);
    assert_eq!(pending.body["pending"], 1);
    assert_eq!(pending.body["confirmed"], 0);
    let row = pending.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["email"] == email)
        .expect("pending row");
    assert!(row["confirmed_at"].is_null());
    assert!(row["confirm_token"].is_null());
    assert!(row["unsub_token"].is_null());
    let pending_id = row["id"].as_str().unwrap().to_string();

    let mails = mails_to(&st, &email).await;
    let confirm = mails
        .iter()
        .find(|m| m.text.contains("/status/confirm/"))
        .expect("confirm mail");
    let token = confirm
        .text
        .lines()
        .find(|l| l.contains("/status/confirm/"))
        .unwrap()
        .trim()
        .rsplit('/')
        .next()
        .unwrap();
    assert_eq!(
        call(
            &app,
            "POST",
            &format!("/api/v1/public/network-status/confirm/{token}"),
            None,
            &[]
        )
        .await
        .status,
        StatusCode::OK
    );

    // Already confirmed: second subscribe is a no-op for mail.
    let before = mails_to(&st, &email).await.len();
    assert_eq!(
        call(
            &app,
            "POST",
            "/api/v1/public/network-status/subscribe",
            Some(json!({"email": email.to_uppercase(), "locale": "en"})),
            &[]
        )
        .await
        .status,
        StatusCode::OK
    );
    assert_eq!(mails_to(&st, &email).await.len(), before);

    let confirmed = call(
        &app,
        "GET",
        "/api/v1/admin/network-status/subscribers",
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(confirmed.body["confirmed"], 1);
    assert_eq!(confirmed.body["pending"], 0);
    let id = confirmed.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["email"] == email)
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(id, pending_id);

    assert_eq!(
        call(
            &app,
            "DELETE",
            &format!("/api/v1/admin/network-status/subscribers/{id}"),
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
            &format!("/api/v1/admin/network-status/subscribers/{id}"),
            None,
            &admin.h()
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );
    let empty = call(
        &app,
        "GET",
        "/api/v1/admin/network-status/subscribers",
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(empty.body["confirmed"], 0);
    assert_eq!(empty.body["pending"], 0);
    assert_eq!(
        call(
            &app,
            "GET",
            "/api/v1/admin/network-issues",
            None,
            &admin.h(),
        )
        .await
        .body["subscribers"],
        0
    );
}
