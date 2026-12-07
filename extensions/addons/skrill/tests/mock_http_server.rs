#![allow(dead_code, unused_imports)]
//! Real HTTP (reqwest) against a local axum mock server on 127.0.0.1; no
//! Skrill host is ever contacted.
use axum::routing::post;
use axum::{body::Bytes, Router};
use pelty_payments::*;
use serde_json::json;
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
        pelty_addon_gateway_skrill::skrill::descriptor(),
        pelty_addon_gateway_skrill::skrill::factory,
    );
    r
}

#[tokio::test]
async fn non_loopback_http_base_is_refused() {
    let cfg = GatewayConfig {
        config: json!({"api_base": "http://example.com"}),
        secrets: [
            ("pay_to_email".into(), "m@example.test".into()),
            ("merchant_id".into(), "1".into()),
            ("secret_word".into(), "unit-test-only".into()),
            ("api_password".into(), "unit-test-mqi-cred".into()),
        ]
        .into(),
        ..Default::default()
    };
    assert!(reg().build("skrill", &cfg).is_err());
}

#[tokio::test]
async fn prepare_and_refund_against_local_mock() {
    async fn prepare(body: Bytes) -> String {
        let s = String::from_utf8_lossy(&body);
        assert!(s.contains("prepare_only=1"));
        assert!(s.contains("amount=19.99"));
        assert!(s.contains("currency=EUR"));
        "localsid123".into()
    }
    async fn refund(body: Bytes) -> String {
        let s = String::from_utf8_lossy(&body);
        if s.contains("action=prepare") {
            assert!(s.contains("transaction_id=pay_mock"));
            return r#"<?xml version="1.0"?><response><sid>local-refund-sid</sid></response>"#
                .into();
        }
        assert!(s.contains("action=refund"));
        assert!(s.contains("sid=local-refund-sid"));
        r#"<?xml version="1.0"?><response><transaction><mb_transaction_id>R9</mb_transaction_id><status>2</status></transaction></response>"#.into()
    }
    let base = serve(
        Router::new()
            .route("/", post(prepare))
            .route("/app/refund.pl", post(refund)),
    )
    .await;
    let cfg = GatewayConfig {
        config: json!({
            "api_base": base,
            "refund_base": format!("{base}/app/refund.pl"),
        }),
        secrets: [
            ("pay_to_email".into(), "m@example.test".into()),
            ("merchant_id".into(), "100005".into()),
            ("secret_word".into(), "unit-test-only".into()),
            ("api_password".into(), "unit-test-mqi-cred".into()),
        ]
        .into(),
        ..Default::default()
    };
    let gw = reg().build("skrill", &cfg).unwrap();
    let init = gw
        .create_payment(&PaymentRequest {
            payment_id: "pay_mock".into(),
            reference: "INV-1".into(),
            amount: pelty_core::money::Money::new(
                rust_decimal::Decimal::new(1999, 2),
                pelty_core::money::Currency::parse("EUR").unwrap(),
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
            url: format!("{base}/?sid=localsid123"),
            provider_ref: "pay_mock".into(),
        }
    );
    let refund = gw
        .refund(
            "pay_mock",
            pelty_core::money::Money::new(
                rust_decimal::Decimal::new(1999, 2),
                pelty_core::money::Currency::parse("EUR").unwrap(),
            ),
            "r-1",
        )
        .await
        .unwrap();
    assert_eq!(refund.provider_ref.as_deref(), Some("R9"));
    assert_eq!(refund.status, "succeeded");

    use pelty_addon_gateway_skrill::skrill::status_md5sig;
    use pelty_payments::http::form_encode;
    use pelty_payments::{Headers, WebhookKind};
    let sig = status_md5sig("100005", "pay_mock", "unit-test-only", "19.99", "EUR", "2");
    let webhook = form_encode(&[
        ("merchant_id", "100005".into()),
        ("transaction_id", "pay_mock".into()),
        ("mb_transaction_id", "999".into()),
        ("mb_amount", "19.99".into()),
        ("mb_currency", "EUR".into()),
        ("status", "2".into()),
        ("md5sig", sig),
        ("pelty_payment_id", "pay_mock".into()),
    ]);
    let ev = gw
        .parse_webhook(&Headers::new(), webhook.as_bytes(), 0)
        .unwrap();
    assert_eq!(
        (ev.kind, ev.payment_id.as_deref()),
        (WebhookKind::PaymentSucceeded, Some("pay_mock"))
    );
    let bad_mid = webhook.replace("merchant_id=100005", "merchant_id=999999");
    assert!(gw
        .parse_webhook(&Headers::new(), bad_mid.as_bytes(), 0)
        .is_err());
}
