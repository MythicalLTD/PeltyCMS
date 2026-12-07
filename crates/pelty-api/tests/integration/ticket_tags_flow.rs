use crate::common;
use axum::http::StatusCode;
use common::*;
use serde_json::json;

const SUPPORT: &str = "00000000-0000-0000-0002-000000000001";

#[tokio::test]
async fn ticket_tag_catalog_assign_and_filter() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let staff = sess(&app, &st, "staff").await;
    let cust = sess(&app, &st, "customer").await;

    assert_eq!(
        call(&app, "GET", "/api/v1/admin/ticket-tags", None, &cust.h())
            .await
            .status,
        StatusCode::FORBIDDEN
    );

    let slug = format!("vip_{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
    let billing = format!("bill_{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);

    let r = call(
        &app,
        "POST",
        "/api/v1/admin/ticket-tags",
        Some(json!({
            "tag": slug,
            "name": "VIP clients",
            "color": "destructive",
            "extra": true
        })),
        &staff.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);

    let r = call(
        &app,
        "POST",
        "/api/v1/admin/ticket-tags",
        Some(json!({
            "tag": format!(" {slug} "),
            "name": "VIP clients",
            "color": "destructive"
        })),
        &staff.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["tag"], slug);

    assert_eq!(
        call(
            &app,
            "POST",
            "/api/v1/admin/ticket-tags",
            Some(json!({
                "tag": slug,
                "name": "Dup",
                "color": "secondary"
            })),
            &admin.h()
        )
        .await
        .status,
        StatusCode::CONFLICT
    );
    assert_eq!(
        call(
            &app,
            "POST",
            "/api/v1/admin/ticket-tags",
            Some(json!({"tag": "!!", "name": "Bad", "color": "secondary"})),
            &admin.h()
        )
        .await
        .body["error"]["code"],
        "error.invalid_tag"
    );

    let a = call(
        &app,
        "POST",
        "/api/v1/client/tickets",
        Some(json!({
            "department_id": SUPPORT,
            "subject": "Tagged A",
            "body": "needs vip help",
            "priority": "high"
        })),
        &cust.h(),
    )
    .await;
    assert_eq!(a.status, StatusCode::OK, "{:?}", a.body);
    let a_id = a.body["ticket"]["id"].as_str().unwrap().to_string();

    let b = call(
        &app,
        "POST",
        "/api/v1/client/tickets",
        Some(json!({
            "department_id": SUPPORT,
            "subject": "Untagged B",
            "body": "plain ticket",
            "priority": "low"
        })),
        &cust.h(),
    )
    .await;
    assert_eq!(b.status, StatusCode::OK, "{:?}", b.body);
    let b_id = b.body["ticket"]["id"].as_str().unwrap().to_string();

    let r = call(
        &app,
        "PUT",
        &format!("/api/v1/admin/tickets/{a_id}/tags"),
        Some(json!({"tags": [slug, billing]})),
        &staff.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let mut expected = vec![billing.clone(), slug.clone()];
    expected.sort();
    assert_eq!(r.body["tags"], json!(expected));

    let catalog = call(&app, "GET", "/api/v1/admin/ticket-tags", None, &admin.h()).await;
    assert_eq!(catalog.status, StatusCode::OK);
    let items = catalog.body["items"].as_array().unwrap();
    let vip = items
        .iter()
        .find(|x| x["tag"] == slug)
        .expect("vip in catalog");
    assert_eq!(vip["name"], "VIP clients");
    assert_eq!(vip["color"], "destructive");
    assert!(vip["tickets"].as_i64().unwrap() >= 1);
    assert!(
        items
            .iter()
            .any(|x| x["tag"] == billing && x["name"] == billing),
        "free-form assign upserts catalog: {:?}",
        items
    );

    assert_eq!(
        call(
            &app,
            "PUT",
            &format!("/api/v1/admin/ticket-tags/{slug}"),
            Some(json!({"name": "VIP", "color": "default"})),
            &admin.h()
        )
        .await
        .status,
        StatusCode::OK
    );

    let filtered = call(
        &app,
        "GET",
        &format!("/api/v1/admin/tickets?tag={slug}&status=active"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(filtered.status, StatusCode::OK, "{:?}", filtered.body);
    let ids: Vec<_> = filtered.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["id"].as_str().unwrap().to_string())
        .collect();
    assert!(ids.contains(&a_id), "{ids:?}");
    assert!(!ids.contains(&b_id), "{ids:?}");

    assert_eq!(
        call(
            &app,
            "GET",
            "/api/v1/admin/tickets?tag=!!",
            None,
            &admin.h()
        )
        .await
        .body["error"]["code"],
        "error.invalid_tag"
    );

    assert_eq!(
        call(
            &app,
            "DELETE",
            &format!("/api/v1/admin/ticket-tags/{billing}"),
            None,
            &admin.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    let after = call(
        &app,
        "GET",
        &format!("/api/v1/admin/tickets/{a_id}"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(after.body["tags"], json!([slug]));
    assert!(
        !call(&app, "GET", "/api/v1/admin/ticket-tags", None, &admin.h())
            .await
            .body["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["tag"] == billing)
    );
}
