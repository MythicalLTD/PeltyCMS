//! Admin canned/predefined replies: CRUD, department filter, and ticket insert.
use crate::common;
use axum::http::StatusCode;
use common::*;
use serde_json::json;

#[tokio::test]
async fn canned_crud_and_insert() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let cust = sess(&app, &st, "customer").await;
    let (ah, ch) = (admin.h(), cust.h());

    let dep = call(
        &app,
        "POST",
        "/api/v1/admin/ticket-departments",
        Some(json!({"name": format!("Can {}", uuid::Uuid::new_v4().simple())})),
        &ah,
    )
    .await
    .body["id"]
        .as_str()
        .unwrap()
        .to_string();
    let other = call(
        &app,
        "POST",
        "/api/v1/admin/ticket-departments",
        Some(json!({"name": format!("Other {}", uuid::Uuid::new_v4().simple())})),
        &ah,
    )
    .await
    .body["id"]
        .as_str()
        .unwrap()
        .to_string();

    assert_eq!(
        call(&app, "GET", "/api/v1/admin/ticket-canned", None, &ch)
            .await
            .status,
        StatusCode::FORBIDDEN
    );

    let r = call(
        &app,
        "POST",
        "/api/v1/admin/ticket-canned",
        Some(json!({"title": " ", "body": "x"})),
        &ah,
    )
    .await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);

    let r = call(
        &app,
        "POST",
        "/api/v1/admin/ticket-canned",
        Some(json!({
            "title": "Greeting",
            "body": "Hi {customer_first_name}, ticket #{ticket_number} ({ticket_subject}). — {staff_name}",
            "department_id": dep,
            "category": "General",
            "sort_order": 10
        })),
        &ah,
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let cid = r.body["id"].as_str().unwrap().to_string();
    assert_eq!(r.body["category"], "General");
    assert_eq!(r.body["sort_order"], 10);
    assert_eq!(r.body["uses"], 0);

    let global = call(
        &app,
        "POST",
        "/api/v1/admin/ticket-canned",
        Some(json!({
            "title": "Thanks",
            "body": "Thanks for contacting us.",
            "category": "Closing",
            "sort_order": 1
        })),
        &ah,
    )
    .await;
    assert_eq!(global.status, StatusCode::OK, "{:?}", global.body);
    let gid = global.body["id"].as_str().unwrap().to_string();

    let other_only = call(
        &app,
        "POST",
        "/api/v1/admin/ticket-canned",
        Some(json!({
            "title": "Other dept",
            "body": "Wrong desk",
            "department_id": other
        })),
        &ah,
    )
    .await;
    let oid = other_only.body["id"].as_str().unwrap().to_string();

    let r = call(
        &app,
        "PUT",
        &format!("/api/v1/admin/ticket-canned/{cid}"),
        Some(json!({
            "title": "Greeting",
            "body": "Hi {customer_first_name}, ticket #{ticket_number} ({ticket_subject}). — {staff_name}",
            "department_id": dep,
            "category": "Onboarding",
            "sort_order": 5
        })),
        &ah,
    )
    .await;
    assert_eq!(r.body["category"], "Onboarding");
    assert_eq!(r.body["sort_order"], 5);

    let listed = call(
        &app,
        "GET",
        &format!("/api/v1/admin/ticket-canned?department_id={dep}"),
        None,
        &ah,
    )
    .await;
    let items = listed.body["items"].as_array().unwrap();
    assert!(items.iter().any(|c| c["id"] == cid));
    assert!(
        items.iter().any(|c| c["id"] == gid),
        "global replies visible"
    );
    assert!(
        items.iter().all(|c| c["id"] != oid),
        "other department hidden"
    );

    let ticket = call(
        &app,
        "POST",
        "/api/v1/client/tickets",
        Some(json!({
            "department_id": dep,
            "subject": "Disk full",
            "body": "Please help"
        })),
        &ch,
    )
    .await;
    assert_eq!(ticket.status, StatusCode::OK, "{:?}", ticket.body);
    let tid = ticket.body["ticket"]["id"].as_str().unwrap().to_string();
    let number = ticket.body["ticket"]["number"].as_i64().unwrap();

    let preview = call(
        &app,
        "POST",
        &format!("/api/v1/admin/tickets/{tid}/canned/{cid}/preview"),
        None,
        &ah,
    )
    .await;
    assert_eq!(preview.status, StatusCode::OK, "{:?}", preview.body);
    let preview_body = preview.body["body"].as_str().unwrap();
    assert!(!preview_body.contains("{ticket_number}"), "{preview_body}");
    let uses_before = call(
        &app,
        "GET",
        &format!("/api/v1/admin/ticket-canned?department_id={dep}"),
        None,
        &ah,
    )
    .await;
    let row = uses_before.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == cid)
        .unwrap();
    assert_eq!(row["uses"], 0, "preview must not bump uses");

    let inactive = call(
        &app,
        "PUT",
        &format!("/api/v1/admin/ticket-canned/{cid}"),
        Some(json!({
            "title": "Greeting",
            "body": "Hi {customer_first_name}, ticket #{ticket_number} ({ticket_subject}). — {staff_name}",
            "department_id": dep,
            "category": "Onboarding",
            "sort_order": 5,
            "is_active": false
        })),
        &ah,
    )
    .await;
    assert_eq!(inactive.status, StatusCode::OK, "{:?}", inactive.body);

    let picker = call(
        &app,
        "GET",
        &format!("/api/v1/admin/ticket-canned?department_id={dep}&for_reply=true"),
        None,
        &ah,
    )
    .await;
    let picker_ids: Vec<_> = picker.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_str().unwrap())
        .collect();
    assert!(!picker_ids.contains(&cid.as_str()), "inactive hidden from picker");

    assert_eq!(
        call(
            &app,
            "POST",
            &format!("/api/v1/admin/tickets/{tid}/canned/{cid}/insert"),
            None,
            &ah,
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );

    let _ = call(
        &app,
        "PUT",
        &format!("/api/v1/admin/ticket-canned/{cid}"),
        Some(json!({
            "title": "Greeting",
            "body": "Hi {customer_first_name}, ticket #{ticket_number} ({ticket_subject}). — {staff_name}",
            "department_id": dep,
            "category": "Onboarding",
            "sort_order": 5,
            "is_active": true
        })),
        &ah,
    )
    .await;

    let inserted = call(
        &app,
        "POST",
        &format!("/api/v1/admin/tickets/{tid}/canned/{cid}/insert"),
        None,
        &ah,
    )
    .await;
    assert_eq!(inserted.status, StatusCode::OK, "{:?}", inserted.body);
    let body = inserted.body["body"].as_str().unwrap();
    assert!(
        body.contains(&format!("ticket #{number}")) && body.contains("Disk full"),
        "{body}"
    );
    assert!(!body.contains("{ticket_number}"), "{body}");
    assert!(!body.contains("{ticket_subject}"), "{body}");
    assert_eq!(inserted.body["canned"]["uses"], 1);

    let edited = call(
        &app,
        "POST",
        &format!("/api/v1/admin/tickets/{tid}/canned/{cid}/insert"),
        Some(json!({"body": "Custom staff text"})),
        &ah,
    )
    .await;
    assert_eq!(edited.status, StatusCode::OK, "{:?}", edited.body);
    assert_eq!(edited.body["body"], "Custom staff text");

    let again = call(
        &app,
        "POST",
        &format!("/api/v1/admin/tickets/{tid}/canned/{cid}/insert"),
        None,
        &ah,
    )
    .await;
    assert_eq!(again.body["canned"]["uses"], 3);

    let wrong = call(
        &app,
        "POST",
        &format!("/api/v1/admin/tickets/{tid}/canned/{oid}/insert"),
        None,
        &ah,
    )
    .await;
    assert_eq!(wrong.status, StatusCode::UNPROCESSABLE_ENTITY);

    assert_eq!(
        call(
            &app,
            "DELETE",
            &format!("/api/v1/admin/ticket-canned/{cid}"),
            None,
            &ah
        )
        .await
        .status,
        StatusCode::OK
    );
    assert_eq!(
        call(
            &app,
            "DELETE",
            &format!("/api/v1/admin/ticket-canned/{cid}"),
            None,
            &ah
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(
            &app,
            "DELETE",
            &format!("/api/v1/admin/ticket-canned/{gid}"),
            None,
            &ah
        )
        .await
        .status,
        StatusCode::OK
    );
    assert_eq!(
        call(
            &app,
            "DELETE",
            &format!("/api/v1/admin/ticket-canned/{oid}"),
            None,
            &ah
        )
        .await
        .status,
        StatusCode::OK
    );
}
