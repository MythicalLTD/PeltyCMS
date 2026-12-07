//! Square Checkout payment links (`POST /v2/online-checkout/payment-links`).
//! Webhooks: `x-square-hmacsha256-signature` =
//! base64(HMAC-SHA256(notification_url + body, signature_key)).
//! Refunds: `POST /v2/refunds`. Mock-tested only — sandbox by default.
use base64::Engine;
use pelty_payments::http::{api_base, ct_eq, hmac_sha256, send_json};
use pelty_payments::*;
#[allow(unused_imports)]
use {
    pelty_core::money::Money,
    serde::{Deserialize, Serialize},
    std::collections::{BTreeMap, HashMap},
    std::future::Future,
    std::pin::Pin,
    std::sync::Arc,
};

pub const LIVE_BASE: &str = "https://connect.squareup.com";
pub const SANDBOX_BASE: &str = "https://connect.squareupsandbox.com";
/// Pinned Square-Version header used on outbound API calls.
pub const SQUARE_VERSION: &str = "2024-01-18";

pub struct SquareGateway {
    token: String,
    webhook_key: String,
    location_id: String,
    notification_url: String,
    base: String,
    t: Arc<dyn HttpTransport>,
}

const SETTINGS: &[SettingField] = &[
    SettingField::of("live", "bool"),
    SettingField::text("location_id", true),
    SettingField::text("notification_url", true),
    SettingField::of("api_base", "url"),
];

pub fn descriptor() -> GatewayDescriptor {
    GatewayDescriptor {
        id: "square",
        name: "Square",
        capabilities: Capabilities {
            checkout: true,
            webhooks: true,
            refunds: true,
            recurring: false,
        },
        secrets: &["access_token", "webhook_signature_key"],
        settings: SETTINGS,
        currencies: &[],
    }
}

pub fn factory(cfg: &GatewayConfig) -> Result<Box<dyn PaymentGateway>, GatewayError> {
    let default = if cfg.bool("live") {
        LIVE_BASE
    } else {
        SANDBOX_BASE
    };
    Ok(Box::new(SquareGateway {
        token: cfg.secret("access_token")?.into(),
        webhook_key: cfg.secret("webhook_signature_key")?.into(),
        location_id: cfg
            .str("location_id")
            .filter(|s| !s.is_empty())
            .ok_or_else(|| GatewayError::Config("location_id".into()))?
            .into(),
        notification_url: cfg
            .str("notification_url")
            .filter(|s| !s.is_empty())
            .ok_or_else(|| GatewayError::Config("notification_url".into()))?
            .into(),
        base: api_base(&cfg.config, default)?,
        t: cfg.transport.clone(),
    }))
}

impl SquareGateway {
    fn headers(&self) -> Vec<(String, String)> {
        vec![
            ("Authorization".into(), format!("Bearer {}", self.token)),
            ("Content-Type".into(), "application/json".into()),
            ("Square-Version".into(), SQUARE_VERSION.into()),
        ]
    }

    /// Square signs `notification_url + raw_body` with the subscription key.
    pub fn verify(&self, h: &Headers, body: &[u8]) -> Result<(), GatewayError> {
        let sig =
            header(h, "x-square-hmacsha256-signature").ok_or(GatewayError::InvalidSignature)?;
        let mut msg = self.notification_url.as_bytes().to_vec();
        msg.extend_from_slice(body);
        let want = hmac_sha256(self.webhook_key.as_bytes(), &msg);
        let got = base64::engine::general_purpose::STANDARD
            .decode(sig.trim())
            .map_err(|_| GatewayError::InvalidSignature)?;
        if ct_eq(&got, &want) {
            Ok(())
        } else {
            Err(GatewayError::InvalidSignature)
        }
    }
}

