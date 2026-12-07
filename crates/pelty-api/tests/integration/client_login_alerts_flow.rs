//! Client login alerts: per-user opt-in and admin force-for-all, email on new IP.
//! Concurrent logins from the same new IP must emit only one alert (claim table).
use crate::common;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode};
use common::*;
use serde_json::json;
use std::net::SocketAddr;
use tower::ServiceExt;

async fn login_from(app: &axum::Router, email: &str, pw: &str, ip: [u8; 4]) -> StatusCode {
    let mut req = Request::builder()
        .method("POST")
        .uri("/api/v1/auth/login")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({"email": email, "password": pw}).to_string(),
        ))
        .unwrap();
    req.extensions_mut()
        .insert(ConnectInfo(SocketAddr::from((ip, 40000))));
    app.clone().oneshot(req).await.unwrap().status()
}

async fn alerts(pool: &sqlx::PgPool, email: &str) -> i64 {
    sqlx::query_scalar::<_, i64>(
        "SELECT count(*) FROM jobs WHERE kind = 'email.send' AND payload->>'template' = 'client_login_alert' AND payload->>'to' = $1",
    )
    .bind(email)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn set_client_login_alerts(app: &axum::Router, admin: &Sess, on: bool) {
    let pol = call(
        app,
        "GET",
        "/api/v1/admin/security/policy",
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(pol.status, StatusCode::OK, "{:?}", pol.body);
    let mut policy = pol.body["policy"].clone();
    policy["client_login_alerts"] = json!(on);
    let r = call(
        app,
        "PUT",
        "/api/v1/admin/security/policy",
        Some(policy),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    pelty_auth::policy::invalidate();
}

#[tokio::test]
async fn client_login_alerts() {
    let (app, st) = app().await;
    let cust = sess(&app, &st, "customer").await;
    let pw = "Very-Long-Pass-123";
    let admin = sess(&app, &st, "admin").await;

    // Opt-in off by default: no alert on a new IP.
    assert_eq!(
        login_from(&app, &cust.email, pw, [203, 0, 113, 10]).await,
        StatusCode::OK
    );
    assert_eq!(alerts(&st.pool, &cust.email).await, 0);

    let r = call(&app, "GET", "/api/v1/account/login-alerts", None, &cust.h()).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["enabled"], false);
    assert_eq!(r.body["forced"], false);

    let r = call(
        &app,
        "PUT",
        "/api/v1/account/login-alerts",
        Some(json!({"enabled": true})),
        &cust.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["enabled"], true);

    // Same IP as the first login after opt-in: already claimed, no alert.
    assert_eq!(
        login_from(&app, &cust.email, pw, [203, 0, 113, 10]).await,
        StatusCode::OK
    );
    assert_eq!(alerts(&st.pool, &cust.email).await, 0);

    // New IP with opt-in: one alert.
    assert_eq!(
        login_from(&app, &cust.email, pw, [203, 0, 113, 11]).await,
        StatusCode::OK
    );
    assert_eq!(alerts(&st.pool, &cust.email).await, 1);
    assert_eq!(
        login_from(&app, &cust.email, pw, [203, 0, 113, 11]).await,
        StatusCode::OK
    );
    assert_eq!(alerts(&st.pool, &cust.email).await, 1);

    // Opt out again.
    assert_eq!(
        call(
            &app,
            "PUT",
            "/api/v1/account/login-alerts",
            Some(json!({"enabled": false})),
            &cust.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    assert_eq!(
        login_from(&app, &cust.email, pw, [203, 0, 113, 12]).await,
        StatusCode::OK
    );
    assert_eq!(alerts(&st.pool, &cust.email).await, 1);

    // Admin force-for-all: alert even when the client opted out. Restore after.
    set_client_login_alerts(&app, &admin, true).await;
    let r = call(&app, "GET", "/api/v1/account/login-alerts", None, &cust.h()).await;
    assert_eq!(r.body["forced"], true);

    assert_eq!(
        login_from(&app, &cust.email, pw, [203, 0, 113, 13]).await,
        StatusCode::OK
    );
    assert_eq!(alerts(&st.pool, &cust.email).await, 2);

    // Forced clients still do not receive the staff template.
    let staff_n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM jobs WHERE kind = 'email.send' AND payload->>'template' = 'admin_login_alert' AND payload->>'to' = $1",
    )
    .bind(&cust.email)
    .fetch_one(&st.pool)
    .await
    .unwrap();
    assert_eq!(staff_n, 0);

    set_client_login_alerts(&app, &admin, false).await;
}

#[tokio::test]
async fn client_login_alerts_concurrent_new_ip_once() {
    let (app, st) = app().await;
    let cust = sess(&app, &st, "customer").await;
    let pw = "Very-Long-Pass-123";

    let r = call(
        &app,
        "PUT",
        "/api/v1/account/login-alerts",
        Some(json!({"enabled": true})),
        &cust.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);

    let ip = [198, 51, 100, 77];
    let (a, b) = tokio::join!(
        login_from(&app, &cust.email, pw, ip),
        login_from(&app, &cust.email, pw, ip),
    );
    assert_eq!(a, StatusCode::OK);
    assert_eq!(b, StatusCode::OK);
    assert_eq!(
        alerts(&st.pool, &cust.email).await,
        1,
        "concurrent logins from the same new IP must queue a single alert"
    );

    // A third login from the same IP stays silent.
    assert_eq!(login_from(&app, &cust.email, pw, ip).await, StatusCode::OK);
    assert_eq!(alerts(&st.pool, &cust.email).await, 1);
}
