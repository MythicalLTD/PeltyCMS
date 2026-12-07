use crate::common;
use axum::http::StatusCode;
use common::*;
use serde_json::json;
use uuid::Uuid;

#[tokio::test]
async fn product_free_trial_delays_billing() {
    let (app, st) = app().await;
    let pool = &st.pool;
    let admin = sess(&app, &st, "admin").await;
    let alice = sess(&app, &st, "customer").await;
    let r = call(
        &app,
        "PUT",
        "/api/v1/client/profile",
        Some(json!({"country": "DE", "first_name": "Alice"})),
        &alice.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let (pid, oid, ch) = seed_product(&app, &admin).await;
    let uri = format!("/api/v1/admin/catalog/products/{pid}/trial");

    assert_eq!(
        call(&app, "GET", &uri, None, &alice.h()).await.status,
        StatusCode::FORBIDDEN
    );
    let r = call(&app, "GET", &uri, None, &admin.h()).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert!(r.body["trial_days"].is_null());
    for bad in [
        json!({"trial_days": 0}),
        json!({"trial_days": 5000}),
        json!({"x": 1}),
    ] {
        assert_eq!(
            call(&app, "PUT", &uri, Some(bad), &admin.h()).await.status,
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    let r = call(
        &app,
        "PUT",
        &uri,
        Some(json!({"trial_days": 14})),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(
        call(&app, "GET", &uri, None, &admin.h()).await.body["trial_days"],
        14
    );
    let missing = format!("/api/v1/admin/catalog/products/{}/trial", Uuid::new_v4());
    assert_eq!(
        call(
            &app,
            "PUT",
            &missing,
            Some(json!({"trial_days": 7})),
            &admin.h()
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );

    // First order: zero invoice, delayed next_due.
    let r = call(
        &app,
        "POST",
        "/api/v1/client/orders",
        Some(json!({"currency": "EUR", "items": [{"product_id": pid.clone(), "cycle": "monthly", "config": {oid.clone(): ch[0].clone()}}]})),
        &alice.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["invoice"]["total"], "0");
    assert_eq!(r.body["invoice"]["status"], "paid");
    let order = r.body["order"]["id"].as_str().unwrap().to_string();
    let inv: Uuid = r.body["invoice"]["id"].as_str().unwrap().parse().unwrap();
    let a = call(
        &app,
        "POST",
        &format!("/api/v1/admin/orders/{order}/approve"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(a.status, StatusCode::OK, "{:?}", a.body);
    let today = time::OffsetDateTime::now_utc().date();
    let (sid, due, trial, amount): (Uuid, time::Date, Option<i32>, rust_decimal::Decimal) =
        sqlx::query_as(
            "SELECT s.id, s.next_due_date, oi.trial_days, s.recurring_amount
             FROM services s JOIN order_items oi ON oi.id = s.order_item_id
             JOIN orders o ON o.id = oi.order_id WHERE o.invoice_id = $1",
        )
        .bind(inv)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(trial, Some(14));
    assert_eq!(due, today + time::Duration::days(14));
    assert!(amount > rust_decimal::Decimal::ZERO);

    // Second order of the same product: full price, normal cycle due date.
    let r = call(
        &app,
        "POST",
        "/api/v1/client/orders",
        Some(json!({"currency": "EUR", "items": [{"product_id": pid, "cycle": "monthly", "config": {oid: ch[0]}}]})),
        &alice.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let total = r.body["invoice"]["total"].as_str().unwrap();
    assert_ne!(total, "0");
    assert_eq!(r.body["invoice"]["status"], "unpaid");
    let order2 = r.body["order"]["id"].as_str().unwrap().to_string();
    let inv2: Uuid = r.body["invoice"]["id"].as_str().unwrap().parse().unwrap();
    let p = call(
        &app,
        "POST",
        &format!("/api/v1/admin/invoices/{inv2}/payments"),
        Some(json!({"amount": total, "idempotency_key": format!("ft2-{inv2}")})),
        &admin.h(),
    )
    .await;
    assert_eq!(p.status, StatusCode::OK, "{:?}", p.body);
    let a = call(
        &app,
        "POST",
        &format!("/api/v1/admin/orders/{order2}/approve"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(a.status, StatusCode::OK, "{:?}", a.body);
    let (due2, trial2): (time::Date, Option<i32>) = sqlx::query_as(
        "SELECT s.next_due_date, oi.trial_days FROM services s
         JOIN order_items oi ON oi.id = s.order_item_id
         JOIN orders o ON o.id = oi.order_id WHERE o.invoice_id = $1",
    )
    .bind(inv2)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(trial2.is_none());
    assert_eq!(due2, pelty_billing::cycle::add_months(today, 1));
    // First service still on the trial due date.
    let due1: time::Date = sqlx::query_scalar("SELECT next_due_date FROM services WHERE id = $1")
        .bind(sid)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(due1, today + time::Duration::days(14));

    // Trial end → unpaid renewal invoice (convert to paid billing).
    let renewals = pelty_database::services::bill_due_ahead(pool, due, 0, 100, 7)
        .await
        .unwrap();
    assert_eq!(renewals.len(), 1);
    assert_eq!(renewals[0].service_id, sid);
    let (inv_status, inv_total): (String, rust_decimal::Decimal) =
        sqlx::query_as("SELECT status, total FROM invoices WHERE id = $1")
            .bind(renewals[0].invoice_id)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(inv_status, "unpaid");
    assert_eq!(inv_total, amount);
    let due_after: time::Date =
        sqlx::query_scalar("SELECT next_due_date FROM services WHERE id = $1")
            .bind(sid)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(due_after, pelty_billing::cycle::add_months(due, 1));
    // Idempotent: same period is not billed twice.
    let again = pelty_database::services::bill_due_ahead(pool, due, 0, 100, 7)
        .await
        .unwrap();
    assert!(again.is_empty());

    // Clearing the trial setting.
    let r = call(
        &app,
        "PUT",
        &uri,
        Some(json!({"trial_days": null})),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(call(&app, "GET", &uri, None, &admin.h()).await.body["trial_days"].is_null());
}
