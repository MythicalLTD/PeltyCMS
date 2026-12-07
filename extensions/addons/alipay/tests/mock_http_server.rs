#![allow(dead_code, unused_imports)]
//! Real HTTP (reqwest) against a local axum mock server on 127.0.0.1; no
//! provider is ever contacted. `MockTransport::offline()` covers unit tests.
use axum::extract::State;
use axum::routing::post;
use axum::{Json, Router};
use pelty_core::money::{Currency, Money};
use pelty_payments::http::{form_decode, hmac_sha256};
use pelty_payments::*;
use serde_json::json;
use std::collections::BTreeMap;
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
        pelty_addon_gateway_alipay::alipay::descriptor(),
        pelty_addon_gateway_alipay::alipay::factory,
    );
    r
}

fn sign_notify(secret: &str, pairs: &[(&str, &str)]) -> String {
    let mut m: BTreeMap<String, String> = pairs
        .iter()
        .map(|(k, v)| ((*k).into(), (*v).into()))
        .collect();
    let canonical = m
        .iter()
        .filter(|(k, v)| k.as_str() != "sign" && !v.is_empty())
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("&");
    let sign = hex::encode(hmac_sha256(secret.as_bytes(), canonical.as_bytes()));
    m.insert("sign".into(), sign);
    m.iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("&")
}

#[tokio::test]
async fn alipay_page_pay_query_refund_over_http() {
    let log: Log = Default::default();
    let app = Router::new()
        .route(
            "/gateway.do",
            post(|State(l): State<Log>, body: String| async move {
                let fields: BTreeMap<String, String> = form_decode(body.as_bytes()).into_iter().collect();
                let method = fields.get("method").cloned().unwrap_or_default();
                l.lock().unwrap().push((method.clone(), body));
                match method.as_str() {
                    "alipay.trade.page.pay" => Json(json!({
                        "alipay_trade_page_pay_response": {
                            "code": "10000",
                            "out_trade_no": "p-1",
                            "payment_url": "https://openapi-sandbox.dl.alipaydev.com/cashier?out_trade_no=p-1"
                        }
                    })),
                    "alipay.trade.query" => Json(json!({
                        "alipay_trade_query_response": {
                            "code": "10000",
                            "out_trade_no": "p-1",
                            "trade_no": "2023120100001",
                            "trade_status": "TRADE_SUCCESS"
                        }
                    })),
                    "alipay.trade.refund" => Json(json!({
                        "alipay_trade_refund_response": {
                            "code": "10000",
                            "fund_change": "Y",
                            "trade_no": "RF1"
                        }
                    })),
                    _ => Json(json!({"error":"unknown"})),
                }
            }),
        )
        .with_state(log.clone());
    let base = serve(app).await;
    let cfg = GatewayConfig {
        config: json!({"api_base": base}),
        secrets: [
            ("app_id".into(), "2021000000000000".into()),
            ("app_secret".into(), "sekrit".into()),
        ]
        .into(),
        ..Default::default()
    };
    let gw = reg().build("alipay", &cfg).unwrap();
    assert_eq!(
        gw.create_payment(&req()).await.unwrap(),
        PaymentInit::Redirect {
            url: "https://openapi-sandbox.dl.alipaydev.com/cashier?out_trade_no=p-1".into(),
            provider_ref: "p-1".into()
        }
    );
    let notify = sign_notify(
        "sekrit",
        &[
            ("out_trade_no", "p-1"),
            ("trade_no", "2023120100001"),
            ("trade_status", "TRADE_SUCCESS"),
        ],
    );
    let e = gw
        .handle_webhook(&Headers::new(), notify.as_bytes(), 0)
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
    let methods: Vec<_> = log.lock().unwrap().iter().map(|(m, _)| m.clone()).collect();
    assert!(methods.iter().any(|m| m == "alipay.trade.page.pay"));
    assert!(methods.iter().any(|m| m == "alipay.trade.query"));
    assert!(methods.iter().any(|m| m == "alipay.trade.refund"));
}

#[tokio::test]
async fn non_loopback_http_base_is_refused() {
    let cfg = GatewayConfig {
        config: json!({"api_base": "http://example.com"}),
        secrets: [
            ("app_id".into(), "a".into()),
            ("app_secret".into(), "s".into()),
        ]
        .into(),
        ..Default::default()
    };
    assert!(reg().build("alipay", &cfg).is_err());
}

#[test]
fn mock_transport_reports_offline() {
    assert!(MockTransport::new().offline());
}
