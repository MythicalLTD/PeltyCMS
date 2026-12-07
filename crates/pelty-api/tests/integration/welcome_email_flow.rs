//! WHMCS-parity product / group welcome email on service activation.
use crate::common;
use axum::http::StatusCode;
use common::*;
use pelty_extensions::events::DomainEvent;
use serde_json::json;
use uuid::Uuid;

async fn wait_mail(
    st: &pelty_api::AppState,
    to: &str,
    n: usize,
) -> Vec<pelty_notifications::Email> {
    for _ in 0..100 {
        let m = mails_to(st, to).await;
        if m.len() >= n {
            return m;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    mails_to(st, to).await
}

#[tokio::test]
async fn product_and_group_welcome_email_on_activate() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let alice = sess(&app, &st, "customer").await;
    let r = call(
        &app,
        "PUT",
        "/api/v1/client/profile",
        Some(json!({"country": "DE", "first_name": "Alice"})),
        &alice.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let email = r.body["email"].as_str().unwrap().to_string();
    let (pid, oid, ch) = seed_product(&app, &admin).await;
    let uri = format!("/api/v1/admin/catalog/products/{pid}/welcome-email");

    assert_eq!(
        call(&app, "GET", &uri, None, &alice.h()).await.status,
        StatusCode::FORBIDDEN
    );
    let r = call(&app, "GET", &uri, None, &admin.h()).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert!(r.body["welcome_email"].is_null());
    assert_eq!(r.body["effective"], "new_service_info");
    assert_eq!(r.body["default"], "new_service_info");

    for bad in [
        json!({"welcome_email": "password_reset"}),
        json!({"welcome_email": "nope"}),
        json!({"x": 1}),
    ] {
        assert_eq!(
            call(&app, "PUT", &uri, Some(bad), &admin.h()).await.status,
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }

    // Group override while product inherits.
    let gid: Uuid = sqlx::query_scalar("SELECT group_id FROM products WHERE id = $1::uuid")
        .bind(&pid)
        .fetch_one(&st.pool)
        .await
        .unwrap();
    let guri = format!("/api/v1/admin/catalog/groups/{gid}/welcome-email");
    let r = call(
        &app,
        "PUT",
        &guri,
        Some(json!({"welcome_email": "upgrade_order_confirmation"})),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(
        call(&app, "GET", &uri, None, &admin.h()).await.body["effective"],
        "upgrade_order_confirmation"
    );

    // Product None disables send even when the group has a template.
    let r = call(
        &app,
        "PUT",
        &uri,
        Some(json!({"welcome_email": ""})),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(
        call(&app, "GET", &uri, None, &admin.h()).await.body["effective"],
        serde_json::Value::Null
    );

    let r = call(
        &app,
        "POST",
        "/api/v1/client/orders",
        Some(json!({"currency": "EUR", "items": [{"product_id": pid, "cycle": "monthly", "config": {oid: ch[0]}}]})),
        &alice.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let order = r.body["order"]["id"].as_str().unwrap().to_string();
    let a = call(
        &app,
        "POST",
        &format!("/api/v1/admin/orders/{order}/approve"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(a.status, StatusCode::OK, "{:?}", a.body);
    let sid = a.body["services"][0].as_str().unwrap().to_string();
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    let _ = mails_to(&st, &email).await; // drain order confirmation etc.
    let sent: Option<time::OffsetDateTime> =
        sqlx::query_scalar("SELECT welcome_sent_at FROM services WHERE id = $1::uuid")
            .bind(&sid)
            .fetch_one(&st.pool)
            .await
            .unwrap();
    assert!(sent.is_none(), "welcome disabled on product");

    // Clear product override → group template; activate a pending service.
    assert_eq!(
        call(
            &app,
            "PUT",
            &uri,
            Some(json!({"welcome_email": null})),
            &admin.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    let pending: Uuid = sqlx::query_scalar(
        "INSERT INTO services (id, customer_id, product_id, status, cycle, currency, recurring_amount)
         SELECT gen_random_uuid(), customer_id, product_id, 'pending', cycle, currency, recurring_amount
         FROM services WHERE id = $1::uuid RETURNING id",
    )
    .bind(&sid)
    .fetch_one(&st.pool)
    .await
    .unwrap();
    let before = mails_to(&st, &email).await.len();
    let r = call(
        &app,
        "POST",
        &format!("/api/v1/admin/services/{pending}/action"),
        Some(json!({"action": "activate"})),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let m = wait_mail(&st, &email, before + 1).await;
    assert!(
        m.iter().any(|x| x.subject.starts_with("Upgrade order")),
        "{:?}",
        m.iter().map(|x| &x.subject).collect::<Vec<_>>()
    );
    let sent: Option<time::OffsetDateTime> =
        sqlx::query_scalar("SELECT welcome_sent_at FROM services WHERE id = $1")
            .bind(pending)
            .fetch_one(&st.pool)
            .await
            .unwrap();
    assert!(sent.is_some());

    // Dedup: re-emitting activated does not send again.
    let before = mails_to(&st, &email).await.len();
    st.emit(DomainEvent::new(
        "service.activated",
        json!({ "service_id": pending, "from": "pending" }),
    ));
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    assert_eq!(mails_to(&st, &email).await.len(), before);

    // Product-level template wins over the group.
    assert_eq!(
        call(
            &app,
            "PUT",
            &uri,
            Some(json!({"welcome_email": "new_service_info"})),
            &admin.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    assert_eq!(
        call(&app, "GET", &uri, None, &admin.h()).await.body["effective"],
        "new_service_info"
    );
    let missing = format!(
        "/api/v1/admin/catalog/products/{}/welcome-email",
        Uuid::new_v4()
    );
    assert_eq!(
        call(
            &app,
            "PUT",
            &missing,
            Some(json!({"welcome_email": "new_service_info"})),
            &admin.h()
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );
}
