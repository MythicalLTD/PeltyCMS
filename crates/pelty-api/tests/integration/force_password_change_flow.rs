//! Admin force-password-change + client must-change gate (WHMCS parity).
use crate::common;
use axum::http::StatusCode;
use common::*;
use serde_json::json;

#[tokio::test]
async fn admin_force_password_change_gates_until_changed() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let cust = sess(&app, &st, "customer").await;
    let pw = "Very-Long-Pass-123";

    let me = call(&app, "GET", "/api/v1/auth/me", None, &cust.h()).await;
    assert_eq!(me.status, StatusCode::OK, "{:?}", me.body);
    assert_eq!(me.body["must_change_password"], false);
    let uid = me.body["id"].as_str().expect("id").to_string();

    let r = call(
        &app,
        "POST",
        &format!("/api/v1/admin/users/{uid}/force-password-change"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["ok"], true);

    let me = call(&app, "GET", "/api/v1/auth/me", None, &cust.h()).await;
    assert_eq!(me.status, StatusCode::OK, "{:?}", me.body);
    assert_eq!(me.body["must_change_password"], true);

    let blocked = call(
        &app,
        "GET",
        "/api/v1/client/invoices",
        None,
        &cust.h(),
    )
    .await;
    assert_eq!(blocked.status, StatusCode::FORBIDDEN, "{:?}", blocked.body);
    assert_eq!(
        blocked.body["error"]["code"],
        "error.password_change_required"
    );

    let access = call(&app, "GET", "/api/v1/client/access", None, &cust.h()).await;
    assert_eq!(access.status, StatusCode::OK, "{:?}", access.body);

    let bad = call(
        &app,
        "POST",
        "/api/v1/auth/password/change",
        Some(json!({
            "current_password": pw,
            "new_password": pw
        })),
        &cust.h(),
    )
    .await;
    assert_eq!(bad.body["error"]["code"], "error.password_reused");

    let ok = call(
        &app,
        "POST",
        "/api/v1/auth/password/change",
        Some(json!({
            "current_password": pw,
            "new_password": "Another-Long-Pass-456"
        })),
        &cust.h(),
    )
    .await;
    assert_eq!(ok.status, StatusCode::NO_CONTENT, "{:?}", ok.body);

    let me = call(&app, "GET", "/api/v1/auth/me", None, &cust.h()).await;
    assert_eq!(me.status, StatusCode::OK, "{:?}", me.body);
    assert_eq!(me.body["must_change_password"], false);

    let invoices = call(
        &app,
        "GET",
        "/api/v1/client/invoices",
        None,
        &cust.h(),
    )
    .await;
    assert_eq!(invoices.status, StatusCode::OK, "{:?}", invoices.body);
}

#[tokio::test]
async fn customer_force_password_change_endpoint() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let (_, _, email) = login_new(&app, &st, "customer").await;
    let uid: uuid::Uuid = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(&email)
        .fetch_one(&st.pool)
        .await
        .unwrap();
    let cid = pelty_database::customers::id_for_user(&st.pool, uid)
        .await
        .expect("customer");

    let r = call(
        &app,
        "POST",
        &format!("/api/v1/admin/customers/{cid}/force-password-change"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);

    let forced: bool =
        sqlx::query_scalar("SELECT force_password_change FROM users WHERE id = $1")
            .bind(uid)
            .fetch_one(&st.pool)
            .await
            .unwrap();
    assert!(forced);
}
