//! WHMCS-parity client login history: record successful sign-ins and list them
//! for the client and for staff on the customer profile.
use crate::common::*;
use axum::http::StatusCode;
use serde_json::json;

#[tokio::test]
async fn client_and_admin_see_successful_logins() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let alice = sess(&app, &st, "customer").await;

    // Ensure the customer profile exists (id_for_user on first client call).
    let prof = call(&app, "GET", "/api/v1/client/profile", None, &alice.h()).await;
    assert_eq!(prof.status, StatusCode::OK, "{:?}", prof.body);
    let cust = prof.body["id"].as_str().unwrap().to_string();

    // Second successful login adds another history row.
    let again = call(
        &app,
        "POST",
        "/api/v1/auth/login",
        Some(json!({"email": alice.email, "password": "Very-Long-Pass-123"})),
        &[],
    )
    .await;
    assert_eq!(again.status, StatusCode::OK, "{:?}", again.body);

    let mine = call(
        &app,
        "GET",
        "/api/v1/client/login-history",
        None,
        &alice.h(),
    )
    .await;
    assert_eq!(mine.status, StatusCode::OK, "{:?}", mine.body);
    let items = mine.body["items"].as_array().unwrap();
    assert!(items.len() >= 2, "{:?}", mine.body);
    assert!(items
        .iter()
        .all(|e| e["id"].is_string() && e["created_at"].is_string()));

    // Staff can list the same history on the customer.
    let admin_hist = call(
        &app,
        "GET",
        &format!("/api/v1/admin/customers/{cust}/login-history?limit=20"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(admin_hist.status, StatusCode::OK, "{:?}", admin_hist.body);
    let admin_items = admin_hist.body["items"].as_array().unwrap();
    assert!(admin_items.len() >= 2, "{:?}", admin_hist.body);

    // Clients cannot read another customer's history.
    assert_eq!(
        call(
            &app,
            "GET",
            &format!("/api/v1/admin/customers/{cust}/login-history"),
            None,
            &alice.h(),
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );

    // Missing customer → 404.
    assert_eq!(
        call(
            &app,
            "GET",
            "/api/v1/admin/customers/00000000-0000-4000-8000-000000000000/login-history",
            None,
            &admin.h(),
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn staff_logins_are_not_client_history() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let hist = call(
        &app,
        "GET",
        "/api/v1/client/login-history",
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(hist.status, StatusCode::OK, "{:?}", hist.body);
    assert_eq!(hist.body["items"], json!([]));
}
