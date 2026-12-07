//! Affiliate signup custom fields (WHMCS type=affiliate parity).
use crate::common;
use axum::http::StatusCode;
use common::*;
use serde_json::json;

#[tokio::test]
async fn signup_fields_required_on_enroll_and_editable() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let cust = sess(&app, &st, "customer").await;

    assert_eq!(
        call(
            &app,
            "POST",
            "/api/v1/admin/affiliate-fields",
            Some(json!({"name": "x", "field_type": "dropdown"})),
            &admin.h()
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );

    let r = call(
        &app,
        "POST",
        "/api/v1/admin/affiliate-fields",
        Some(json!({
            "name": "Promo site",
            "field_type": "link",
            "required": true
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let pubf = r.body["id"].as_str().unwrap().to_string();

    let r = call(
        &app,
        "POST",
        "/api/v1/admin/affiliate-fields",
        Some(json!({
            "name": "Risk note",
            "field_type": "text",
            "admin_only": true
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let privf = r.body["id"].as_str().unwrap().to_string();

    let none = call(&app, "GET", "/api/v1/client/affiliate", None, &cust.h()).await;
    assert_eq!(none.status, StatusCode::OK, "{:?}", none.body);
    assert_eq!(none.body["enrolled"], false);
    let fields = none.body["fields"].as_array().unwrap();
    assert!(fields.iter().any(|f| f["id"] == pubf.as_str()));
    assert!(!fields.iter().any(|f| f["id"] == privf.as_str()));

    // Empty enroll fails while a required public field is unset.
    let bad = call(&app, "POST", "/api/v1/client/affiliate", None, &cust.h()).await;
    assert_eq!(
        bad.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{:?}",
        bad.body
    );

    // Client cannot submit admin-only field ids.
    let bad = call(
        &app,
        "POST",
        "/api/v1/client/affiliate",
        Some(json!({"values": {privf.clone(): "watch", pubf.clone(): "https://a.example"}})),
        &cust.h(),
    )
    .await;
    assert_eq!(
        bad.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{:?}",
        bad.body
    );

    let en = call(
        &app,
        "POST",
        "/api/v1/client/affiliate",
        Some(json!({"values": {pubf.clone(): "https://promo.example/ref"}})),
        &cust.h(),
    )
    .await;
    assert_eq!(en.status, StatusCode::OK, "{:?}", en.body);
    assert_eq!(en.body["enrolled"], true);
    assert_eq!(
        en.body["field_values"][pubf.as_str()],
        "https://promo.example/ref"
    );
    let aff_id = en.body["affiliate"]["id"].as_str().unwrap().to_string();

    // Re-enroll is idempotent and does not require fields again.
    let again = call(&app, "POST", "/api/v1/client/affiliate", None, &cust.h()).await;
    assert_eq!(again.status, StatusCode::OK, "{:?}", again.body);
    assert_eq!(again.body["enrolled"], true);

    assert_eq!(
        call(
            &app,
            "PUT",
            "/api/v1/client/affiliate/fields",
            Some(json!({"values": {pubf.clone(): "ftp://bad"}})),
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
            "/api/v1/client/affiliate/fields",
            Some(json!({"values": {pubf.clone(): "https://new.example"}})),
            &cust.h()
        )
        .await
        .status,
        StatusCode::OK
    );

    let av = call(
        &app,
        "GET",
        &format!("/api/v1/admin/affiliates/{aff_id}/fields"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(av.status, StatusCode::OK, "{:?}", av.body);
    assert_eq!(av.body["values"][pubf.as_str()], "https://new.example");
    assert_eq!(
        call(
            &app,
            "PUT",
            &format!("/api/v1/admin/affiliates/{aff_id}/fields"),
            Some(json!({"values": {privf.clone(): "manual review"}})),
            &admin.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    let av = call(
        &app,
        "GET",
        &format!("/api/v1/admin/affiliates/{aff_id}/fields"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(av.body["values"][privf.as_str()], "manual review");

    // Client never sees admin-only values.
    let d = call(&app, "GET", "/api/v1/client/affiliate", None, &cust.h()).await;
    assert!(d.body["field_values"].get(privf.as_str()).is_none());

    assert_eq!(
        call(
            &app,
            "DELETE",
            &format!("/api/v1/admin/affiliate-fields/{privf}"),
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
            &format!("/api/v1/admin/affiliate-fields/{privf}"),
            None,
            &admin.h()
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn signup_required_textarea_and_dropdown() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let cust = sess(&app, &st, "customer2").await;

    let plan = call(
        &app,
        "POST",
        "/api/v1/admin/affiliate-fields",
        Some(json!({
            "name": "Plan",
            "field_type": "dropdown",
            "options": ["Blog", "YouTube"],
            "required": true
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(plan.status, StatusCode::OK, "{:?}", plan.body);
    let plan_id = plan.body["id"].as_str().unwrap();

    let bio = call(
        &app,
        "POST",
        "/api/v1/admin/affiliate-fields",
        Some(json!({
            "name": "Pitch",
            "field_type": "textarea",
            "required": true
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(bio.status, StatusCode::OK, "{:?}", bio.body);
    let bio_id = bio.body["id"].as_str().unwrap();

    let bad = call(
        &app,
        "POST",
        "/api/v1/client/affiliate",
        Some(json!({"values": {plan_id: "Blog"}})),
        &cust.h(),
    )
    .await;
    assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY, "{:?}", bad.body);

    let bad = call(
        &app,
        "POST",
        "/api/v1/client/affiliate",
        Some(json!({"values": {plan_id: "Podcast", bio_id: "Hello\nworld"}})),
        &cust.h(),
    )
    .await;
    assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY, "{:?}", bad.body);

    let ok = call(
        &app,
        "POST",
        "/api/v1/client/affiliate",
        Some(json!({"values": {plan_id: "YouTube", bio_id: "Line one\nLine two"}})),
        &cust.h(),
    )
    .await;
    assert_eq!(ok.status, StatusCode::OK, "{:?}", ok.body);
    assert_eq!(ok.body["field_values"][plan_id], "YouTube");
    assert_eq!(ok.body["field_values"][bio_id], "Line one\nLine two");
}
