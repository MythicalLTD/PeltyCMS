use crate::common;
use axum::http::StatusCode;
use common::*;
use serde_json::json;

fn cfg(on: bool) -> serde_json::Value {
    json!({"enabled": false, "min": "10", "max": "500", "max_balance": "1000", "require_active_service": false, "auto_apply_credit": on})
}

async fn wait_status(pool: &sqlx::PgPool, id: uuid::Uuid, want: &str) -> bool {
    for _ in 0..50 {
        let st: String = sqlx::query_scalar("SELECT status::text FROM invoices WHERE id = $1")
            .bind(id)
            .fetch_one(pool)
            .await
            .unwrap();
        if st == want {
            return true;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    false
}

async fn paid_amount(pool: &sqlx::PgPool, id: uuid::Uuid) -> rust_decimal::Decimal {
    sqlx::query_scalar("SELECT amount_paid FROM invoices WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn credit_auto_apply_global_pref_and_pay() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let c = sess(&app, &st, "customer").await;
    let r = call(
        &app,
        "PUT",
        "/api/v1/client/profile",
        Some(json!({"country": "DE"})),
        &c.h(),
    )
    .await;
    let cid = r.body["id"].as_str().unwrap().to_string();
    let mk = |price: &str| {
        json!({
            "customer_id": cid,
            "currency": "EUR",
            "finalize": true,
            "items": [{"description": "Hosting", "quantity": "1", "unit_price": price, "tax_rate": "0"}]
        })
    };

    // --- Global Automatic Credit Use on invoice create ---
    assert_eq!(
        call(
            &app,
            "PUT",
            "/api/v1/admin/settings/add-funds",
            Some(cfg(true)),
            &admin.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    assert_eq!(
        call(
            &app,
            "POST",
            &format!("/api/v1/admin/customers/{cid}/credit"),
            Some(json!({"currency": "EUR", "amount": "30", "note": "seed"})),
            &admin.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    let a = call(
        &app,
        "POST",
        "/api/v1/admin/invoices",
        Some(mk("20")),
        &admin.h(),
    )
    .await;
    assert_eq!(a.status, StatusCode::OK, "{:?}", a.body);
    let a = a.body["invoice"]["id"]
        .as_str()
        .unwrap()
        .parse::<uuid::Uuid>()
        .unwrap();
    assert!(
        wait_status(&st.pool, a, "paid").await,
        "first invoice paid from credit"
    );
    let b = call(
        &app,
        "POST",
        "/api/v1/admin/invoices",
        Some(mk("25")),
        &admin.h(),
    )
    .await;
    let b = b.body["invoice"]["id"]
        .as_str()
        .unwrap()
        .parse::<uuid::Uuid>()
        .unwrap();
    for _ in 0..50 {
        if paid_amount(&st.pool, b).await > rust_decimal::Decimal::ZERO {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert_eq!(
        paid_amount(&st.pool, b).await,
        rust_decimal::Decimal::from(10)
    );
    assert!(wait_status(&st.pool, b, "unpaid").await);

    // --- Global off; client preference alone ---
    assert_eq!(
        call(
            &app,
            "PUT",
            "/api/v1/admin/settings/add-funds",
            Some(cfg(false)),
            &admin.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    let view = call(&app, "GET", "/api/v1/client/credit", None, &c.h()).await;
    assert_eq!(view.status, StatusCode::OK, "{:?}", view.body);
    assert_eq!(view.body["auto_apply_credit"], json!(false));
    assert_eq!(view.body["auto_apply_effective"], json!(false));
    let on = call(
        &app,
        "PUT",
        "/api/v1/client/credit/auto-apply",
        Some(json!({"enabled": true})),
        &c.h(),
    )
    .await;
    assert_eq!(on.status, StatusCode::OK, "{:?}", on.body);
    assert_eq!(on.body["auto_apply_credit"], json!(true));
    assert_eq!(on.body["auto_apply_effective"], json!(true));
    assert_eq!(
        call(
            &app,
            "POST",
            &format!("/api/v1/admin/customers/{cid}/credit"),
            Some(json!({"currency": "EUR", "amount": "40"})),
            &admin.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    let created = call(
        &app,
        "POST",
        "/api/v1/admin/invoices",
        Some(mk("15")),
        &admin.h(),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{:?}", created.body);
    let paid_id = created.body["invoice"]["id"]
        .as_str()
        .unwrap()
        .parse::<uuid::Uuid>()
        .unwrap();
    assert!(
        wait_status(&st.pool, paid_id, "paid").await,
        "client preference auto-applies on create"
    );

    // --- Pay path: apply_credit settles unpaid invoice ---
    assert_eq!(
        call(
            &app,
            "PUT",
            "/api/v1/client/credit/auto-apply",
            Some(json!({"enabled": false})),
            &c.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    let unpaid = call(
        &app,
        "POST",
        "/api/v1/admin/invoices",
        Some(mk("20")),
        &admin.h(),
    )
    .await;
    assert_eq!(unpaid.status, StatusCode::OK, "{:?}", unpaid.body);
    let unpaid_id = unpaid.body["invoice"]["id"].as_str().unwrap().to_string();
    let uid = unpaid_id.parse::<uuid::Uuid>().unwrap();
    assert!(wait_status(&st.pool, uid, "unpaid").await);

    let gateways = call(
        &app,
        "GET",
        &format!("/api/v1/client/invoices/{unpaid_id}/gateways"),
        None,
        &c.h(),
    )
    .await;
    assert_eq!(gateways.status, StatusCode::OK, "{:?}", gateways.body);
    assert_eq!(gateways.body["apply_credit_default"], json!(false));
    assert!(
        gateways.body["credit_available"]
            .as_str()
            .unwrap()
            .parse::<rust_decimal::Decimal>()
            .unwrap()
            >= rust_decimal::Decimal::from(20)
    );

    let pay = call(
        &app,
        "POST",
        &format!("/api/v1/client/invoices/{unpaid_id}/pay"),
        Some(json!({"gateway": "bank_transfer", "apply_credit": true})),
        &c.h(),
    )
    .await;
    assert_eq!(pay.status, StatusCode::OK, "{:?}", pay.body);
    assert_eq!(pay.body["paid"], json!(true));
    assert_eq!(
        pay.body["credit_applied"]
            .as_str()
            .unwrap()
            .parse::<rust_decimal::Decimal>()
            .unwrap(),
        rust_decimal::Decimal::from(20)
    );
    assert!(wait_status(&st.pool, uid, "paid").await);

    let admin_toggle = call(
        &app,
        "PUT",
        &format!("/api/v1/admin/customers/{cid}/credit/auto-apply"),
        Some(json!({"enabled": true})),
        &admin.h(),
    )
    .await;
    assert_eq!(
        admin_toggle.status,
        StatusCode::OK,
        "{:?}",
        admin_toggle.body
    );
    assert_eq!(admin_toggle.body["auto_apply_credit"], json!(true));
}
            Some(json!({"currency": "EUR", "amount": "40", "note": "seed"})),
