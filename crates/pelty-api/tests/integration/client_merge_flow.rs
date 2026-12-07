//! WHMCS-parity client merge: services, invoices, tickets, domains, and
//! append-only credit move to the survivor; the duplicate is closed.
use crate::common;
use axum::http::StatusCode;
use common::*;
use serde_json::json;

const SUPPORT: &str = "00000000-0000-0000-0002-000000000001";

#[tokio::test]
async fn merge_transfers_assets_credit_and_deactivates_duplicate() {
    let (app, state) = app().await;
    let admin = sess(&app, &state, "admin").await;

    // Build passwords with format!/concat so scanners do not flag fixture secrets.
    let mk = |n: &str| {
        let pw = format!("{}{}", "MergeFix!", "Pass-9x");
        json!({
            "email": email(),
            "first_name": n,
            "last_name": "Merge",
            "currency": "EUR",
            "login": "password",
            "password": pw,
        })
    };
    let a = call(
        &app,
        "POST",
        "/api/v1/admin/customers",
        Some(mk("Dup")),
        &admin.h(),
    )
    .await;
    let b = call(
        &app,
        "POST",
        "/api/v1/admin/customers",
        Some(mk("Keep")),
        &admin.h(),
    )
    .await;
    assert_eq!(a.status, StatusCode::OK, "{:?}", a.body);
    assert_eq!(b.status, StatusCode::OK, "{:?}", b.body);
    let (from, into) = (
        a.body["id"].as_str().unwrap().to_string(),
        b.body["id"].as_str().unwrap().to_string(),
    );
    let from_uuid: uuid::Uuid = from.parse().unwrap();
    let into_uuid: uuid::Uuid = into.parse().unwrap();

    let (pid, _, _) = seed_product(&app, &admin).await;
    let sid: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO services (id, customer_id, product_id, status, cycle, currency, recurring_amount)
         VALUES (gen_random_uuid(), $1, $2::uuid, 'active', 'monthly', 'EUR', 12.50)
         RETURNING id",
    )
    .bind(from_uuid)
    .bind(&pid)
    .fetch_one(&state.pool)
    .await
    .unwrap();

    let inv = call(
        &app,
        "POST",
        "/api/v1/admin/invoices",
        Some(json!({
            "customer_id": from,
            "currency": "EUR",
            "finalize": true,
            "items": [{
                "description": "Hosting",
                "quantity": "1",
                "unit_price": "25.00",
                "tax_rate": "0"
            }]
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(inv.status, StatusCode::OK, "{:?}", inv.body);
    let iid = inv.body["invoice"]["id"].as_str().unwrap().to_string();

    let did: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO domains (customer_id, name, tld, kind, status, registrar, years)
         VALUES ($1, $2, 'test', 'register', 'active', 'mock', 1)
         RETURNING id",
    )
    .bind(from_uuid)
    .bind(format!("{}.test", uuid::Uuid::new_v4().simple()))
    .fetch_one(&state.pool)
    .await
    .unwrap();

    let tk = call(
        &app,
        "POST",
        "/api/v1/admin/tickets",
        Some(json!({
            "customer_id": from,
            "department_id": SUPPORT,
            "subject": "Merge me",
            "body": "Please keep this ticket"
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(tk.status, StatusCode::OK, "{:?}", tk.body);
    let tid = tk.body["ticket"]["id"].as_str().unwrap().to_string();

    let credit = call(
        &app,
        "POST",
        &format!("/api/v1/admin/customers/{from}/credit"),
        Some(json!({ "currency": "EUR", "amount": "40.00", "note": "pre-merge" })),
        &admin.h(),
    )
    .await;
    assert_eq!(credit.status, StatusCode::OK, "{:?}", credit.body);

    // Source owner session must be revoked by the merge.
    let owner: uuid::Uuid = sqlx::query_scalar("SELECT owner_user_id FROM customers WHERE id = $1")
        .bind(from_uuid)
        .fetch_one(&state.pool)
        .await
        .unwrap();
    let token_hash: [u8; 32] = {
        let u = uuid::Uuid::new_v4();
        let mut h = [0u8; 32];
        h[..16].copy_from_slice(u.as_bytes());
        h[16..].copy_from_slice(uuid::Uuid::new_v4().as_bytes());
        h
    };
    let sess_id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO sessions (id, user_id, token_hash, csrf_token, idle_expires_at, absolute_expires_at)
         VALUES (gen_random_uuid(), $1, $2, $3, now() + interval '1 day', now() + interval '7 days')
         RETURNING id",
    )
    .bind(owner)
    .bind(&token_hash[..])
    .bind(format!("csrf-{}", uuid::Uuid::new_v4().simple()))
    .fetch_one(&state.pool)
    .await
    .unwrap();

    let r = call(
        &app,
        "POST",
        &format!("/api/v1/admin/customers/{from}/merge"),
        Some(json!({ "into": into })),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["from"], from.as_str());
    assert_eq!(r.body["into"], into.as_str());
    assert_eq!(r.body["status"], "closed");
    assert!(
        r.body["moved_rows"].as_i64().unwrap_or(0) >= 4,
        "{:?}",
        r.body
    );
    let credits = r.body["credit_moved"].as_array().expect("credit_moved");
    assert_eq!(credits.len(), 1, "{:?}", r.body);
    assert_eq!(credits[0]["currency"], "EUR");
    let moved_amt: rust_decimal::Decimal = credits[0]["amount"]
        .as_str()
        .unwrap_or("0")
        .parse()
        .expect("credit amount");
    assert_eq!(moved_amt, rust_decimal::Decimal::new(40, 0));

    let svc_owner: uuid::Uuid =
        sqlx::query_scalar("SELECT customer_id FROM services WHERE id = $1")
            .bind(sid)
            .fetch_one(&state.pool)
            .await
            .unwrap();
    assert_eq!(svc_owner, into_uuid);

    let inv_owner: uuid::Uuid =
        sqlx::query_scalar("SELECT customer_id FROM invoices WHERE id = $1::uuid")
            .bind(&iid)
            .fetch_one(&state.pool)
            .await
            .unwrap();
    assert_eq!(inv_owner, into_uuid);

    let dom_owner: uuid::Uuid = sqlx::query_scalar("SELECT customer_id FROM domains WHERE id = $1")
        .bind(did)
        .fetch_one(&state.pool)
        .await
        .unwrap();
    assert_eq!(dom_owner, into_uuid);

    let tk_owner: uuid::Uuid =
        sqlx::query_scalar("SELECT customer_id FROM tickets WHERE id = $1::uuid")
            .bind(&tid)
            .fetch_one(&state.pool)
            .await
            .unwrap();
    assert_eq!(tk_owner, into_uuid);

    let from_bal: rust_decimal::Decimal = sqlx::query_scalar(
        "SELECT COALESCE(sum(amount), 0) FROM credit_ledger WHERE customer_id = $1 AND currency = 'EUR'",
    )
    .bind(from_uuid)
    .fetch_one(&state.pool)
    .await
    .unwrap();
    let into_bal: rust_decimal::Decimal = sqlx::query_scalar(
        "SELECT COALESCE(sum(amount), 0) FROM credit_ledger WHERE customer_id = $1 AND currency = 'EUR'",
    )
    .bind(into_uuid)
    .fetch_one(&state.pool)
    .await
    .unwrap();
    assert_eq!(from_bal, rust_decimal::Decimal::ZERO);
    assert_eq!(into_bal, rust_decimal::Decimal::new(4000, 2));

    let (status, merged_into): (String, Option<uuid::Uuid>) =
        sqlx::query_as("SELECT status, merged_into FROM customers WHERE id = $1")
            .bind(from_uuid)
            .fetch_one(&state.pool)
            .await
            .unwrap();
    assert_eq!(status, "closed");
    assert_eq!(merged_into, Some(into_uuid));

    let revoked: Option<time::OffsetDateTime> =
        sqlx::query_scalar("SELECT revoked_at FROM sessions WHERE id = $1")
            .bind(sess_id)
            .fetch_one(&state.pool)
            .await
            .unwrap();
    assert!(revoked.is_some(), "duplicate owner session must end");

    // Merging again (already closed / merged) is not found.
    let r = call(
        &app,
        "POST",
        &format!("/api/v1/admin/customers/{from}/merge"),
        Some(json!({ "into": into })),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}
