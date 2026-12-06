//! Gift cards sold as store products: configure face value, issue on
//! purchase, buyer reveal, redeem, void unused on refund, claw back after redeem.
use crate::common;
use axum::http::StatusCode;
use common::*;
use pelty_extensions::events::DomainEvent;
use serde_json::json;

async fn my_code(app: &axum::Router, s: &Sess) -> (String, String) {
    for _ in 0..100 {
        let r = call(
            app,
            "GET",
            "/api/v1/client/gift-cards/purchased",
            None,
            &s.h(),
        )
        .await;
        if let Some(it) = r.body["items"].as_array().and_then(|a| a.first()) {
            let code = it["code"].as_str().unwrap_or("").to_string();
            let id = it["card"]["id"].as_str().unwrap_or("").to_string();
            if !code.is_empty() && !id.is_empty() {
                return (id, code);
            }
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("gift card was not issued");
}

async fn card_status(app: &axum::Router, admin: &Sess, id: &str) -> String {
    let r = call(app, "GET", "/api/v1/admin/gift-cards", None, &admin.h()).await;
    r.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == id)
        .map(|c| c["status"].as_str().unwrap().to_string())
        .unwrap_or_default()
}

#[tokio::test]
async fn store_gift_card_issue_redeem_and_refund() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let alice = sess(&app, &st, "customer").await;

    let (pid, oid, ch) = seed_product(&app, &admin).await;
    let bad = call(
        &app,
        "PUT",
        &format!("/api/v1/admin/gift-card-products/{pid}"),
        Some(json!({"currency": "EU", "face_value": "25.00", "expiry_days": null})),
        &admin.h(),
    )
    .await;
    assert_eq!(
        bad.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{:?}",
        bad.body
    );

    let conf = call(
        &app,
        "PUT",
        &format!("/api/v1/admin/gift-card-products/{pid}"),
        Some(json!({"currency": "EUR", "face_value": "25.00", "expiry_days": 365})),
        &admin.h(),
    )
    .await;
    assert_eq!(conf.status, StatusCode::OK, "{:?}", conf.body);
    assert!(
        conf.body["face_value"]
            .as_str()
            .unwrap_or("")
            .starts_with("25"),
        "{:?}",
        conf.body
    );

    let list = call(
        &app,
        "GET",
        "/api/v1/admin/gift-card-products",
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(list.status, StatusCode::OK, "{:?}", list.body);
    assert!(list.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p["product_id"] == pid.as_str()));

    let o = call(
        &app,
        "POST",
        "/api/v1/client/orders",
        Some(json!({
            "currency": "EUR",
            "items": [{"product_id": pid, "cycle": "monthly", "config": {oid.clone(): ch[0]}}]
        })),
        &alice.h(),
    )
    .await;
    assert_eq!(o.status, StatusCode::OK, "{:?}", o.body);
    let order_id = o.body["order"]["id"].as_str().unwrap().to_string();
    let ap = call(
        &app,
        "POST",
        &format!("/api/v1/admin/orders/{order_id}/approve"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(ap.status, StatusCode::OK, "{:?}", ap.body);

    let (card_id, code) = my_code(&app, &alice).await;
    assert_eq!(code.len(), 19);
    assert_eq!(card_status(&app, &admin, &card_id).await, "active");

    let red = call(
        &app,
        "POST",
        "/api/v1/client/gift-cards/redeem",
        Some(json!({"code": code})),
        &alice.h(),
    )
    .await;
    assert_eq!(red.status, StatusCode::OK, "{:?}", red.body);
    assert_eq!(card_status(&app, &admin, &card_id).await, "redeemed");

    st.emit(DomainEvent::new(
        "order.refunded",
        json!({ "order_id": order_id }),
    ));
    let mut disabled = false;
    for _ in 0..100 {
        if card_status(&app, &admin, &card_id).await == "disabled" {
            disabled = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert!(
        disabled,
        "redeemed sold card should be disabled after refund"
    );

    // Second product: unused card is voided on refund (cannot redeem).
    let (pid2, oid2, ch2) = seed_product(&app, &admin).await;
    assert_eq!(
        call(
            &app,
            "PUT",
            &format!("/api/v1/admin/gift-card-products/{pid2}"),
            Some(json!({"currency": "EUR", "face_value": "10.00", "expiry_days": null})),
            &admin.h(),
        )
        .await
        .status,
        StatusCode::OK
    );
    let o2 = call(
        &app,
        "POST",
        "/api/v1/client/orders",
        Some(json!({
            "currency": "EUR",
            "items": [{"product_id": pid2, "cycle": "monthly", "config": {oid2: ch2[0]}}]
        })),
        &alice.h(),
    )
    .await;
    let order2 = o2.body["order"]["id"].as_str().unwrap().to_string();
    assert_eq!(
        call(
            &app,
            "POST",
            &format!("/api/v1/admin/orders/{order2}/approve"),
            None,
            &admin.h(),
        )
        .await
        .status,
        StatusCode::OK
    );
    let (card2, code2) = my_code(&app, &alice).await;
    assert_ne!(card2, card_id);
    st.emit(DomainEvent::new(
        "order.refunded",
        json!({ "order_id": order2 }),
    ));
    let mut voided = false;
    for _ in 0..100 {
        if card_status(&app, &admin, &card2).await == "disabled" {
            voided = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert!(voided);
    let red2 = call(
        &app,
        "POST",
        "/api/v1/client/gift-cards/redeem",
        Some(json!({"code": code2})),
        &alice.h(),
    )
    .await;
    assert_eq!(
        red2.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{:?}",
        red2.body
    );

    assert_eq!(
        call(
            &app,
            "DELETE",
            &format!("/api/v1/admin/gift-card-products/{pid}"),
            None,
            &admin.h(),
        )
        .await
        .status,
        StatusCode::OK
    );
}
