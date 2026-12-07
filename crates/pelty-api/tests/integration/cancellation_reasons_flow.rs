//! Cancellation reason catalog and required client submissions.
use crate::common;
use axum::http::StatusCode;
use common::*;
use serde_json::json;

#[tokio::test]
async fn cancellation_reasons_required_and_stored() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let client = sess(&app, &st, "customer").await;
    let (pid, oid, ch) = seed_product(&app, &admin).await;
    let sid = service(&app, &admin, &client, &pid, &oid, &ch[0]).await;
    let base = format!("/api/v1/client/services/{sid}");

    let empty = call(
        &app,
        "POST",
        &format!("{base}/cancellation"),
        Some(json!({"kind": "immediate", "reason": ""})),
        &client.h(),
    )
    .await;
    assert_eq!(empty.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(empty.body["error"]["code"], "error.cancel_reason_required");

    let reasons = call(&app, "GET", &format!("{base}/lifecycle"), None, &client.h()).await;
    assert_eq!(reasons.status, StatusCode::OK);
    let items = reasons.body["cancellation_reasons"].as_array().unwrap();
    assert!(!items.is_empty());
    let rid = items[0]["id"].as_str().unwrap();

    let no_note = call(
        &app,
        "POST",
        &format!("{base}/cancellation"),
        Some(json!({"kind": "immediate", "reason_id": rid, "reason": ""})),
        &client.h(),
    )
    .await;
    if items[0]["requires_note"].as_bool().unwrap_or(false) {
        assert_eq!(no_note.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            no_note.body["error"]["code"],
            "error.cancel_reason_note_required"
        );
        let ok = call(
            &app,
            "POST",
            &format!("{base}/cancellation"),
            Some(json!({"kind": "immediate", "reason_id": rid, "reason": "details"})),
            &client.h(),
        )
        .await;
        assert_eq!(ok.status, StatusCode::OK);
        assert_eq!(ok.body["cancellation"]["reason_id"].as_str().unwrap(), rid);
        assert_eq!(ok.body["cancellation"]["reason_label"], items[0]["label"]);
        let _ = call(
            &app,
            "DELETE",
            &format!("{base}/cancellation"),
            None,
            &client.h(),
        )
        .await;
    } else {
        assert_eq!(no_note.status, StatusCode::OK);
        assert_eq!(
            no_note.body["cancellation"]["reason_id"].as_str().unwrap(),
            rid
        );
        // Catalog label is snapshotted into `reason` when the client leaves the note empty.
        assert_eq!(no_note.body["cancellation"]["reason"], items[0]["label"]);
        let _ = call(
            &app,
            "DELETE",
            &format!("{base}/cancellation"),
            None,
            &client.h(),
        )
        .await;
    }

    sqlx::query("DELETE FROM cancellation_reasons")
        .execute(&st.pool)
        .await
        .unwrap();
    let legacy = call(
        &app,
        "POST",
        &format!("{base}/cancellation"),
        Some(json!({"kind": "end_of_period", "reason": "moving"})),
        &client.h(),
    )
    .await;
    assert_eq!(legacy.status, StatusCode::OK);
    assert!(legacy.body["cancellation"]["reason_id"].is_null());
    assert_eq!(legacy.body["cancellation"]["reason"], "moving");

    let list = call(
        &app,
        "GET",
        "/api/v1/admin/cancellations?status=pending",
        None,
        &admin.h(),
    )
    .await;
    assert!(list.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|i| i["reason"].as_str() == Some("moving")));

    let add = call(
        &app,
        "POST",
        "/api/v1/admin/cancellation-reasons",
        Some(json!({"label": "Test reason", "requires_note": true})),
        &admin.h(),
    )
    .await;
    assert_eq!(add.status, StatusCode::OK);
    let new_id = add.body["id"].as_str().unwrap().to_string();
    let patched = call(
        &app,
        "PATCH",
        &format!("/api/v1/admin/cancellation-reasons/{new_id}"),
        Some(json!({"label": "Renamed reason", "requires_note": false, "enabled": true})),
        &admin.h(),
    )
    .await;
    assert_eq!(patched.status, StatusCode::OK);
    let moved = call(
        &app,
        "POST",
        &format!("/api/v1/admin/cancellation-reasons/{new_id}/move"),
        Some(json!({"delta": -1})),
        &admin.h(),
    )
    .await;
    assert_eq!(moved.status, StatusCode::OK);
    let _ = call(
        &app,
        "PATCH",
        &format!("/api/v1/admin/cancellation-reasons/{new_id}"),
        Some(json!({"enabled": false})),
        &admin.h(),
    )
    .await;

    // Shared test DB: restore migration seeds so later suites still see a catalog.
    sqlx::query(
        "INSERT INTO cancellation_reasons (id, label, requires_note, sort_order, enabled) VALUES
            ('a1000000-0000-4000-8000-000000000001', 'No longer needed', false, 10, true),
            ('a1000000-0000-4000-8000-000000000002', 'Too expensive', false, 20, true),
            ('a1000000-0000-4000-8000-000000000003', 'Switching provider', false, 30, true),
            ('a1000000-0000-4000-8000-000000000004', 'Technical problems', true, 40, true),
            ('a1000000-0000-4000-8000-000000000005', 'Other', true, 50, true)
         ON CONFLICT (id) DO UPDATE SET
            label = EXCLUDED.label,
            requires_note = EXCLUDED.requires_note,
            sort_order = EXCLUDED.sort_order,
            enabled = EXCLUDED.enabled",
    )
    .execute(&st.pool)
    .await
    .unwrap();
}

async fn service(
    app: &axum::Router,
    admin: &Sess,
    client: &Sess,
    pid: &str,
    oid: &str,
    ch: &str,
) -> String {
    let o = call(
        app,
        "POST",
        "/api/v1/client/orders",
        Some(json!({"currency": "EUR", "items": [{"product_id": pid, "cycle": "monthly", "config": {oid: ch}}]})),
        &client.h(),
    )
    .await;
    assert_eq!(o.status, StatusCode::OK, "{:?}", o.body);
    let order_id = o.body["order"]["id"].as_str().unwrap().to_string();
    let ap = call(
        app,
        "POST",
        &format!("/api/v1/admin/orders/{order_id}/approve"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(ap.status, StatusCode::OK, "{:?}", ap.body);
    ap.body["services"][0].as_str().unwrap().to_string()
}
