#![allow(dead_code, unused_imports)]
//! Real HTTP (reqwest) against a local axum mock server on 127.0.0.1; no
//! Worldpay host is ever contacted.
use axum::http::HeaderMap;
use axum::routing::post;
use axum::{Json, Router};
use pelty_payments::*;
use serde_json::{json, Value};
use std::sync::Arc;

async fn serve(app: Router) -> String {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    format!("http://{addr}")
}

fn req() -> PaymentRequest {
    pelty_payments::test_util::req("12.50", "GBP")
}

fn reg() -> GatewayRegistry {
    let mut r = GatewayRegistry::with_transport(Arc::new(ReqwestTransport::new().unwrap()));
    r.register(
        pelty_addon_gateway_worldpay::worldpay::descriptor(),
        pelty_addon_gateway_worldpay::worldpay::factory,
    );
    r
}

#[tokio::test]
async fn non_loopback_http_base_is_refused() {
    let cfg = GatewayConfig {
        config: json!({"api_base": "http://example.com", "merchant_entity": "default"}),
        secrets: [
            ("username".into(), "u".into()),
            ("password".into(), "p".into()),
            ("webhook_secret".into(), "wh".into()),
        ]
        .into(),
        ..Default::default()
    };
    assert!(reg().build("worldpay", &cfg).is_err());
}

#[tokio::test]
async fn hpp_and_refund_against_local_mock() {
    async fn payment_pages(headers: HeaderMap, body: String) -> Json<Value> {
        assert!(
            headers
                .get("authorization")
                .and_then(|v| v.to_str().ok())
                .is_some_and(|h| h.starts_with("Basic "))
        );
        let v: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["merchant"]["entity"], "default");
        Json(json!({
            "url": "https://payments.worldpay.com/app/hpp/local",
            "paymentId": "pay_local",
            "_links": {"self": {"href": "https://try.access.worldpay.com/payments/pay_local"}}
        }))
    }
    async fn partial_refund(body: String) -> Json<Value> {
        let v: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["reference"], "idem-r");
        Json(json!({"refundId": "rf_local"}))
    }
    let base = serve(
        Router::new()
            .route("/payment_pages", post(payment_pages))
            .route("/payments/pay_local/partialRefunds", post(partial_refund)),
    )
    .await;
    let cfg = GatewayConfig {
        config: json!({"api_base": base, "merchant_entity": "default", "live": false}),
        secrets: [
            ("username".into(), "user".into()),
            ("password".into(), "pass".into()),
            ("webhook_secret".into(), "wh".into()),
        ]
        .into(),
        ..Default::default()
    };
    let gw = reg().build("worldpay", &cfg).unwrap();
    match gw.create_payment(&req()).await.unwrap() {
        PaymentInit::Redirect { url, provider_ref } => {
            assert_eq!(url, "https://payments.worldpay.com/app/hpp/local");
            assert_eq!(provider_ref, "pay_local");
        }
        other => panic!("{other:?}"),
    }
    let refund = gw
        .refund(
            "pay_local",
            pelty_payments::test_util::money("5", "GBP"),
            "idem-r",
        )
        .await
        .unwrap();
    assert_eq!(refund.provider_ref.as_deref(), Some("rf_local"));
}