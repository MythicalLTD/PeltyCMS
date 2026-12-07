//! Invoice generation settings: days before due, renewal toggles, continuous.
use crate::common;
use axum::http::StatusCode;
use common::*;
use serde_json::json;
use uuid::Uuid;

#[tokio::test]
async fn invoice_generation_settings_drive_renewals() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let cust = sess(&app, &st, "customer").await;
    let ah = admin.h();
    let path = "/api/v1/admin/settings/invoice-generation";
    sqlx::query("DELETE FROM system_settings WHERE key = 'billing.invoice_generation'")
        .execute(&st.pool)
        .await
        .unwrap();

    let def = call(&app, "GET", path, None, &ah).await;
    assert_eq!(def.status, StatusCode::OK);
    assert_eq!(def.body["days_before"], 7);
    assert_eq!(def.body["domain_days_before"], 14);
    assert_eq!(def.body["generate_services"], true);
    assert_eq!(def.body["generate_domains"], true);
    assert_eq!(def.body["continuous"], true);

    assert_eq!(
        call(
            &app,
            "PUT",
            path,
            Some(json!({
                "days_before": 400,
                "domain_days_before": 14,
                "generate_services": true,
                "generate_domains": true,
                "continuous": true
            })),
            &ah
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );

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

    let tag = Uuid::new_v4().simple().to_string();
    let (gid, pid, sid) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    sqlx::query("INSERT INTO product_groups (id, name, slug) VALUES ($1,'G',$2)")
        .bind(gid)
        .bind(format!("igen-{}", &tag[..10]))
        .execute(&st.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO products (id, group_id, name, slug) VALUES ($1,$2,'VPS',$3)")
        .bind(pid)
        .bind(gid)
        .bind(format!("igenp-{}", &tag[..10]))
        .execute(&st.pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO services (id, customer_id, product_id, status, cycle, currency, recurring_amount, next_due_date)
         VALUES ($1,$2::uuid,$3,'active','monthly','EUR',10.00, CURRENT_DATE + 5)",
    )
    .bind(sid)
    .bind(&cid)
    .bind(pid)
    .execute(&st.pool)
    .await
    .unwrap();

    // generate_services=false: recurring job creates nothing for services.
    assert_eq!(
        call(
            &app,
            "PUT",
            path,
            Some(json!({
                "days_before": 7,
                "domain_days_before": 14,
                "generate_services": false,
                "generate_domains": true,
                "continuous": true
            })),
            &ah
        )
        .await
        .status,
        StatusCode::OK
    );
    let r = call(&app, "POST", "/api/v1/admin/jobs/recurring", None, &ah).await;
    assert_eq!(r.status, StatusCode::OK);
    pelty_api::worker::run_once(&st, "igen-off", 10)
        .await
        .unwrap();
    if let Some(rid) = r.body["id"].as_i64() {
        let j = pelty_database::jobs::get(&st.pool, rid)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(j.status, "succeeded", "{:?}", j.last_error);
        assert_eq!(j.result.as_ref().unwrap()["generate_services"], false);
        assert_eq!(j.result.unwrap()["invoices_created"], 0);
    }
    let unpaid: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM invoice_items ii JOIN invoices i ON i.id = ii.invoice_id
         WHERE ii.service_id = $1 AND i.status = 'unpaid'",
    )
    .bind(sid)
    .fetch_one(&st.pool)
    .await
    .unwrap();
    assert_eq!(unpaid, 0, "no renewals while generate_services=false");

    // continuous=false: first renewal ok, second blocked while unpaid.
    assert_eq!(
        call(
            &app,
            "PUT",
            path,
            Some(json!({
                "days_before": 7,
                "domain_days_before": 14,
                "generate_services": true,
                "generate_domains": true,
                "continuous": false
            })),
            &ah
        )
        .await
        .status,
        StatusCode::OK
    );
    let today = time::OffsetDateTime::now_utc().date();
    let first = pelty_database::services::bill_due_ahead(&st.pool, today, 7, 1000, 7, false)
        .await
        .unwrap();
    assert!(
        first.iter().any(|r| r.service_id == sid),
        "first renewal with continuous=false"
    );

    sqlx::query("UPDATE services SET next_due_date = CURRENT_DATE + 3 WHERE id = $1")
        .bind(sid)
        .execute(&st.pool)
        .await
        .unwrap();
    let blocked = pelty_database::services::bill_due_ahead(&st.pool, today, 7, 1000, 7, false)
        .await
        .unwrap();
    assert!(
        !blocked.iter().any(|r| r.service_id == sid),
        "unpaid prior invoice blocks when continuous=false"
    );

    let cont = pelty_database::services::bill_due_ahead(&st.pool, today, 7, 1000, 7, true)
        .await
        .unwrap();
    assert!(
        cont.iter().any(|r| r.service_id == sid),
        "continuous=true invoices with unpaid prior"
    );

    assert_eq!(
        call(
            &app,
            "PUT",
            path,
            Some(json!({
                "days_before": 21,
                "domain_days_before": 30,
                "generate_services": true,
                "generate_domains": false,
                "continuous": true
            })),
            &ah
        )
        .await
        .status,
        StatusCode::OK
    );
    let pb = call(
        &app,
        "GET",
        &format!("/api/v1/admin/catalog/products/{pid}/billing"),
        None,
        &ah,
    )
    .await;
    assert_eq!(pb.status, StatusCode::OK);
    assert_eq!(pb.body["default_days"], 21);
    let saved = call(&app, "GET", path, None, &ah).await.body;
    assert_eq!(saved["domain_days_before"], 30);
    assert_eq!(saved["generate_domains"], false);
    assert_eq!(saved["defaults"]["days_before"], 7);
    assert_eq!(saved["defaults"]["domain_days_before"], 14);

    let audit: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_logs WHERE action = 'settings.invoice_generation'",
    )
    .fetch_one(&st.pool)
    .await
    .unwrap();
    assert!(audit >= 3, "each PUT records audit");
}