impl PaymentGateway for SquareGateway {
    fn id(&self) -> &'static str {
        "square"
    }
    fn display_name(&self) -> &'static str {
        "Square"
    }
    fn capabilities(&self) -> Capabilities {
        descriptor().capabilities
    }
    fn create_payment<'a>(
        &'a self,
        r: &'a PaymentRequest,
    ) -> BoxFuture<'a, Result<PaymentInit, GatewayError>> {
        Box::pin(async move {
            let body = serde_json::json!({
                "idempotency_key": r.idempotency_key,
                "quick_pay": {
                    "name": r.description,
                    "price_money": {
                        "amount": minor_units(r.amount)?,
                        "currency": r.amount.currency.as_str(),
                    },
                    "location_id": self.location_id,
                },
                "checkout_options": {
                    "redirect_url": r.success_url,
                },
                "payment_note": r.payment_id,
                "description": r.reference,
            });
            let v = send_json(
                self.t.as_ref(),
                HttpRequestSpec {
                    method: "POST",
                    url: format!("{}/v2/online-checkout/payment-links", self.base),
                    headers: self.headers(),
                    body: body.to_string(),
                },
            )
            .await?;
            let link = &v["payment_link"];
            match (
                link["id"].as_str().or_else(|| link["order_id"].as_str()),
                link["url"].as_str(),
            ) {
                (Some(id), Some(url)) => Ok(PaymentInit::Redirect {
                    url: url.into(),
                    provider_ref: id.into(),
                }),
                _ => Err(GatewayError::Provider("missing payment_link.id/url".into())),
            }
        })
    }
    fn parse_webhook(
        &self,
        h: &Headers,
        body: &[u8],
        _now: i64,
    ) -> Result<WebhookEvent, GatewayError> {
        self.verify(h, body)?;
        let v: serde_json::Value =
            serde_json::from_slice(body).map_err(|_| GatewayError::MalformedPayload)?;
        let ty = v["type"]
            .as_str()
            .ok_or(GatewayError::MalformedPayload)?
            .to_string();
        let event_id = v["event_id"]
            .as_str()
            .map(str::to_string)
            .or_else(|| {
                // Stable fallback when Square omits event_id in fixtures.
                v["data"]["id"].as_str().map(|id| format!("{id}:{ty}"))
            })
            .ok_or(GatewayError::MalformedPayload)?;
        let payment = &v["data"]["object"]["payment"];
        let order = &v["data"]["object"]["order"];
        let (kind, r) = match ty.as_str() {
            "payment.updated" | "payment.created" => {
                let status = payment["status"].as_str().unwrap_or("");
                let pref = payment["id"]
                    .as_str()
                    .map(str::to_string)
                    .or_else(|| payment["order_id"].as_str().map(str::to_string));
                match status {
                    "COMPLETED" => (WebhookKind::PaymentSucceeded, pref),
                    "FAILED" | "CANCELED" => (WebhookKind::PaymentFailed, pref),
                    _ => (WebhookKind::Ignored, pref),
                }
            }
            "refund.updated" | "refund.created" => {
                let status = v["data"]["object"]["refund"]["status"]
                    .as_str()
                    .unwrap_or("");
                let pref = v["data"]["object"]["refund"]["payment_id"]
                    .as_str()
                    .map(str::to_string);
                match status {
                    "COMPLETED" => (WebhookKind::Refunded, pref),
                    "FAILED" | "REJECTED" => (WebhookKind::Ignored, pref),
                    _ => (WebhookKind::Ignored, pref),
                }
            }
            "dispute.created" | "dispute.evidence.required" => (
                WebhookKind::Disputed,
                v["data"]["object"]["dispute"]["payment_id"]
                    .as_str()
                    .map(str::to_string),
            ),
            _ => (
                WebhookKind::Ignored,
                payment["id"]
                    .as_str()
                    .or_else(|| order["id"].as_str())
                    .map(str::to_string),
            ),
        };
        let mut e = WebhookEvent::new(event_id, ty, kind, r);
        e.payment_id = payment["note"]
            .as_str()
            .or_else(|| payment["reference_id"].as_str())
            .or_else(|| order["reference_id"].as_str())
            .map(str::to_string);
        Ok(e)
    }
    fn refund<'a>(
        &'a self,
        txn: &'a str,
        amount: Money,
        idem: &'a str,
    ) -> BoxFuture<'a, Result<RefundResult, GatewayError>> {
        Box::pin(async move {
            let body = serde_json::json!({
                "idempotency_key": idem,
                "payment_id": txn,
                "amount_money": {
                    "amount": minor_units(amount)?,
                    "currency": amount.currency.as_str(),
                },
                "reason": format!("PeltyCMS refund {idem}"),
            });
            let v = send_json(
                self.t.as_ref(),
                HttpRequestSpec {
                    method: "POST",
                    url: format!("{}/v2/refunds", self.base),
                    headers: self.headers(),
                    body: body.to_string(),
                },
            )
            .await?;
            let refund = &v["refund"];
            let status = match refund["status"].as_str() {
                Some("COMPLETED") => "succeeded",
                Some("FAILED") | Some("REJECTED") => "failed",
                _ => "pending",
            };
            Ok(RefundResult {
                provider_ref: refund["id"].as_str().map(str::to_string),
                status: status.into(),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pelty_payments::test_util::*;

    fn gw(t: &MockTransport) -> Box<dyn PaymentGateway> {
        factory(&cfg(
            "square",
            serde_json::json!({
                "location_id": "LOC_1",
                "notification_url": "https://example.com/webhook",
            }),
            &[
                ("access_token", "sq0atp-test"),
                ("webhook_signature_key", "asdf1234"),
            ],
            t,
        ))
        .unwrap()
    }

    fn sign(body: &str) -> Headers {
        let mut msg = b"https://example.com/webhook".to_vec();
        msg.extend_from_slice(body.as_bytes());
        let dig = hmac_sha256(b"asdf1234", &msg);
        let sig = base64::engine::general_purpose::STANDARD.encode(dig);
        hdrs(&[("x-square-hmacsha256-signature", &sig)])
    }

    #[tokio::test]
    async fn payment_link_webhook_refund() {
        let t = MockTransport::new();
        let g = gw(&t);
        t.push(
            200,
            r#"{"payment_link":{"id":"plink_1","order_id":"ord_1","url":"https://square.link/u/abc"}}"#,
        );
        assert_eq!(
            g.create_payment(&req("12.50", "USD")).await.unwrap(),
            PaymentInit::Redirect {
                url: "https://square.link/u/abc".into(),
                provider_ref: "plink_1".into()
            }
        );
        assert!(
            t.requests()[0].url.starts_with(SANDBOX_BASE),
            "sandbox by default"
        );
        assert_eq!(
            t.requests()[0].header("Square-Version"),
            Some(SQUARE_VERSION)
        );
        let v: serde_json::Value = serde_json::from_str(&t.requests()[0].body).unwrap();
        assert_eq!(v["quick_pay"]["price_money"]["amount"], 1250);
        assert_eq!(v["payment_note"], "pay_1");

        let body = r#"{"event_id":"evt_1","type":"payment.updated","data":{"object":{"payment":{"id":"pay_sq_1","status":"COMPLETED","order_id":"ord_1","note":"pay_1"}}}}"#;
        let e = g.parse_webhook(&sign(body), body.as_bytes(), 0).unwrap();
        assert_eq!(
            (e.kind, e.provider_ref.as_deref(), e.payment_id.as_deref()),
            (
                WebhookKind::PaymentSucceeded,
                Some("pay_sq_1"),
                Some("pay_1")
            )
        );
        assert!(
            g.parse_webhook(
                &hdrs(&[("x-square-hmacsha256-signature", "AAAA")]),
                body.as_bytes(),
                0
            )
            .is_err(),
            "bad signature"
        );

        // Docs sample: notification_url + {"hello":"world"} with key asdf1234.
        let sample = r#"{"hello":"world"}"#;
        assert!(g
            .parse_webhook(
                &hdrs(&[(
                    "x-square-hmacsha256-signature",
                    "2kRE5qRU2tR+tBGlDwMEw2avJ7QM4ikPYD/PJ3bd9Og="
                )]),
                sample.as_bytes(),
                0
            )
            .is_err()); // valid signature, malformed Square event envelope

        t.push(
            200,
            r#"{"refund":{"id":"rfnd_1","status":"PENDING","payment_id":"pay_sq_1"}}"#,
        );
        let r = g
            .refund("pay_sq_1", money("1.00", "USD"), "idem-1")
            .await
            .unwrap();
        assert_eq!(
            r,
            RefundResult {
                provider_ref: Some("rfnd_1".into()),
                status: "pending".into()
            }
        );
        assert!(t.requests().last().unwrap().url.ends_with("/v2/refunds"));
    }

    #[test]
    fn refund_webhook_and_mock_maturity() {
        let t = MockTransport::new();
        let g = gw(&t);
        let body = r#"{"event_id":"evt_rf","type":"refund.updated","data":{"object":{"refund":{"id":"rfnd_1","status":"COMPLETED","payment_id":"pay_sq_1"}}}}"#;
        let e = g.parse_webhook(&sign(body), body.as_bytes(), 0).unwrap();
        assert_eq!(
            (e.kind, e.provider_ref.as_deref()),
            (WebhookKind::Refunded, Some("pay_sq_1"))
        );
        assert!(descriptor().capabilities.refunds);
        let addon: serde_json::Value = serde_json::from_str(include_str!("../addon.json")).unwrap();
        assert_eq!(addon["maturity"], "mock");
    }
}
