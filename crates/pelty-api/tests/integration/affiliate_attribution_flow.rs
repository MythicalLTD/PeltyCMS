use crate::common;
use axum::http::StatusCode;
use axum::Router;
use common::*;
use pelty_api::AppState;
use serde_json::json;
use tokio::sync::Mutex;

/// Shared DB settings key — serialize tests that mutate `affiliates.attribution`.
static AFF_SETTINGS: Mutex<()> = Mutex::const_new(());

fn ref_cookie(cookies: &[String]) -> Option<String> {
    cookies
        .iter()
        .find(|c| c.starts_with("pelty_ref="))
        .map(|c| c.split(';').next().unwrap().to_string())
}

fn max_age(cookies: &[String]) -> Option<i64> {
    cookies.iter().find_map(|c| {
        if !c.starts_with("pelty_ref=") {
            return None;
        }
        c.split(';').find_map(|p| {
            let p = p.trim();
            p.strip_prefix("Max-Age=")
                .and_then(|v| v.parse::<i64>().ok())
        })
    })
}

async fn enroll(app: &Router, st: &AppState) -> (Sess, String, String) {
    let aff = sess(app, st, "customer").await;
    let en = call(app, "POST", "/api/v1/client/affiliate", None, &aff.h()).await;
    assert_eq!(en.status, StatusCode::OK, "{:?}", en.body);
    let code = en.body["affiliate"]["code"].as_str().unwrap().to_string();
    let id = en.body["affiliate"]["id"].as_str().unwrap().to_string();
    (aff, code, id)
}

