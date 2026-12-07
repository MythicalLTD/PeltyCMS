#![allow(dead_code, unused_imports)]
//! Real HTTP (reqwest) against a local axum mock server on 127.0.0.1; no
//! provider is ever contacted. `MockTransport::offline()` covers unit tests.
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use pelty_core::money::{Currency, Money};
use pelty_payments::http::hmac_sha256;
use pelty_payments::*;
use serde_json::{json, Value};
use std::str::FromStr;
use std::sync::{Arc, Mutex};

type Log = Arc<Mutex<Vec<(String, String)>>>;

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
            Currency::parse("CNY").unwrap(),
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
        pelty_addon_gateway_wechatpay::wechatpay::descriptor(),
        pelty_addon_gateway_wechatpay::wechatpay::factory,
    );
    r
}

fn sig(secret: &str, body: &str) -> String {
    base64::engine::general_purpose::STANDARD
        .encode(hmac_sha256(secret.as_bytes(), body.as_bytes()))
}

#[tokio::test]
async fn wechatpay_h5_query_refund_over_http() {
    let log: Log = Default::default();
    let app = Router::new()
        .route(
            "/v3/pay/transactions/h5",
            post(
                |State(l): State<Log>, h: HeaderMap, Json(b): Json<Value>| async move {
                    assert!(h
                        .get("authorization")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("")
                        .contains("WECHATPAY2-SHA256-RSA2048"));
                    l.lock().unwrap().push(("h5".into(), b.to_string()));
                    Json(json!({
                        "h5_url": "https://wx.tenpay.com/cgi-bin/mmpayweb-bin/checkmweb?prepay_id=wx1"
                    }))
                },
            ),
        )
        .route(
            "/v3/pay/transactions/out-trade-no/{id}",
            get(
                |State(l): State<Log>, Path(id): Path<String>| async move {
                    l.lock().unwrap().push(("query".into(), id.clone()));
                    Json(json!({
                        "out_trade_no": id,
                        "trade_state": "SUCCESS",
                        "transaction_id": "4200001"
                    }))
                },
            ),
        )
        .route(
            "/v3/refund/domestic/refunds",
            post(|State(l): State<Log>, Json(b): Json<Value>| async move {
                l.lock().unwrap().push(("refund".into(), b.to_string()));
                Json(json!({"refund_id": "RF1", "status": "SUCCESS"}))
            }),
        )
        .with_state(log.clone());
    let base = serve(app).await;
    let cfg = GatewayConfig {
        config: json!({"api_base": base}),
        secrets: [
            ("app_id".into(), "wx123".into()),
            ("mch_id".into(), "1900000000".into()),
            ("api_v3_key".into(), "v3key".into()),
            ("serial_no".into(), "SERIAL1".into()),
        ]
        .into(),
        ..Default::default()
    };
    let gw = reg().build("wechatpay", &cfg).unwrap();
    assert_eq!(
        gw.create_payment(&req()).await.unwrap(),
        PaymentInit::Redirect {
            url: "https://wx.tenpay.com/cgi-bin/mmpayweb-bin/checkmweb?prepay_id=wx1".into(),
            provider_ref: "p-1".into()
        }
    );
    let body = r#"{"event_type":"TRANSACTION.SUCCESS","out_trade_no":"p-1"}"#;
    let e = gw
        .handle_webhook(
            &[("wechatpay-signature".into(), sig("v3key", body))]
                .into_iter()
                .collect(),
            body.as_bytes(),
            0,
        )
        .await
        .unwrap();
    assert_eq!(e.kind, WebhookKind::PaymentSucceeded);
    let r = gw
        .refund(
            "p-1",
            Money::new(
                rust_decimal::Decimal::from_str("5.00").unwrap(),
                Currency::parse("CNY").unwrap(),
            ),
            "rk",
        )
        .await
        .unwrap();
    assert_eq!(r.status, "succeeded");
    let ops: Vec<String> = log.lock().unwrap().iter().map(|(m, _)| m.clone()).collect();
    assert_eq!(
        ops,
        vec!["h5".to_string(), "query".to_string(), "refund".to_string()]
    );
}

#[tokio::test]
async fn non_loopback_http_base_is_refused() {
    let cfg = GatewayConfig {
        config: json!({"api_base": "http://example.com"}),
        secrets: [
            ("app_id".into(), "a".into()),
            ("mch_id".into(), "m".into()),
            ("api_v3_key".into(), "k".into()),
            ("serial_no".into(), "s".into()),
        ]
        .into(),
        ..Default::default()
    };
    assert!(reg().build("wechatpay", &cfg).is_err());
}

#[test]
fn mock_transport_reports_offline() {
    assert!(MockTransport::new().offline());
}
