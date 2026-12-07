#![allow(dead_code, unused_imports)]
//! Real HTTP (reqwest) against a local axum mock server on 127.0.0.1; no
//! provider is ever contacted.
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::post;
use axum::{Json, Router};
use pelty_core::money::{Currency, Money};
use pelty_payments::*;
use serde_json::{json, Value};
use std::str::FromStr;
use std::sync::{Arc, Mutex};

type Log = Arc<Mutex<Vec<(String, String, String)>>>;

async fn serve(app: Router) -> String {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    format!("http://{addr}")
}

fn req() -> PaymentRequest {
    PaymentRequest {
        payment_id: "p-1".into(),
        reference: "INV-1".into(),
        amount: Money::new(
            rust_decimal::Decimal::from_str("25.00").unwrap(),
            Currency::parse("USD").unwrap(),
        ),
        description: "Hosting".into(),
        customer_email: None,
        success_url: "https://panel.example/ok".into(),
        cancel_url: "https://panel.example/no".into(),
        webhook_url: "https://panel.example/api/v1/webhooks/x".into(),
        idempotency_key: "idem-9".into(),
    }
}

fn reg() -> GatewayRegistry {
    let mut r = GatewayRegistry::with_transport(Arc::new(ReqwestTransport::new().unwrap()));
    r.register(
        pelty_addon_gateway_crypto::crypto::descriptor(),
        pelty_addon_gateway_crypto::crypto::factory,
    );
    r
}

#[tokio::test]
async fn crypto_charge_over_http() {
    let log: Log = Default::default();
    let app = Router::new()
        .route(
            "/charges",
            post(
                |State(l): State<Log>, h: HeaderMap, Json(b): Json<Value>| async move {
                    l.lock().unwrap().push((
                        "POST".into(),
                        h.get("x-cc-api-key")
                            .and_then(|v| v.to_str().ok())
                            .unwrap_or("")
                            .into(),
                        b.to_string(),
                    ));
                    Json(json!({
                        "data": {
                            "code": "ABCD1234",
                            "hosted_url": "https://commerce.coinbase.com/charges/ABCD1234"
                        }
                    }))
                },
            ),
        )
        .with_state(log.clone());
    let base = serve(app).await;
    let cfg = GatewayConfig {
        config: json!({"api_base": base}),
        secrets: [
            ("api_key".into(), "cc_test_key".into()),
            ("webhook_secret".into(), "whs".into()),
        ]
        .into(),
        ..Default::default()
    };
    let gw = reg().build("crypto", &cfg).unwrap();
    let init = gw.create_payment(&req()).await.unwrap();
    assert_eq!(
        init,
        PaymentInit::Redirect {
            url: "https://commerce.coinbase.com/charges/ABCD1234".into(),
            provider_ref: "ABCD1234".into()
        }
    );
    let l = log.lock().unwrap().clone();
    assert_eq!(l[0].1, "cc_test_key");
    assert!(l[0].2.contains("\"amount\":\"25.00\""));
    assert!(l[0].2.contains("\"pelty_payment_id\":\"p-1\""));
}

#[tokio::test]
async fn non_loopback_http_base_is_refused() {
    let cfg = GatewayConfig {
        config: json!({"api_base": "http://example.com"}),
        secrets: [
            ("api_key".into(), "k".into()),
            ("webhook_secret".into(), "whs".into()),
        ]
        .into(),
        ..Default::default()
    };
    assert!(reg().build("crypto", &cfg).is_err());
}