#[tokio::test]
async fn admin_settings_cookie_days_and_attribution_mode() {
    let _guard = AFF_SETTINGS.lock().await;
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let cust = sess(&app, &st, "customer").await;

    assert_eq!(
        call(
            &app,
            "GET",
            "/api/v1/admin/settings/affiliates",
            None,
            &cust.h()
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );

    let reset = call(
        &app,
        "PUT",
        "/api/v1/admin/settings/affiliates",
        Some(json!({"cookie_days": 90, "mode": "last_click"})),
        &admin.h(),
    )
    .await;
    assert_eq!(reset.status, StatusCode::OK, "{:?}", reset.body);

    let g = call(
        &app,
        "GET",
        "/api/v1/admin/settings/affiliates",
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(g.status, StatusCode::OK, "{:?}", g.body);
    assert_eq!(g.body["cookie_days"], 90);
    assert_eq!(g.body["mode"], "last_click");

    let bad = call(
        &app,
        "PUT",
        "/api/v1/admin/settings/affiliates",
        Some(json!({"cookie_days": 0, "mode": "last_click"})),
        &admin.h(),
    )
    .await;
    assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(bad.body["error"]["code"], "error.invalid_cookie_days");

    let ok = call(
        &app,
        "PUT",
        "/api/v1/admin/settings/affiliates",
        Some(json!({"cookie_days": 14, "mode": "first_click"})),
        &admin.h(),
    )
    .await;
    assert_eq!(ok.status, StatusCode::OK, "{:?}", ok.body);
    assert_eq!(ok.body["cookie_days"], 14);
    assert_eq!(ok.body["mode"], "first_click");

    // Track uses configured Max-Age.
    let (_, code, _) = enroll(&app, &st).await;
    let t = call(
        &app,
        "GET",
        &format!("/api/v1/affiliates/r/{code}"),
        None,
        &[],
    )
    .await;
    assert_eq!(t.status, StatusCode::SEE_OTHER);
    assert_eq!(max_age(&t.cookies), Some(14 * 86_400));
}

#[tokio::test]
async fn first_click_keeps_cookie_last_click_overwrites() {
    let _guard = AFF_SETTINGS.lock().await;
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let (a1, c1, _) = enroll(&app, &st).await;
    let (a2, c2, _) = enroll(&app, &st).await;
    assert_ne!(c1, c2);
    let _ = (a1, a2);

    // First-click: second track must not replace the cookie.
    let set = call(
        &app,
        "PUT",
        "/api/v1/admin/settings/affiliates",
        Some(json!({"cookie_days": 30, "mode": "first_click"})),
        &admin.h(),
    )
    .await;
    assert_eq!(set.status, StatusCode::OK, "{:?}", set.body);

    let first = call(
        &app,
        "POST",
        "/api/v1/affiliates/track",
        Some(json!({"code": c1})),
        &[],
    )
    .await;
    assert_eq!(first.body["valid"], true);
    let ck1 = ref_cookie(&first.cookies).expect("first cookie");
    assert!(ck1.contains(&c1));

    let second = call(
        &app,
        "POST",
        "/api/v1/affiliates/track",
        Some(json!({"code": c2})),
        &[("cookie", ck1.as_str())],
    )
    .await;
    assert_eq!(second.body["valid"], true);
    assert!(
        second.cookies.iter().all(|c| !c.starts_with("pelty_ref=")),
        "first_click must not overwrite: {:?}",
        second.cookies
    );

    // Last-click: second track overwrites.
    let set2 = call(
        &app,
        "PUT",
        "/api/v1/admin/settings/affiliates",
        Some(json!({"cookie_days": 7, "mode": "last_click"})),
        &admin.h(),
    )
    .await;
    assert_eq!(set2.status, StatusCode::OK, "{:?}", set2.body);
    let overwrite = call(
        &app,
        "POST",
        "/api/v1/affiliates/track",
        Some(json!({"code": c2})),
        &[("cookie", ck1.as_str())],
    )
    .await;
    assert_eq!(overwrite.body["valid"], true);
    let ck2 = ref_cookie(&overwrite.cookies).expect("overwritten cookie");
    assert!(ck2.contains(&c2));
    assert_eq!(max_age(&overwrite.cookies), Some(7 * 86_400));
}

#[tokio::test]
async fn checkout_attribution_respects_last_click_mode() {
    let _guard = AFF_SETTINGS.lock().await;
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let (pid, oid, ch) = seed_product(&app, &admin).await;
    let (_, c1, id1) = enroll(&app, &st).await;
    let (_, c2, id2) = enroll(&app, &st).await;

    let set = call(
        &app,
        "PUT",
        "/api/v1/admin/settings/affiliates",
        Some(json!({"cookie_days": 90, "mode": "last_click"})),
        &admin.h(),
    )
    .await;
    assert_eq!(set.status, StatusCode::OK, "{:?}", set.body);

    // Buyer signs up under first affiliate, then orders under the second cookie.
    let t1 = call(
        &app,
        "POST",
        "/api/v1/affiliates/track",
        Some(json!({"code": c1})),
        &[],
    )
    .await;
    let ck1 = ref_cookie(&t1.cookies).unwrap();
    let e = email();
    let reg = call(
        &app,
        "POST",
        "/api/v1/auth/register",
        Some(json!({"email": e, "password": "Very-Long-Pass-123", "display_name": "R"})),
        &[("cookie", ck1.as_str())],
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

    let t2 = call(
        &app,
        "POST",
        "/api/v1/affiliates/track",
        Some(json!({"code": c2})),
        &[],
    )
    .await;
    let ck2 = ref_cookie(&t2.cookies).unwrap();
    let rh = [
        ("cookie", format!("{}; {}", cookie, ck2)),
        ("x-csrf-token", csrf),
    ];
    let rh_refs: Vec<(&str, &str)> = rh.iter().map(|(k, v)| (*k, v.as_str())).collect();

    let o = call(
        &app,
        "POST",
        "/api/v1/client/orders",
        Some(json!({"currency": "EUR", "items": [{"product_id": pid, "cycle": "monthly", "config": {oid: ch[0]}}]})),
        &rh_refs,
    )
    .await;
    assert_eq!(o.status, StatusCode::OK, "{:?}", o.body);

    let uid: uuid::Uuid = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(&e)
        .fetch_one(&st.pool)
        .await
        .unwrap();
    let aff: uuid::Uuid =
        sqlx::query_scalar("SELECT affiliate_id FROM affiliate_referrals WHERE user_id = $1")
            .bind(uid)
            .fetch_one(&st.pool)
            .await
            .unwrap();
    assert_eq!(aff.to_string(), id2);
    assert_ne!(aff.to_string(), id1);
}
