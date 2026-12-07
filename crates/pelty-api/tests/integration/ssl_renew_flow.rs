//! SSL product expiry reminders (`ssl.daily`) and host renew allowlist.
use crate::common;
use axum::http::StatusCode;
use common::*;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

#[tokio::test]
async fn expiry_reminder_once_per_threshold() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let cust = sess(&app, &st, "customer").await;
    // Ensure the customer row exists (created lazily on first client call).
    call(&app, "GET", "/api/v1/client/services", None, &cust.h()).await;

    assert!(
        pelty_api::routes::modules_ext::CLIENT_ACTIONS.contains(&"renew"),
        "client renew action allowlisted"
    );

    let (pid, _, _) = seed_product(&app, &admin).await;
    // Module may not be WASM-loaded in this suite; stamp product.module directly.
    sqlx::query(
        "UPDATE products SET module = 'ssl_reseller',
            module_config = jsonb_build_object('ssl_product', 'positivessl')
         WHERE id = $1::uuid",
    )
    .bind(Uuid::parse_str(&pid).unwrap())
    .execute(&st.pool)
    .await
    .unwrap();

    let today = OffsetDateTime::now_utc().date();
    let expires = today + Duration::days(7);
    // cancel_at before expiry → reminders only (skip auto-renew attempt).
    let cancel_at = today + Duration::days(1);
    let sid: Uuid = sqlx::query_scalar(
        "INSERT INTO services (id, customer_id, product_id, status, cycle, currency, recurring_amount,
            next_due_date, cancel_at, remote_id, module_data)
         SELECT gen_random_uuid(), c.id, $2::uuid, 'active', 'annual', c.currency, 0,
            $3, $4, 'ord-77',
            jsonb_build_object('domain', 'shop.example', 'status', 'active', 'valid_until', $5::text)
         FROM customers c JOIN users u ON u.id = c.owner_user_id WHERE u.email = $1
         RETURNING id",
    )
    .bind(&cust.email)
    .bind(Uuid::parse_str(&pid).unwrap())
    .bind(today + Duration::days(30))
    .bind(cancel_at)
    .bind(expires.to_string())
    .fetch_one(&st.pool)
    .await
    .unwrap();

    let st1 = pelty_api::ssl_renew::daily(&st, today).await.unwrap();
    assert!(st1.reminders >= 1, "{st1:?}");
    assert_eq!(st1.renew_failed, 0);

    let claimed: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ssl_service_reminders WHERE service_id = $1 AND days_before = 7",
    )
    .bind(sid)
    .fetch_one(&st.pool)
    .await
    .unwrap();
    assert_eq!(claimed, 1);

    // Drain the mail queue; template subject comes from locales.
    let mails = mails_to(&st, &cust.email).await;
    let all = mailbox().sent.lock().unwrap().clone();
    assert!(
        mails
            .iter()
            .any(|m| m.subject.contains("SSL") || m.subject.contains("shop.example"))
            || all.iter().any(|m| {
                m.subject.contains("SSL")
                    || m.subject.contains("shop.example")
                    || m.text.contains("shop.example")
            }),
        "expected SSL expiry mail; to={} mails={mails:?} all={all:?}",
        cust.email
    );

    // Idempotent for this service: claim stays unique.
    let st2 = pelty_api::ssl_renew::daily(&st, today).await.unwrap();
    let claimed2: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ssl_service_reminders WHERE service_id = $1 AND days_before = 7",
    )
    .bind(sid)
    .fetch_one(&st.pool)
    .await
    .unwrap();
    assert_eq!(
        claimed2, 1,
        "second daily pass must not re-claim; stats={st2:?}"
    );

    // Automation lists the daily SSL task.
    let tasks = call(
        &app,
        "GET",
        "/api/v1/admin/automation/tasks",
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(tasks.status, StatusCode::OK, "{:?}", tasks.body);
    let names: Vec<_> = tasks.body["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    assert!(
        names.iter().any(|n| *n == pelty_api::ssl_renew::DAILY_JOB),
        "{names:?}"
    );
}
