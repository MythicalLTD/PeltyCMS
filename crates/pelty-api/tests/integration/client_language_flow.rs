//! Preferred language: client `/auth/locale`, admin PATCH, workspace + mail/PDF locale.
use crate::common::*;
use axum::http::StatusCode;
use serde_json::json;

#[tokio::test]
async fn client_and_admin_preferred_language_drive_recipient_locale() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let cust = sess(&app, &st, "customer").await;

    // Client persists a preference from the account settings API.
    let r = call(
        &app,
        "PUT",
        "/api/v1/auth/locale",
        Some(json!({"locale": "ro"})),
        &cust.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{:?}", r.body);

    let me = call(&app, "GET", "/api/v1/auth/me", None, &cust.h()).await;
    assert_eq!(me.body["locale"], "ro");

    let uid: uuid::Uuid = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(&cust.email)
        .fetch_one(&st.pool)
        .await
        .expect("user");
    let cid = pelty_database::customers::id_for_user(&st.pool, uid)
        .await
        .expect("customer");

    let recip = pelty_database::overdue::recipient(&st.pool, cid)
        .await
        .expect("recipient")
        .expect("row");
    assert_eq!(recip.2.as_deref(), Some("ro"));

    let locale = pelty_api::mail::customer_locale(&st, cid)
        .await
        .expect("customer_locale");
    assert_eq!(locale, "ro");

    // Workspace surfaces the preferred language for staff.
    let ws = call(
        &app,
        "GET",
        &format!("/api/v1/admin/customers/{cid}/workspace"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(ws.status, StatusCode::OK, "{:?}", ws.body);
    assert_eq!(ws.body["customer"]["locale"], "ro");

    // Staff can change it (and clear back to default).
    let r = call(
        &app,
        "PATCH",
        &format!("/api/v1/admin/customers/{cid}"),
        Some(json!({"locale": "de"})),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let me = call(&app, "GET", "/api/v1/auth/me", None, &cust.h()).await;
    assert_eq!(me.body["locale"], "de");
    assert_eq!(
        pelty_api::mail::customer_locale(&st, cid).await.unwrap(),
        "de"
    );

    let r = call(
        &app,
        "PATCH",
        &format!("/api/v1/admin/customers/{cid}"),
        Some(json!({"locale": ""})),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let me = call(&app, "GET", "/api/v1/auth/me", None, &cust.h()).await;
    assert!(me.body["locale"].is_null(), "{:?}", me.body);
    assert_eq!(
        pelty_api::mail::customer_locale(&st, cid).await.unwrap(),
        st.cfg.default_locale
    );

    // Unknown locale is refused for both client and admin.
    let r = call(
        &app,
        "PUT",
        "/api/v1/auth/locale",
        Some(json!({"locale": "zz"})),
        &cust.h(),
    )
    .await;
    assert_eq!(r.body["error"]["code"], "error.unknown_locale");
    let r = call(
        &app,
        "PATCH",
        &format!("/api/v1/admin/customers/{cid}"),
        Some(json!({"locale": "zz"})),
        &admin.h(),
    )
    .await;
    assert_eq!(r.body["error"]["code"], "error.invalid_locale");

    // Customers without a login cannot have a language set.
    let e = email();
    let r = call(
        &app,
        "POST",
        "/api/v1/admin/customers",
        Some(json!({"email": e, "organization": "NoLogin Co"})),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let bare = r.body["id"].as_str().unwrap().to_string();
    let r = call(
        &app,
        "PATCH",
        &format!("/api/v1/admin/customers/{bare}"),
        Some(json!({"locale": "ro"})),
        &admin.h(),
    )
    .await;
    assert_eq!(r.body["error"]["code"], "error.customer_no_login");
}
