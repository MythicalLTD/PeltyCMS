//! Admin notification center: unread badges, activity feed, mark-read.
use crate::common;
use axum::http::StatusCode;
use common::*;
use serde_json::json;
use uuid::Uuid;

#[tokio::test]
async fn feed_badges_and_mark_read() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let staff = sess(&app, &st, "staff").await;
    let cust = sess(&app, &st, "customer").await;

    assert_eq!(
        call(
            &app,
            "GET",
            "/api/v1/admin/notification-center/badges",
            None,
            &cust.h()
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );

    // Pending order via the store (also materialises the customer row).
    let (pid, oid, ch) = seed_product(&app, &admin).await;
    let order = call(
        &app,
        "POST",
        "/api/v1/client/orders",
        Some(json!({"currency": "EUR", "items": [{"product_id": pid, "cycle": "monthly", "config": {oid.clone(): ch[0].clone()}}]})),
        &cust.h(),
    )
    .await;
    assert_eq!(order.status, StatusCode::OK, "{:?}", order.body);
    let order_id = order.body["order"]["id"].as_str().unwrap().to_string();
    let cid: Uuid = sqlx::query_scalar(
        "SELECT c.id FROM customers c JOIN users u ON u.id = c.owner_user_id WHERE u.email = $1::citext",
    )
    .bind(&cust.email)
    .fetch_one(&st.pool)
    .await
    .unwrap();

    // Ticket awaiting staff.
    let ticket_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO tickets (id, customer_id, department_id, subject, status)
         VALUES ($1, $2, '00000000-0000-0000-0002-000000000001', 'Need help', 'open')",
    )
    .bind(ticket_id)
    .bind(cid)
    .execute(&st.pool)
    .await
    .unwrap();

    // Pending cancellation on an approved service.
    let sid = {
        let o = call(
            &app,
            "POST",
            "/api/v1/client/orders",
            Some(json!({"currency": "EUR", "items": [{"product_id": pid, "cycle": "monthly", "config": {oid: ch[0]}}]})),
            &cust.h(),
        )
        .await;
        let oid2 = o.body["order"]["id"].as_str().unwrap().to_string();
        let ap = call(
            &app,
            "POST",
            &format!("/api/v1/admin/orders/{oid2}/approve"),
            None,
            &admin.h(),
        )
        .await;
        assert_eq!(ap.status, StatusCode::OK, "{:?}", ap.body);
        ap.body["services"][0].as_str().unwrap().to_string()
    };
    let cancel_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO cancellation_requests (id, service_id, customer_id, kind, reason, status)
         VALUES ($1, $2::uuid, $3, 'end_of_period', 'too expensive', 'pending')",
    )
    .bind(cancel_id)
    .bind(&sid)
    .bind(cid)
    .execute(&st.pool)
    .await
    .unwrap();

    let badges = call(
        &app,
        "GET",
        "/api/v1/admin/notification-center/badges",
        None,
        &staff.h(),
    )
    .await;
    assert_eq!(badges.status, StatusCode::OK, "{:?}", badges.body);
    assert!(badges.body["badges"]["orders"].as_i64().unwrap() >= 1);
    assert!(badges.body["badges"]["tickets"].as_i64().unwrap() >= 1);
    assert!(badges.body["badges"]["cancellations"].as_i64().unwrap() >= 1);
    assert!(badges.body["badges"]["total"].as_i64().unwrap() >= 3);

    let feed = call(
        &app,
        "GET",
        "/api/v1/admin/notification-center?limit=50",
        None,
        &staff.h(),
    )
    .await;
    assert_eq!(feed.status, StatusCode::OK, "{:?}", feed.body);
    let items = feed.body["items"].as_array().unwrap();
    let find = |kind: &str, id: &str| {
        items
            .iter()
            .find(|i| i["kind"] == kind && i["entity_id"] == id)
            .cloned()
            .unwrap_or_else(|| panic!("missing {kind} {id} in {items:?}"))
    };
    assert_eq!(find("order", &order_id)["unread"], true);
    assert_eq!(find("ticket", &ticket_id.to_string())["unread"], true);
    assert_eq!(find("cancellation", &cancel_id.to_string())["unread"], true);
    assert_eq!(
        find("cancellation", &cancel_id.to_string())["href"].as_str(),
        Some("/admin/cancellations?status=pending")
    );

    // Mark one ticket read; badges drop for that kind only for this staff member.
    let mark = call(
        &app,
        "POST",
        "/api/v1/admin/notification-center/read",
        Some(json!({"kind": "ticket", "entity_id": ticket_id})),
        &staff.h(),
    )
    .await;
    assert_eq!(mark.status, StatusCode::OK, "{:?}", mark.body);
    assert_eq!(
        call(
            &app,
            "POST",
            "/api/v1/admin/notification-center/read",
            Some(json!({"kind": "invoice", "entity_id": ticket_id})),
            &staff.h()
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );

    let feed2 = call(
        &app,
        "GET",
        "/api/v1/admin/notification-center?limit=50",
        None,
        &staff.h(),
    )
    .await;
    assert_eq!(
        feed2.body["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["entity_id"] == ticket_id.to_string())
            .unwrap()["unread"],
        false
    );

    // Admin still sees the ticket as unread (per-staff reads).
    let admin_feed = call(
        &app,
        "GET",
        "/api/v1/admin/notification-center?limit=50",
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(
        admin_feed.body["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["entity_id"] == ticket_id.to_string())
            .unwrap()["unread"],
        true
    );

    let all = call(
        &app,
        "POST",
        "/api/v1/admin/notification-center/read-all",
        Some(json!({})),
        &staff.h(),
    )
    .await;
    assert_eq!(all.status, StatusCode::OK, "{:?}", all.body);
    assert_eq!(all.body["badges"]["total"], 0);

    let kind_only = call(
        &app,
        "POST",
        "/api/v1/admin/notification-center/read-all",
        Some(json!({"kind": "order"})),
        &admin.h(),
    )
    .await;
    assert_eq!(kind_only.status, StatusCode::OK, "{:?}", kind_only.body);
    assert_eq!(kind_only.body["badges"]["orders"], 0);
    assert!(kind_only.body["badges"]["tickets"].as_i64().unwrap() >= 1);

    assert_eq!(
        call(
            &app,
            "POST",
            "/api/v1/admin/notification-center/read-all",
            Some(json!({"kind": "invoice"})),
            &admin.h()
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
}

#[tokio::test]
async fn feed_kind_and_unread_filters() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let cust = sess(&app, &st, "customer").await;

    let (pid, oid, ch) = seed_product(&app, &admin).await;
    let order = call(
        &app,
        "POST",
        "/api/v1/client/orders",
        Some(json!({"currency": "EUR", "items": [{"product_id": pid, "cycle": "monthly", "config": {oid: ch[0]}}]})),
        &cust.h(),
    )
    .await;
    assert_eq!(order.status, StatusCode::OK, "{:?}", order.body);
    let order_id = order.body["order"]["id"].as_str().unwrap().to_string();

    let cid: Uuid = sqlx::query_scalar(
        "SELECT c.id FROM customers c JOIN users u ON u.id = c.owner_user_id WHERE u.email = $1::citext",
    )
    .bind(&cust.email)
    .fetch_one(&st.pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE customers SET first_name = 'Ada', last_name = 'Lovelace', organization = 'Analytical Engines'
         WHERE id = $1",
    )
    .bind(cid)
    .execute(&st.pool)
    .await
    .unwrap();

    let ticket_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO tickets (id, customer_id, department_id, subject, status)
         VALUES ($1, $2, '00000000-0000-0000-0002-000000000001', 'Filter me', 'open')",
    )
    .bind(ticket_id)
    .bind(cid)
    .execute(&st.pool)
    .await
    .unwrap();

    let tickets = call(
        &app,
        "GET",
        "/api/v1/admin/notification-center?kind=ticket&limit=40",
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(tickets.status, StatusCode::OK, "{:?}", tickets.body);
    let items = tickets.body["items"].as_array().unwrap();
    assert!(!items.is_empty());
    assert!(items.iter().all(|i| i["kind"] == "ticket"));
    assert!(
        items
            .iter()
            .any(|i| i["summary"].as_str() == Some("Ada Lovelace")),
        "expected customer name in summary: {:?}",
        items
    );

    let bad = call(
        &app,
        "GET",
        "/api/v1/admin/notification-center?kind=invoice",
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(
        bad.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{:?}",
        bad.body
    );

    // Mark the order read, then unread=true should hide it while tickets remain.
    let marked = call(
        &app,
        "POST",
        "/api/v1/admin/notification-center/read",
        Some(json!({"kind": "order", "entity_id": order_id})),
        &admin.h(),
    )
    .await;
    assert_eq!(marked.status, StatusCode::OK, "{:?}", marked.body);

    let unread = call(
        &app,
        "GET",
        "/api/v1/admin/notification-center?unread=true&limit=80",
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(unread.status, StatusCode::OK, "{:?}", unread.body);
    let unread_items = unread.body["items"].as_array().unwrap();
    assert!(unread_items.iter().all(|i| i["unread"] == true));
    assert!(unread_items.iter().all(|i| i["entity_id"] != order_id));
    assert!(unread_items
        .iter()
        .any(|i| i["entity_id"] == ticket_id.to_string()));
}
