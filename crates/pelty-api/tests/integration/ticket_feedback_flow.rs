use crate::common;
use axum::http::StatusCode;
use common::*;
use serde_json::json;

#[tokio::test]
async fn post_close_feedback_mail_once() {
    let (app, state) = app().await;
    let admin = sess(&app, &state, "admin").await;
    let cust = sess(&app, &state, "customer").await;
    let dep = call(
        &app,
        "POST",
        "/api/v1/admin/ticket-departments",
        Some(json!({"name": format!("FB {}", uuid::Uuid::new_v4().simple())})),
        &admin.h(),
    )
    .await;
    let dep = dep.body["id"].as_str().unwrap();
    let tid = call(
        &app,
        "POST",
        "/api/v1/client/tickets",
        Some(json!({"department_id": dep, "subject": "help", "body": "please"})),
        &cust.h(),
    )
    .await;
    let tid = tid.body["ticket"]["id"].as_str().unwrap();
    call(
        &app,
        "POST",
        &format!("/api/v1/admin/tickets/{tid}/reply"),
        Some(json!({"body": "sure"})),
        &admin.h(),
    )
    .await;
    let r = call(
        &app,
        "PATCH",
        &format!("/api/v1/admin/tickets/{tid}"),
        Some(json!({"status": "closed"})),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK);
    async fn feedback_mails(state: &pelty_api::AppState, email: &str) -> usize {
        mails_to(state, email)
            .await
            .into_iter()
            .filter(|m| m.subject.contains("How did we do"))
            .count()
    }
    assert_eq!(feedback_mails(&state, &cust.email).await, 1);
    call(
        &app,
        "PATCH",
        &format!("/api/v1/admin/tickets/{tid}"),
        Some(json!({"priority": "high"})),
        &admin.h(),
    )
    .await;
    assert_eq!(
        feedback_mails(&state, &cust.email).await,
        1,
        "re-patching a closed ticket must not resend feedback"
    );
    let r = call(
        &app,
        "POST",
        &format!("/api/v1/client/tickets/{tid}/rate"),
        Some(json!({"rating": 5, "comment": "thanks"})),
        &cust.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK);
    let r = call(
        &app,
        "GET",
        &format!("/api/v1/admin/tickets/{tid}"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(r.body["ticket"]["rating"], 5);
    assert_eq!(r.body["ticket"]["rating_comment"], "thanks");
}

#[tokio::test]
async fn client_close_then_rate() {
    let (app, state) = app().await;
    let admin = sess(&app, &state, "admin").await;
    let cust = sess(&app, &state, "customer").await;
    let dep = call(
        &app,
        "POST",
        "/api/v1/admin/ticket-departments",
        Some(json!({"name": format!("CC {}", uuid::Uuid::new_v4().simple())})),
        &admin.h(),
    )
    .await;
    let dep = dep.body["id"].as_str().unwrap();
    let tid = call(
        &app,
        "POST",
        "/api/v1/client/tickets",
        Some(json!({"department_id": dep, "subject": "done", "body": "x"})),
        &cust.h(),
    )
    .await;
    let tid = tid.body["ticket"]["id"].as_str().unwrap();
    call(
        &app,
        "POST",
        &format!("/api/v1/admin/tickets/{tid}/reply"),
        Some(json!({"body": "ok"})),
        &admin.h(),
    )
    .await;
    let bad = call(
        &app,
        "POST",
        &format!("/api/v1/client/tickets/{tid}/rate"),
        Some(json!({"rating": 3})),
        &cust.h(),
    )
    .await;
    assert_eq!(bad.body["error"]["code"], "error.ticket_not_rateable");
    call(
        &app,
        "POST",
        &format!("/api/v1/client/tickets/{tid}/close"),
        None,
        &cust.h(),
    )
    .await;
    let mails = mails_to(&state, &cust.email).await;
    assert!(mails.iter().any(|m| m.subject.contains("How did we do")));
    let r = call(
        &app,
        "POST",
        &format!("/api/v1/client/tickets/{tid}/rate"),
        Some(json!({"rating": 4, "comment": "fine"})),
        &cust.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK);
}