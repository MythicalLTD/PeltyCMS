use crate::common;
use axum::http::StatusCode;
use common::*;
use serde_json::json;

#[tokio::test]
async fn department_auto_escalation_timeout_target_and_note() {
    let (app, state) = app().await;
    let admin = sess(&app, &state, "admin").await;
    let cust = sess(&app, &state, "customer").await;

    async fn mk_dep(app: &axum::Router, admin: &Sess, name: String) -> String {
        let r = call(
            app,
            "POST",
            "/api/v1/admin/ticket-departments",
            Some(json!({"name": name})),
            &admin.h(),
        )
        .await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
        r.body["id"].as_str().unwrap().to_string()
    }
    let from = mk_dep(
        &app,
        &admin,
        format!("From {}", uuid::Uuid::new_v4().simple()),
    )
    .await;
    let to = mk_dep(
        &app,
        &admin,
        format!("To {}", uuid::Uuid::new_v4().simple()),
    )
    .await;

    let roles = call(&app, "GET", "/api/v1/admin/ticket-staff", None, &admin.h()).await;
    assert_eq!(roles.status, StatusCode::OK, "{:?}", roles.body);
    let role = roles.body["roles"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == "admin")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();

    // Timeout without a target is refused.
    let r = call(
        &app,
        "PUT",
        &format!("/api/v1/admin/ticket-departments/{from}/escalation"),
        Some(json!({"escalate_after_minutes": 5})),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(r.body["error"]["code"], "error.invalid_escalation_target");

    // Self-target refused.
    let r = call(
        &app,
        "PUT",
        &format!("/api/v1/admin/ticket-departments/{from}/escalation"),
        Some(json!({
            "escalate_after_minutes": 5,
            "escalate_to_department": from,
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);

    let r = call(
        &app,
        "PUT",
        &format!("/api/v1/admin/ticket-departments/{from}/escalation"),
        Some(json!({
            "escalate_after_minutes": 5,
            "escalate_to_department": to,
            "escalate_to_role": role,
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);

    let sla = call(
        &app,
        "GET",
        "/api/v1/admin/ticket-departments-sla",
        None,
        &admin.h(),
    )
    .await;
    let row = sla.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["id"] == from)
        .unwrap();
    assert_eq!(row["escalate_after_minutes"], 5);
    assert_eq!(row["escalate_to_department"], to);
    assert_eq!(row["escalate_to_role"], role);

    let r = call(
        &app,
        "POST",
        "/api/v1/client/tickets",
        Some(json!({"department_id": from, "subject": "Need help", "body": "please"})),
        &cust.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let tid = r.body["ticket"]["id"].as_str().unwrap().to_string();

    sqlx::query(
        "UPDATE tickets SET last_reply_at = now() - interval '10 minutes' WHERE id = $1::uuid",
    )
    .bind(&tid)
    .execute(&state.pool)
    .await
    .unwrap();

    let n = pelty_database::support::run_escalations(&state.pool)
        .await
        .unwrap();
    assert!(n >= 1, "expected department escalation, got {n}");

    let r = call(
        &app,
        "GET",
        &format!("/api/v1/admin/tickets/{tid}"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["ticket"]["department_id"], to);
    assert!(r.body["ticket"]["assigned_to"].as_str().is_some());
    assert_eq!(r.body["tags"], json!(["escalated"]));
    let notes: Vec<_> = r.body["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["is_internal"] == true)
        .collect();
    assert_eq!(notes.len(), 1, "{:?}", r.body["messages"]);
    assert!(
        notes[0]["body"]
            .as_str()
            .unwrap()
            .contains("Auto-escalated"),
        "{:?}",
        notes[0]
    );

    // Fires once.
    let again = pelty_database::support::run_escalations(&state.pool)
        .await
        .unwrap();
    let _ = again;
    let r = call(
        &app,
        "GET",
        &format!("/api/v1/admin/tickets/{tid}"),
        None,
        &admin.h(),
    )
    .await;
    let notes = r.body["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["is_internal"] == true)
        .count();
    assert_eq!(notes, 1);

    // Clear escalation settings.
    let r = call(
        &app,
        "PUT",
        &format!("/api/v1/admin/ticket-departments/{from}/escalation"),
        Some(json!({
            "escalate_after_minutes": null,
            "escalate_to_department": null,
            "escalate_to_role": null,
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
}
