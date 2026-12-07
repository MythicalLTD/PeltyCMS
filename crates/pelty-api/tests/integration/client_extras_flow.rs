use crate::common;
use axum::http::StatusCode;
use common::*;
use serde_json::json;

#[tokio::test]
async fn notes_fields_and_todos() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let staff = sess(&app, &st, "staff").await;
    let cust = sess(&app, &st, "customer").await;
    let cid = call(&app, "GET", "/api/v1/client/profile", None, &cust.h())
        .await
        .body["id"]
        .as_str()
        .unwrap()
        .to_string();

    // Notes: customer cannot touch them; empty note rejected.
    let np = format!("/api/v1/admin/customers/{cid}/notes");
    assert_eq!(
        call(&app, "POST", &np, Some(json!({"body": "x"})), &cust.h())
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(&app, "POST", &np, Some(json!({"body": "  "})), &admin.h())
            .await
            .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let r = call(
        &app,
        "POST",
        &np,
        Some(json!({"body": "VIP client", "sticky": true})),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let nid = r.body["id"].as_str().unwrap().to_string();
    let l = call(&app, "GET", &np, None, &admin.h()).await;
    assert_eq!(l.body["items"][0]["body"], "VIP client");
    assert_eq!(l.body["items"][0]["sticky"], true);
    assert!(l.body["items"][0]["pinned_at"].as_str().is_some());
    // Body-only edits must not clear the pin.
    assert_eq!(
        call(
            &app,
            "PUT",
            &format!("{np}/{nid}"),
            Some(json!({"body": "VIP"})),
            &admin.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    let after_edit = call(&app, "GET", &np, None, &admin.h()).await;
    assert_eq!(after_edit.body["items"][0]["body"], "VIP");
    assert_eq!(after_edit.body["items"][0]["sticky"], true);
    assert_eq!(
        call(&app, "DELETE", &format!("{np}/{nid}"), None, &admin.h())
            .await
            .status,
        StatusCode::OK
    );
    assert_eq!(
        call(&app, "DELETE", &format!("{np}/{nid}"), None, &admin.h())
            .await
            .status,
        StatusCode::NOT_FOUND
    );

    // Fields: a public dropdown and an admin-only text field.
    assert_eq!(
        call(
            &app,
            "POST",
            "/api/v1/admin/client-fields",
            Some(json!({"name": "x", "field_type": "dropdown"})),
            &admin.h()
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let r = call(&app, "POST", "/api/v1/admin/client-fields", Some(json!({"name": "Source", "field_type": "dropdown", "options": ["Google", "Friend"], "required": true})), &admin.h()).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let pubf = r.body["id"].as_str().unwrap().to_string();
    let r = call(
        &app,
        "POST",
        "/api/v1/admin/client-fields",
        Some(json!({"name": "Risk", "field_type": "text", "admin_only": true})),
        &admin.h(),
    )
    .await;
    let privf = r.body["id"].as_str().unwrap().to_string();

    let c = call(&app, "GET", "/api/v1/client/fields", None, &cust.h()).await;
    assert_eq!(c.status, StatusCode::OK);
    assert!(!c.body["fields"]
        .as_array()
        .unwrap()
        .iter()
        .any(|f| f["id"] == privf.as_str()));
    assert_eq!(
        call(
            &app,
            "PUT",
            "/api/v1/client/fields",
            Some(json!({"values": {pubf.clone(): "Spam"}})),
            &cust.h()
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        call(
            &app,
            "PUT",
            "/api/v1/client/fields",
            Some(json!({"values": {privf.clone(): "low"}})),
            &cust.h()
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        call(
            &app,
            "PUT",
            "/api/v1/client/fields",
            Some(json!({"values": {pubf.clone(): "Friend"}})),
            &cust.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    let fp = format!("/api/v1/admin/customers/{cid}/fields");
    assert_eq!(
        call(
            &app,
            "PUT",
            &fp,
            Some(json!({"values": {privf.clone(): "low"}})),
            &admin.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    let a = call(&app, "GET", &fp, None, &admin.h()).await;
    assert_eq!(a.body["values"][pubf.as_str()], "Friend");
    assert_eq!(a.body["values"][privf.as_str()], "low");
    let c = call(&app, "GET", "/api/v1/client/fields", None, &cust.h()).await;
    assert!(c.body["values"].get(privf.as_str()).is_none());
    assert_eq!(
        call(
            &app,
            "DELETE",
            &format!("/api/v1/admin/client-fields/{privf}"),
            None,
            &admin.h()
        )
        .await
        .status,
        StatusCode::OK
    );

    // To-dos: staff may manage; customer may not; bad status rejected.
    assert_eq!(
        call(
            &app,
            "POST",
            "/api/v1/admin/todos",
            Some(json!({"title": "Call"})),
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
            "/api/v1/admin/todos",
            Some(json!({"title": "Call", "status": "nope"})),
            &staff.h()
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let r = call(
        &app,
        "POST",
        "/api/v1/admin/todos",
        Some(json!({"title": "Call client", "due_date": "2030-01-02"})),
        &staff.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let tid = r.body["id"].as_str().unwrap().to_string();
    let open = call(
        &app,
        "GET",
        "/api/v1/admin/todos?status=open",
        None,
        &admin.h(),
    )
    .await;
    assert!(open.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|t| t["id"] == tid.as_str()));
    assert_eq!(
        call(
            &app,
            "PUT",
            &format!("/api/v1/admin/todos/{tid}"),
            Some(json!({"title": "Call client", "status": "done"})),
            &admin.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    let open = call(
        &app,
        "GET",
        "/api/v1/admin/todos?status=open",
        None,
        &admin.h(),
    )
    .await;
    assert!(!open.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|t| t["id"] == tid.as_str()));
    assert_eq!(
        call(
            &app,
            "DELETE",
            &format!("/api/v1/admin/todos/{tid}"),
            None,
            &staff.h()
        )
        .await
        .status,
        StatusCode::OK
    );
}

#[tokio::test]
async fn pinned_notes_float_to_top_via_pin_endpoint() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let cust = sess(&app, &st, "customer").await;
    let cid = call(&app, "GET", "/api/v1/client/profile", None, &cust.h())
        .await
        .body["id"]
        .as_str()
        .unwrap()
        .to_string();
    let np = format!("/api/v1/admin/customers/{cid}/notes");

    let older = call(
        &app,
        "POST",
        &np,
        Some(json!({"body": "older unpinned"})),
        &admin.h(),
    )
    .await;
    assert_eq!(older.status, StatusCode::OK, "{:?}", older.body);
    let older_id = older.body["id"].as_str().unwrap().to_string();

    let newer = call(
        &app,
        "POST",
        &np,
        Some(json!({"body": "newer unpinned"})),
        &admin.h(),
    )
    .await;
    assert_eq!(newer.status, StatusCode::OK, "{:?}", newer.body);
    let newer_id = newer.body["id"].as_str().unwrap().to_string();

    let listed = call(&app, "GET", &np, None, &admin.h()).await;
    assert_eq!(listed.body["items"][0]["id"], newer_id);
    assert_eq!(listed.body["items"][1]["id"], older_id);

    let pin = call(
        &app,
        "PUT",
        &format!("{np}/{older_id}/pin"),
        Some(json!({"sticky": true})),
        &admin.h(),
    )
    .await;
    assert_eq!(pin.status, StatusCode::OK, "{:?}", pin.body);
    assert_eq!(pin.body["sticky"], true);

    let pinned_first = call(&app, "GET", &np, None, &admin.h()).await;
    assert_eq!(pinned_first.body["items"][0]["id"], older_id);
    assert_eq!(pinned_first.body["items"][0]["sticky"], true);
    assert!(pinned_first.body["items"][0]["pinned_at"]
        .as_str()
        .is_some());
    assert_eq!(pinned_first.body["items"][1]["id"], newer_id);
    assert_eq!(pinned_first.body["items"][1]["sticky"], false);

    let unpin = call(
        &app,
        "PUT",
        &format!("{np}/{older_id}/pin"),
        Some(json!({"sticky": false})),
        &admin.h(),
    )
    .await;
    assert_eq!(unpin.status, StatusCode::OK, "{:?}", unpin.body);
    let restored = call(&app, "GET", &np, None, &admin.h()).await;
    assert_eq!(restored.body["items"][0]["id"], newer_id);
    assert_eq!(restored.body["items"][1]["sticky"], false);
    assert!(restored.body["items"][1]["pinned_at"].is_null());
}

#[tokio::test]
async fn later_pin_ranks_above_earlier_among_sticky_notes() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let cust = sess(&app, &st, "customer").await;
    let cid = call(&app, "GET", "/api/v1/client/profile", None, &cust.h())
        .await
        .body["id"]
        .as_str()
        .unwrap()
        .to_string();
    let np = format!("/api/v1/admin/customers/{cid}/notes");
    let a = call(&app, "POST", &np, Some(json!({"body": "a"})), &admin.h())
        .await
        .body["id"]
        .as_str()
        .unwrap()
        .to_string();
    let b = call(&app, "POST", &np, Some(json!({"body": "b"})), &admin.h())
        .await
        .body["id"]
        .as_str()
        .unwrap()
        .to_string();
    for id in [&a, &b] {
        assert_eq!(
            call(
                &app,
                "PUT",
                &format!("{np}/{id}/pin"),
                Some(json!({"sticky": true})),
                &admin.h()
            )
            .await
            .status,
            StatusCode::OK
        );
    }
    let items = call(&app, "GET", &np, None, &admin.h()).await.body["items"].clone();
    assert_eq!(items[0]["id"], b);
    assert_eq!(items[1]["id"], a);
    assert!(items[0]["pinned_at"].as_str() >= items[1]["pinned_at"].as_str());
}
