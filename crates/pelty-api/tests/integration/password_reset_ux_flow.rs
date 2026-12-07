//! Public password requirements + admin-initiated reset email from the client profile.
use crate::common::*;
use axum::http::StatusCode;
use serde_json::json;

#[tokio::test]
async fn public_requirements_and_admin_send_reset() {
    let (app, state) = app().await;
    let admin = sess(&app, &state, "admin").await;

    // Defaults match the bundled security.policy password rules.
    let r = call(&app, "GET", "/api/v1/auth/password/requirements", None, &[]).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["requirements"]["password_min_length"], 12);
    assert_eq!(r.body["requirements"]["require_symbol"], false);

    // Prefer a client password policy setting when present (forward-compat).
    pelty_database::settings::set(
        &state.pool,
        pelty_auth::policy::CLIENT_PASSWORD_SETTING_KEY,
        json!({
            "password_min_length": 14,
            "require_upper": true,
            "require_lower": false,
            "require_digit": true,
            "require_symbol": true
        }),
    )
    .await
    .unwrap();
    pelty_auth::policy::invalidate();
    let r = call(&app, "GET", "/api/v1/auth/password/requirements", None, &[]).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["requirements"]["password_min_length"], 14);
    assert_eq!(r.body["requirements"]["require_upper"], true);
    assert_eq!(r.body["requirements"]["require_digit"], true);
    assert_eq!(r.body["requirements"]["require_symbol"], true);

    // Create a client with a login, then admin-send a reset email.
    let client_email = email();
    let create_pw = format!("{}{}", "Client-Invite-", "Pass-9x");
    let created = call(
        &app,
        "POST",
        "/api/v1/admin/customers",
        Some(json!({
            "email": client_email,
            "login": "password",
            "password": create_pw,
            "first_name": "Reset",
            "last_name": "Client"
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{:?}", created.body);
    let cid = created.body["id"].as_str().unwrap().to_string();

    let before = mails_to(&state, &client_email).await.len();
    let r = call(
        &app,
        "POST",
        &format!("/api/v1/admin/customers/{cid}/send-password-reset"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["ok"], true);
    assert_eq!(r.body["email"], client_email);

    let mails = mails_to(&state, &client_email).await;
    let reset_mails: Vec<_> = mails
        .iter()
        .filter(|m| m.text.contains("reset-password"))
        .collect();
    assert_eq!(
        reset_mails.len(),
        before + 1,
        "admin must enqueue a reset mail"
    );
    let tok = token_from(reset_mails.last().unwrap());
    let new_pw = format!("{}{}", "Brand-New-Pass-", "456z");
    let reset = call(
        &app,
        "POST",
        "/api/v1/auth/password/reset",
        Some(json!({ "token": tok, "password": new_pw })),
        &[],
    )
    .await;
    assert_eq!(reset.status, StatusCode::NO_CONTENT, "{:?}", reset.body);
    assert_eq!(
        call(
            &app,
            "POST",
            "/api/v1/auth/login",
            Some(json!({ "email": client_email, "password": new_pw })),
            &[]
        )
        .await
        .status,
        StatusCode::OK
    );

    // Customers without a login cannot receive a reset.
    let no_login = call(
        &app,
        "POST",
        "/api/v1/admin/customers",
        Some(json!({ "email": email(), "organization": "Billing Only" })),
        &admin.h(),
    )
    .await;
    assert_eq!(no_login.status, StatusCode::OK, "{:?}", no_login.body);
    let nid = no_login.body["id"].as_str().unwrap();
    let r = call(
        &app,
        "POST",
        &format!("/api/v1/admin/customers/{nid}/send-password-reset"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(r.body["error"]["code"], "error.customer_no_login");

    // Customers cannot trigger admin send-reset.
    let cust = sess(&app, &state, "customer").await;
    let r = call(
        &app,
        "POST",
        &format!("/api/v1/admin/customers/{cid}/send-password-reset"),
        None,
        &cust.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);

    // Restore defaults for later suites.
    let _ = sqlx::query("DELETE FROM system_settings WHERE key = $1")
        .bind(pelty_auth::policy::CLIENT_PASSWORD_SETTING_KEY)
        .execute(&state.pool)
        .await;
    pelty_auth::policy::invalidate();
}
