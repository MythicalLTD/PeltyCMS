//! Post-close ticket feedback request email (setting + catalog template).
use crate::common;
use axum::http::StatusCode;
use common::*;
use serde_json::json;

const SUPPORT: &str = "00000000-0000-0000-0002-000000000001";

#[tokio::test]
async fn close_mails_feedback_once_when_enabled() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let cust = sess(&app, &st, "customer").await;

    // Staff only for the setting.
    assert_eq!(
        call(
            &app,
            "GET",
            "/api/v1/admin/settings/ticket-feedback-request",
            None,
            &cust.h()
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );
    let g = call(
        &app,
        "GET",
        "/api/v1/admin/settings/ticket-feedback-request",
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(g.status, StatusCode::OK, "{:?}", g.body);
    assert_eq!(g.body["enabled"], true);

    // Catalog includes the template (WHMCS-style support mail).
    let catalog = call(
        &app,
        "GET",
        "/api/v1/admin/email-templates",
        None,
        &admin.h(),
    )
    .await;
    assert!(
        catalog.body["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["name"] == "ticket_feedback_request" && i["category"] == "support"),
        "{:?}",
        catalog.body["items"]
    );

    let r = call(
        &app,
        "POST",
        "/api/v1/client/tickets",
        Some(json!({"department_id": SUPPORT, "subject": "rate me", "body": "help"})),
        &cust.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let id = r.body["ticket"]["id"].as_str().unwrap().to_string();

    // Staff reply so the client ratings UI is available on the ticket page.
    assert_eq!(
        call(
            &app,
            "POST",
            &format!("/api/v1/admin/tickets/{id}/reply"),
            Some(json!({"body": "Fixed"})),
            &admin.h()
        )
        .await
        .status,
        StatusCode::OK
    );

    let r = call(
        &app,
        "PATCH",
        &format!("/api/v1/admin/tickets/{id}"),
        Some(json!({"status": "closed"})),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["ticket"]["status"], "closed");

    let mails = mails_to(&st, &cust.email).await;
    let feedback: Vec<_> = mails
        .iter()
        .filter(|m| m.subject.contains("How did we do"))
        .collect();
    assert_eq!(
        feedback.len(),
        1,
        "{:?}",
        mails.iter().map(|m| &m.subject).collect::<Vec<_>>()
    );
    assert!(
        feedback[0].text.contains(&format!("/tickets/{id}"))
            || feedback[0].html.contains(&format!("/tickets/{id}")),
        "link should point at client ticket ratings UI: {}",
        feedback[0].text
    );

    // Closing again (or another close path) must not re-send.
    let before = mails_to(&st, &cust.email).await.len();
    let _ = call(
        &app,
        "PATCH",
        &format!("/api/v1/admin/tickets/{id}"),
        Some(json!({"status": "closed"})),
        &admin.h(),
    )
    .await;
    assert_eq!(mails_to(&st, &cust.email).await.len(), before);

    // Disable: a new closed ticket must not get the mail.
    assert_eq!(
        call(
            &app,
            "PUT",
            "/api/v1/admin/settings/ticket-feedback-request",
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
        "/api/v1/client/tickets",
        Some(json!({"department_id": SUPPORT, "subject": "no mail", "body": "x"})),
        &cust.h(),
    )
    .await;
    let id2 = r.body["ticket"]["id"].as_str().unwrap().to_string();
    call(
        &app,
        "POST",
        &format!("/api/v1/admin/tickets/{id2}/reply"),
        Some(json!({"body": "ok"})),
        &admin.h(),
    )
    .await;
    let before = mails_to(&st, &cust.email)
        .await
        .into_iter()
        .filter(|m| m.subject.contains("How did we do"))
        .count();
    call(
        &app,
        "PATCH",
        &format!("/api/v1/admin/tickets/{id2}"),
        Some(json!({"status": "closed"})),
        &admin.h(),
    )
    .await;
    let after = mails_to(&st, &cust.email)
        .await
        .into_iter()
        .filter(|m| m.subject.contains("How did we do"))
        .count();
    assert_eq!(after, before, "disabled setting must skip feedback mail");

    // Restore default for other tests sharing the DB.
    let _ = call(
        &app,
        "PUT",
        "/api/v1/admin/settings/ticket-feedback-request",
        Some(json!({"enabled": true})),
        &admin.h(),
    )
    .await;
}
