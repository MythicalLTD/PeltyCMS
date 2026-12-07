#![allow(dead_code, unused_imports)]
//! Real HTTP (reqwest) against a local axum mock server on 127.0.0.1; no
//! PayU host is ever contacted.
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::{get, post};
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
            rust_decimal::Decimal::from_str("19.99").unwrap(),
            Currency::parse("RON").unwrap(),
        ),
        description: "Hosting".into(),
        customer_email: Some("a@example.test".into()),
        success_url: "https://panel.example/ok".into(),
        cancel_url: "https://panel.example/no".into(),
        webhook_url: "https://panel.example/api/v1/webhooks/x".into(),
        idempotency_key: "idem-9".into(),
    }
}

fn reg() -> GatewayRegistry {
    let mut r = GatewayRegistry::with_transport(Arc::new(ReqwestTransport::new().unwrap()));
    r.register(
        pelty_addon_gateway_payu::payu::descriptor(),
        pelty_addon_gateway_payu::payu::factory,
    );
    r
}

#[tokio::test]
async fn non_loopback_http_base_is_refused() {
    let cfg = GatewayConfig {
        config: json!({"api_base": "http://example.com"}),
        secrets: [
            ("client_id".into(), "1".into()),
            ("client_secret".into(), "2".into()),
            ("second_key".into(), "3".into()),
        ]
        .into(),
        ..Default::default()
    };
    assert!(reg().build("payu", &cfg).is_err());
}

#[tokio::test]
async fn oauth_order_and_refund_against_local_mock() {
    let log: Log = Arc::new(Mutex::new(Vec::new()));
    let app =
        Router::new()
            .route(
                "/pl/standard/user/oauth/authorize",
                post(|State(log): State<Log>, body: String| async move {
                    log.lock()
                        .unwrap()
                        .push(("POST".into(), "oauth".into(), body));
                    Json(json!({
                        "access_token": "local-tok",
                        "token_type": "bearer",
                        "expires_in": 3600
                    }))
                }),
            )
            .route(
                "/api/v2_1/orders",
                post(
                    |State(log): State<Log>, headers: HeaderMap, body: String| async move {
                        let auth = headers
                            .get("authorization")
                            .and_then(|v| v.to_str().ok())
                            .unwrap_or_default()
                            .to_string();
                        log.lock()
                            .unwrap()
                            .push(("POST".into(), format!("orders:{auth}"), body));
                        Json(json!({
                            "status": {"statusCode": "SUCCESS"},
                            "redirectUri": "https://pay.example/local",
                            "orderId": "LOCAL1",
                            "extOrderId": "p-1"
                        }))
                    },
                ),
            )
            .route(
                "/api/v2_1/orders/{id}/refunds",
                post(
                    |State(log): State<Log>,
                     axum::extract::Path(id): axum::extract::Path<String>,
                     body: String| async move {
                        log.lock()
                            .unwrap()
                            .push(("POST".into(), format!("refund:{id}"), body));
                        Json(json!({
                            "orderId": id,
                            "refund": {
                                "refundId": "LR1",
                                "status": "PENDING",
                                "amount": "1999",
                                "currencyCode": "RON"
                            }
                        }))
                    },
                ),
            )
            .route(
                "/api/v2_1/orders/{id}",
                get(
                    |State(log): State<Log>,
                     axum::extract::Path(id): axum::extract::Path<String>| async move {
                        log.lock().unwrap().push((
                            "GET".into(),
                            format!("order:{id}"),
                            String::new(),
                        ));
                        Json(json!({
                            "orders": [{"orderId": id, "status": "COMPLETED", "extOrderId": "p-1"}]
                        }))
                    },
                ),
            )
            .with_state(log.clone());

    let base = serve(app).await;
    let cfg = GatewayConfig {
        config: json!({"api_base": base, "live": false}),
        secrets: [
            ("client_id".into(), "pos1".into()),
            ("client_secret".into(), "sec".into()),
            ("second_key".into(), "second".into()),
        ]
        .into(),
        ..Default::default()
    };
    let gw = reg().build("payu", &cfg).unwrap();
    match gw.create_payment(&req()).await.unwrap() {
        PaymentInit::Redirect { url, provider_ref } => {
            assert_eq!(url, "https://pay.example/local");
            assert_eq!(provider_ref, "LOCAL1");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(
        gw.complete_payment("LOCAL1", &Default::default())
            .await
            .unwrap(),
        CompleteStatus::Succeeded
    );
    let refund = gw
        .refund(
            "LOCAL1",
            Money::new(
                rust_decimal::Decimal::from_str("19.99").unwrap(),
                Currency::parse("RON").unwrap(),
            ),
            "r-1",
        )
        .await
        .unwrap();
    assert_eq!(refund.provider_ref.as_deref(), Some("LR1"));

    let entries = log.lock().unwrap().clone();
    assert!(entries.iter().any(|(m, p, _)| m == "POST" && p == "oauth"));
    assert!(entries
        .iter()
        .any(|(m, p, _)| m == "POST" && p.starts_with("orders:Bearer local-tok")));
    assert!(entries
        .iter()
        .any(|(m, p, _)| m == "POST" && p == "refund:LOCAL1"));

    let body = br#"{"order":{"orderId":"LOCAL1","extOrderId":"p-1","status":"COMPLETED","totalAmount":"1999"}}"#;
    let dig = format!("{:x}", md5::compute([body.as_slice(), b"second"].concat()));
    let mut headers = pelty_payments::Headers::new();
    headers.insert(
        "openpayu-signature".into(),
        format!("sender=checkout;signature={dig};algorithm=MD5;content=DOCUMENT"),
    );
    let event = gw
        .parse_webhook(&headers, body, 0)
        .expect("signed notify");
    assert_eq!(event.kind, pelty_payments::WebhookKind::PaymentSucceeded);
    assert_eq!(event.provider_ref.as_deref(), Some("LOCAL1"));
}
