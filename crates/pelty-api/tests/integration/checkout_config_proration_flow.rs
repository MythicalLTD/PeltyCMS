//! Module-driven checkout-config + mid-cycle configurable-option proration.
use crate::common;
use axum::http::StatusCode;
use common::*;
use pelty_api::AppState;
use pelty_billing::{cycle, proration};
use rust_decimal::Decimal;
use serde_json::{json, Value};
use std::str::FromStr;
use time::OffsetDateTime;

fn dec(v: &Value) -> Decimal {
    Decimal::from_str(v.as_str().unwrap_or_else(|| panic!("not a decimal: {v}"))).unwrap()
}

async fn activate_with_choice(
    app: &axum::Router,
    _st: &AppState,
    admin: &Sess,
    alice: &Sess,
    pid: &str,
    oid: &str,
    choice: &str,
) -> String {
    let o = call(
        app,
        "POST",
        "/api/v1/client/orders",
        Some(json!({
            "currency": "EUR",
            "items": [{"product_id": pid, "cycle": "monthly", "config": {oid: choice}}]
        })),
        &alice.h(),
    )
    .await;
    assert_eq!(o.status, StatusCode::OK, "{:?}", o.body);
    let order_id = o.body["order"]["id"].as_str().unwrap();
    let ap = call(
        app,
        "POST",
        &format!("/api/v1/admin/orders/{order_id}/approve"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(ap.status, StatusCode::OK, "{:?}", ap.body);
    ap.body["services"][0].as_str().unwrap().to_string()
}

async fn pin_period(st: &AppState, sid: &str, next: time::Date, amount: &str) {
    sqlx::query(
        "UPDATE services SET next_due_date = $2, recurring_amount = $3 WHERE id = $1::uuid",
    )
    .bind(sid)
    .bind(next)
    .bind(Decimal::from_str(amount).unwrap())
    .execute(&st.pool)
    .await
    .unwrap();
}

async fn add_pricey_choice(st: &AppState, oid: &str, amount: &str) -> uuid::Uuid {
    let pricey = uuid::Uuid::new_v4();
    sqlx::query(
        "INSERT INTO product_config_choices (id, option_id, label, sort_order) VALUES ($1,$2::uuid,'Premium', 50)",
    )
    .bind(pricey)
    .bind(oid)
    .execute(&st.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO product_config_prices (choice_id, currency, cycle, amount) VALUES ($1,'EUR','monthly',$2)",
    )
    .bind(pricey)
    .bind(Decimal::from_str(amount).unwrap())
    .execute(&st.pool)
    .await
    .unwrap();
    pricey
}

#[tokio::test]
async fn checkout_config_returns_fields() {
    let (app, _st) = app().await;
    let admin = sess(&app, &_st, "admin").await;
    let (pid, _oid, _ch) = seed_product(&app, &admin).await;

    let ex = call(
        &app,
        "GET",
        &format!("/api/v1/catalog/products/{pid}/extras"),
        None,
        &[],
    )
    .await;
    assert_eq!(ex.status, StatusCode::OK, "{:?}", ex.body);

    let cfg = call(
        &app,
        "POST",
        &format!("/api/v1/catalog/products/{pid}/checkout-config"),
        Some(json!({"selected": {}})),
        &[],
    )
    .await;
    assert_eq!(cfg.status, StatusCode::OK, "{:?}", cfg.body);
    assert!(cfg.body["fields"].is_array(), "{:?}", cfg.body);
    // Without a module that declares checkout fields, response mirrors extras.
    assert_eq!(
        cfg.body["fields"].as_array().unwrap().len(),
        ex.body["fields"].as_array().unwrap().len()
    );
}

#[tokio::test]
async fn option_upgrade_prorates_mid_cycle() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let alice = sess(&app, &st, "customer").await;
    let today = OffsetDateTime::now_utc().date();

    let (pid, oid, ch) = seed_product(&app, &admin).await;
    let pricey = add_pricey_choice(&st, &oid, "10.00").await;
    let sid = activate_with_choice(&app, &st, &admin, &alice, &pid, &oid, &ch[0]).await;
    let next = today + time::Duration::days(10);
    pin_period(&st, &sid, next, "10.00").await;

    let new_cfg = json!({ oid.clone(): pricey.to_string() });
    let q = call(
        &app,
        "POST",
        &format!("/api/v1/client/services/{sid}/options/quote"),
        Some(json!({ "config": new_cfg })),
        &alice.h(),
    )
    .await;
    assert_eq!(q.status, StatusCode::OK, "{:?}", q.body);
    assert_eq!(q.body["kind"], "upgrade", "{:?}", q.body);
    let new_amount = dec(&q.body["new_amount"]);
    let expect = proration::prorate(
        Decimal::from(10),
        new_amount,
        cycle::sub_months(next, 1),
        next,
        today,
        2,
    )
    .unwrap();
    assert_eq!(dec(&q.body["due_now"]), expect.net);

    let c = call(
        &app,
        "POST",
        &format!("/api/v1/client/services/{sid}/options/change"),
        Some(json!({ "config": new_cfg })),
        &alice.h(),
    )
    .await;
    assert_eq!(c.status, StatusCode::OK, "{:?}", c.body);
    assert_eq!(c.body["change"]["status"], "awaiting_payment");
    assert!(c.body["invoice"]["id"].is_string(), "{:?}", c.body);
    let iid = c.body["invoice"]["id"].as_str().unwrap().to_string();
    assert_eq!(dec(&c.body["invoice"]["total"]), expect.net);

    // Pending option change blocks a plan change.
    let group: String =
        sqlx::query_scalar("SELECT group_id::text FROM products WHERE id = $1::uuid")
            .bind(&pid)
            .fetch_one(&st.pool)
            .await
            .unwrap();
    let slug = format!("p{}", &uuid::Uuid::new_v4().simple().to_string()[..10]);
    let other = call(
        &app,
        "POST",
        "/api/v1/admin/catalog/products",
        Some(json!({"group_id": group, "name": "VPS L", "slug": slug})),
        &admin.h(),
    )
    .await;
    let other_id = other.body["id"].as_str().unwrap().to_string();
    call(
        &app,
        "PUT",
        &format!("/api/v1/admin/catalog/products/{other_id}/prices"),
        Some(json!({"prices": [{"currency": "EUR", "cycle": "monthly", "amount": "20.00"}]})),
        &admin.h(),
    )
    .await;
    let blocked = call(
        &app,
        "POST",
        &format!("/api/v1/client/services/{sid}/change"),
        Some(json!({"product_id": other_id})),
        &alice.h(),
    )
    .await;
    assert_eq!(blocked.body["error"]["code"], "error.change_pending");

    let pay = call(
        &app,
        "POST",
        &format!("/api/v1/admin/invoices/{iid}/payments"),
        Some(json!({
            "amount": expect.net.to_string(),
            "idempotency_key": uuid::Uuid::new_v4().to_string(),
            "reference": format!("bank-opt-{iid}")
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(pay.status, StatusCode::OK, "{:?}", pay.body);

    let (cfg, amt): (Value, Decimal) =
        sqlx::query_as("SELECT config, recurring_amount FROM services WHERE id = $1::uuid")
            .bind(&sid)
            .fetch_one(&st.pool)
            .await
            .unwrap();
    assert_eq!(cfg[oid.as_str()], json!(pricey.to_string()));
    assert_eq!(amt, new_amount);
}

#[tokio::test]
async fn option_downgrade_schedules_and_cancel_restores() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let alice = sess(&app, &st, "customer").await;
    let today = OffsetDateTime::now_utc().date();

    let (pid, oid, ch) = seed_product(&app, &admin).await;
    let pricey = add_pricey_choice(&st, &oid, "10.00").await;
    let sid =
        activate_with_choice(&app, &st, &admin, &alice, &pid, &oid, &pricey.to_string()).await;
    let next = today + time::Duration::days(10);
    // Base product is 10 + pricey choice 10 = 20 when ordered with Premium.
    pin_period(&st, &sid, next, "20.00").await;

    let down_cfg = json!({ oid.clone(): ch[0].clone() });
    let q = call(
        &app,
        "POST",
        &format!("/api/v1/client/services/{sid}/options/quote"),
        Some(json!({ "config": down_cfg })),
        &alice.h(),
    )
    .await;
    assert_eq!(q.status, StatusCode::OK, "{:?}", q.body);
    assert_eq!(q.body["kind"], "downgrade", "{:?}", q.body);
    assert_eq!(q.body["effective_date"], next.to_string());
    assert_eq!(dec(&q.body["due_now"]), Decimal::ZERO);

    let c = call(
        &app,
        "POST",
        &format!("/api/v1/client/services/{sid}/options/change"),
        Some(json!({ "config": down_cfg })),
        &alice.h(),
    )
    .await;
    assert_eq!(c.status, StatusCode::OK, "{:?}", c.body);
    assert_eq!(c.body["change"]["status"], "scheduled");
    assert!(c.body["invoice"].is_null());
    let amt: Decimal =
        sqlx::query_scalar("SELECT recurring_amount FROM services WHERE id = $1::uuid")
            .bind(&sid)
            .fetch_one(&st.pool)
            .await
            .unwrap();
    assert_eq!(amt, dec(&c.body["change"]["new_amount"]));

    let undo = call(
        &app,
        "DELETE",
        &format!("/api/v1/client/services/{sid}/options/change"),
        None,
        &alice.h(),
    )
    .await;
    assert_eq!(undo.status, StatusCode::OK, "{:?}", undo.body);
    let amt: Decimal =
        sqlx::query_scalar("SELECT recurring_amount FROM services WHERE id = $1::uuid")
            .bind(&sid)
            .fetch_one(&st.pool)
            .await
            .unwrap();
    assert_eq!(amt, Decimal::from(20));
}

#[tokio::test]
async fn option_lateral_change_applies_immediately() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let alice = sess(&app, &st, "customer").await;
    let today = OffsetDateTime::now_utc().date();

    let (pid, oid, ch) = seed_product(&app, &admin).await;
    // Same-price alternate choice.
    let alt = uuid::Uuid::new_v4();
    sqlx::query(
        "INSERT INTO product_config_choices (id, option_id, label, sort_order) VALUES ($1,$2::uuid,'Alt', 40)",
    )
    .bind(alt)
    .bind(&oid)
    .execute(&st.pool)
    .await
    .unwrap();
    // Seeded Location choice is typically free; keep alt free too.
    let sid = activate_with_choice(&app, &st, &admin, &alice, &pid, &oid, &ch[0]).await;
    let next = today + time::Duration::days(10);
    pin_period(&st, &sid, next, "10.00").await;

    let cfg = json!({ oid.clone(): alt.to_string() });
    let q = call(
        &app,
        "POST",
        &format!("/api/v1/client/services/{sid}/options/quote"),
        Some(json!({ "config": cfg })),
        &alice.h(),
    )
    .await;
    assert_eq!(q.status, StatusCode::OK, "{:?}", q.body);
    assert_eq!(q.body["kind"], "change", "{:?}", q.body);
    assert_eq!(dec(&q.body["due_now"]), Decimal::ZERO);

    let c = call(
        &app,
        "POST",
        &format!("/api/v1/client/services/{sid}/options/change"),
        Some(json!({ "config": cfg })),
        &alice.h(),
    )
    .await;
    assert_eq!(c.status, StatusCode::OK, "{:?}", c.body);
    assert_eq!(c.body["change"]["status"], "applied");
    assert!(c.body["invoice"].is_null());
    let stored: Value = sqlx::query_scalar("SELECT config FROM services WHERE id = $1::uuid")
        .bind(&sid)
        .fetch_one(&st.pool)
        .await
        .unwrap();
    assert_eq!(stored[oid.as_str()], json!(alt.to_string()));
}

#[tokio::test]
async fn option_partial_config_merges_existing() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let alice = sess(&app, &st, "customer").await;
    let today = OffsetDateTime::now_utc().date();

    let (pid, oid, ch) = seed_product(&app, &admin).await;
    // Second option on the same product.
    let oid2 = uuid::Uuid::new_v4();
    sqlx::query(
        "INSERT INTO product_config_options (id, product_id, name, required, option_type, qty_min, qty_max, sort_order)
         VALUES ($1,$2::uuid,'Backup', true, 'dropdown', 0, 0, 10)",
    )
    .bind(oid2)
    .bind(&pid)
    .execute(&st.pool)
    .await
    .unwrap();
    let backup_a = uuid::Uuid::new_v4();
    let backup_b = uuid::Uuid::new_v4();
    for (id, label, sort, price) in [
        (backup_a, "Daily", 0i32, "0.00"),
        (backup_b, "Hourly", 1i32, "5.00"),
    ] {
        sqlx::query(
            "INSERT INTO product_config_choices (id, option_id, label, sort_order) VALUES ($1,$2,$3,$4)",
        )
        .bind(id)
        .bind(oid2)
        .bind(label)
        .bind(sort)
        .execute(&st.pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO product_config_prices (choice_id, currency, cycle, amount) VALUES ($1,'EUR','monthly',$2)",
        )
        .bind(id)
        .bind(Decimal::from_str(price).unwrap())
        .execute(&st.pool)
        .await
        .unwrap();
    }

    let o = call(
        &app,
        "POST",
        "/api/v1/client/orders",
        Some(json!({
            "currency": "EUR",
            "items": [{"product_id": pid, "cycle": "monthly", "config": {
                oid.clone(): ch[0].clone(),
                oid2.to_string(): backup_a.to_string()
            }}]
        })),
        &alice.h(),
    )
    .await;
    assert_eq!(o.status, StatusCode::OK, "{:?}", o.body);
    let order_id = o.body["order"]["id"].as_str().unwrap();
    let ap = call(
        &app,
        "POST",
        &format!("/api/v1/admin/orders/{order_id}/approve"),
        None,
        &admin.h(),
    )
    .await;
    let sid = ap.body["services"][0].as_str().unwrap().to_string();
    let next = today + time::Duration::days(10);
    pin_period(&st, &sid, next, "10.00").await;

    // Only patch the backup option; location must be preserved by merge.
    let patch = json!({ oid2.to_string(): backup_b.to_string() });
    let c = call(
        &app,
        "POST",
        &format!("/api/v1/client/services/{sid}/options/change"),
        Some(json!({ "config": patch })),
        &alice.h(),
    )
    .await;
    assert_eq!(c.status, StatusCode::OK, "{:?}", c.body);
    assert_eq!(c.body["change"]["status"], "awaiting_payment");
    let old = &c.body["change"]["old_config"];
    let new = &c.body["change"]["new_config"];
    assert_eq!(old[oid.as_str()], json!(ch[0]));
    assert_eq!(new[oid.as_str()], json!(ch[0]));
    assert_eq!(new[oid2.to_string()], json!(backup_b.to_string()));
}

#[tokio::test]
async fn admin_option_change_path() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let alice = sess(&app, &st, "customer").await;
    let today = OffsetDateTime::now_utc().date();

    let (pid, oid, ch) = seed_product(&app, &admin).await;
    let pricey = add_pricey_choice(&st, &oid, "10.00").await;
    let sid = activate_with_choice(&app, &st, &admin, &alice, &pid, &oid, &ch[0]).await;
    let next = today + time::Duration::days(10);
    pin_period(&st, &sid, next, "10.00").await;

    let cfg = json!({ oid.clone(): pricey.to_string() });
    let q = call(
        &app,
        "POST",
        &format!("/api/v1/admin/services/{sid}/options/quote"),
        Some(json!({ "config": cfg })),
        &admin.h(),
    )
    .await;
    assert_eq!(q.status, StatusCode::OK, "{:?}", q.body);
    assert_eq!(q.body["kind"], "upgrade");

    let denied = call(
        &app,
        "POST",
        &format!("/api/v1/admin/services/{sid}/options/quote"),
        Some(json!({ "config": cfg })),
        &alice.h(),
    )
    .await;
    assert_eq!(denied.status, StatusCode::FORBIDDEN);

    let c = call(
        &app,
        "POST",
        &format!("/api/v1/admin/services/{sid}/options/change"),
        Some(json!({ "config": cfg })),
        &admin.h(),
    )
    .await;
    assert_eq!(c.status, StatusCode::OK, "{:?}", c.body);
    assert_eq!(c.body["change"]["status"], "awaiting_payment");
}
