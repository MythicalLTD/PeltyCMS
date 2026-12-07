//! WHMCS SendEmail: staff catalog + queue a template to one client.
use crate::common;
use axum::http::StatusCode;
use common::*;
use serde_json::json;

#[tokio::test]
async fn catalog_and_send_rejects_sensitive_disabled_and_queues() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let cust = sess(&app, &st, "customer").await;

    // Catalog is for customers.manage; clients cannot list it.
    assert_eq!(
        call(
            &app,
            "GET",
            "/api/v1/admin/customer-email-templates",
            None,
            &cust.h()
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );
    let cat = call(
        &app,
        "GET",
        "/api/v1/admin/customer-email-templates",
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(cat.status, StatusCode::OK, "{:?}", cat.body);
    let items = cat.body["items"].as_array().unwrap();
    assert!(items.len() >= 10, "{}", items.len());
    assert!(items.iter().any(|i| i["name"] == "invoice_reminder"));
    assert!(items.iter().all(|i| {
        let n = i["name"].as_str().unwrap();
        n != "password_reset" && n != "mass_mail" && i["category"] != "admin"
    }));

    let email = format!("send-{}@example.test", uuid::Uuid::new_v4());
    let c = call(
        &app,
        "POST",
        "/api/v1/admin/customers",
        Some(json!({"email": email, "first_name": "Sam", "last_name": "Client"})),
        &admin.h(),
    )
    .await;
    let cid = c.body["id"].as_str().unwrap().to_string();
    let path = format!("/api/v1/admin/customers/{cid}/emails/send");

    // Bad / sensitive / unknown templates.
    for body in [
        json!({"template": ""}),
        json!({"template": "password_reset"}),
        json!({"template": "admin_login_alert"}),
        json!({"template": "not_a_real_template"}),
        json!({"template": "invoice-reminder"}),
    ] {
        let r = call(&app, "POST", &path, Some(body), &admin.h()).await;
        assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{:?}", r.body);
        assert_eq!(r.body["error"]["code"], "error.email_template");
    }

    // Disabled template is rejected explicitly (not a silent no-op).
    assert_eq!(
        call(
            &app,
            "PUT",
            "/api/v1/admin/email-templates/invoice_reminder/enabled",
            Some(json!({"enabled": false})),
            &admin.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    let r = call(
        &app,
        "POST",
        &path,
        Some(json!({"template": "invoice_reminder"})),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{:?}", r.body);
    assert_eq!(r.body["error"]["code"], "error.email_template_disabled");
    assert_eq!(
        call(
            &app,
            "PUT",
            "/api/v1/admin/email-templates/invoice_reminder/enabled",
            Some(json!({"enabled": true})),
            &admin.h()
        )
        .await
        .status,
        StatusCode::OK
    );

    // Happy path + audit.
    let r = call(
        &app,
        "POST",
        &path,
        Some(json!({
            "template": "invoice_reminder",
            "vars": {
                "invoice_number": "INV-1",
                "total": "10.00",
                "due_date": "2026-12-01",
                "days_overdue": "3",
                "link": "https://x.test/i/1"
            }
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{:?}", r.body);
    assert_eq!(r.body["template"], "invoice_reminder");
    let mails = mails_to(&st, &email).await;
    assert!(
        mails
            .iter()
            .any(|m| m.subject.contains("INV-1") || m.text.contains("INV-1")),
        "{mails:?}"
    );
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_logs WHERE action = 'email.sent' AND target = $1",
    )
    .bind(&cid)
    .fetch_one(&st.pool)
    .await
    .unwrap();
    assert!(n >= 1, "audit email.sent missing");

    // Missing customer.
    let missing = uuid::Uuid::new_v4();
    assert_eq!(
        call(
            &app,
            "POST",
            &format!("/api/v1/admin/customers/{missing}/emails/send"),
            Some(json!({"template": "invoice_reminder"})),
            &admin.h()
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );
}
