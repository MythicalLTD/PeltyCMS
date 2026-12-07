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
    assert_eq!(it["affects_me"], false);
    assert!(it["server_id"].is_null());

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

#[tokio::test]
async fn network_issue_service_linkage_affects_client() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let cust = sess(&app, &st, "customer").await;
    let other = sess(&app, &st, "customer").await;
    // Ensure customer rows exist (public status uses optional session → customer id).
    call(&app, "GET", "/api/v1/client/services", None, &cust.h()).await;
    call(&app, "GET", "/api/v1/client/services", None, &other.h()).await;
    let (pid, _, _) = seed_product(&app, &admin).await;

    // Seed a provisioning server row directly (module registry not required for linkage).
    let server_id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO servers (id, name, module, base_url, api_key_sealed)
         VALUES (gen_random_uuid(), 'EU-1', 'example', 'https://panel.test', decode('00','hex'))
         RETURNING id",
    )
    .fetch_one(&st.pool)
    .await
    .unwrap();

    // Customer's service sits on that server.
    sqlx::query(
        "INSERT INTO services (id, customer_id, product_id, status, cycle, currency, recurring_amount, next_due_date, server_id)
         SELECT gen_random_uuid(), c.id, $2::uuid, 'active', 'monthly', c.currency, 0, CURRENT_DATE + 30, $3
         FROM customers c JOIN users u ON u.id = c.owner_user_id WHERE u.email = $1",
    )
    .bind(&cust.email)
    .bind(uuid::Uuid::parse_str(&pid).unwrap())
    .bind(server_id)
    .execute(&st.pool)
    .await
    .unwrap();

    // Unknown server_id rejected.
    let bad = call(
        &app,
        "POST",
        "/api/v1/admin/network-issues",
        Some(json!({
            "title": "Bad link",
            "kind": "outage",
            "priority": "high",
            "status": "investigating",
            "server_id": uuid::Uuid::new_v4()
        })),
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
        "POST",
        "/api/v1/admin/network-issues",
        Some(json!({
            "title": "EU-1 maintenance",
            "component": "EU-1",
            "kind": "maintenance",
            "priority": "medium",
            "status": "scheduled",
            "server_id": server_id,
            "product_id": pid
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let id = r.body["id"].as_str().unwrap().to_string();

    let anon = call(&app, "GET", "/api/v1/public/network-status", None, &[]).await;
    let it = anon.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["id"] == id.as_str())
        .unwrap();
    assert_eq!(it["affects_me"], false);
    assert_eq!(it["server_id"], server_id.to_string());
    assert_eq!(it["product_id"], pid);
    assert_eq!(it["server_name"], "EU-1");

    let mine = call(
        &app,
        "GET",
        "/api/v1/public/network-status",
        None,
        &cust.h(),
    )
    .await;
    let it = mine.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["id"] == id.as_str())
        .unwrap();
    assert_eq!(it["affects_me"], true, "{:?}", it);

    let theirs = call(
        &app,
        "GET",
        "/api/v1/public/network-status",
        None,
        &other.h(),
    )
    .await;
    let it = theirs.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["id"] == id.as_str())
        .unwrap();
    assert_eq!(it["affects_me"], false, "{:?}", it);

    // Clear linkage via update.
    let r = call(
        &app,
        "PUT",
        &format!("/api/v1/admin/network-issues/{id}"),
        Some(json!({
            "title": "EU-1 maintenance",
            "kind": "maintenance",
            "priority": "medium",
            "status": "scheduled",
            "server_id": null,
            "product_id": null
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let mine = call(
        &app,
        "GET",
        "/api/v1/public/network-status",
        None,
        &cust.h(),
    )
    .await;
    let it = mine.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["id"] == id.as_str())
        .unwrap();
    assert_eq!(it["affects_me"], false);
    assert!(it["server_id"].is_null());
}
    assert_eq!(a.body["subscribers"], 0);
async fn network_status_subscribe_confirm_and_notify() {
    let email = format!("status-{}@example.test", uuid::Uuid::new_v4());
    // Honeypot: pretend success, no confirm mail.
            "/api/v1/public/network-status/subscribe",
            Some(json!({"email": email, "website": "http://bot"})),
            &[]
    let pending: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM jobs WHERE kind = 'email.send' AND payload->>'template' = 'status_subscribe_confirm' AND payload->>'to' = $1",
    .bind(&email)
    assert_eq!(pending, 0);
        "/api/v1/public/network-status/subscribe",
        Some(json!({"email": &email, "locale": "en"})),
        &[],
    let mails = mails_to(&st, &email).await;
    let confirm = mails
        .find(|m| m.subject.contains("status subscription") || m.text.contains("/status/confirm/"))
        .expect("confirm mail");
    let link = confirm
        .text
        .lines()
        .find(|l| l.contains("/status/confirm/"))
        .trim();
    let token = link.rsplit('/').next().unwrap();
    let look = call(
        &format!("/api/v1/public/network-status/confirm/{token}"),
        &[],
    assert_eq!(look.status, StatusCode::OK);
    assert_eq!(look.body["email"], email);
    assert_eq!(look.body["confirmed"], false);
            &format!("/api/v1/public/network-status/confirm/{token}"),
            &[]
    let admin_list = call(
    assert_eq!(admin_list.body["subscribers"], 1);
    // Creating an issue mails confirmed subscribers.
    let created = call(
            "title": "Edge routing",
            "component": "Edge",
            "priority": "critical",
            "description": "Packet loss on edge"
    assert_eq!(created.status, StatusCode::OK, "{:?}", created.body);
    let got = mails_to(&st, &email).await;
    let update = got
        .find(|m| m.text.contains("Packet loss on edge") || m.subject.contains("Edge routing"))
        .expect("incident mail");
    assert!(
        update
            .list_unsubscribe
            .as_ref()
            .is_some_and(|u| u.contains("/api/v1/public/network-status/unsubscribe/")),
        update.list_unsubscribe
    let unsub = update
        .list_unsubscribe
        .as_ref()
        .rsplit('/')
        .next()
            &format!("/api/v1/public/network-status/unsubscribe/{unsub}"),
            &[]
        .body["email"],
        email
            &format!("/api/v1/public/network-status/unsubscribe/{unsub}"),
            &[]
    let admin_list = call(
    assert_eq!(admin_list.body["subscribers"], 0);
async fn network_status_subscribe_edge_cases_and_admin_list() {
    let email = format!("status-edge-{}@example.test", uuid::Uuid::new_v4());
            Some(json!({"email": "not-an-email", "locale": "en"})),
                "/api/v1/public/network-status/confirm/{}",
                uuid::Uuid::new_v4()
                "/api/v1/public/network-status/unsubscribe/{}",
                uuid::Uuid::new_v4()
            "/api/v1/admin/network-status/subscribers",
    let pending = call(
        "/api/v1/admin/network-status/subscribers",
    assert_eq!(pending.status, StatusCode::OK, "{:?}", pending.body);
    assert_eq!(pending.body["pending"], 1);
    assert_eq!(pending.body["confirmed"], 0);
    let row = pending.body["items"]
        .find(|i| i["email"] == email)
        .expect("pending row");
    assert!(row["confirmed_at"].is_null());
    assert!(row["confirm_token"].is_null());
    assert!(row["unsub_token"].is_null());
    let pending_id = row["id"].as_str().unwrap().to_string();
        .find(|m| m.text.contains("/status/confirm/"))
    let token = confirm
        .trim()
    // Already confirmed: second subscribe is a no-op for mail.
    let before = mails_to(&st, &email).await.len();
            Some(json!({"email": email.to_uppercase(), "locale": "en"})),
    assert_eq!(mails_to(&st, &email).await.len(), before);
    let confirmed = call(
        "/api/v1/admin/network-status/subscribers",
    assert_eq!(confirmed.body["confirmed"], 1);
    assert_eq!(confirmed.body["pending"], 0);
    let id = confirmed.body["items"]
        .find(|i| i["email"] == email)
        .unwrap()["id"]
        .as_str()
        .to_string();
    assert_eq!(id, pending_id);
            &format!("/api/v1/admin/network-status/subscribers/{id}"),
            &format!("/api/v1/admin/network-status/subscribers/{id}"),
    let empty = call(
        "/api/v1/admin/network-status/subscribers",
    assert_eq!(empty.body["confirmed"], 0);
    assert_eq!(empty.body["pending"], 0);
            &admin.h(),
        .body["subscribers"],
        0
