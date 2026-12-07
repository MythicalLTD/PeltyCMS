#![allow(dead_code, unused_imports)]
//! Real HTTP (reqwest) against a local axum mock server on 127.0.0.1; no
//! 2Checkout host is ever contacted.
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

fn reg() -> GatewayRegistry {
    let mut r = GatewayRegistry::with_transport(Arc::new(ReqwestTransport::new().unwrap()));
    r.register(
        pelty_addon_gateway_twocheckout::twocheckout::descriptor(),
        pelty_addon_gateway_twocheckout::twocheckout::factory,
    );
    r
}

#[tokio::test]
async fn non_loopback_http_base_is_refused() {
    let cfg = GatewayConfig {
        config: json!({"api_base": "http://example.com", "merchant_code": "DEMO"}),
        secrets: [("secret_key".into(), "s".into())].into(),
        ..Default::default()
    };
    assert!(reg().build("twocheckout", &cfg).is_err());
}

#[tokio::test]
async fn order_and_refund_against_local_mock() {
    async fn create_order(headers: HeaderMap, body: String) -> (axum::http::StatusCode, Json<Value>) {
        assert!(headers
            .get("x-avangate-authentication")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|h| h.contains("code=\"DEMO\"")));
        let v: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["TestOrder"], true);
        assert_eq!(v["BillingDetails"]["CountryCode"], "GB");
        (
            axum::http::StatusCode::CREATED,
            Json(json!({
                "RefNo": "9001",
                "RedirectURL": "https://secure.2checkout.com/checkout/payment/9001"
            })),
        )
    }
    async fn refund_order(body: String) -> Json<Value> {
        let v: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["RefNo"], "9001");
        Json(json!({"RefNo": "9001"}))
    }
    let base = serve(
        Router::new()
            .route("/rest/6.0/orders/", post(create_order))
            .route("/rest/6.0/orders/9001/refund/", post(refund_order)),
    )
    .await;
    let cfg = GatewayConfig {
        config: json!({
            "api_base": base,
            "merchant_code": "DEMO",
            "billing_country": "GB",
            "live": false
        }),
        secrets: [("secret_key".into(), "secret".into())].into(),
        ..Default::default()
    };
    let gw = reg().build("twocheckout", &cfg).unwrap();
    let pay = pelty_payments::test_util::req("19.99", "EUR");
    match gw.create_payment(&pay).await.unwrap() {
        PaymentInit::Redirect { url, provider_ref } => {
            assert_eq!(url, "https://secure.2checkout.com/checkout/payment/9001");
            assert_eq!(provider_ref, "9001");
        }
        other => panic!("{other:?}"),
    }
    let refund = gw
        .refund(
            "9001",
            pelty_payments::test_util::money("9.99", "EUR"),
            "r-1",
        )
        .await
        .unwrap();
    assert_eq!(refund.status, "succeeded");
}