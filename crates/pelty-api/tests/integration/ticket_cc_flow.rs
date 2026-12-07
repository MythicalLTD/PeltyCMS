use crate::common;
use axum::http::StatusCode;
use common::*;
use serde_json::json;

const SUPPORT: &str = "00000000-0000-0000-0002-000000000001";

#[tokio::test]
async fn ticket_cc_add_list_and_notify_on_reply() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let cust = sess(&app, &st, "customer").await;

    let ticket = call(
        &app,
        "POST",
        "/api/v1/client/tickets",
        Some(json!({
            "department_id": SUPPORT,
            "subject": "Please CC my teammate",
            "body": "Need extra eyes on this",
            "priority": "medium"
        })),
        &cust.h(),
    )
    .await;
    assert_eq!(ticket.status, StatusCode::OK, "{:?}", ticket.body);
    let tid = ticket.body["ticket"]["id"].as_str().unwrap().to_string();

    // Clients cannot manage another customer's ticket CCs.
    assert_eq!(
        call(
            &app,
            "GET",
            &format!("/api/v1/admin/tickets/{tid}/cc"),
            None,
            &cust.h()
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );

    // Invalid email rejected.
    let bad = call(
        &app,
        "POST",
        &format!("/api/v1/client/tickets/{tid}/cc"),
        Some(json!({"email": "not-an-email"})),
        &cust.h(),
    )
    .await;
    assert_eq!(
        bad.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{:?}",
        bad.body
    );

    let cc = format!("teammate-{}@example.com", uuid::Uuid::new_v4().simple());
    let add = call(
        &app,
        "POST",
        &format!("/api/v1/client/tickets/{tid}/cc"),
        Some(json!({"email": cc})),
        &cust.h(),
    )
    .await;
    assert_eq!(add.status, StatusCode::OK, "{:?}", add.body);
    let items = add.body["items"].as_array().unwrap();
    assert!(
        items.iter().any(|x| x["email"] == cc),
        "cc present after add: {:?}",
        add.body
    );

    let listed = call(
        &app,
        "GET",
        &format!("/api/v1/client/tickets/{tid}/cc"),
        None,
        &cust.h(),
    )
    .await;
    assert_eq!(listed.status, StatusCode::OK);
    assert!(listed.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|x| x["email"] == cc));

    // Staff can list the same CCs.
    let admin_list = call(
        &app,
        "GET",
        &format!("/api/v1/admin/tickets/{tid}/cc"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(admin_list.status, StatusCode::OK);
    assert!(admin_list.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|x| x["email"] == cc));

    let before: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM jobs WHERE kind = 'email.send'
         AND payload->>'template' = 'ticket_reply'
         AND payload->>'to' = $1",
    )
    .bind(&cc)
    .fetch_one(&st.pool)
    .await
    .unwrap();

    // Public staff reply notifies CCs (mail is queued as jobs — no real SMTP).
    let reply = call(
        &app,
        "POST",
        &format!("/api/v1/admin/tickets/{tid}/reply"),
        Some(json!({"body": "We are looking into this"})),
        &admin.h(),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{:?}", reply.body);

    let after: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM jobs WHERE kind = 'email.send'
         AND payload->>'template' = 'ticket_reply'
         AND payload->>'to' = $1
         AND payload->'vars'->>'ticket_number' = (
             SELECT number::text FROM tickets WHERE id = $2::uuid
         )",
    )
    .bind(&cc)
    .bind(&tid)
    .fetch_one(&st.pool)
    .await
    .unwrap();
    assert_eq!(after, before + 1, "CC should get ticket_reply mail");

    // Internal notes do not notify CCs.
    let note = call(
        &app,
        "POST",
        &format!("/api/v1/admin/tickets/{tid}/reply"),
        Some(json!({"body": "Internal only", "internal": true})),
        &admin.h(),
    )
    .await;
    assert_eq!(note.status, StatusCode::OK, "{:?}", note.body);
    let after_note: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM jobs WHERE kind = 'email.send'
         AND payload->>'template' = 'ticket_reply'
         AND payload->>'to' = $1
         AND payload->'vars'->>'ticket_number' = (
             SELECT number::text FROM tickets WHERE id = $2::uuid
         )",
    )
    .bind(&cc)
    .bind(&tid)
    .fetch_one(&st.pool)
    .await
    .unwrap();
    assert_eq!(after_note, after, "internal notes must not mail CCs");

    // Client reply also notifies CCs.
    let client_reply = call(
        &app,
        "POST",
        &format!("/api/v1/client/tickets/{tid}/reply"),
        Some(json!({"body": "Any update?"})),
        &cust.h(),
    )
    .await;
    assert_eq!(
        client_reply.status,
        StatusCode::OK,
        "{:?}",
        client_reply.body
    );
    let after_client: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM jobs WHERE kind = 'email.send'
         AND payload->>'template' = 'ticket_reply'
         AND payload->>'to' = $1
         AND payload->'vars'->>'ticket_number' = (
             SELECT number::text FROM tickets WHERE id = $2::uuid
         )",
    )
    .bind(&cc)
    .bind(&tid)
    .fetch_one(&st.pool)
    .await
    .unwrap();
    assert_eq!(after_client, after + 1, "client reply should mail CCs");

    // Staff can replace the list / remove.
    let other = format!("other-{}@example.com", uuid::Uuid::new_v4().simple());
    let set = call(
        &app,
        "PUT",
        &format!("/api/v1/admin/tickets/{tid}/cc"),
        Some(json!({"emails": [&other]})),
        &admin.h(),
    )
    .await;
    assert_eq!(set.status, StatusCode::OK, "{:?}", set.body);
    let emails: Vec<_> = set.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["email"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(emails, vec![other.clone()]);

    let del = call(
        &app,
        "DELETE",
        &format!(
            "/api/v1/admin/tickets/{tid}/cc/{}",
            other.replace('@', "%40")
        ),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(del.status, StatusCode::OK, "{:?}", del.body);
    assert!(del.body["items"].as_array().unwrap().is_empty());
}
