//! Staff ticket watchers (WHMCS parity): self watch/unwatch, bulk set,
//! customer + staff reply notifications via ticket_staff_notify.
use crate::common;
use axum::http::StatusCode;
use common::*;
use serde_json::json;

async fn staff_mails(
    state: &pelty_api::AppState,
    to: &str,
    ticket: &str,
) -> Vec<serde_json::Value> {
    sqlx::query_scalar(
        "SELECT payload FROM jobs WHERE kind = 'email.send'
          AND payload->>'template' = 'ticket_staff_notify'
          AND payload->>'to' = $1
          AND payload->'vars'->>'link' LIKE '%' || $2",
    )
    .bind(to)
    .bind(ticket)
    .fetch_all(&state.pool)
    .await
    .unwrap()
}

fn watcher_ids(body: &serde_json::Value) -> Vec<String> {
    body["watchers"]
        .as_array()
        .unwrap_or(&vec![])
        .iter()
        .filter_map(|w| w["id"].as_str().map(str::to_string))
        .collect()
}

#[tokio::test]
async fn watch_unwatch_and_reply_mail() {
    let (app, state) = app().await;
    let admin = sess(&app, &state, "admin").await;
    let watcher = sess(&app, &state, "admin").await;
    let cust = sess(&app, &state, "customer").await;

    let r = call(
        &app,
        "POST",
        "/api/v1/admin/ticket-departments",
        Some(json!({"name": format!("Watch {}", uuid::Uuid::new_v4().simple())})),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let dep = r.body["id"].as_str().unwrap().to_string();

    let r = call(
        &app,
        "POST",
        "/api/v1/client/tickets",
        Some(json!({
            "department_id": dep,
            "subject": "Need eyes on this",
            "body": "Please watch my ticket"
        })),
        &cust.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let tid = r.body["ticket"]["id"].as_str().unwrap().to_string();

    // Assign to admin so customer replies do not fan out to every staff member.
    let me = call(&app, "GET", "/api/v1/auth/me", None, &admin.h()).await;
    let admin_id = me.body["user"]["id"]
        .as_str()
        .or(me.body["id"].as_str())
        .unwrap()
        .to_string();
    let r = call(
        &app,
        "PATCH",
        &format!("/api/v1/admin/tickets/{tid}"),
        Some(json!({"assigned_to": admin_id})),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);

    // Self watch / unwatch.
    let r = call(
        &app,
        "POST",
        &format!("/api/v1/admin/tickets/{tid}/watch"),
        None,
        &watcher.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["watching"], json!(true));
    assert_eq!(watcher_ids(&r.body).len(), 1);

    let r = call(
        &app,
        "GET",
        &format!("/api/v1/admin/tickets/{tid}/watchers"),
        None,
        &watcher.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["watching"], json!(true));
    assert!(r.body["watchers"][0]["email"]
        .as_str()
        .unwrap()
        .contains('@'));

    let r = call(
        &app,
        "DELETE",
        &format!("/api/v1/admin/tickets/{tid}/watch"),
        None,
        &watcher.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["watching"], json!(false));
    assert!(watcher_ids(&r.body).is_empty());

    // Customers cannot be added as watchers; staff can via bulk replace.
    let watcher_id: uuid::Uuid = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(&watcher.email)
        .fetch_one(&state.pool)
        .await
        .unwrap();
    let cust_id: uuid::Uuid = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(&cust.email)
        .fetch_one(&state.pool)
        .await
        .unwrap();
    let r = call(
        &app,
        "PUT",
        &format!("/api/v1/admin/tickets/{tid}/watchers"),
        Some(json!({"user_ids": [watcher_id, cust_id]})),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(watcher_ids(&r.body), vec![watcher_id.to_string()]);
    assert_eq!(r.body["watching"], json!(false));

    // Customer reply mails assignee + watcher.
    let before_w = staff_mails(&state, &watcher.email, &tid).await.len();
    let before_a = staff_mails(&state, &admin.email, &tid).await.len();
    let r = call(
        &app,
        "POST",
        &format!("/api/v1/client/tickets/{tid}/reply"),
        Some(json!({"body": "Any update for watchers?"})),
        &cust.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(
        staff_mails(&state, &watcher.email, &tid).await.len(),
        before_w + 1
    );
    assert_eq!(
        staff_mails(&state, &admin.email, &tid).await.len(),
        before_a + 1
    );

    // Staff public reply mails other watchers, not the author.
    let before_w = staff_mails(&state, &watcher.email, &tid).await.len();
    let before_a = staff_mails(&state, &admin.email, &tid).await.len();
    let r = call(
        &app,
        "POST",
        &format!("/api/v1/admin/tickets/{tid}/reply"),
        Some(json!({"body": "Staff update for watchers"})),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let w_mails = staff_mails(&state, &watcher.email, &tid).await;
    assert_eq!(w_mails.len(), before_w + 1);
    assert!(w_mails
        .iter()
        .any(|m| m["vars"]["message"] == "Staff update for watchers"));
    assert_eq!(
        staff_mails(&state, &admin.email, &tid).await.len(),
        before_a,
        "author is not emailed their own reply"
    );

    // Internal notes do not notify watchers.
    let before_w = staff_mails(&state, &watcher.email, &tid).await.len();
    let r = call(
        &app,
        "POST",
        &format!("/api/v1/admin/tickets/{tid}/reply"),
        Some(json!({"body": "secret note", "internal": true})),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(
        staff_mails(&state, &watcher.email, &tid).await.len(),
        before_w
    );

    // Clients cannot manage watchers.
    assert_eq!(
        call(
            &app,
            "GET",
            &format!("/api/v1/admin/tickets/{tid}/watchers"),
            None,
            &cust.h()
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );
}
