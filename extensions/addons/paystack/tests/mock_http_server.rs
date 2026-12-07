#![allow(dead_code, unused_imports)]
//! Real HTTP (reqwest) against a local axum mock server on 127.0.0.1; no
//! provider is ever contacted.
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
        pelty_addon_gateway_paystack::paystack::descriptor(),
        pelty_addon_gateway_paystack::paystack::factory,
    );
    r
}

#[tokio::test]
async fn non_loopback_http_base_is_refused() {
    let cfg = GatewayConfig {
        config: json!({"api_base": "http://example.com"}),
        secrets: [("secret_key".into(), "sk_test_x".into())].into(),
        ..Default::default()
    };
    assert!(reg().build("paystack", &cfg).is_err());
}

#[tokio::test]
async fn initialize_against_local_mock() {
    async fn initialize(Json(body): Json<Value>) -> Json<Value> {
        assert_eq!(body["amount"], 1999);
        assert_eq!(body["currency"], "NGN");
        Json(json!({
            "status": true,
            "data": {
                "authorization_url": "https://checkout.paystack.com/mock",
                "access_code": "mock",
                "reference": body["reference"],
            }
        }))
    }
    let base = serve(Router::new().route("/transaction/initialize", post(initialize))).await;
    let cfg = GatewayConfig {
        config: json!({"api_base": base}),
        secrets: [("secret_key".into(), "sk_test_x".into())].into(),
        ..Default::default()
    };
    let gw = reg().build("paystack", &cfg).unwrap();
    let init = gw
        .create_payment(&PaymentRequest {
            payment_id: "pay_mock".into(),
            reference: "INV-1".into(),
            amount: pelty_core::money::Money::new(
                rust_decimal::Decimal::new(1999, 2),
                pelty_core::money::Currency::parse("NGN").unwrap(),
            ),
            description: "Hosting".into(),
            customer_email: Some("buyer@example.com".into()),
            success_url: "https://panel.example/ok".into(),
            cancel_url: "https://panel.example/no".into(),
            webhook_url: "https://panel.example/api/v1/webhooks/x".into(),
            idempotency_key: "idem-9".into(),
        })
        .await
        .unwrap();
    assert_eq!(
        init,
        PaymentInit::Redirect {
            url: "https://checkout.paystack.com/mock".into(),
            provider_ref: "pay_mock".into(),
        }
    );
}
