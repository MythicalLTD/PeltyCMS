use crate::common;
use axum::http::StatusCode;
use common::*;
use serde_json::json;

/// Both tests touch the global `affiliates` settings key.
static AFFILIATE_SETTINGS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[tokio::test]
async fn referral_cookie_attributes_signup_and_paid_invoice_accrues_commission() {
    let _guard = AFFILIATE_SETTINGS.lock().await;
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let (pid, oid, ch) = seed_product(&app, &admin).await;
    let aff = sess(&app, &st, "customer").await;

    let none = call(&app, "GET", "/api/v1/client/affiliate", None, &aff.h()).await;
    assert_eq!(none.body["enrolled"], false);
    let en = call(&app, "POST", "/api/v1/client/affiliate", None, &aff.h()).await;
    assert_eq!(en.status, StatusCode::OK, "{:?}", en.body);
    let code = en.body["affiliate"]["code"].as_str().unwrap().to_string();
    let aff_id = en.body["affiliate"]["id"].as_str().unwrap().to_string();

    // Unknown code: redirect, no cookie.
    let bad = call(&app, "GET", "/api/v1/affiliates/r/nosuchcode1", None, &[]).await;
    assert_eq!(bad.status, StatusCode::SEE_OTHER);
    assert!(bad.cookies.iter().all(|c| !c.starts_with("pelty_ref=")));
    let t = call(
        &app,
        "GET",
        &format!("/api/v1/affiliates/r/{code}"),
        None,
        &[],
    )
    .await;
    assert_eq!(t.status, StatusCode::SEE_OTHER);
    let ck = t
        .cookies
        .iter()
        .find(|c| c.starts_with("pelty_ref="))
        .expect("ref cookie");
    assert!(ck.contains("HttpOnly"));
    let ck = ck.split(';').next().unwrap().to_string();

    // SPA landing endpoint.
    let tj = call(
        &app,
        "POST",
        "/api/v1/affiliates/track",
        Some(json!({"code": code})),
        &[],
    )
    .await;
    assert_eq!(tj.body["valid"], true);
    assert!(tj.cookies.iter().any(|c| c.starts_with("pelty_ref=")));
    let tb = call(
        &app,
        "POST",
        "/api/v1/affiliates/track",
        Some(json!({"code": "zzzzzzzzzz"})),
        &[],
    )
    .await;
    assert_eq!(tb.body["valid"], false);
    assert_eq!(en.body["link"], format!("/r/{code}"));
    let e = email();
    let reg = call(
        &app,
        "POST",
        "/api/v1/auth/register",
        Some(json!({"email": e, "password": "Very-Long-Pass-123", "display_name": "R"})),
        &[("cookie", ck.as_str())],
    )
    .await;
    assert_eq!(reg.status, StatusCode::CREATED, "{:?}", reg.body);
    let l = call(
        &app,
        "POST",
        "/api/v1/auth/login",
        Some(json!({"email": e, "password": "Very-Long-Pass-123"})),
        &[],
    )
    .await;
    let cookie = l
        .cookies
        .iter()
        .find(|c| c.starts_with("pelty_session="))
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();
    let csrf = l.body["csrf_token"].as_str().unwrap().to_string();
    let rh = [("cookie", cookie.as_str()), ("x-csrf-token", csrf.as_str())];

    // Referred user orders (10 + 5 setup = 15.00 EUR) and admin records payment.
    let o = call(&app, "POST", "/api/v1/client/orders",
        Some(json!({"currency": "EUR", "items": [{"product_id": pid, "cycle": "monthly", "config": {oid: ch[0]}}]})), &rh).await;
    assert_eq!(o.status, StatusCode::OK, "{:?}", o.body);
    let iid = o.body["invoice"]["id"].as_str().unwrap().to_string();
    let total = o.body["invoice"]["total"].as_str().unwrap().to_string();
    let p = call(
        &app,
        "POST",
        &format!("/api/v1/admin/invoices/{iid}/payments"),
        Some(json!({"amount": total, "idempotency_key": format!("aff-{iid}")})),
        &admin.h(),
    )
    .await;
    assert_eq!(p.status, StatusCode::OK, "{:?}", p.body);

    let d = call(&app, "GET", "/api/v1/client/affiliate", None, &aff.h()).await;
    assert_eq!(d.body["affiliate"]["referrals"], 1);
    let c = &d.body["commissions"][0];
    assert_eq!(c["invoice_id"], iid.as_str());
    // 10% default, exact decimals, rounded to the currency exponent.
    let expect = (total.parse::<rust_decimal::Decimal>().unwrap()
        / rust_decimal::Decimal::from(10))
    .round_dp(2);
    assert_eq!(
        c["amount"]
            .as_str()
            .unwrap()
            .parse::<rust_decimal::Decimal>()
            .unwrap(),
        expect
    );

    // Payout: over balance rejected, valid one accepted, then balance is spent.
    let over = call(
        &app,
        "POST",
        "/api/v1/client/affiliate/payouts",
        Some(json!({"currency": "EUR", "amount": "999"})),
        &aff.h(),
    )
    .await;
    assert_eq!(
        over.body["error"]["code"],
        "error.affiliate.insufficient_balance"
    );
    let ok = call(
        &app,
        "POST",
        "/api/v1/client/affiliate/payouts",
        Some(json!({"currency": "EUR", "amount": expect.to_string()})),
        &aff.h(),
    )
    .await;
    assert_eq!(ok.status, StatusCode::OK, "{:?}", ok.body);
    // Staff with affiliates.manage get an email job.
    let jobs: i64 = sqlx::query_scalar("SELECT count(*) FROM jobs WHERE kind = 'email.send' AND payload->>'template' = 'affiliate_payout_requested' AND payload->>'to' = $1")
        .bind(&admin.email).fetch_one(&st.pool).await.unwrap();
    assert_eq!(jobs, 1);
    let again = call(
        &app,
        "POST",
        "/api/v1/client/affiliate/payouts",
        Some(json!({"currency": "EUR", "amount": "0.01"})),
        &aff.h(),
    )
    .await;
    assert_eq!(again.status, StatusCode::UNPROCESSABLE_ENTITY);

    // Admin only.
    assert_eq!(
        call(&app, "GET", "/api/v1/admin/affiliates", None, &aff.h())
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    let pid_ = ok.body["id"].as_str().unwrap();
    // Approve, then mark paid (WHMCS-style two-step). Direct pay still works
    // for other payouts; this one goes through approved first.
    let ap = call(
        &app,
        "POST",
        &format!("/api/v1/admin/affiliates/payouts/{pid_}"),
        Some(json!({"status": "approved"})),
        &admin.h(),
    )
    .await;
    assert_eq!(ap.status, StatusCode::OK, "{:?}", ap.body);
    let listed = call(
        &app,
        "GET",
        "/api/v1/admin/affiliates/payouts",
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(listed.status, StatusCode::OK, "{:?}", listed.body);
    assert!(
        listed.body["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["id"] == pid_ && p["status"] == "approved"),
        "{:?}",
        listed.body
    );
    // Cannot re-approve.
    let bad_ap = call(
        &app,
        "POST",
        &format!("/api/v1/admin/affiliates/payouts/{pid_}"),
        Some(json!({"status": "approved"})),
        &admin.h(),
    )
    .await;
    assert_eq!(bad_ap.status, StatusCode::CONFLICT);
    assert_eq!(bad_ap.body["error"]["code"], "error.affiliate.payout_state");
    let pr = call(
        &app,
        "POST",
        &format!("/api/v1/admin/affiliates/payouts/{pid_}"),
        Some(json!({"status": "paid", "note": "SEPA"})),
        &admin.h(),
    )
    .await;
    assert_eq!(pr.status, StatusCode::OK, "{:?}", pr.body);
    let paid_mail: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM jobs WHERE kind = 'email.send' AND payload->>'template' = 'affiliate_payout_paid' AND payload->>'to' = $1",
    )
    .bind(&aff.email)
    .fetch_one(&st.pool)
    .await
    .unwrap();
    assert_eq!(paid_mail, 1);
    let twice = call(
        &app,
        "POST",
        &format!("/api/v1/admin/affiliates/payouts/{pid_}"),
        Some(json!({"status": "rejected"})),
        &admin.h(),
    )
    .await;
    assert_eq!(twice.status, StatusCode::CONFLICT);
    assert_eq!(
        twice.body["error"]["code"],
        "error.affiliate.payout_processed"
    );
    let up = call(
        &app,
        "PUT",
        &format!("/api/v1/admin/affiliates/{aff_id}"),
        Some(json!({"commission_percent": "12.5", "status": "active"})),
        &admin.h(),
    )
    .await;
    assert_eq!(up.status, StatusCode::OK, "{:?}", up.body);
}

#[tokio::test]
async fn minimum_payout_setting_blocks_small_requests() {
    let _guard = AFFILIATE_SETTINGS.lock().await;
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let (pid, oid, ch) = seed_product(&app, &admin).await;
    let aff = sess(&app, &st, "customer").await;

    let set = call(
        &app,
        "PUT",
        "/api/v1/admin/affiliates/settings",
        Some(json!({"min_payout": "10.00"})),
        &admin.h(),
    )
    .await;
    assert_eq!(set.status, StatusCode::OK, "{:?}", set.body);
    let get = call(
        &app,
        "GET",
        "/api/v1/admin/affiliates/settings",
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(get.body["min_payout"], "10.00");

    let en = call(&app, "POST", "/api/v1/client/affiliate", None, &aff.h()).await;
    assert_eq!(en.status, StatusCode::OK, "{:?}", en.body);
    assert_eq!(en.body["settings"]["min_payout"], "10.00");
    let code = en.body["affiliate"]["code"].as_str().unwrap().to_string();

    let t = call(
        &app,
        "GET",
        &format!("/api/v1/affiliates/r/{code}"),
        None,
        &[],
    )
    .await;
    let ck = t
        .cookies
        .iter()
        .find(|c| c.starts_with("pelty_ref="))
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();
    let e = email();
    let reg = call(
        &app,
        "POST",
        "/api/v1/auth/register",
        Some(json!({"email": e, "password": "Very-Long-Pass-123", "display_name": "R"})),
        &[("cookie", ck.as_str())],
    )
    .await;
    assert_eq!(reg.status, StatusCode::CREATED, "{:?}", reg.body);
    let l = call(
        &app,
        "POST",
        "/api/v1/auth/login",
        Some(json!({"email": e, "password": "Very-Long-Pass-123"})),
        &[],
    )
    .await;
    let cookie = l
        .cookies
        .iter()
        .find(|c| c.starts_with("pelty_session="))
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();
    let csrf = l.body["csrf_token"].as_str().unwrap().to_string();
    let rh = [("cookie", cookie.as_str()), ("x-csrf-token", csrf.as_str())];
    let o = call(
        &app,
        "POST",
        "/api/v1/client/orders",
        Some(json!({"currency": "EUR", "items": [{"product_id": pid, "cycle": "monthly", "config": {oid.clone(): ch[0]}}]})),
        &rh,
    )
    .await;
    assert_eq!(o.status, StatusCode::OK, "{:?}", o.body);
    let iid = o.body["invoice"]["id"].as_str().unwrap().to_string();
    let total = o.body["invoice"]["total"].as_str().unwrap().to_string();
    let p = call(
        &app,
        "POST",
        &format!("/api/v1/admin/invoices/{iid}/payments"),
        Some(json!({"amount": total, "idempotency_key": format!("aff-min-{iid}")})),
        &admin.h(),
    )
    .await;
    assert_eq!(p.status, StatusCode::OK, "{:?}", p.body);

    let d = call(&app, "GET", "/api/v1/client/affiliate", None, &aff.h()).await;
    let avail = d.body["balances"][0]["available"]
        .as_str()
        .unwrap()
        .parse::<rust_decimal::Decimal>()
        .unwrap();
    assert!(avail > rust_decimal::Decimal::ZERO);
    // Below the floor.
    let low = call(
        &app,
        "POST",
        "/api/v1/client/affiliate/payouts",
        Some(json!({"currency": "EUR", "amount": "1.00"})),
        &aff.h(),
    )
    .await;
    assert_eq!(low.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(low.body["error"]["code"], "error.affiliate.below_minimum");
    // At/above the floor when balance allows; seed_product yields ~1.50 at 10%,
    // so raise commission and accrue again if needed.
    if avail < rust_decimal::Decimal::new(10, 0) {
        let aff_id = en.body["affiliate"]["id"].as_str().unwrap();
        let up = call(
            &app,
            "PUT",
            &format!("/api/v1/admin/affiliates/{aff_id}"),
            Some(json!({"commission_percent": "100", "status": "active"})),
            &admin.h(),
        )
        .await;
        assert_eq!(up.status, StatusCode::OK, "{:?}", up.body);
        let e2 = email();
        let reg2 = call(
            &app,
            "POST",
            "/api/v1/auth/register",
            Some(json!({"email": e2, "password": "Very-Long-Pass-123", "display_name": "R2"})),
            &[("cookie", ck.as_str())],
        )
        .await;
        assert_eq!(reg2.status, StatusCode::CREATED, "{:?}", reg2.body);
        let l2 = call(
            &app,
            "POST",
            "/api/v1/auth/login",
            Some(json!({"email": e2, "password": "Very-Long-Pass-123"})),
            &[],
        )
        .await;
        let cookie2 = l2
            .cookies
            .iter()
            .find(|c| c.starts_with("pelty_session="))
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_string();
        let csrf2 = l2.body["csrf_token"].as_str().unwrap().to_string();
        let rh2 = [
            ("cookie", cookie2.as_str()),
            ("x-csrf-token", csrf2.as_str()),
        ];
        let o2 = call(
            &app,
            "POST",
            "/api/v1/client/orders",
            Some(json!({"currency": "EUR", "items": [{"product_id": pid, "cycle": "monthly", "config": {oid: ch[0]}}]})),
            &rh2,
        )
        .await;
        assert_eq!(o2.status, StatusCode::OK, "{:?}", o2.body);
        let iid2 = o2.body["invoice"]["id"].as_str().unwrap().to_string();
        let total2 = o2.body["invoice"]["total"].as_str().unwrap().to_string();
        let p2 = call(
            &app,
            "POST",
            &format!("/api/v1/admin/invoices/{iid2}/payments"),
            Some(json!({"amount": total2, "idempotency_key": format!("aff-min2-{iid2}")})),
            &admin.h(),
        )
        .await;
        assert_eq!(p2.status, StatusCode::OK, "{:?}", p2.body);
    }
    let ok = call(
        &app,
        "POST",
        "/api/v1/client/affiliate/payouts",
        Some(json!({"currency": "EUR", "amount": "10.00"})),
        &aff.h(),
    )
    .await;
    assert_eq!(ok.status, StatusCode::OK, "{:?}", ok.body);

    // Reset so other tests in the same DB aren't surprised (min stays 10
    // otherwise for the process lifetime of this suite's pool).
    let reset = call(
        &app,
        "PUT",
        "/api/v1/admin/affiliates/settings",
        Some(json!({"min_payout": "0", "pay_to_credit": false})),
        &admin.h(),
    )
    .await;
    assert_eq!(reset.status, StatusCode::OK, "{:?}", reset.body);
}

#[tokio::test]
async fn pay_to_credit_on_paid_and_reject_mails_affiliate() {
    let _guard = AFFILIATE_SETTINGS.lock().await;
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let (pid, oid, ch) = seed_product(&app, &admin).await;
    let aff = sess(&app, &st, "customer").await;

    let set = call(
        &app,
        "PUT",
        "/api/v1/admin/affiliates/settings",
        Some(json!({"min_payout": "0", "pay_to_credit": true})),
        &admin.h(),
    )
    .await;
    assert_eq!(set.status, StatusCode::OK, "{:?}", set.body);

    call(&app, "POST", "/api/v1/client/affiliate", None, &aff.h()).await;
    let code = call(&app, "GET", "/api/v1/client/affiliate", None, &aff.h())
        .await
        .body["affiliate"]["code"]
        .as_str()
        .unwrap()
        .to_string();
    let t = call(
        &app,
        "GET",
        &format!("/api/v1/affiliates/r/{code}"),
        None,
        &[],
    )
    .await;
    let ck = t
        .cookies
        .iter()
        .find(|c| c.starts_with("pelty_ref="))
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();
    let e = email();
    let reg = call(
        &app,
        "POST",
        "/api/v1/auth/register",
        Some(json!({"email": e, "password": "Very-Long-Pass-123", "display_name": "R"})),
        &[("cookie", ck.as_str())],
    )
    .await;
    assert_eq!(reg.status, StatusCode::CREATED, "{:?}", reg.body);
    let l = call(
        &app,
        "POST",
        "/api/v1/auth/login",
        Some(json!({"email": e, "password": "Very-Long-Pass-123"})),
        &[],
    )
    .await;
    let cookie = l
        .cookies
        .iter()
        .find(|c| c.starts_with("pelty_session="))
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();
    let csrf = l.body["csrf_token"].as_str().unwrap().to_string();
    let rh = [("cookie", cookie.as_str()), ("x-csrf-token", csrf.as_str())];
    let o = call(
        &app,
        "POST",
        "/api/v1/client/orders",
        Some(json!({"currency": "EUR", "items": [{"product_id": pid, "cycle": "monthly", "config": {oid: ch[0]}}]})),
        &rh,
    )
    .await;
    let iid = o.body["invoice"]["id"].as_str().unwrap().to_string();
    let total = o.body["invoice"]["total"].as_str().unwrap().to_string();
    call(
        &app,
        "POST",
        &format!("/api/v1/admin/invoices/{iid}/payments"),
        Some(json!({"amount": total, "idempotency_key": format!("aff-cred-{iid}")})),
        &admin.h(),
    )
    .await;

    let bal_before = call(
        &app,
        "GET",
        "/api/v1/client/credit",
        None,
        &aff.h(),
    )
    .await;
    let eur_before = bal_before.body["balances"]
        .as_array()
        .and_then(|a| a.iter().find(|b| b["currency"] == "EUR"))
        .and_then(|b| b["amount"].as_str())
        .unwrap_or("0")
        .to_string();

    let req = call(
        &app,
        "POST",
        "/api/v1/client/affiliate/payouts",
        Some(json!({"currency": "EUR", "amount": "1.50"})),
        &aff.h(),
    )
    .await;
    assert_eq!(req.status, StatusCode::OK, "{:?}", req.body);
    let po_id = req.body["id"].as_str().unwrap();

    let paid = call(
        &app,
        "POST",
        &format!("/api/v1/admin/affiliates/payouts/{po_id}"),
        Some(json!({"status": "paid"})),
        &admin.h(),
    )
    .await;
    assert_eq!(paid.status, StatusCode::OK, "{:?}", paid.body);

    let bal_after = call(
        &app,
        "GET",
        "/api/v1/client/credit",
        None,
        &aff.h(),
    )
    .await;
    let eur_after = bal_after.body["balances"]
        .as_array()
        .and_then(|a| a.iter().find(|b| b["currency"] == "EUR"))
        .and_then(|b| b["amount"].as_str())
        .unwrap_or("0")
        .parse::<rust_decimal::Decimal>()
        .unwrap();
    let before = eur_before.parse::<rust_decimal::Decimal>().unwrap();
    assert_eq!(eur_after - before, rust_decimal::Decimal::new(150, 2));

    call(
        &app,
        "PUT",
        "/api/v1/admin/affiliates/settings",
        Some(json!({"min_payout": "0", "pay_to_credit": false})),
        &admin.h(),
    )
    .await;
}

#[tokio::test]
async fn reject_payout_mails_affiliate() {
    let _guard = AFFILIATE_SETTINGS.lock().await;
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let (pid, oid, ch) = seed_product(&app, &admin).await;
    let aff = sess(&app, &st, "customer").await;
    call(&app, "POST", "/api/v1/client/affiliate", None, &aff.h()).await;
    let code = call(&app, "GET", "/api/v1/client/affiliate", None, &aff.h())
        .await
        .body["affiliate"]["code"]
        .as_str()
        .unwrap()
        .to_string();
    let ck = call(
        &app,
        "GET",
        &format!("/api/v1/affiliates/r/{code}"),
        None,
        &[],
    )
    .await
    .cookies
    .iter()
    .find(|c| c.starts_with("pelty_ref="))
    .unwrap()
    .split(';')
    .next()
    .unwrap()
    .to_string();
    let e = email();
    call(
        &app,
        "POST",
        "/api/v1/auth/register",
        Some(json!({"email": e, "password": "Very-Long-Pass-123", "display_name": "R"})),
        &[("cookie", ck.as_str())],
    )
    .await;
    let l = call(
        &app,
        "POST",
        "/api/v1/auth/login",
        Some(json!({"email": e, "password": "Very-Long-Pass-123"})),
        &[],
    )
    .await;
    let cookie = l
        .cookies
        .iter()
        .find(|c| c.starts_with("pelty_session="))
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();
    let csrf = l.body["csrf_token"].as_str().unwrap().to_string();
    let rh = [("cookie", cookie.as_str()), ("x-csrf-token", csrf.as_str())];
    let o = call(
        &app,
        "POST",
        "/api/v1/client/orders",
        Some(json!({"currency": "EUR", "items": [{"product_id": pid, "cycle": "monthly", "config": {oid: ch[0]}}]})),
        &rh,
    )
    .await;
    let iid = o.body["invoice"]["id"].as_str().unwrap();
    let total = o.body["invoice"]["total"].as_str().unwrap();
    call(
        &app,
        "POST",
        &format!("/api/v1/admin/invoices/{iid}/payments"),
        Some(json!({"amount": total, "idempotency_key": format!("aff-rej-{iid}")})),
        &admin.h(),
    )
    .await;
    let req = call(
        &app,
        "POST",
        "/api/v1/client/affiliate/payouts",
        Some(json!({"currency": "EUR", "amount": "1.50"})),
        &aff.h(),
    )
    .await;
    assert_eq!(req.status, StatusCode::OK, "{:?}", req.body);
    let po = req.body["id"].as_str().unwrap();
    let rej = call(
        &app,
        "POST",
        &format!("/api/v1/admin/affiliates/payouts/{po}"),
        Some(json!({"status": "rejected", "note": "nope"})),
        &admin.h(),
    )
    .await;
    assert_eq!(rej.status, StatusCode::OK, "{:?}", rej.body);
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM jobs WHERE kind = 'email.send' AND payload->>'template' = 'affiliate_payout_rejected' AND payload->>'to' = $1",
    )
    .bind(&aff.email)
    .fetch_one(&st.pool)
    .await
    .unwrap();
    assert_eq!(n, 1);
}
