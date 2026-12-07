//! Client/admin bulk domain renew (WHMCS-parity): multi-select → renewal
//! invoices via existing create_renewal, including premium renew pricing.
use crate::common;
use axum::http::StatusCode;
use common::*;
use rust_decimal::Decimal;
use serde_json::json;
use std::str::FromStr;

fn d(s: &str) -> Decimal {
    Decimal::from_str(s).unwrap()
}

async fn seed_active_domain(
    pool: &sqlx::PgPool,
    customer_id: uuid::Uuid,
    name: &str,
    tld: &str,
    premium_renew: Option<Decimal>,
) -> uuid::Uuid {
    let id = uuid::Uuid::new_v4();
    sqlx::query(
        "INSERT INTO domains (id, customer_id, name, tld, kind, status, registrar, years, expires_on,
                              premium, premium_renew_price, contact)
         VALUES ($1,$2,$3,$4,'register','active','mock',1, CURRENT_DATE + 40, $5, $6, '{}'::jsonb)",
    )
    .bind(id)
    .bind(customer_id)
    .bind(name)
    .bind(tld)
    .bind(premium_renew.is_some())
    .bind(premium_renew)
    .execute(pool)
    .await
    .unwrap();
    id
}

#[tokio::test]
async fn bulk_renew_client_and_admin_respects_premium() {
    let (app, state) = app().await;
    let admin = sess(&app, &state, "admin").await;
    let cust = sess(&app, &state, "customer").await;
    let uid: uuid::Uuid = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(&cust.email)
        .fetch_one(&state.pool)
        .await
        .unwrap();
    let cid = pelty_database::customers::id_for_user(&state.pool, uid)
        .await
        .unwrap();
    let tld = format!("b{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
    let tag = &uuid::Uuid::new_v4().simple().to_string()[..6];

    // Seed TLD pricing without calling the registrar-gated admin upsert.
    for cur in ["EUR", "USD", "RON"] {
        sqlx::query(
            "INSERT INTO tld_pricing (tld, currency, register_price, renew_price, transfer_price,
             min_years, max_years, registrar, active, grace_days, grace_fee, redemption_days,
             redemption_fee, id_protection_price, dns_management_price, epp_required)
             VALUES ($1,$2,10,12,8,1,5,'mock',true,30,0,30,0,0,0,true)
             ON CONFLICT (tld, currency) DO UPDATE SET renew_price = EXCLUDED.renew_price",
        )
        .bind(&tld)
        .bind(cur)
        .execute(&state.pool)
        .await
        .unwrap();
    }

    let premium_id = seed_active_domain(
        &state.pool,
        cid,
        &format!("premium{tag}.{tld}"),
        &tld,
        Some(d("33.00")),
    )
    .await;
    let standard_id =
        seed_active_domain(&state.pool, cid, &format!("plain{tag}.{tld}"), &tld, None).await;

    // Client bulk renew: one invoice per domain; premium uses stored renew price.
    let r = call(
        &app,
        "POST",
        "/api/v1/client/domains/bulk",
        Some(json!({"ids": [premium_id, standard_id], "action": "renew", "years": 1})),
        &cust.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["ok"], 2, "{:?}", r.body);
    assert_eq!(r.body["failed"], 0, "{:?}", r.body);
    let results = r.body["results"].as_array().unwrap();
    let prem_row = results
        .iter()
        .find(|x| x["id"] == premium_id.to_string())
        .expect("premium result");
    let std_row = results
        .iter()
        .find(|x| x["id"] == standard_id.to_string())
        .expect("standard result");
    assert_eq!(prem_row["ok"], true);
    assert_eq!(prem_row["result"]["premium"], true);
    assert_eq!(std_row["result"]["premium"], false);

    let prem_inv =
        uuid::Uuid::parse_str(prem_row["result"]["invoice_id"].as_str().unwrap()).unwrap();
    let std_inv = uuid::Uuid::parse_str(std_row["result"]["invoice_id"].as_str().unwrap()).unwrap();
    let prem_items = pelty_database::invoices::items(&state.pool, prem_inv)
        .await
        .unwrap();
    let std_items = pelty_database::invoices::items(&state.pool, std_inv)
        .await
        .unwrap();
    assert_eq!(prem_items[0].unit_price, d("33.00"), "{prem_items:?}");
    assert_eq!(std_items[0].unit_price, d("12.00"), "{std_items:?}");

    // Idempotent per term: second bulk renew reports failures.
    let r = call(
        &app,
        "POST",
        "/api/v1/client/domains/bulk",
        Some(json!({"ids": [premium_id], "action": "renew"})),
        &cust.h(),
    )
    .await;
    assert_eq!(r.body["failed"], 1, "{:?}", r.body);
    assert_eq!(r.body["ok"], 0, "{:?}", r.body);

    // Admin bulk renew on a fresh domain with multi-year term.
    let other_id =
        seed_active_domain(&state.pool, cid, &format!("admin{tag}.{tld}"), &tld, None).await;
    let r = call(
        &app,
        "POST",
        "/api/v1/admin/domains/bulk",
        Some(json!({"ids": [other_id], "action": "renew", "years": 2})),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["ok"], 1, "{:?}", r.body);
    assert_eq!(r.body["results"][0]["result"]["years"], 2);
    let inv = uuid::Uuid::parse_str(
        r.body["results"][0]["result"]["invoice_id"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    let items = pelty_database::invoices::items(&state.pool, inv)
        .await
        .unwrap();
    assert_eq!(items[0].quantity, d("2"));
    assert_eq!(items[0].unit_price, d("12.00"));

    // Non-owner cannot bulk renew someone else's domain.
    let stranger = sess(&app, &state, "customer").await;
    let r = call(
        &app,
        "POST",
        "/api/v1/client/domains/bulk",
        Some(json!({"ids": [other_id], "action": "renew"})),
        &stranger.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}
