use crate::common;
use axum::http::StatusCode;
use common::*;
use serde_json::json;

const SUPPORT: &str = "00000000-0000-0000-0002-000000000001";

#[tokio::test]
async fn staff_appointments_crud() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let staff = sess(&app, &st, "staff").await;
    let cust = sess(&app, &st, "customer").await;
    let other = sess(&app, &st, "customer").await;
    let staff_id: uuid::Uuid = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(&staff.email)
        .fetch_one(&st.pool)
        .await
        .unwrap();

    let cid = call(
        &app,
        "PUT",
        "/api/v1/client/profile",
        Some(json!({"country": "DE"})),
        &cust.h(),
    )
    .await
    .body["id"]
        .as_str()
        .unwrap()
        .to_string();
    let other_cid = call(
        &app,
        "PUT",
        "/api/v1/client/profile",
        Some(json!({"country": "DE"})),
        &other.h(),
    )
    .await
    .body["id"]
        .as_str()
        .unwrap()
        .to_string();

    let ticket = call(
        &app,
        "POST",
        "/api/v1/client/tickets",
        Some(json!({
            "department_id": SUPPORT,
            "subject": "Need a callback",
            "body": "Please call me back",
            "priority": "medium"
        })),
        &cust.h(),
    )
    .await;
    assert_eq!(ticket.status, StatusCode::OK, "{:?}", ticket.body);
    let ticket_id = ticket.body["ticket"]["id"].as_str().unwrap().to_string();
    let ticket_number = ticket.body["ticket"]["number"].as_i64().unwrap();

    assert_eq!(
        call(&app, "GET", "/api/v1/admin/appointments", None, &cust.h())
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(
            &app,
            "POST",
            "/api/v1/admin/appointments",
            Some(json!({
                "scheduled_on": "2030-06-15",
                "customer_id": cid,
                "extra": true
            })),
            &staff.h()
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        call(
            &app,
            "POST",
            "/api/v1/admin/appointments",
            Some(json!({
                "scheduled_on": "2030-06-15",
                "customer_id": cid,
                "ticket_id": ticket_id,
                "notes": "Morning call"
            })),
            &cust.h()
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );

    // Ticket must belong to the selected client.
    assert_eq!(
        call(
            &app,
            "POST",
            "/api/v1/admin/appointments",
            Some(json!({
                "scheduled_on": "2030-06-15",
                "customer_id": other_cid,
                "ticket_id": ticket_id,
                "notes": "Wrong client"
            })),
            &staff.h()
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );

    // Resolve ticket by number + assign staff + explicit start time.
    let r = call(
        &app,
        "POST",
        "/api/v1/admin/appointments",
        Some(json!({
            "starts_at": "2030-06-15T14:30:00Z",
            "customer_id": cid,
            "ticket_number": ticket_number,
            "assigned_to": staff_id,
            "notes": "Afternoon call"
        })),
        &staff.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let id = r.body["id"].as_str().unwrap().to_string();

    let list = call(
        &app,
        "GET",
        "/api/v1/admin/appointments?from=2030-06-01&to=2030-06-30&status=scheduled",
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(list.status, StatusCode::OK);
    let item = list.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["id"] == id)
        .expect("appointment listed");
    assert_eq!(item["scheduled_on"], "2030-06-15");
    assert_eq!(item["starts_at"], "2030-06-15T14:30:00Z");
    assert_eq!(item["notes"], "Afternoon call");
    assert_eq!(item["ticket_id"], ticket_id);
    assert_eq!(item["assigned_to"], staff_id.to_string());
    assert_eq!(item["status"], "scheduled");

    let mine = call(
        &app,
        "GET",
        &format!("/api/v1/admin/appointments?assigned_to={staff_id}"),
        None,
        &admin.h(),
    )
    .await;
    assert!(mine.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|x| x["id"] == id));

    assert_eq!(
        call(
            &app,
            "PUT",
            &format!("/api/v1/admin/appointments/{id}"),
            Some(json!({
                "starts_at": "2030-06-16T10:00:00Z",
                "customer_id": cid,
                "ticket_id": null,
                "assigned_to": null,
                "notes": "Rescheduled",
                "status": "scheduled"
            })),
            &admin.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    let list = call(&app, "GET", "/api/v1/admin/appointments", None, &staff.h()).await;
    let item = list.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["id"] == id)
        .unwrap();
    assert_eq!(item["scheduled_on"], "2030-06-16");
    assert_eq!(item["starts_at"], "2030-06-16T10:00:00Z");
    assert_eq!(item["notes"], "Rescheduled");
    assert!(item["ticket_id"].is_null());
    assert!(item["assigned_to"].is_null());

    let cal = call(
        &app,
        "GET",
        "/api/v1/admin/calendar?month=2030-06",
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(cal.status, StatusCode::OK, "{:?}", cal.body);
    assert!(cal.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|x| x["kind"] == "appointment" && x["id"] == id));

    // Completing removes it from the ops calendar and scheduled list.
    assert_eq!(
        call(
            &app,
            "PUT",
            &format!("/api/v1/admin/appointments/{id}"),
            Some(json!({
                "starts_at": "2030-06-16T10:00:00Z",
                "customer_id": cid,
                "notes": "Rescheduled",
                "status": "completed"
            })),
            &admin.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    let open = call(
        &app,
        "GET",
        "/api/v1/admin/appointments?status=scheduled",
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
        "/api/v1/admin/appointments?status=completed",
        None,
        &admin.h(),
    )
    .await;
    let item = done.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["id"] == id)
        .expect("completed appointment");
    assert_eq!(item["status"], "completed");
    assert!(item["completed_at"].as_str().is_some());

    let cal = call(
        &app,
        "GET",
        "/api/v1/admin/calendar?month=2030-06",
        None,
        &admin.h(),
    )
    .await;
    assert!(!cal.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|x| x["kind"] == "appointment" && x["id"] == id));

    assert_eq!(
        call(
            &app,
            "DELETE",
            &format!("/api/v1/admin/appointments/{id}"),
            None,
            &staff.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    let list = call(
        &app,
        "GET",
        "/api/v1/admin/appointments?status=all",
        None,
        &admin.h(),
    )
    .await;
    assert!(!list.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|x| x["id"] == id));
}
