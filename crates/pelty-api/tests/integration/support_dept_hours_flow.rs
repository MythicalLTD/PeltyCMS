use crate::common;
use axum::http::StatusCode;
use common::*;
use serde_json::json;

#[tokio::test]
async fn department_hours_display_and_sla_stretch() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let cust = sess(&app, &st, "customer").await;
    let (ah, ch) = (admin.h(), cust.h());

    let r = call(
        &app,
        "POST",
        "/api/v1/admin/ticket-departments",
        Some(json!({"name": format!("Hours {}", uuid::Uuid::new_v4().simple())})),
        &ah,
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let dep = r.body["id"].as_str().unwrap().to_string();
    let base = format!("/api/v1/admin/ticket-departments/{dep}/hours");

    assert_eq!(
        call(&app, "GET", &base, None, &ch).await.status,
        StatusCode::FORBIDDEN
    );
    let g = call(&app, "GET", &base, None, &ah).await;
    assert_eq!(g.status, StatusCode::OK, "{:?}", g.body);
    assert_eq!(g.body["hours"], json!([]));
    assert_eq!(g.body["is_open"], true);

    // Invalid window rejected.
    let bad = call(
        &app,
        "PUT",
        &base,
        Some(json!({"hours":[{"day":8,"start_minute":0,"end_minute":60}]})),
        &ah,
    )
    .await;
    assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY);

    // Mon–Fri 09:00–17:00 UTC.
    let hours = json!([
        {"day":1,"start_minute":540,"end_minute":1020},
        {"day":2,"start_minute":540,"end_minute":1020},
        {"day":3,"start_minute":540,"end_minute":1020},
        {"day":4,"start_minute":540,"end_minute":1020},
        {"day":5,"start_minute":540,"end_minute":1020}
    ]);
    let put = call(&app, "PUT", &base, Some(json!({"hours": hours})), &ah).await;
    assert_eq!(put.status, StatusCode::OK, "{:?}", put.body);
    assert_eq!(put.body["hours"].as_array().unwrap().len(), 5);

    let client_deps = call(&app, "GET", "/api/v1/client/ticket-departments", None, &ch).await;
    assert_eq!(client_deps.status, StatusCode::OK, "{:?}", client_deps.body);
    let row = client_deps.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["id"] == dep)
        .expect("department listed");
    assert_eq!(row["has_hours"], true);
    assert!(row["is_open"].is_boolean());

    // 60-minute first-response SLA stretched across closed hours.
    let pol = call(
        &app,
        "POST",
        "/api/v1/admin/ticket-sla/policies",
        Some(json!({"department_id": dep, "first_response_minutes": 60})),
        &ah,
    )
    .await;
    assert_eq!(pol.status, StatusCode::OK, "{:?}", pol.body);

    let tk = call(
        &app,
        "POST",
        "/api/v1/client/tickets",
        Some(json!({"department_id": dep, "subject": "hours sla", "body": "x"})),
        &ch,
    )
    .await;
    assert_eq!(tk.status, StatusCode::OK, "{:?}", tk.body);
    let tid = tk.body["ticket"]["id"].as_str().unwrap();

    // Place creation at Monday 16:30 UTC so 60 business minutes land Tuesday 09:30.
    sqlx::query(
        "UPDATE tickets SET created_at = timestamptz '2026-01-05 16:30:00+00' WHERE id = $1::uuid",
    )
    .bind(tid)
    .execute(&st.pool)
    .await
    .unwrap();

    let sla = call(
        &app,
        "GET",
        &format!("/api/v1/admin/tickets/{tid}/sla"),
        None,
        &ah,
    )
    .await;
    assert_eq!(sla.status, StatusCode::OK, "{:?}", sla.body);
    assert_eq!(sla.body["business_hours"], true);
    // Wall clock would be 17:30 the same day; business hours stretch into Tuesday open.
    assert_eq!(
        sla.body["first_response"]["due_at"].as_str().unwrap(),
        "2026-01-06T09:30:00Z"
    );
}
