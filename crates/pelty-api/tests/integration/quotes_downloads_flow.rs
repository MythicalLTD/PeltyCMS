use crate::common;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use common::*;
use serde_json::json;
use tower::ServiceExt;

async fn cust_id(app: &axum::Router, s: &Sess) -> String {
    let p = call(app, "GET", "/api/v1/client/profile", None, &s.h()).await;
    assert_eq!(p.status, StatusCode::OK, "{:?}", p.body);
    p.body["id"].as_str().expect("customer id").to_string()
}

#[tokio::test]
async fn quote_send_accept_creates_invoice_once() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let alice = sess(&app, &st, "customer").await;
    let bob = sess(&app, &st, "customer").await;
    let cid = cust_id(&app, &alice).await;
    let _ = cust_id(&app, &bob).await;
    let body = json!({"customer_id": cid, "currency": "eur", "subject": "Dedicated setup", "valid_until": "2099-01-01",
        "items": [{"description": "Server", "quantity": "2", "unit_price": "49.995", "tax_rate": "19"}, {"description": "Setup", "quantity": "1", "unit_price": "10"}]});
    assert_eq!(
        call(
            &app,
            "POST",
            "/api/v1/admin/quotes",
            Some(body.clone()),
            &alice.h()
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );
    let q = call(&app, "POST", "/api/v1/admin/quotes", Some(body), &admin.h()).await;
    assert_eq!(q.status, StatusCode::OK, "{:?}", q.body);
    let qid = q.body["id"].as_str().unwrap().to_string();
    assert!(q.body["number"].as_str().unwrap().starts_with("Q-"));
    // 2 × 49.995 = 99.99; tax 19% = 19.00 (rounded); + 10 = 128.99
    assert_eq!(q.body["subtotal"], "109.99");
    assert_eq!(
        q.body["total"]
            .as_str()
            .unwrap()
            .parse::<rust_decimal::Decimal>()
            .unwrap(),
        "128.99".parse().unwrap()
    );

    // Drafts are invisible to the customer.
    assert_eq!(
        call(
            &app,
            "GET",
            &format!("/api/v1/client/quotes/{qid}"),
            None,
            &alice.h()
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(
            &app,
            "POST",
            &format!("/api/v1/admin/quotes/{qid}/send"),
            None,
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
            &format!("/api/v1/admin/quotes/{qid}/send"),
            None,
            &admin.h()
        )
        .await
        .status,
        StatusCode::CONFLICT
    );
    let jobs: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM jobs WHERE kind = 'email.send' AND payload->>'template' = 'quote_sent' AND payload->>'to' = $1",
    )
    .bind(&alice.email)
    .fetch_one(&st.pool)
    .await
    .unwrap();
    assert_eq!(jobs, 1, "one quote email queued");
    // Quote PDF: owner and staff get a real PDF; other customers 404.
    for (uri, h, want) in [
        (
            format!("/api/v1/client/quotes/{qid}/pdf"),
            alice.h(),
            StatusCode::OK,
        ),
        (
            format!("/api/v1/admin/quotes/{qid}/pdf"),
            admin.h(),
            StatusCode::OK,
        ),
        (
            format!("/api/v1/client/quotes/{qid}/pdf"),
            bob.h(),
            StatusCode::NOT_FOUND,
        ),
    ] {
        let mut b = Request::builder().uri(&uri);
        for (k, v) in &h {
            b = b.header(*k, *v);
        }
        let res = app
            .clone()
            .oneshot(b.body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(res.status(), want, "{uri}");
        if want == StatusCode::OK {
            assert_eq!(res.headers()["content-type"], "application/pdf");
            let bytes = http_body_util::BodyExt::collect(res.into_body())
                .await
                .unwrap()
                .to_bytes();
            assert!(bytes.starts_with(b"%PDF-"));
        }
    }
    let l = call(&app, "GET", "/api/v1/client/quotes", None, &alice.h()).await;
    assert_eq!(l.body["total"], 1);
    // Other customers can't see or accept it.
    assert_eq!(
        call(
            &app,
            "GET",
            &format!("/api/v1/client/quotes/{qid}"),
            None,
            &bob.h()
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(
            &app,
            "POST",
            &format!("/api/v1/client/quotes/{qid}/accept"),
            None,
            &bob.h()
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );

    let a = call(
        &app,
        "POST",
        &format!("/api/v1/client/quotes/{qid}/accept"),
        None,
        &alice.h(),
    )
    .await;
    assert_eq!(a.status, StatusCode::OK, "{:?}", a.body);
    let iid = a.body["invoice_id"].as_str().unwrap().to_string();
    let oid = a.body["order_id"].as_str().unwrap().to_string();
    let inv = call(
        &app,
        "GET",
        &format!("/api/v1/client/invoices/{iid}"),
        None,
        &alice.h(),
    )
    .await;
    assert_eq!(inv.status, StatusCode::OK, "{:?}", inv.body);
    assert_eq!(inv.body["invoice"]["order_id"], oid);
    let order = call(
        &app,
        "GET",
        &format!("/api/v1/client/orders/{oid}"),
        None,
        &alice.h(),
    )
    .await;
    assert_eq!(order.status, StatusCode::OK, "{:?}", order.body);
    assert_eq!(order.body["order"]["quote_id"], qid);
    assert_eq!(order.body["order"]["invoice_id"], iid);
    assert_eq!(order.body["order"]["status"], "active");
    let qget = call(
        &app,
        "GET",
        &format!("/api/v1/admin/quotes/{qid}"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(qget.body["order_id"], oid);
    let stats = call(
        &app,
        "GET",
        "/api/v1/admin/quotes/conversion",
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(stats.status, StatusCode::OK, "{:?}", stats.body);
    assert!(stats.body["accepted"].as_i64().unwrap() >= 1);
    assert!(stats.body["with_order"].as_i64().unwrap() >= 1);
    assert!(
        stats.body["conversion_rate"]
            .as_str()
            .unwrap()
            .parse::<f64>()
            .unwrap()
            > 0.0
    );
    assert_eq!(
        call(
            &app,
            "GET",
            "/api/v1/admin/quotes/conversion",
            None,
            &alice.h()
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(
            &app,
            "POST",
            &format!("/api/v1/client/quotes/{qid}/accept"),
            None,
            &alice.h()
        )
        .await
        .status,
        StatusCode::CONFLICT
    );
    assert_eq!(
        call(
            &app,
            "POST",
            &format!("/api/v1/client/quotes/{qid}/decline"),
            None,
            &alice.h()
        )
        .await
        .status,
        StatusCode::CONFLICT
    );
    // Sent/accepted quotes can't be edited or deleted.
    assert_eq!(
        call(
            &app,
            "DELETE",
            &format!("/api/v1/admin/quotes/{qid}"),
            None,
            &admin.h()
        )
        .await
        .status,
        StatusCode::CONFLICT
    );

    // Expired quote can't be accepted.
    let e = call(&app, "POST", "/api/v1/admin/quotes", Some(json!({"customer_id": cid, "currency": "EUR", "subject": "Old", "valid_until": "2000-01-01",
        "items": [{"description": "X", "quantity": "1", "unit_price": "1"}]})), &admin.h()).await;
    let eid = e.body["id"].as_str().unwrap().to_string();
    call(
        &app,
        "POST",
        &format!("/api/v1/admin/quotes/{eid}/send"),
        None,
        &admin.h(),
    )
    .await;
    let ex = call(
        &app,
        "POST",
        &format!("/api/v1/client/quotes/{eid}/accept"),
        None,
        &alice.h(),
    )
    .await;
    assert_eq!(ex.body["error"]["code"], "error.quote.expired");
    assert_eq!(
        call(
            &app,
            "POST",
            &format!("/api/v1/client/quotes/{eid}/decline"),
            None,
            &alice.h()
        )
        .await
        .status,
        StatusCode::OK
    );
}

#[tokio::test]
async fn admin_duplicate_and_force_accept() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let alice = sess(&app, &st, "customer").await;
    let cid = cust_id(&app, &alice).await;
    let body = json!({"customer_id": cid, "currency": "EUR", "subject": "Clone me", "valid_until": "2099-01-01",
        "items": [{"description": "Line", "quantity": "1", "unit_price": "25.00"}]});
    let q = call(&app, "POST", "/api/v1/admin/quotes", Some(body), &admin.h()).await;
    let qid = q.body["id"].as_str().unwrap().to_string();
    call(
        &app,
        "POST",
        &format!("/api/v1/admin/quotes/{qid}/send"),
        None,
        &admin.h(),
    )
    .await;
    let dup = call(
        &app,
        "POST",
        &format!("/api/v1/admin/quotes/{qid}/duplicate"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(dup.status, StatusCode::OK, "{:?}", dup.body);
    assert_ne!(dup.body["id"].as_str().unwrap(), qid);
    assert_eq!(dup.body["status"], "draft");
    assert_eq!(dup.body["subject"], "Clone me");
    assert_eq!(dup.body["total"], "25.00");
    assert_eq!(
        call(
            &app,
            "POST",
            &format!("/api/v1/admin/quotes/{qid}/accept"),
            None,
            &alice.h()
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );
    let a = call(
        &app,
        "POST",
        &format!("/api/v1/admin/quotes/{qid}/accept"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(a.status, StatusCode::OK, "{:?}", a.body);
    let iid = a.body["invoice_id"].as_str().unwrap();
    assert_eq!(
        call(
            &app,
            "GET",
            &format!("/api/v1/admin/invoices/{iid}"),
            None,
            &admin.h(),
        )
        .await
        .status,
        StatusCode::OK
    );
    assert_eq!(
        call(
            &app,
            "POST",
            &format!("/api/v1/admin/quotes/{qid}/accept"),
            None,
            &admin.h()
        )
        .await
        .status,
        StatusCode::CONFLICT
    );

    // Staff can accept past valid_until; clients still cannot.
    let old = call(
        &app,
        "POST",
        "/api/v1/admin/quotes",
        Some(json!({"customer_id": cid, "currency": "EUR", "subject": "Expired", "valid_until": "2000-01-01",
            "items": [{"description": "X", "quantity": "1", "unit_price": "5"}]})),
        &admin.h(),
    )
    .await;
    let oid = old.body["id"].as_str().unwrap().to_string();
    call(
        &app,
        "POST",
        &format!("/api/v1/admin/quotes/{oid}/send"),
        None,
        &admin.h(),
    )
    .await;
    let staff = call(
        &app,
        "POST",
        &format!("/api/v1/admin/quotes/{oid}/accept"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(staff.status, StatusCode::OK, "{:?}", staff.body);
    assert!(staff.body["invoice_id"].as_str().is_some());
}

async fn upload(
    app: &axum::Router,
    admin: &Sess,
    q: &str,
    data: &[u8],
) -> (StatusCode, serde_json::Value) {
    let req = Request::builder()
        .method("POST")
        .uri(format!("/api/v1/admin/downloads?{q}"))
        .header("cookie", &admin.cookie)
        .header("x-csrf-token", &admin.csrf)
        .header("content-type", "application/octet-stream")
        .body(Body::from(data.to_vec()))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let st = res.status();
    let b = http_body_util::BodyExt::collect(res.into_body())
        .await
        .unwrap()
        .to_bytes();
    (
        st,
        serde_json::from_slice(&b).unwrap_or(serde_json::Value::Null),
    )
}

#[tokio::test]
async fn downloads_are_gated_by_active_service() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let (pid, oid, ch) = seed_product(&app, &admin).await;
    let alice = sess(&app, &st, "customer").await;
    let bob = sess(&app, &st, "customer").await;
    let acid = cust_id(&app, &alice).await;
    let _ = cust_id(&app, &bob).await;

    let (s, _) = upload(
        &app,
        &admin,
        "title=Bad&filename=x.exe",
        b"MZ\x90\x00\x03\x00",
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    let (s, b) = upload(
        &app,
        &admin,
        &format!("title=Agent&filename=../../agent.zip&products={pid}"),
        b"PK\x03\x04zipdata",
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b:?}");
    let gated = b["id"].as_str().unwrap().to_string();
    let (s, b) = upload(&app, &admin, "title=Readme&filename=readme.txt", b"hello").await;
    assert_eq!(s, StatusCode::OK);
    let public = b["id"].as_str().unwrap().to_string();

    let lb = call(&app, "GET", "/api/v1/client/downloads", None, &bob.h()).await;
    let ids: Vec<&str> = lb.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|d| d["id"].as_str())
        .collect();
    assert!(ids.contains(&public.as_str()) && !ids.contains(&gated.as_str()));
    assert_eq!(
        call(
            &app,
            "GET",
            &format!("/api/v1/client/downloads/{gated}"),
            None,
            &bob.h()
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );

    // Alice orders the product and gets an active service.
    let o = call(&app, "POST", "/api/v1/client/orders",
        Some(json!({"currency": "EUR", "items": [{"product_id": pid, "cycle": "monthly", "config": {oid: ch[0]}}]})), &alice.h()).await;
    assert_eq!(o.status, StatusCode::OK, "{:?}", o.body);
    assert_eq!(
        call(
            &app,
            "GET",
            &format!("/api/v1/client/downloads/{gated}"),
            None,
            &alice.h()
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );
    let order_id = o.body["order"]["id"].as_str().unwrap();
    call(
        &app,
        "POST",
        &format!("/api/v1/admin/orders/{order_id}/approve"),
        None,
        &admin.h(),
    )
    .await;
    sqlx::query("UPDATE services SET status = 'active' WHERE customer_id = $1::uuid")
        .bind(&acid)
        .execute(&st.pool)
        .await
        .unwrap();
    let la = call(&app, "GET", "/api/v1/client/downloads", None, &alice.h()).await;
    let d = la.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["id"] == gated.as_str())
        .expect("listed")
        .clone();
    assert_eq!(d["filename"], "agent.zip", "path components stripped");
    let req = Request::builder()
        .uri(format!("/api/v1/client/downloads/{gated}"))
        .header("cookie", &alice.cookie)
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(res.headers()["x-content-type-options"], "nosniff");
    assert!(res.headers()["content-disposition"]
        .to_str()
        .unwrap()
        .starts_with("attachment"));

    assert_eq!(
        call(
            &app,
            "DELETE",
            &format!("/api/v1/admin/downloads/{gated}"),
            None,
            &alice.h()
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(
            &app,
            "DELETE",
            &format!("/api/v1/admin/downloads/{gated}"),
            None,
            &admin.h()
        )
        .await
        .status,
        StatusCode::OK
    );
}
async fn quote_expiry_reminders_once_per_threshold() {
    let ah = admin.h();
            "PUT",
            "/api/v1/admin/settings/quote-expiry-reminders",
            Some(json!({"enabled": true, "days_before": [0]})),
            &ah
        StatusCode::UNPROCESSABLE_ENTITY
    let r = call(
        "PUT",
        "/api/v1/admin/settings/quote-expiry-reminders",
        Some(json!({"enabled": true, "days_before": [7, 3, 3]})),
        &ah,
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["days_before"], json!([3, 7]));
    let today = time::OffsetDateTime::now_utc().date();
    let until = today + time::Duration::days(2);
    let q = call(
        Some(json!({
            "customer_id": cid,
            "currency": "EUR",
            "subject": "Expiring soon",
            "valid_until": until.to_string(),
            "items": [{"description": "Line", "quantity": "1", "unit_price": "10"}]
        })),
        &ah,
            &ah
    let mine = |v: Vec<pelty_database::quotes::ExpiringSoon>| {
        v.into_iter()
            .filter(|d| d.quote_id.to_string() == qid)
            .collect::<Vec<_>>()
    };
    let first = mine(
        pelty_database::quotes::run_expiry_reminders(&st.pool, today)
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].days_left, 2);
    assert!(
        mine(
            pelty_database::quotes::run_expiry_reminders(&st.pool, today)
        .is_empty(),
        "sent once"
    // Full job path mails exactly once for this quote.
    let before: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM jobs WHERE kind = 'email.send' AND payload->>'template' = 'quote_expiry_soon' AND payload->>'to' = $1",
    let out = pelty_api::quote_reminders::run(&st, today).await.unwrap();
    assert_eq!(out["sent"], 0, "already claimed by run_expiry_reminders");
    // Remail after clearing claim rows to exercise mail enqueue.
    sqlx::query("DELETE FROM quote_expiry_reminders WHERE quote_id = $1::uuid")
        .bind(&qid)
    let out = pelty_api::quote_reminders::run(&st, today).await.unwrap();
    assert!(out["sent"].as_u64().unwrap() >= 1, "{out}");
    let after: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM jobs WHERE kind = 'email.send' AND payload->>'template' = 'quote_expiry_soon' AND payload->>'to' = $1",
    assert_eq!(after, before + 1);
        "PUT",
        "/api/v1/admin/settings/quote-expiry-reminders",
        Some(json!({"enabled": false, "days_before": [3]})),
        &ah,
        a.body["checkout_path"].as_str().unwrap(),
        format!("/invoices/{iid}/pay")
    let pay_url = a.body["payment_url"].as_str().unwrap();
        pay_url.ends_with(&format!("/invoices/{iid}/pay")),
        "{pay_url}"
    // quote.accepted → quote_accepted mail with the invoice pay link.
    let mut pay_link_ok = false;
    for _ in 0..100 {
        let jobs: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM jobs WHERE kind = 'email.send' AND payload->>'template' = 'quote_accepted' AND payload->>'to' = $1",
        .bind(&alice.email)
        .fetch_one(&st.pool)
        if jobs >= 1 {
            let mails = mails_to(&st, &alice.email).await;
            pay_link_ok = mails.iter().any(|m| {
                let needle = format!("/invoices/{iid}/pay");
                m.text.contains(&needle) || m.html.contains(&needle)
            });
            if pay_link_ok {
                break;
            }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    assert!(pay_link_ok, "quote_accepted email with pay link for {iid}");
async fn quote_expiry_reminders_schedule_preview_and_once() {
            Some(json!({
                "enabled": true,
                "first_notice_days": 61,
                "second_notice_days": 0,
                "third_notice_days": 0,
                "days_before": []
            })),
            "enabled": true,
            "first_notice_days": 7,
            "second_notice_days": 3,
            "third_notice_days": 3,
            "days_before": [7, 3]
    assert_eq!(r.body["first_notice_days"], 7);
    assert_eq!(r.body["second_notice_days"], 3);
    assert_eq!(r.body["third_notice_days"], 0);
    // Legacy days_before-only PUT still hydrates notices.
    let legacy = call(
        Some(json!({"enabled": true, "days_before": [7, 3, 1]})),
    assert_eq!(legacy.status, StatusCode::OK, "{:?}", legacy.body);
    assert_eq!(legacy.body["first_notice_days"], 7);
    assert_eq!(legacy.body["second_notice_days"], 3);
    assert_eq!(legacy.body["third_notice_days"], 1);
    let preview = call(
        "/api/v1/admin/quotes/expiry-reminder-preview?days=7",
    assert_eq!(preview.status, StatusCode::OK, "{:?}", preview.body);
    assert_eq!(preview.body["enabled"], true);
    let items = preview.body["items"].as_array().unwrap();
        items.iter().any(|i| i["quote_id"] == qid),
        "preview should list the sent quote: {items:?}"
    let out = call(
        "/api/v1/admin/quotes/expiry-reminders/run",
        Some(json!({})),
    assert_eq!(out.status, StatusCode::OK, "{:?}", out.body);
    assert!(out.body["sent"].as_u64().unwrap() >= 1, "{:?}", out.body);
            "enabled": false,
            "first_notice_days": 7,
            "second_notice_days": 3,
            "third_notice_days": 1,
            "days_before": [1, 3, 7]
async fn quote_expiry_reminders_fires_each_threshold_on_separate_days() {
    let cid = cust_id(&app, &sess(&app, &st, "customer").await).await;
    let until = today + time::Duration::days(10);
            "subject": "Three-step",
    let mine = |run: time::Date| async {
        pelty_database::quotes::run_expiry_reminders(&st.pool, run)
            .into_iter()
            .filter(|x| x.quote_id.to_string() == qid)
    let d7 = mine(today + time::Duration::days(3)).await;
    assert_eq!(d7.len(), 1);
    assert_eq!(d7[0].days_left, 7);
        mine(today + time::Duration::days(3)).await.is_empty(),
        "7d claim is once"
    let d3 = mine(today + time::Duration::days(7)).await;
    assert_eq!(d3.len(), 1);
    assert_eq!(d3[0].days_left, 3);
    let d1 = mine(today + time::Duration::days(9)).await;
    assert_eq!(d1.len(), 1);
    assert_eq!(d1[0].days_left, 1);
    let marks: Vec<i32> = sqlx::query_scalar(
        "SELECT days FROM quote_expiry_reminders WHERE quote_id = $1::uuid ORDER BY days",
    .bind(&qid)
    .fetch_all(&st.pool)
    assert_eq!(marks, vec![1, 3, 7]);
        Some(json!({"enabled": false, "first_notice_days": 7, "second_notice_days": 3, "third_notice_days": 1, "days_before": [1, 3, 7]})),
async fn quote_expiry_reminders_skip_draft_and_already_expired() {
    let cid = cust_id(&app, &sess(&app, &st, "customer").await).await;
            "second_notice_days": 0,
            "third_notice_days": 0,
            "days_before": [7]
    let draft = call(
            "subject": "Draft only",
            "valid_until": (today + time::Duration::days(2)).to_string(),
    let draft_id = draft.body["id"].as_str().unwrap();
    let expired = call(
            "subject": "Expired sent",
            "valid_until": (today - time::Duration::days(1)).to_string(),
    let expired_id = expired.body["id"].as_str().unwrap();
            &format!("/api/v1/admin/quotes/{expired_id}/send"),
        "/api/v1/admin/quotes/expiry-reminder-preview?days=14",
    let ids: Vec<_> = preview.body["items"]
        .map(|i| i["quote_id"].as_str().unwrap())
    assert!(!ids.contains(&draft_id));
    assert!(!ids.contains(&expired_id));
            .iter()
            .all(|r| r.quote_id.to_string() != draft_id && r.quote_id.to_string() != expired_id)
        Some(json!({"enabled": false, "first_notice_days": 7, "second_notice_days": 0, "third_notice_days": 0, "days_before": [7]})),
