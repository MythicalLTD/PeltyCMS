use crate::common;
use axum::http::StatusCode;
use common::*;
use serde_json::json;

const SUPPORT: &str = "00000000-0000-0000-0002-000000000001";

#[tokio::test]
async fn ticket_followups_crud_and_staff_list() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let staff = sess(&app, &st, "staff").await;
    let cust = sess(&app, &st, "customer").await;
    let staff_id: uuid::Uuid = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(&staff.email)
        .fetch_one(&st.pool)
        .await
        .unwrap();
    let cust_id: uuid::Uuid = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(&cust.email)
        .fetch_one(&st.pool)
        .await
        .unwrap();

    let ticket = call(
        &app,
        "POST",
        "/api/v1/client/tickets",
        Some(json!({
            "department_id": SUPPORT,
            "subject": "Follow up next week",
            "body": "Please check back with me",
            "priority": "medium"
        })),
        &cust.h(),
    )
    .await;
    assert_eq!(ticket.status, StatusCode::OK, "{:?}", ticket.body);
    let ticket_id = ticket.body["ticket"]["id"].as_str().unwrap().to_string();

    assert_eq!(
        call(
            &app,
            "GET",
            "/api/v1/admin/ticket-followups",
            None,
            &cust.h()
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(
            &app,
            "POST",
            &format!("/api/v1/admin/tickets/{ticket_id}/followups"),
            Some(json!({
                "due_at": "2031-01-15T10:00:00Z",
                "notes": "Call the client",
                "extra": true
            })),
            &staff.h()
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );

    // Non-staff assignee rejected.
    assert_eq!(
        call(
            &app,
            "POST",
            &format!("/api/v1/admin/tickets/{ticket_id}/followups"),
            Some(json!({
                "due_at": "2031-01-15T10:00:00Z",
                "assigned_to": cust_id,
                "notes": "Wrong assignee"
            })),
            &staff.h()
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );

    let r = call(
        &app,
        "POST",
        &format!("/api/v1/admin/tickets/{ticket_id}/followups"),
        Some(json!({
            "due_at": "2031-01-15T10:00:00Z",
            "assigned_to": staff_id,
            "notes": "Call the client"
        })),
        &staff.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let id = r.body["id"].as_str().unwrap().to_string();

    let on_ticket = call(
        &app,
        "GET",
        &format!("/api/v1/admin/tickets/{ticket_id}/followups"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(on_ticket.status, StatusCode::OK);
    let item = on_ticket.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["id"] == id)
        .expect("follow-up on ticket");
    assert_eq!(item["notes"], "Call the client");
    assert_eq!(item["status"], "pending");
    assert_eq!(item["assigned_to"], staff_id.to_string());

    let list = call(
        &app,
        "GET",
        "/api/v1/admin/ticket-followups?status=open&mine=true",
        None,
        &staff.h(),
    )
    .await;
    assert_eq!(list.status, StatusCode::OK, "{:?}", list.body);
    assert!(list.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|x| x["id"] == id && x["ticket_id"] == ticket_id));

    // Past due shows up as overdue.
    assert_eq!(
        call(
            &app,
            "PUT",
            &format!("/api/v1/admin/ticket-followups/{id}"),
            Some(json!({
                "due_at": "2020-01-01T09:00:00Z",
                "assigned_to": staff_id,
                "notes": "Overdue check-in",
                "status": "pending"
            })),
            &admin.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    let overdue = call(
        &app,
        "GET",
        "/api/v1/admin/ticket-followups?overdue=true",
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(overdue.status, StatusCode::OK);
    assert!(overdue.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|x| x["id"] == id && x["notes"] == "Overdue check-in"));

    assert_eq!(
        call(
            &app,
            "PUT",
            &format!("/api/v1/admin/ticket-followups/{id}"),
            Some(json!({
                "due_at": "2031-01-16T11:00:00Z",
                "assigned_to": null,
                "notes": "Done",
                "status": "done"
            })),
            &staff.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    let open = call(
        &app,
        "GET",
        "/api/v1/admin/ticket-followups?status=open",
        None,
        &admin.h(),
    )
    .await;
    assert!(!open.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|x| x["id"] == id));

    let done = call(
        &app,
        "GET",
        "/api/v1/admin/ticket-followups?status=done",
        None,
        &admin.h(),
    )
    .await;
    let item = done.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["id"] == id)
        .unwrap();
    assert_eq!(item["status"], "done");
    assert!(item["completed_at"].as_str().is_some());

    assert_eq!(
        call(
            &app,
            "DELETE",
            &format!("/api/v1/admin/ticket-followups/{id}"),
            None,
            &staff.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    assert_eq!(
        call(
            &app,
            "DELETE",
            &format!("/api/v1/admin/ticket-followups/{id}"),
            None,
            &admin.h()
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );

    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_logs WHERE action LIKE 'ticket.followup_%' AND (target = $1 OR target = $2)",
    )
    .bind(&ticket_id)
    .bind(&id)
    .fetch_one(&st.pool)
    .await
    .unwrap();
    assert!(n >= 3, "create/update/delete audited, got {n}");
}
