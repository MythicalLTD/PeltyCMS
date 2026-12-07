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
