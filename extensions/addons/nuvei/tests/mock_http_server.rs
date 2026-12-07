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
        pelty_addon_gateway_nuvei::nuvei::descriptor(),
        pelty_addon_gateway_nuvei::nuvei::factory,
    );
    r
}

#[tokio::test]
async fn non_loopback_http_base_is_refused() {
    let cfg = GatewayConfig {
        config: json!({
            "api_base": "http://example.com",
            "merchant_id": "mid",
            "merchant_site_id": "site",
        }),
        secrets: [("merchant_secret_key".into(), "sekret".into())].into(),
        ..Default::default()
    };
    assert!(reg().build("nuvei", &cfg).is_err());
}

#[tokio::test]
async fn open_order_against_local_mock() {
    async fn open_order(Json(body): Json<Value>) -> Json<Value> {
        assert_eq!(body["amount"], "19.99");
        assert_eq!(body["currency"], "USD");
        assert_eq!(body["merchantId"], "mid");
        Json(json!({
            "status": "SUCCESS",
            "errCode": 0,
            "sessionToken": "sess_mock",
            "orderId": "ord_mock",
        }))
    }
    let base = serve(Router::new().route("/openOrder.do", post(open_order))).await;
    let cfg = GatewayConfig {
        config: json!({
            "api_base": base,
            "page_base": "https://ppp-test.nuvei.com",
            "merchant_id": "mid",
            "merchant_site_id": "site",
        }),
        secrets: [("merchant_secret_key".into(), "sekret".into())].into(),
        ..Default::default()
    };
    let gw = reg().build("nuvei", &cfg).unwrap();
    let init = gw
        .create_payment(&PaymentRequest {
            payment_id: "pay_mock".into(),
            reference: "INV-1".into(),
            amount: pelty_core::money::Money::new(
                rust_decimal::Decimal::new(1999, 2),
                pelty_core::money::Currency::parse("USD").unwrap(),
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
            url: "https://ppp-test.nuvei.com/ppp/purchase.do?sessionToken=sess_mock".into(),
            provider_ref: "ord_mock".into(),
        }
    );
}
