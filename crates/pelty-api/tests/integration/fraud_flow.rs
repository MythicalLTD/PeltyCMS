use crate::common;
use axum::http::StatusCode;
use common::*;
use pelty_payments::MockTransport;
use serde_json::json;
use std::sync::Arc;

static FRAUD_SUITE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

struct Flagger;
impl pelty_api::fraud::FraudHook for Flagger {
    fn name(&self) -> &'static str {
        "test"
    }
    fn check<'a>(
        &'a self,
        ctx: &'a pelty_api::fraud::OrderContext,
    ) -> pelty_api::fraud::BoxFuture<'a, Result<pelty_api::fraud::HookOutcome, String>> {
        Box::pin(async move {
            if ctx.country == "FR" {
                Ok(pelty_api::fraud::HookOutcome {
                    hits: vec![pelty_api::fraud::Hit {
                        rule: "fr".into(),
                        score: 55,
                    }],
                    signals: json!({}),
                })
            } else if ctx.country == "IT" {
                Err("provider down".into())
            } else {
                Ok(pelty_api::fraud::HookOutcome::default())
            }
        })
    }
}

// One test: fraud settings are global.
#[tokio::test]
async fn fraud_screening_accept_review_reject() {
    let _gate = FRAUD_SUITE.lock().await;
    let (app, st) = app().await;
    st.fraud_hooks.write().unwrap().push(Arc::new(Flagger));
    let admin = sess(&app, &st, "admin").await;
    let (pid, oid, ch) = seed_product(&app, &admin).await;
    let body = json!({"currency": "EUR", "items": [{"product_id": pid, "cycle": "monthly", "config": {oid: ch[0]}}]});
    let customer = |country: &'static str| {
        let app = app.clone();
        let st = st.clone();
        async move {
            let c = sess(&app, &st, "customer").await;
            let r = call(
                &app,
                "PUT",
                "/api/v1/client/profile",
                Some(json!({"country": country, "first_name": "F"})),
                &c.h(),
            )
            .await;
            assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
            c
        }
    };

    // Settings: staff-only, validated.
    let bad = call(
        &app,
        "PUT",
        "/api/v1/admin/settings/fraud",
        Some(json!({"enabled": true, "review_score": 90, "reject_score": 10})),
        &admin.h(),
    )
    .await;
    assert_eq!(bad.body["error"]["code"], "error.fraud_thresholds");
    let r = call(&app, "PUT", "/api/v1/admin/settings/fraud", Some(json!({
        "enabled": true, "review_score": 50, "reject_score": 90, "max_orders_per_ip_day": 0, "max_orders_per_customer_day": 2,
        "max_first_order_total": "0", "blocked_countries": ["kp"]
    })), &admin.h()).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["blocked_countries"], json!(["KP"]));

    // Accept; hook error is ignored (fail-open).
    let de = customer("IT").await;
    assert_eq!(
        call(
            &app,
            "POST",
            "/api/v1/client/orders",
            Some(body.clone()),
            &de.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    // Review via plugin hook: order goes through but is flagged.
    let fr = customer("FR").await;
    let r = call(
        &app,
        "POST",
        "/api/v1/client/orders",
        Some(body.clone()),
        &fr.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let fr_order = r.body["order"]["id"].as_str().unwrap().to_string();
    // Reject: blocked country → order cancelled as fraud, 422.
    let kp = customer("KP").await;
    let r = call(
        &app,
        "POST",
        "/api/v1/client/orders",
        Some(body.clone()),
        &kp.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(r.body["error"]["code"], "error.order_rejected");
    let st_kp: String = sqlx::query_scalar("SELECT o.status FROM orders o JOIN customers c ON c.id = o.customer_id JOIN users u ON u.id = c.owner_user_id WHERE u.email = $1")
        .bind(&kp.email).fetch_one(&st.pool).await.unwrap();
    assert_eq!(st_kp, "fraud");

    // Customer velocity: third order in a day → 50 → review.
    assert_eq!(
        call(
            &app,
            "POST",
            "/api/v1/client/orders",
            Some(body.clone()),
            &de.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    assert_eq!(
        call(
            &app,
            "POST",
            "/api/v1/client/orders",
            Some(body.clone()),
            &de.h()
        )
        .await
        .status,
        StatusCode::OK
    );

    let rv = call(
        &app,
        "GET",
        "/api/v1/admin/fraud/checks?verdict=review&per_page=100",
        None,
        &admin.h(),
    )
    .await;
    let items = rv.body["items"].as_array().unwrap();
    let f = items
        .iter()
        .find(|x| x["order_id"] == fr_order.as_str())
        .expect("review row");
    assert_eq!(
        (f["score"].clone(), f["reasons"][0]["rule"].clone()),
        (json!(55), json!("test:fr"))
    );
    assert!(items
        .iter()
        .any(|x| x["customer_email"] == de.email.as_str()
            && x["reasons"][0]["rule"] == "customer_velocity"));
    let rj = call(
        &app,
        "GET",
        "/api/v1/admin/fraud/checks?verdict=reject",
        None,
        &admin.h(),
    )
    .await;
    assert!(rj.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|x| x["customer_email"] == kp.email.as_str() && x["score"] == 100));
    let cust = sess(&app, &st, "customer").await;
    assert_eq!(
        call(&app, "GET", "/api/v1/admin/fraud/checks", None, &cust.h())
            .await
            .status,
        StatusCode::FORBIDDEN
    );

    // ---- Review queue ----
    let hold = |order: String| {
        let pool = st.pool.clone();
        async move {
            let id: uuid::Uuid = order.parse().unwrap();
            let rules = pelty_database::order_approval::ApprovalRules::default();
            pelty_database::order_approval::facts(&pool, id, &rules)
                .await
                .unwrap()
                .unwrap()
                .fraud_review
        }
    };
    let status = |order: String| {
        let pool = st.pool.clone();
        async move {
            sqlx::query_scalar::<_, String>("SELECT status FROM orders WHERE id = $1::uuid")
                .bind(order)
                .fetch_one(&pool)
                .await
                .unwrap()
        }
    };
    let open = call(
        &app,
        "GET",
        "/api/v1/admin/fraud/checks?open=true&per_page=100",
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(open.status, StatusCode::OK, "{:?}", open.body);
    let open_items = open.body["items"].as_array().unwrap();
    assert!(open_items.iter().all(|x| x["verdict"] == "review"
        && x["decision"].is_null()
        && x["order_status"] == "pending"));
    let fr_check = open_items
        .iter()
        .find(|x| x["order_id"] == fr_order.as_str())
        .expect("fr in queue")["id"]
        .as_str()
        .unwrap()
        .to_string();
    let de_row = open_items
        .iter()
        .find(|x| x["customer_email"] == de.email.as_str())
        .expect("de in queue");
    let (de_check, de_order) = (
        de_row["id"].as_str().unwrap().to_string(),
        de_row["order_id"].as_str().unwrap().to_string(),
    );
    assert!(hold(fr_order.clone()).await, "review holds the order");
    let sum = call(&app, "GET", "/api/v1/admin/fraud/summary", None, &admin.h()).await;
    assert!(
        sum.body["open_reviews"].as_i64().unwrap() >= 2 && sum.body["enabled"] == true,
        "{:?}",
        sum.body
    );
    let one = call(
        &app,
        "GET",
        &format!("/api/v1/admin/fraud/checks/{fr_check}"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(
        (
            one.body["signals"]["billing_country"].clone(),
            one.body["signals"]["email_domain"].clone()
        ),
        (json!("FR"), json!("pelty.test"))
    );
    // Customers can't decide; notes are bounded.
    assert_eq!(
        call(
            &app,
            "POST",
            &format!("/api/v1/admin/fraud/checks/{fr_check}/approve"),
            Some(json!({})),
            &cust.h()
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );
    let long = "x".repeat(2001);
    assert_eq!(
        call(
            &app,
            "POST",
            &format!("/api/v1/admin/fraud/checks/{fr_check}/approve"),
            Some(json!({"note": long})),
            &admin.h()
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );

    // Reject: the order is cancelled as fraud; deciding twice is a conflict.
    let r = call(
        &app,
        "POST",
        &format!("/api/v1/admin/fraud/checks/{de_check}/reject"),
        Some(json!({"note": "stolen card"})),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(
        (
            r.body["check"]["decision"].clone(),
            r.body["check"]["review_note"].clone()
        ),
        (json!("rejected"), json!("stolen card"))
    );
    assert_eq!(r.body["check"]["reviewer_email"], admin.email.as_str());
    assert_eq!(status(de_order.clone()).await, "fraud");
    let again = call(
        &app,
        "POST",
        &format!("/api/v1/admin/fraud/checks/{de_check}/approve"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(
        (again.status, again.body["error"]["code"].clone()),
        (StatusCode::CONFLICT, json!("error.fraud_already_reviewed"))
    );

    // Approve and activate: services are provisioned, the hold is gone.
    let r = call(
        &app,
        "POST",
        &format!("/api/v1/admin/fraud/checks/{fr_check}/approve"),
        Some(json!({"note": "called the customer", "approve_order": true})),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(
        (
            r.body["order_approved"].clone(),
            r.body["check"]["decision"].clone()
        ),
        (json!(true), json!("approved"))
    );
    assert_eq!(r.body["services"].as_array().unwrap().len(), 1);
    assert_eq!(status(fr_order.clone()).await, "active");
    assert!(!hold(fr_order.clone()).await);
    let audited: i64 = sqlx::query_scalar("SELECT count(*) FROM audit_logs WHERE action IN ('fraud.review_approved', 'fraud.review_rejected') AND target IN ($1, $2)")
        .bind(&fr_order).bind(&de_order).fetch_one(&st.pool).await.unwrap();
    assert_eq!(audited, 2);

    // ---- Heuristics: disposable e-mail + client-side proxy headers ----
    let r = call(&app, "PUT", "/api/v1/admin/settings/fraud", Some(json!({
        "enabled": true, "review_score": 50, "reject_score": 90, "max_orders_per_ip_day": 0, "max_orders_per_customer_day": 0,
        "max_customers_per_ip": 0, "disposable_domains": ["Burner.Pelty.test"], "vpn_ranges": ["198.51.100.7", "198.51.100.0/24"]
    })), &admin.h()).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(
        (
            r.body["disposable_domains"].clone(),
            r.body["vpn_ranges"].clone()
        ),
        (
            json!(["burner.pelty.test"]),
            json!(["198.51.100.7/32", "198.51.100.0/24"])
        )
    );
    let bad = call(
        &app,
        "PUT",
        "/api/v1/admin/settings/fraud",
        Some(json!({"enabled": true, "vpn_ranges": ["nope"]})),
        &admin.h(),
    )
    .await;
    assert_eq!(bad.body["error"]["code"], "error.invalid_cidr");
    let bad = call(
        &app,
        "PUT",
        "/api/v1/admin/settings/fraud",
        Some(json!({"enabled": true, "disposable_domains": ["no spaces.com"]})),
        &admin.h(),
    )
    .await;
    assert_eq!(bad.body["error"]["code"], "error.invalid_domain");

    let burner = customer("DE").await;
    sqlx::query("UPDATE customers SET email = $2 FROM users u WHERE u.id = customers.owner_user_id AND u.email = $1")
        .bind(&burner.email).bind(format!("{}@mailinator.com", uuid::Uuid::new_v4().simple())).execute(&st.pool).await.unwrap();
    let bh = burner.h();
    let h = [bh[0], bh[1], ("via", "1.1 squid")];
    let r = call_from(
        &app,
        "203.0.113.77",
        "POST",
        "/api/v1/client/orders",
        Some(body.clone()),
        &h,
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let b_order = r.body["order"]["id"].as_str().unwrap().to_string();
    let q = call(
        &app,
        "GET",
        &format!("/api/v1/admin/fraud/checks?order_id={b_order}"),
        None,
        &admin.h(),
    )
    .await;
    let row = &q.body["items"][0];
    assert_eq!(
        (row["verdict"].clone(), row["score"].clone()),
        (json!("review"), json!(65)),
        "{row:?}"
    );
    let rules: Vec<&str> = row["reasons"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h["rule"].as_str().unwrap())
        .collect();
    assert_eq!(rules, vec!["disposable_email", "proxy_headers"]);
    assert_eq!(
        (
            row["signals"]["proxy_headers"].clone(),
            row["signals"]["email_domain"].clone()
        ),
        (json!(["via"]), json!("mailinator.com"))
    );
    // Staff approving the order elsewhere also closes its review.
    let r = call(
        &app,
        "POST",
        &format!("/api/v1/admin/orders/{b_order}/approve"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let c = call(
        &app,
        "GET",
        &format!("/api/v1/admin/fraud/checks/{}", row["id"].as_str().unwrap()),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(
        (c.body["decision"].clone(), c.body["review_note"].clone()),
        (json!("approved"), json!("order approved"))
    );

    // VPN range from the same untrusted public peer.
    let vpn = customer("DE").await;
    let r = call_from(
        &app,
        "198.51.100.7",
        "POST",
        "/api/v1/client/orders",
        Some(body.clone()),
        &vpn.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let q = call(
        &app,
        "GET",
        &format!(
            "/api/v1/admin/fraud/checks?customer_id={}",
            r.body["order"]["customer_id"].as_str().unwrap()
        ),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(
        q.body["items"][0]["reasons"],
        json!([{"rule": "vpn_ip", "score": 40}])
    );

    let off = call(
        &app,
        "PUT",
        "/api/v1/admin/settings/fraud",
        Some(json!({"enabled": false})),
        &admin.h(),
    )
    .await;
    assert_eq!(off.status, StatusCode::OK);
}

#[tokio::test]
async fn maxmind_http_hook_scores_orders() {
    let _gate = FRAUD_SUITE.lock().await;
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let (pid, oid, ch) = seed_product(&app, &admin).await;
    let body = json!({"currency": "EUR", "items": [{"product_id": pid, "cycle": "monthly", "config": {oid: ch[0]}}]});

    let bad = call(
        &app,
        "PUT",
        "/api/v1/admin/settings/fraud",
        Some(json!({
            "enabled": true,
            "http_hook_provider": "maxmind",
            "http_hook_key": "license-only"
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(bad.body["error"]["code"], "error.fraud_maxmind_key");

    let mock = MockTransport::new();
    mock.push(200, r#"{"risk_score":68.2,"id":"abc"}"#);
    st.set_http(Arc::new(mock.clone()));

    let r = call(
        &app,
        "PUT",
        "/api/v1/admin/settings/fraud",
        Some(json!({
            "enabled": true,
            "review_score": 50,
            "reject_score": 90,
            "max_orders_per_ip_day": 0,
            "max_orders_per_customer_day": 0,
            "max_customers_per_ip": 0,
            "http_hook_provider": "maxmind",
            "http_hook_url": "https://minfraud.test/minfraud/v2.0/score",
            "http_hook_key": "42:test-license"
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["http_hook_provider"], "maxmind");

    let cust = sess(&app, &st, "customer").await;
    assert_eq!(
        call(
            &app,
            "PUT",
            "/api/v1/client/profile",
            Some(json!({"country": "DE", "first_name": "Max"})),
            &cust.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    let r = call(&app, "POST", "/api/v1/client/orders", Some(body), &cust.h()).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let order = r.body["order"]["id"].as_str().unwrap().to_string();
    let q = call(
        &app,
        "GET",
        &format!("/api/v1/admin/fraud/checks?order_id={order}"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(q.status, StatusCode::OK, "{:?}", q.body);
    let row = &q.body["items"][0];
    assert_eq!(
        (
            row["verdict"].clone(),
            row["score"].clone(),
            row["reasons"].clone()
        ),
        (
            json!("review"),
            json!(68),
            json!([{"rule": "http:risk_score", "score": 68}])
        ),
        "{row:?}"
    );
    let reqs = mock.requests();
    assert_eq!(reqs.len(), 1);
    assert!(reqs[0].url.ends_with("/minfraud/v2.0/score"));
    assert!(reqs[0]
        .header("authorization")
        .unwrap()
        .starts_with("Basic "));
    let posted: serde_json::Value = serde_json::from_str(&reqs[0].body).unwrap();
    assert_eq!(posted["billing"]["country"], "DE");
    assert_eq!(posted["email"]["address"], cust.email);

    st.set_http(Arc::new(pelty_payments::NoTransport));
    let off = call(
        &app,
        "PUT",
        "/api/v1/admin/settings/fraud",
        Some(json!({"enabled": false})),
        &admin.h(),
    )
    .await;
    assert_eq!(off.status, StatusCode::OK);
}

#[tokio::test]
async fn fraudlabs_http_hook_scores_orders() {
    let _gate = FRAUD_SUITE.lock().await;
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let (pid, oid, ch) = seed_product(&app, &admin).await;
    let body = json!({"currency": "EUR", "items": [{"product_id": pid, "cycle": "monthly", "config": {oid: ch[0]}}]});

    let bad = call(
        &app,
        "PUT",
        "/api/v1/admin/settings/fraud",
        Some(json!({
            "enabled": true,
            "http_hook_provider": "nope"
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(bad.body["error"]["code"], "error.fraud_http_provider");

    let mock = MockTransport::new();
    mock.push(
        200,
        r#"{"fraudlabspro_score":61,"fraudlabspro_status":"REVIEW","fraudlabspro_id":"20260101-ABC"}"#,
    );
    st.set_http(Arc::new(mock.clone()));

    let r = call(
        &app,
        "PUT",
        "/api/v1/admin/settings/fraud",
        Some(json!({
            "enabled": true,
            "review_score": 50,
            "reject_score": 90,
            "max_orders_per_ip_day": 0,
            "max_orders_per_customer_day": 0,
            "max_customers_per_ip": 0,
            "http_hook_provider": "fraudlabspro",
            "http_hook_url": "https://api.fraudlabs.test/v2/order/screen",
            "http_hook_key": "flp-test-key"
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["http_hook_provider"], "fraudlabs");

    let cust = sess(&app, &st, "customer").await;
    assert_eq!(
        call(
            &app,
            "PUT",
            "/api/v1/client/profile",
            Some(json!({"country": "NL", "first_name": "Flp"})),
            &cust.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    let r = call_from(
        &app,
        "203.0.113.44",
        "POST",
        "/api/v1/client/orders",
        Some(body.clone()),
        &cust.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let order = r.body["order"]["id"].as_str().unwrap().to_string();
    let q = call(
        &app,
        "GET",
        &format!("/api/v1/admin/fraud/checks?order_id={order}"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(q.status, StatusCode::OK, "{:?}", q.body);
    let row = &q.body["items"][0];
    assert_eq!(
        (
            row["verdict"].clone(),
            row["score"].clone(),
            row["reasons"].clone()
        ),
        (
            json!("review"),
            json!(61),
            json!([{"rule": "http:fraudlabspro_score", "score": 61}])
        ),
        "{row:?}"
    );
    assert_eq!(
        row["signals"]["http_hook"]["fraudlabspro_status"],
        json!("REVIEW")
    );
    assert_eq!(
        row["signals"]["http_hook"]["fraudlabspro_id"],
        json!("20260101-ABC")
    );
    let reqs = mock.requests();
    assert_eq!(reqs.len(), 1);
    assert!(reqs[0].url.ends_with("/v2/order/screen"));
    assert_eq!(
        reqs[0].header("content-type"),
        Some("application/x-www-form-urlencoded")
    );
    assert!(reqs[0].body.contains("key=flp-test-key"));
    assert!(reqs[0].body.contains("ip=203.0.113.44"));
    assert!(reqs[0].body.contains("bill_country=NL"));
    assert!(reqs[0].body.contains("email="));
    assert!(reqs[0].body.contains("format=json"));

    // Provider API errors fail open (no extra hit).
    mock.push(200, r#"{"fraudlabspro_error_code":"101"}"#);
    let cust2 = sess(&app, &st, "customer").await;
    assert_eq!(
        call(
            &app,
            "PUT",
            "/api/v1/client/profile",
            Some(json!({"country": "BE", "first_name": "Ok"})),
            &cust2.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    let r = call_from(
        &app,
        "203.0.113.55",
        "POST",
        "/api/v1/client/orders",
        Some(body.clone()),
        &cust2.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let order2 = r.body["order"]["id"].as_str().unwrap().to_string();
    let q = call(
        &app,
        "GET",
        &format!("/api/v1/admin/fraud/checks?order_id={order2}"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(q.body["items"][0]["score"], json!(0));
    assert_eq!(q.body["items"][0]["reasons"], json!([]));

    st.set_http(Arc::new(pelty_payments::NoTransport));
    let off = call(
        &app,
        "PUT",
        "/api/v1/admin/settings/fraud",
        Some(json!({"enabled": false})),
        &admin.h(),
    )
    .await;
    assert_eq!(off.status, StatusCode::OK);
}

/// WHMCS Set Back to Pending: clear an automatic reject hold with a reason,
/// and marking fraud from the order page closes an open review.
#[tokio::test]
async fn fraud_manual_override_and_cancel_closes_review() {
    let _gate = FRAUD_SUITE.lock().await;
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let (pid, oid, ch) = seed_product(&app, &admin).await;
    let body = json!({"currency": "EUR", "items": [{"product_id": pid, "cycle": "monthly", "config": {oid: ch[0]}}]});
    let put = call(
        &app,
        "PUT",
        "/api/v1/admin/settings/fraud",
        Some(json!({
            "enabled": true, "review_score": 40, "reject_score": 50,
            "max_orders_per_ip_day": 0, "max_orders_per_customer_day": 0,
            "max_customers_per_ip": 0, "blocked_countries": ["KP"]
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(put.status, StatusCode::OK, "{:?}", put.body);

    let rejected = sess(&app, &st, "customer").await;
    call(
        &app,
        "PUT",
        "/api/v1/client/profile",
        Some(json!({"country": "KP", "first_name": "K"})),
        &rejected.h(),
    )
    .await;
    let r = call(
        &app,
        "POST",
        "/api/v1/client/orders",
        Some(body.clone()),
        &rejected.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{:?}", r.body);
    let order_id: String = sqlx::query_scalar(
        "SELECT o.id::text FROM orders o JOIN customers c ON c.id = o.customer_id JOIN users u ON u.id = c.owner_user_id WHERE u.email = $1 ORDER BY o.created_at DESC LIMIT 1",
    )
    .bind(&rejected.email)
    .fetch_one(&st.pool)
    .await
    .unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT status FROM orders WHERE id = $1::uuid")
            .bind(&order_id)
            .fetch_one(&st.pool)
            .await
            .unwrap(),
        "fraud"
    );
    let no_note = call(
        &app,
        "POST",
        &format!("/api/v1/admin/orders/{order_id}/pending"),
        Some(json!({})),
        &admin.h(),
    )
    .await;
    assert_eq!(
        (no_note.status, no_note.body["error"]["code"].clone()),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            json!("error.fraud_override_reason")
        )
    );
    let cleared = call(
        &app,
        "POST",
        &format!("/api/v1/admin/orders/{order_id}/pending"),
        Some(json!({"note": "known good customer"})),
        &admin.h(),
    )
    .await;
    assert_eq!(cleared.status, StatusCode::OK, "{:?}", cleared.body);
    assert_eq!(cleared.body["status"], "pending");
    assert_eq!(
        (
            cleared.body["fraud_check"]["decision"].clone(),
            cleared.body["fraud_check"]["review_note"].clone()
        ),
        (json!("approved"), json!("known good customer"))
    );

    let held = sess(&app, &st, "customer").await;
    call(
        &app,
        "PUT",
        "/api/v1/client/profile",
        Some(json!({"country": "FR", "first_name": "F"})),
        &held.h(),
    )
    .await;
    let put = call(
        &app,
        "PUT",
        "/api/v1/admin/settings/fraud",
        Some(json!({
            "enabled": true, "review_score": 40, "reject_score": 90,
            "max_orders_per_ip_day": 0, "max_orders_per_customer_day": 0,
            "max_customers_per_ip": 0, "disposable_email_score": 50,
            "disposable_domains": ["hold.test"]
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(put.status, StatusCode::OK, "{:?}", put.body);
    sqlx::query("UPDATE customers SET email = $2 FROM users u WHERE u.id = customers.owner_user_id AND u.email = $1")
        .bind(&held.email)
        .bind(format!("{}@hold.test", uuid::Uuid::new_v4().simple()))
        .execute(&st.pool)
        .await
        .unwrap();
    let r = call(&app, "POST", "/api/v1/client/orders", Some(body), &held.h()).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let hold_order = r.body["order"]["id"].as_str().unwrap().to_string();
    let q = call(
        &app,
        "GET",
        &format!("/api/v1/admin/fraud/checks?order_id={hold_order}&open=true"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(q.body["items"].as_array().unwrap().len(), 1, "{:?}", q.body);
    let check_id = q.body["items"][0]["id"].as_str().unwrap().to_string();
    let cancel = call(
        &app,
        "POST",
        &format!("/api/v1/admin/orders/{hold_order}/cancel"),
        Some(json!({"fraud": true, "note": "confirmed chargeback ring"})),
        &admin.h(),
    )
    .await;
    assert_eq!(cancel.status, StatusCode::OK, "{:?}", cancel.body);
    assert_eq!(cancel.body["status"], "fraud");
    assert_eq!(
        (
            cancel.body["fraud_check"]["decision"].clone(),
            cancel.body["fraud_check"]["review_note"].clone()
        ),
        (json!("rejected"), json!("confirmed chargeback ring"))
    );
    let c = call(
        &app,
        "GET",
        &format!("/api/v1/admin/fraud/checks/{check_id}"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(c.body["decision"], "rejected");

    let _ = call(
        &app,
        "PUT",
        "/api/v1/admin/settings/fraud",
        Some(json!({"enabled": false})),
        &admin.h(),
    )
    .await;
}
