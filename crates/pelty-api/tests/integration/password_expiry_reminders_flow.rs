//! Password max-age expiry reminder emails (staff + clients).
use crate::common::*;
use axum::http::StatusCode;
use serde_json::json;
use time::{Duration, OffsetDateTime};

#[tokio::test]
async fn password_expiry_reminder_schedule_and_mail() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let cust = sess(&app, &st, "customer").await;
    let ah = admin.h();

    let r = call(
        &app,
        "GET",
        "/api/v1/admin/security/password-expiry-reminders",
        None,
        &ah,
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["enabled"], true);
    assert_eq!(r.body["days_before"], json!([14, 7, 1]));
    assert_eq!(r.body["remind_at_expiry"], true);
    assert_eq!(r.body["include_staff"], true);
    assert_eq!(r.body["include_clients"], true);

    assert_eq!(
        call(
            &app,
            "PUT",
            "/api/v1/admin/security/password-expiry-reminders",
            Some(json!({
                "enabled": true,
                "days_before": [0],
                "remind_at_expiry": true,
                "include_staff": true,
                "include_clients": true
            })),
            &ah
        )
        .await
        .body["error"]["code"],
        "error.invalid_reminder_days"
    );

    let r = call(
        &app,
        "PUT",
        "/api/v1/admin/security/password-expiry-reminders",
        Some(json!({
            "enabled": true,
            "days_before": [7, 1],
            "remind_at_expiry": true,
            "include_staff": true,
            "include_clients": true
        })),
        &ah,
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["days_before"], json!([1, 7]));

    // Max age required; without it the job is a no-op.
    let today = OffsetDateTime::now_utc().date();
    let skip = pelty_api::password_expiry::run(&st, today).await.unwrap();
    assert_eq!(skip["skipped"], "no_max_age");

    let r = call(
        &app,
        "PUT",
        "/api/v1/admin/security/policy",
        Some(json!({
            "password_min_length": 12,
            "password_max_age_days": 90,
            "login_alerts": false
        })),
        &ah,
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    pelty_auth::policy::invalidate();

    // 86 days old → 4 days left → crosses the 7-day threshold.
    let changed = OffsetDateTime::now_utc() - Duration::days(86);
    for email in [&admin.email, &cust.email] {
        sqlx::query("UPDATE users SET password_changed_at = $2 WHERE email = $1")
            .bind(email)
            .bind(changed)
            .execute(&st.pool)
            .await
            .unwrap();
    }

    let first = pelty_api::password_expiry::run(&st, today).await.unwrap();
    assert_eq!(first["reminded"], 2, "{first}");

    let admin_mails = mails_to(&st, &admin.email).await;
    let cust_mails = mails_to(&st, &cust.email).await;
    assert!(
        admin_mails.iter().any(|m| m.subject.contains("password")
            || m.text.contains("expires")
            || m.text.contains("/sessions")),
        "staff reminder missing: {admin_mails:?}"
    );
    assert!(
        cust_mails.iter().any(|m| m.text.contains("expires")
            || m.text.contains("/sessions")
            || m.subject.to_lowercase().contains("password")),
        "client reminder missing: {cust_mails:?}"
    );

    let again = pelty_api::password_expiry::run(&st, today).await.unwrap();
    assert_eq!(again["reminded"], 0, "deduped claims: {again}");

    // Staff only: clients suppressed.
    let r = call(
        &app,
        "PUT",
        "/api/v1/admin/security/password-expiry-reminders",
        Some(json!({
            "enabled": true,
            "days_before": [14],
            "remind_at_expiry": false,
            "include_staff": true,
            "include_clients": false
        })),
        &ah,
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);

    // Fresh password ages so the 14-day threshold can fire (76 days old → 14 left).
    let changed14 = OffsetDateTime::now_utc() - Duration::days(76);
    for email in [&admin.email, &cust.email] {
        sqlx::query("UPDATE users SET password_changed_at = $2 WHERE email = $1")
            .bind(email)
            .bind(changed14)
            .execute(&st.pool)
            .await
            .unwrap();
        sqlx::query(
            "DELETE FROM password_expiry_reminders WHERE user_id = (SELECT id FROM users WHERE email = $1)",
        )
        .bind(email)
        .execute(&st.pool)
        .await
        .unwrap();
    }

    let before_admin = mails_to(&st, &admin.email).await.len();
    let before_cust = mails_to(&st, &cust.email).await.len();
    let staff_only = pelty_api::password_expiry::run(&st, today).await.unwrap();
    assert_eq!(staff_only["reminded"], 1, "{staff_only}");
    assert_eq!(mails_to(&st, &admin.email).await.len(), before_admin + 1);
    assert_eq!(mails_to(&st, &cust.email).await.len(), before_cust);

    // Day-of-expiry notice.
    let r = call(
        &app,
        "PUT",
        "/api/v1/admin/security/password-expiry-reminders",
        Some(json!({
            "enabled": true,
            "days_before": [],
            "remind_at_expiry": true,
            "include_staff": true,
            "include_clients": true
        })),
        &ah,
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);

    let expired = OffsetDateTime::now_utc() - Duration::days(91);
    for email in [&admin.email, &cust.email] {
        sqlx::query("UPDATE users SET password_changed_at = $2 WHERE email = $1")
            .bind(email)
            .bind(expired)
            .execute(&st.pool)
            .await
            .unwrap();
        sqlx::query(
            "DELETE FROM password_expiry_reminders WHERE user_id = (SELECT id FROM users WHERE email = $1)",
        )
        .bind(email)
        .execute(&st.pool)
        .await
        .unwrap();
    }
    let at_expiry = pelty_api::password_expiry::run(&st, today).await.unwrap();
    assert_eq!(at_expiry["reminded"], 2, "{at_expiry}");
}
