use crate::common;
use axum::http::StatusCode;
use common::*;
use time::OffsetDateTime;

#[tokio::test]
async fn email_log_records_views_resends_and_scopes() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let cust = sess(&app, &st, "customer").await;
    let other = sess(&app, &st, "customer").await;

    pelty_api::mail::enqueue(
        &st,
        "cart_abandoned",
        "en",
        &cust.email,
        pelty_api::mail::vars(&[("link", "https://x.test/cart")]),
    )
    .await
    .unwrap();
    pelty_api::mail::enqueue(
        &st,
        "password_reset",
        "en",
        &cust.email,
        pelty_api::mail::vars(&[("link", "https://x.test/secret-token")]),
    )
    .await
    .unwrap();
    assert_eq!(mails_to(&st, &cust.email).await.len(), 2);

    // Client sees own history, newest first; security mail body is redacted.
    let l = call(&app, "GET", "/api/v1/client/emails", None, &cust.h()).await;
    assert_eq!(l.status, StatusCode::OK, "{:?}", l.body);
    let items = l.body["items"].as_array().unwrap().clone();
    assert_eq!(items.len(), 2);
    assert!(items.iter().all(|i| i["status"] == "sent"));
    let reset = items
        .iter()
        .find(|i| i["template"] == "password_reset")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let cart = items
        .iter()
        .find(|i| i["template"] == "cart_abandoned")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let d = call(
        &app,
        "GET",
        &format!("/api/v1/client/emails/{reset}"),
        None,
        &cust.h(),
    )
    .await;
    assert_eq!(d.body["body_text"], "[redacted]");
    assert!(!d.body.to_string().contains("secret-token"));
    let d = call(
        &app,
        "GET",
        &format!("/api/v1/client/emails/{cart}"),
        None,
        &cust.h(),
    )
    .await;
    assert!(
        d.body["body_text"]
            .as_str()
            .unwrap()
            .contains("https://x.test/cart"),
        "{:?}",
        d.body
    );

    // Another client can't read it, nor list it.
    assert_eq!(
        call(
            &app,
            "GET",
            &format!("/api/v1/client/emails/{cart}"),
            None,
            &other.h()
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(&app, "GET", "/api/v1/client/emails", None, &other.h())
            .await
            .body["total"],
        0
    );
    // Customers can't use the admin log.
    assert_eq!(
        call(&app, "GET", "/api/v1/admin/email-log", None, &cust.h())
            .await
            .status,
        StatusCode::FORBIDDEN
    );

    // Admin search + resend; security mails can't be resent.
    let a = call(
        &app,
        "GET",
        &format!("/api/v1/admin/email-log?q={}", cust.email),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(a.body["total"], 2, "{:?}", a.body);
    assert_eq!(
        call(
            &app,
            "POST",
            &format!("/api/v1/admin/email-log/{reset}/resend"),
            None,
            &admin.h()
        )
        .await
        .status,
        StatusCode::CONFLICT
    );
    assert_eq!(
        call(
            &app,
            "POST",
            &format!("/api/v1/admin/email-log/{cart}/resend"),
            None,
            &admin.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    let m = mails_to(&st, &cust.email).await;
    assert_eq!(m.len(), 3, "resend delivered");
    assert!(m.last().unwrap().text.contains("https://x.test/cart"));
    assert_eq!(
        call(&app, "GET", "/api/v1/client/emails", None, &cust.h())
            .await
            .body["total"],
        3
    );
}

#[tokio::test]
async fn email_log_admin_filters_to_subject_status_date() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let tag = uuid::Uuid::new_v4().simple().to_string()[..8].to_string();
    let to_a = format!("alpha-{tag}@pelty.test");
    let to_b = format!("beta-{tag}@pelty.test");
    let subj_ok = format!("Invoice {tag}");
    let subj_fail = format!("Alert {tag}");

    let insert = |recipient: String,
                  subject: String,
                  status: &'static str,
                  created: OffsetDateTime| {
        let pool = st.pool.clone();
        async move {
            sqlx::query(
                "INSERT INTO email_log (recipient, template, locale, subject, body_text, status, error, mailer, created_at)
                 VALUES ($1, 'filter_probe', 'en', $2, 'body', $3, CASE WHEN $3 = 'failed' THEN 'boom' END, 'mock', $4)",
            )
            .bind(recipient)
            .bind(subject)
            .bind(status)
            .bind(created)
            .execute(&pool)
            .await
            .unwrap();
        }
    };

    let mid = OffsetDateTime::parse(
        "2025-06-15T12:00:00Z",
        &time::format_description::well_known::Rfc3339,
    )
    .unwrap();
    let early = OffsetDateTime::parse(
        "2025-01-10T12:00:00Z",
        &time::format_description::well_known::Rfc3339,
    )
    .unwrap();
    let late = OffsetDateTime::parse(
        "2025-11-20T12:00:00Z",
        &time::format_description::well_known::Rfc3339,
    )
    .unwrap();

    insert(to_a.clone(), subj_ok.clone(), "sent", mid).await;
    insert(to_a.clone(), subj_fail.clone(), "failed", early).await;
    insert(to_b.clone(), subj_ok.clone(), "sent", late).await;

    let get = |qs: String| {
        let app = &app;
        let admin = &admin;
        async move {
            call(
                app,
                "GET",
                &format!("/api/v1/admin/email-log?{qs}"),
                None,
                &admin.h(),
            )
            .await
        }
    };

    let by_to = get(format!("to={to_a}")).await;
    assert_eq!(by_to.status, StatusCode::OK, "{:?}", by_to.body);
    assert_eq!(by_to.body["total"], 2, "{:?}", by_to.body);
    assert!(by_to.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .all(|i| i["recipient"] == to_a));

    let by_subj = get(format!("subject=Invoice%20{tag}")).await;
    assert_eq!(by_subj.body["total"], 2, "{:?}", by_subj.body);
    assert!(by_subj.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .all(|i| i["subject"].as_str().unwrap().contains("Invoice")));

    let failed = get(format!("to={to_a}&status=failed")).await;
    assert_eq!(failed.body["total"], 1, "{:?}", failed.body);
    assert_eq!(failed.body["items"][0]["status"], "failed");
    assert_eq!(failed.body["items"][0]["subject"], subj_fail);

    let ranged = get(format!("subject={tag}&from=2025-06-01&until=2025-06-30")).await;
    assert_eq!(ranged.body["total"], 1, "{:?}", ranged.body);
    assert_eq!(ranged.body["items"][0]["recipient"], to_a);
    assert_eq!(ranged.body["items"][0]["status"], "sent");

    // Alias: recipient= and to_date=
    let alias = get(format!(
        "recipient={to_b}&from=2025-11-01&to_date=2025-11-30"
    ))
    .await;
    assert_eq!(alias.body["total"], 1, "{:?}", alias.body);
    assert_eq!(alias.body["items"][0]["recipient"], to_b);

    assert_eq!(
        get("status=bogus".into()).await.status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        get("from=2025-12-01&until=2025-01-01".into()).await.status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
}
