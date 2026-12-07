//! WHMCS-parity admin "Login as client" / impersonation polish.
use crate::common;
use axum::http::StatusCode;
use common::*;
use pelty_api::AppState;

fn session_cookie(cookies: &[String]) -> String {
    cookies
        .iter()
        .find(|c| c.starts_with("pelty_session="))
        .map(|c| c.split(';').next().unwrap().to_string())
        .expect("session cookie")
}

fn return_cookie(cookies: &[String]) -> String {
    cookies
        .iter()
        .find(|c| c.starts_with("pelty_imp_return="))
        .map(|c| c.split(';').next().unwrap().to_string())
        .expect("return cookie")
}

async fn customer_id_for(app: &axum::Router, state: &AppState, cust: &Sess) -> String {
    let cid = call(app, "GET", "/api/v1/client/profile", None, &cust.h()).await;
    if let Some(c) = cid.body.get("id").and_then(|v| v.as_str()).or_else(|| {
        cid.body
            .get("customer")
            .and_then(|c| c.get("id"))
            .and_then(|v| v.as_str())
    }) {
        return c.to_string();
    }
    let uid: uuid::Uuid = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(&cust.email)
        .fetch_one(&state.pool)
        .await
        .unwrap();
    pelty_database::customers::id_for_user(&state.pool, uid)
        .await
        .unwrap()
        .to_string()
}

#[tokio::test]
async fn login_as_client_audits_banner_status_and_returns_to_workspace() {
    let (app, state) = app().await;
    let admin = sess(&app, &state, "admin").await;
    let cust = sess(&app, &state, "customer").await;
    let cust_id = customer_id_for(&app, &state, &cust).await;

    let start = call(
        &app,
        "POST",
        &format!("/api/v1/admin/customers/{cust_id}/login-as"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(start.status, StatusCode::OK, "{:?}", start.body);
    assert_eq!(start.body["redirect"], "/dashboard");
    let imp = session_cookie(&start.cookies);
    let ret = return_cookie(&start.cookies);

    let status = call(
        &app,
        "GET",
        "/api/v1/auth/impersonation",
        None,
        &[("cookie", imp.as_str())],
    )
    .await;
    assert_eq!(status.body["active"], true);
    assert_eq!(status.body["admin_email"], admin.email.as_str());
    assert_eq!(status.body["customer_id"], cust_id.as_str());
    assert_eq!(
        status.body["return_path"],
        format!("/admin/customers/{cust_id}")
    );

    let csrf = start.body["csrf_token"].as_str().unwrap().to_string();
    let both = format!("{imp}; {ret}");
    let stop = call(
        &app,
        "POST",
        "/api/v1/auth/impersonation/stop",
        None,
        &[("cookie", both.as_str()), ("x-csrf-token", csrf.as_str())],
    )
    .await;
    assert_eq!(stop.body["restored"], true, "{:?}", stop.body);
    assert_eq!(
        stop.body["redirect"],
        format!("/admin/customers/{cust_id}"),
        "{:?}",
        stop.body
    );

    let admin_uid: uuid::Uuid = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(&admin.email)
        .fetch_one(&state.pool)
        .await
        .unwrap();
    let rows: Vec<(String, serde_json::Value)> = sqlx::query_as(
        "SELECT action, metadata FROM audit_logs
         WHERE actor_id = $1 AND action LIKE 'admin.impersonation%'
         ORDER BY id",
    )
    .bind(admin_uid)
    .fetch_all(&state.pool)
    .await
    .unwrap();
    assert!(
        rows.iter().any(|(a, _)| a == "admin.impersonation_started"),
        "{rows:?}"
    );
    let ended = rows
        .iter()
        .find(|(a, _)| a == "admin.impersonation_ended")
        .expect("ended audit");
    assert_eq!(ended.1["restored"], true);
    assert_eq!(ended.1["customer_id"], cust_id.as_str());
    assert_eq!(ended.1["redirect"], format!("/admin/customers/{cust_id}"));
}

#[tokio::test]
async fn login_as_staff_is_denied_and_audited() {
    let (app, state) = app().await;
    let admin = sess(&app, &state, "admin").await;
    let other = sess(&app, &state, "admin").await;
    let actor_uid: uuid::Uuid = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(&admin.email)
        .fetch_one(&state.pool)
        .await
        .unwrap();
    let other_uid: uuid::Uuid = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(&other.email)
        .fetch_one(&state.pool)
        .await
        .unwrap();

    let r = call(
        &app,
        "POST",
        &format!("/api/v1/admin/users/{other_uid}/login-as"),
        None,
        &admin.h(),
    )
    .await;
    assert!(r.status.is_client_error(), "{:?}", r.body);
    assert_eq!(r.body["error"]["code"], "error.impersonation_staff");

    let denied: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_logs
         WHERE actor_id = $1 AND action = 'admin.impersonation_denied'
           AND metadata->>'reason' = 'error.impersonation_staff'",
    )
    .bind(actor_uid)
    .fetch_one(&state.pool)
    .await
    .unwrap();
    assert!(denied >= 1, "expected denied audit");
}

#[tokio::test]
async fn nested_impersonation_is_denied() {
    let (app, state) = app().await;
    let admin = sess(&app, &state, "admin").await;
    let a = sess(&app, &state, "customer").await;
    let b = sess(&app, &state, "customer").await;
    let a_id = customer_id_for(&app, &state, &a).await;
    let b_id = customer_id_for(&app, &state, &b).await;

    let start = call(
        &app,
        "POST",
        &format!("/api/v1/admin/customers/{a_id}/login-as"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(start.status, StatusCode::OK, "{:?}", start.body);
    let imp = session_cookie(&start.cookies);
    let csrf = start.body["csrf_token"].as_str().unwrap().to_string();

    let nested = call(
        &app,
        "POST",
        &format!("/api/v1/admin/customers/{b_id}/login-as"),
        None,
        &[("cookie", imp.as_str()), ("x-csrf-token", csrf.as_str())],
    )
    .await;
    // Impersonation session is a customer: no customers.manage → 403, or nested validation.
    assert!(nested.status.is_client_error(), "{:?}", nested.body);
}

#[tokio::test]
async fn login_as_user_sets_customer_context_when_owner() {
    let (app, state) = app().await;
    let admin = sess(&app, &state, "admin").await;
    let cust = sess(&app, &state, "customer").await;
    let uid: uuid::Uuid = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(&cust.email)
        .fetch_one(&state.pool)
        .await
        .unwrap();
    let cust_id = pelty_database::customers::id_for_user(&state.pool, uid)
        .await
        .unwrap();

    let start = call(
        &app,
        "POST",
        &format!("/api/v1/admin/users/{uid}/login-as"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(start.status, StatusCode::OK, "{:?}", start.body);
    let imp = session_cookie(&start.cookies);
    let status = call(
        &app,
        "GET",
        "/api/v1/auth/impersonation",
        None,
        &[("cookie", imp.as_str())],
    )
    .await;
    assert_eq!(status.body["active"], true);
    assert_eq!(status.body["customer_id"], cust_id.to_string());
    assert_eq!(
        status.body["return_path"],
        format!("/admin/customers/{cust_id}")
    );

    // Idle status endpoint for a normal session stays inactive.
    let idle = call(&app, "GET", "/api/v1/auth/impersonation", None, &admin.h()).await;
    assert_eq!(idle.body["active"], false);
}
