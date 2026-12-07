//! Client mass pay: one gateway checkout covering several unpaid invoices
//! (WHMCS-style pay-many without merging).
use crate::common::*;
use axum::http::StatusCode;
use hmac::{digest::KeyInit, Hmac, Mac};
use serde_json::{json, Value};
use uuid::Uuid;

fn n(v: &Value) -> String {
    v.as_str()
        .unwrap_or_default()
        .parse::<rust_decimal::Decimal>()
        .map(|d| d.normalize().to_string())
        .unwrap_or_default()
}

async fn invoice(app: &axum::Router, admin: &Sess, cid: &str, amount: &str) -> Value {
    let r = call(
        app,
        "POST",
        "/api/v1/admin/invoices",
        Some(json!({
            "customer_id": cid,
            "currency": "EUR",
            "finalize": true,
            "items": [{"description": "Line", "quantity": "1", "unit_price": amount, "tax_rate": "0"}]
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    r.body["invoice"].clone()
}

async fn enable_gateway(pool: &sqlx::PgPool, engine: &str) {
    // Fresh DBs drop builtin gateway placeholders (0371); re-enable for this suite.
    sqlx::query(
        "INSERT INTO installed_addons (id, kind, engine, version, enabled, source, manifest_hash)
         VALUES ($1, 'gateway', $2, '1.0.0', TRUE, 'builtin', 'builtin')
         ON CONFLICT (id) DO UPDATE SET enabled = TRUE, engine = EXCLUDED.engine",
    )
    .bind(format!("gateway-{engine}"))
    .bind(engine)
    .execute(pool)
    .await
    .unwrap();
}

#[tokio::test]
async fn pay_many_checkout_totals_balances_and_settles_all() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let alice = sess(&app, &st, "customer").await;
    let cid = call(&app, "GET", "/api/v1/client/profile", None, &alice.h())
        .await
        .body["id"]
        .as_str()
        .unwrap()
        .to_string();
    let a = invoice(&app, &admin, &cid, "10.00").await;
    let b = invoice(&app, &admin, &cid, "2.50").await;
    let (ida, idb) = (
        a["id"].as_str().unwrap().to_string(),
        b["id"].as_str().unwrap().to_string(),
    );
    let mut ids = [ida.clone(), idb.clone()];
    ids.sort();

    enable_gateway(&st.pool, "stripe").await;
    enable_gateway(&st.pool, "manual").await;
    std::env::set_var("PELTY_TEST_STRIPE_SK", "sk_test_paymany");
    std::env::set_var("PELTY_TEST_STRIPE_WHSEC", "whsec_paymany");
    pelty_database::raw_execute(
        &st.pool,
        r#"INSERT INTO payment_gateways (id, enabled, secret_refs) VALUES ('stripe', TRUE,
        '{"secret_key":"PELTY_TEST_STRIPE_SK","webhook_secret":"PELTY_TEST_STRIPE_WHSEC"}')
        ON CONFLICT (id) DO UPDATE SET enabled = TRUE, secret_refs = EXCLUDED.secret_refs"#,
    )
    .await
    .unwrap();
    pelty_database::raw_execute(
        &st.pool,
        r#"INSERT INTO payment_gateways (id, enabled, config) VALUES ('manual', TRUE, '{"instructions":"IBAN TEST"}')
        ON CONFLICT (id) DO UPDATE SET enabled = TRUE, config = EXCLUDED.config"#,
    )
    .await
    .unwrap();

    let q = ids.join(",");
    let r = call(
        &app,
        "GET",
        &format!("/api/v1/client/invoices/pay-many/gateways?ids={q}"),
        None,
        &alice.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(n(&r.body["amount"]), "12.5");
    assert_eq!(r.body["currency"], "EUR");
    assert_eq!(r.body["count"], 2);
    assert_eq!(r.body["invoice_ids"].as_array().unwrap().len(), 2);
    assert_eq!(r.body["invoices"].as_array().unwrap().len(), 2);
    let items = r.body["items"].as_array().unwrap();
    assert!(
        items.iter().any(|g| g["id"] == "stripe") && items.iter().any(|g| g["id"] == "manual"),
        "{items:?}"
    );

    // One invoice alone / foreign ownership rejected.
    assert_eq!(
        call(
            &app,
            "GET",
            &format!("/api/v1/client/invoices/pay-many/gateways?ids={ida}"),
            None,
            &alice.h()
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let bob = sess(&app, &st, "customer").await;
    let other = invoice(
        &app,
        &admin,
        call(&app, "GET", "/api/v1/client/profile", None, &bob.h())
            .await
            .body["id"]
            .as_str()
            .unwrap(),
        "1.00",
    )
    .await;
    assert_eq!(
        call(
            &app,
            "GET",
            &format!(
                "/api/v1/client/invoices/pay-many/gateways?ids={ida},{}",
                other["id"].as_str().unwrap()
            ),
            None,
            &alice.h()
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );

    // Manual checkout session for both invoices (no network).
    let r = call(
        &app,
        "POST",
        "/api/v1/client/invoices/pay-many",
        Some(json!({"invoice_ids": ids, "gateway": "manual"})),
        &alice.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["init"]["type"], "instructions");
    assert_eq!(r.body["invoice_ids"].as_array().unwrap().len(), 2);
    let payment_id = r.body["payment_id"].as_str().unwrap().to_string();
    let targets =
        pelty_database::invoices::payment_target_ids(&st.pool, payment_id.parse().unwrap())
            .await
            .unwrap();
    assert_eq!(targets.len(), 2);

    // Still unpaid after manual instructions-only start.
    for id in &ids {
        let inv = pelty_database::invoices::get(&st.pool, id.parse().unwrap())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(inv.status, "unpaid", "{id}");
    }

    // Stripe webhook path settles every target.
    let inv_a = pelty_database::invoices::get(&st.pool, ida.parse().unwrap())
        .await
        .unwrap()
        .unwrap();
    let inv_b = pelty_database::invoices::get(&st.pool, idb.parse().unwrap())
        .await
        .unwrap()
        .unwrap();
    let mut invs = vec![inv_a, inv_b];
    invs.sort_by_key(|i| i.id);
    let pay = pelty_database::invoices::create_pending_multi(
        &st.pool,
        &invs,
        "stripe",
        None,
        &format!("checkout-many:{}:stripe:12.5", ids.join(",")),
    )
    .await
    .unwrap();
    assert_eq!(n(&json!(pay.amount.to_string())), "12.5");
    let cs = format!("cs_{}", Uuid::new_v4().simple());
    pelty_database::invoices::set_provider_ref(&st.pool, pay.id, &cs)
        .await
        .unwrap();

    let sign = |t: i64, body: &str| {
        let mut m = Hmac::<sha2::Sha256>::new_from_slice(b"whsec_paymany").unwrap();
        m.update(format!("{t}.{body}").as_bytes());
        format!("t={t},v1={}", hex::encode(m.finalize().into_bytes()))
    };
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    let evt = format!("evt_{}", Uuid::new_v4().simple());
    let body =
        json!({"id": evt, "type": "checkout.session.completed", "data": {"object": {"id": cs}}})
            .to_string();
    let req = axum::http::Request::post("/api/v1/webhooks/stripe")
        .header("stripe-signature", sign(now, &body))
        .header("content-type", "application/json")
        .body(axum::body::Body::from(body))
        .unwrap();
    let res = tower::ServiceExt::oneshot(app.clone(), req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    for id in &ids {
        let inv = pelty_database::invoices::get(&st.pool, id.parse().unwrap())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(inv.status, "paid", "{id}");
        assert_eq!(inv.amount_paid, inv.total, "{id}");
    }
    let applied = pelty_database::invoices::apply_by_ref(&st.pool, "stripe", &cs)
        .await
        .unwrap()
        .unwrap();
    assert!(applied.duplicate, "replay must no-op");
    assert!(applied.paid_invoice_ids.is_empty());

    // Direct apply returns every newly paid id.
    let c = invoice(&app, &admin, &cid, "3.00").await;
    let d = invoice(&app, &admin, &cid, "4.00").await;
    let mut pair = [
        c["id"].as_str().unwrap().to_string(),
        d["id"].as_str().unwrap().to_string(),
    ];
    pair.sort();
    let mut invs = Vec::new();
    for id in &pair {
        invs.push(
            pelty_database::invoices::get(&st.pool, id.parse().unwrap())
                .await
                .unwrap()
                .unwrap(),
        );
    }
    let pay2 = pelty_database::invoices::create_pending_multi(
        &st.pool,
        &invs,
        "stripe",
        None,
        &format!("checkout-many:{}:stripe:7", pair.join(",")),
    )
    .await
    .unwrap();
    let cs2 = format!("cs_{}", Uuid::new_v4().simple());
    pelty_database::invoices::set_provider_ref(&st.pool, pay2.id, &cs2)
        .await
        .unwrap();
    let applied = pelty_database::invoices::apply_by_ref(&st.pool, "stripe", &cs2)
        .await
        .unwrap()
        .unwrap();
    assert!(!applied.duplicate);
    assert!(applied.invoice_paid);
    assert_eq!(applied.paid_invoice_ids.len(), 2);
}
