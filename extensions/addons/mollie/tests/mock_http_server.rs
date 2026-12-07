#![allow(dead_code, unused_imports)]
//! Real HTTP (reqwest) against a local axum mock server on 127.0.0.1; no
//! provider is ever contacted. Covers Bancontact / iDEAL method pinning.
use axum::extract::{Path, State};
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
            Currency::parse("EUR").unwrap(),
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
        pelty_addon_gateway_mollie::mollie::descriptor(),
        pelty_addon_gateway_mollie::mollie::factory,
    );
    r
}

fn build(base: &str, method: Option<&str>) -> Box<dyn PaymentGateway> {
    let mut config = json!({ "api_base": base });
    if let Some(m) = method {
        config["payment_method"] = json!(m);
    }
    let cfg = GatewayConfig {
        config,
        secrets: [("api_key".into(), "test_abc".into())].into(),
        ..Default::default()
    };
    reg().build("mollie", &cfg).unwrap()
}

#[tokio::test]
async fn non_loopback_http_base_is_refused() {
    let cfg = GatewayConfig {
        config: json!({"api_base": "http://example.com"}),
        secrets: [("api_key".into(), "k".into())].into(),
        ..Default::default()
    };
    assert!(reg().build("mollie", &cfg).is_err());
}

#[tokio::test]
async fn create_payment_pins_ideal_over_http() {
    let log: Log = Arc::new(Mutex::new(Vec::new()));
    let app = Router::new()
        .route(
            "/payments",
            post({
                let log = log.clone();
                move |headers: HeaderMap, body: String| {
                    let log = log.clone();
                    async move {
                        let auth = headers
                            .get("authorization")
                            .and_then(|v| v.to_str().ok())
                            .unwrap_or("")
                            .to_string();
                        log.lock().unwrap().push(("POST".into(), auth, body.clone()));
                        let v: Value = serde_json::from_str(&body).unwrap();
                        assert_eq!(v["method"], "ideal");
                        Json(json!({
                            "id": "tr_ideal",
                            "status": "open",
                            "_links": { "checkout": { "href": "https://www.mollie.com/checkout/tr_ideal" } }
                        }))
                    }
                }
            }),
        )
        .route(
            "/payments/{id}",
            get(|Path(id): Path<String>| async move {
                Json(json!({
                    "id": id,
                    "status": "paid",
                    "amount": { "value": "19.99" },
                    "amountRefunded": { "value": "0.00" },
                    "metadata": { "pelty_payment_id": "p-1" }
                }))
            }),
        );
    let base = serve(app).await;
    let gw = build(&base, Some("ideal"));
    assert_eq!(gw.display_name(), "iDEAL");
    let init = gw.create_payment(&req()).await.unwrap();
    assert_eq!(
        init,
        PaymentInit::Redirect {
            url: "https://www.mollie.com/checkout/tr_ideal".into(),
            provider_ref: "tr_ideal".into(),
        }
    );
    let entry = log.lock().unwrap()[0].clone();
    assert!(entry.1.contains("Bearer test_abc"));
    assert!(entry.2.contains("\"method\":\"ideal\""));

    let e = gw
        .handle_webhook(&Headers::new(), b"id=tr_ideal", 0)
        .await
        .unwrap();
    assert_eq!(e.kind, WebhookKind::PaymentSucceeded);
}

#[tokio::test]
async fn create_payment_pins_bancontact_over_http() {
    let log: Log = Arc::new(Mutex::new(Vec::new()));
    let app = Router::new().route(
        "/payments",
        post({
            let log = log.clone();
            move |body: String| {
                let log = log.clone();
                async move {
                    log.lock().unwrap().push(("POST".into(), String::new(), body.clone()));
                    let v: Value = serde_json::from_str(&body).unwrap();
                    assert_eq!(v["method"], "bancontact");
                    Json(json!({
                        "id": "tr_bc",
                        "status": "open",
                        "_links": { "checkout": { "href": "https://www.mollie.com/checkout/tr_bc" } }
                    }))
                }
            }
        }),
    );
    let base = serve(app).await;
    let gw = build(&base, Some("bancontact"));
    assert_eq!(gw.display_name(), "Bancontact");
    gw.create_payment(&req()).await.unwrap();
    assert!(log.lock().unwrap()[0].2.contains("\"method\":\"bancontact\""));
}

#[tokio::test]
async fn auto_omits_method_over_http() {
    let log: Log = Arc::new(Mutex::new(Vec::new()));
    let app = Router::new().route(
        "/payments",
        post({
            let log = log.clone();
            move |body: String| {
                let log = log.clone();
                async move {
                    log.lock().unwrap().push(("POST".into(), String::new(), body.clone()));
                    let v: Value = serde_json::from_str(&body).unwrap();
                    assert!(v.get("method").is_none());
                    Json(json!({
                        "id": "tr_auto",
                        "status": "open",
                        "_links": { "checkout": { "href": "https://www.mollie.com/checkout/tr_auto" } }
                    }))
                }
            }
        }),
    );
    let base = serve(app).await;
    let gw = build(&base, Some("auto"));
    assert_eq!(gw.display_name(), "Mollie");
    gw.create_payment(&req()).await.unwrap();
}
//! provider is ever contacted.
