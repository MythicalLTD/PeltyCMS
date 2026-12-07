use crate::common;
use axum::http::StatusCode;
use common::*;
use serde_json::json;

#[tokio::test]
async fn transfer_escalates_and_rejects_same_department() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let cust = sess(&app, &st, "customer").await;
    let (ah, ch) = (admin.h(), cust.h());

    let mkdep = |n: &str| {
        call(
            &app,
            "POST",
            "/api/v1/admin/ticket-departments",
            Some(json!({"name": format!("{n} {}", uuid::Uuid::new_v4().simple())})),
            &ah,
        )
    };
    let from = mkdep("From").await.body["id"].as_str().unwrap().to_string();
    let to = mkdep("To").await.body["id"].as_str().unwrap().to_string();

    let r = call(
        &app,
        "POST",
        "/api/v1/client/tickets",
        Some(
            json!({"department_id": from, "subject": "Need L2", "body": "help", "priority": "low"}),
        ),
        &ch,
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let tid = r.body["ticket"]["id"].as_str().unwrap().to_string();

    // Assign so transfer can clear it.
    let me = call(&app, "GET", "/api/v1/auth/me", None, &ah).await;
    let uid = me.body["user"]["id"]
        .as_str()
        .or(me.body["id"].as_str())
        .unwrap()
        .to_string();
    let r = call(
        &app,
        "PATCH",
        &format!("/api/v1/admin/tickets/{tid}"),
        Some(json!({"assigned_to": uid})),
        &ah,
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["ticket"]["assigned_to"], uid);

    // Clients cannot transfer.
    assert_eq!(
        call(
            &app,
            "POST",
            &format!("/api/v1/admin/tickets/{tid}/transfer"),
            Some(json!({"department_id": to})),
            &ch,
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );

    // Same department rejected.
    let r = call(
        &app,
        "POST",
        &format!("/api/v1/admin/tickets/{tid}/transfer"),
        Some(json!({"department_id": from, "escalate": true})),
        &ah,
    )
    .await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{:?}", r.body);
    assert_eq!(r.body["error"]["code"], "error.ticket_transfer_same");

    // Inactive / unknown department rejected.
    let inactive = mkdep("Off").await.body["id"].as_str().unwrap().to_string();
    let r = call(
        &app,
        "PUT",
        &format!("/api/v1/admin/ticket-departments/{inactive}"),
        Some(json!({"name": "Off", "is_active": false})),
        &ah,
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let r = call(
        &app,
        "POST",
        &format!("/api/v1/admin/tickets/{tid}/transfer"),
        Some(json!({"department_id": inactive})),
        &ah,
    )
    .await;
    assert_eq!(r.body["error"]["code"], "error.invalid_department");

    // Transfer with escalate, priority bump, and a public message.
    let r = call(
        &app,
        "POST",
        &format!("/api/v1/admin/tickets/{tid}/transfer"),
        Some(json!({
            "department_id": to,
            "escalate": true,
            "priority": "high",
            "message": "Handing this to tier 2.",
            "suppress_email": true,
        })),
        &ah,
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let tk = &r.body["ticket"];
    assert_eq!(tk["department_id"], to);
    assert_eq!(tk["priority"], "high");
    assert!(tk["assigned_to"].is_null(), "{tk:?}");
    assert!(tk["escalated_at"].is_string(), "{tk:?}");
    let tags = r.body["tags"].as_array().unwrap();
    assert!(tags.iter().any(|t| t == "escalated"), "tags={tags:?}");
    let msgs = r.body["messages"].as_array().unwrap();
    assert!(
        msgs.iter().any(|m| m["is_internal"] == true
            && m["body"]
                .as_str()
                .unwrap_or("")
                .contains("Transferred from")),
        "{msgs:?}"
    );
    assert!(
        msgs.iter()
            .any(|m| m["is_internal"] == false && m["body"] == "Handing this to tier 2."),
        "{msgs:?}"
    );

    // Mass set_department moves another ticket without escalate.
    let r = call(
        &app,
        "POST",
        "/api/v1/client/tickets",
        Some(json!({"department_id": from, "subject": "Mass move", "body": "x"})),
        &ch,
    )
    .await;
    let other = r.body["ticket"]["id"].as_str().unwrap().to_string();
    let r = call(
        &app,
        "POST",
        "/api/v1/admin/mass/tickets",
        Some(json!({"ids": [other], "action": "set_department", "value": to})),
        &ah,
    )
    .await;
    assert_eq!(r.body["ok"], 1, "{:?}", r.body);
    let r = call(
        &app,
        "GET",
        &format!("/api/v1/admin/tickets/{other}"),
        None,
        &ah,
    )
    .await;
    assert_eq!(r.body["ticket"]["department_id"], to);
    assert!(r.body["ticket"]["escalated_at"].is_null());
}
