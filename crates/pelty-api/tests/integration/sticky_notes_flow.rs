use crate::common;
use axum::http::StatusCode;
use common::*;
use serde_json::json;

#[tokio::test]
async fn sticky_notes_personal_shared_and_acl() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let staff = sess(&app, &st, "staff").await;
    let cust = sess(&app, &st, "customer").await;

    assert_eq!(
        call(&app, "GET", "/api/v1/admin/sticky-notes", None, &cust.h())
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(
            &app,
            "POST",
            "/api/v1/admin/sticky-notes",
            Some(json!({"body": "   "})),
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
            "/api/v1/admin/sticky-notes",
            Some(json!({"body": "x", "color": "orange"})),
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
            "/api/v1/admin/sticky-notes",
            Some(json!({"body": "x", "extra": 1})),
            &staff.h()
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );

    let personal = call(
        &app,
        "POST",
        "/api/v1/admin/sticky-notes",
        Some(json!({"body": "Staff only pad", "color": "pink"})),
        &staff.h(),
    )
    .await;
    assert_eq!(personal.status, StatusCode::OK, "{:?}", personal.body);
    let personal_id = personal.body["id"].as_str().unwrap().to_string();

    let shared = call(
        &app,
        "POST",
        "/api/v1/admin/sticky-notes",
        Some(json!({"body": "Team reminder", "color": "blue", "shared": true})),
        &admin.h(),
    )
    .await;
    assert_eq!(shared.status, StatusCode::OK, "{:?}", shared.body);
    let shared_id = shared.body["id"].as_str().unwrap().to_string();

    let staff_list = call(&app, "GET", "/api/v1/admin/sticky-notes", None, &staff.h()).await;
    assert_eq!(staff_list.status, StatusCode::OK);
    let staff_items = staff_list.body["items"].as_array().unwrap();
    assert!(staff_items
        .iter()
        .any(|n| n["id"] == personal_id && n["mine"] == true));
    assert!(staff_items
        .iter()
        .any(|n| n["id"] == shared_id && n["shared"] == true));

    let admin_list = call(&app, "GET", "/api/v1/admin/sticky-notes", None, &admin.h()).await;
    let admin_items = admin_list.body["items"].as_array().unwrap();
    assert!(
        admin_items.iter().all(|n| n["id"] != personal_id),
        "personal notes stay private"
    );
    assert!(admin_items.iter().any(|n| n["id"] == shared_id));

    assert_eq!(
        call(
            &app,
            "PUT",
            &format!("/api/v1/admin/sticky-notes/{personal_id}"),
            Some(json!({"body": "hijack", "color": "yellow"})),
            &admin.h()
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );

    let upd = call(
        &app,
        "PUT",
        &format!("/api/v1/admin/sticky-notes/{personal_id}"),
        Some(json!({"body": "Updated pad", "color": "green", "shared": false})),
        &staff.h(),
    )
    .await;
    assert_eq!(upd.status, StatusCode::OK, "{:?}", upd.body);

    // Staff cannot delete someone else's shared note; admin (settings.manage) can.
    assert_eq!(
        call(
            &app,
            "DELETE",
            &format!("/api/v1/admin/sticky-notes/{shared_id}"),
            None,
            &staff.h()
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(
            &app,
            "DELETE",
            &format!("/api/v1/admin/sticky-notes/{shared_id}"),
            None,
            &admin.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    assert_eq!(
        call(
            &app,
            "DELETE",
            &format!("/api/v1/admin/sticky-notes/{personal_id}"),
            None,
            &staff.h()
        )
        .await
        .status,
        StatusCode::OK
    );

    let prefs = call(&app, "GET", "/api/v1/admin/prefs", None, &admin.h()).await;
    assert_eq!(prefs.status, StatusCode::OK, "{:?}", prefs.body);
    let widgets = prefs.body["prefs"]["widgets"].as_array().unwrap();
    assert!(
        widgets.iter().any(|w| w == "notes"),
        "default prefs include sticky notes widget: {widgets:?}"
    );
}
