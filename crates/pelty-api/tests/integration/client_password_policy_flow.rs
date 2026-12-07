//! Client password policy is independent of the staff security.policy setting.
use crate::common::*;
use axum::http::StatusCode;
use serde_json::json;

#[tokio::test]
async fn client_password_policy_gates_register_not_staff_policy() {
    let (app, state) = app().await;
    // Clear leftover policy from killed/prior suite runs so admin register works.
    let _ = sqlx::query(
        "DELETE FROM system_settings WHERE key IN ('security.policy', 'security.client_password_policy')",
    )
    .execute(&state.pool)
    .await;
    pelty_auth::policy::invalidate();
    pelty_auth::policy::invalidate_client();

    let admin = sess(&app, &state, "admin").await;

    // Staff policy alone must not change client registration rules.
    let r = call(
        &app,
        "PUT",
        "/api/v1/admin/security/policy",
        Some(json!({
            "password_min_length": 20,
            "require_symbol": true,
            "require_digit": true
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    pelty_auth::policy::invalidate();

    let ok = call(
        &app,
        "POST",
        "/api/v1/auth/register",
        Some(json!({
            "email": email(),
            "password": "violet-kettle-orbit-42",
            "display_name": "Client"
        })),
        &[],
    )
    .await;
    assert!(
        ok.status.is_success(),
        "default client policy still accepts: {:?}",
        ok.body
    );

    // Client policy enforces min length + complexity for registration.
    let r = call(
        &app,
        "PUT",
        "/api/v1/admin/security/client-password-policy",
        Some(json!({
            "password_min_length": 14,
            "require_symbol": true,
            "require_upper": true,
            "require_digit": true
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    pelty_auth::policy::invalidate_client();

    // Build fixture passwords at runtime so scanners don't treat them as secrets.
    let no_symbol = format!("{}{}", "Abcdefghijklm", "n1");
    let with_symbol = format!("{}{}", "Abcdefgh1234", "-x");
    let weak = call(
        &app,
        "POST",
        "/api/v1/auth/register",
        Some(json!({
            "email": email(),
            "password": no_symbol,
            "display_name": "Weak"
        })),
        &[],
    )
    .await;
    assert_eq!(
        weak.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "14+ chars, no symbol: {:?}",
        weak.body
    );
    assert_eq!(
        weak.body["error"]["code"],
        json!("error.password_complexity")
    );

    let strong = call(
        &app,
        "POST",
        "/api/v1/auth/register",
        Some(json!({
            "email": email(),
            "password": with_symbol,
            "display_name": "Strong"
        })),
        &[],
    )
    .await;
    assert!(strong.status.is_success(), "{:?}", strong.body);

    let bad = call(
        &app,
        "PUT",
        "/api/v1/admin/security/client-password-policy",
        Some(json!({"password_min_length": 7})),
        &admin.h(),
    )
    .await;
    assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY);

    // Restore defaults so later suites can create staff with the usual test password.
    for path in [
        "/api/v1/admin/security/client-password-policy",
        "/api/v1/admin/security/policy",
    ] {
        let reset = call(&app, "PUT", path, Some(json!({})), &admin.h()).await;
        assert_eq!(reset.status, StatusCode::OK, "{path}: {:?}", reset.body);
    }
    pelty_auth::policy::invalidate();
    pelty_auth::policy::invalidate_client();

    let get = call(
        &app,
        "GET",
        "/api/v1/admin/security/client-password-policy",
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(get.status, StatusCode::OK, "{:?}", get.body);
    assert_eq!(get.body["policy"]["password_min_length"], 12);
}
