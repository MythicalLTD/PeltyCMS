//! Checkout.com Hosted Payments Page (sandbox-first).
//!
//! Creates an HPP session (`POST /hosted-payments`), redirects to
//! `_links.redirect.href`, and verifies workflow webhooks with
//! `Cko-Signature` = hex(HMAC-SHA256(body, webhook_signature_key)).
//! Refunds use `POST /payments/{id}/refunds` and resolve `hpp_…` ids to the
//! underlying payment id when needed. Mock-tested only — not verified against
//! Checkout.com sandbox or live.
use pelty_payments::http::{api_base, ct_eq, hmac_sha256, send_json, url_encode};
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

pub const SANDBOX_BASE: &str = "https://api.sandbox.checkout.com";
pub const LIVE_BASE: &str = "https://api.checkout.com";

pub struct CheckoutGateway {
    secret_key: String,
    webhook_key: String,
    base: String,
    billing_country: String,
    processing_channel_id: Option<String>,
    t: Arc<dyn HttpTransport>,
}

const SETTINGS: &[SettingField] = &[
    SettingField::of("live", "bool"),
    SettingField::of("api_base", "url"),
    SettingField::text("billing_country", false),
    SettingField::text("processing_channel_id", false),
];

pub fn descriptor() -> GatewayDescriptor {
    GatewayDescriptor {
        id: "checkout",
        name: "Checkout.com",
        capabilities: Capabilities {
            checkout: true,
            webhooks: true,
            refunds: true,
            recurring: false,
        },
        secrets: &["secret_key", "webhook_signature_key"],
        settings: SETTINGS,
        currencies: &[
            "AED", "AUD", "BRL", "CAD", "CHF", "CZK", "DKK", "EUR", "GBP", "HKD", "HUF", "ILS",
            "INR", "JPY", "KES", "MXN", "NOK", "NZD", "PLN", "RON", "SAR", "SEK", "SGD", "USD",
            "ZAR",
        ],
    }
}

pub fn factory(cfg: &GatewayConfig) -> Result<Box<dyn PaymentGateway>, GatewayError> {
    let default = if cfg.bool("live") {
        LIVE_BASE
    } else {
        SANDBOX_BASE
    };
    let country = cfg
        .str("billing_country")
        .map(str::trim)
        .filter(|c| !c.is_empty())
        .unwrap_or("GB")
        .to_uppercase();
    if country.len() != 2 || !country.chars().all(|c| c.is_ascii_alphabetic()) {
        return Err(GatewayError::Config(
            "billing_country must be a 2-letter ISO code".into(),
        ));
    }
    let processing_channel_id = cfg
        .str("processing_channel_id")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    Ok(Box::new(CheckoutGateway {
        secret_key: cfg.secret("secret_key")?.into(),
        webhook_key: cfg.secret("webhook_signature_key")?.into(),
        base: api_base(&cfg.config, default)?,
        billing_country: country,
        processing_channel_id,
        t: cfg.transport.clone(),
    }))
}

impl CheckoutGateway {
    fn headers(&self, idem: Option<&str>) -> Vec<(String, String)> {
        let mut h = vec![
            (
                "Authorization".into(),
                format!("Bearer {}", self.secret_key),
            ),
            ("Content-Type".into(), "application/json".into()),
        ];
        if let Some(k) = idem {
            h.push(("Cko-Idempotency-Key".into(), k.into()));
        }
        h
    }

    fn spec(
        &self,
        method: &'static str,
        path: &str,
        body: Option<serde_json::Value>,
        idem: Option<&str>,
    ) -> HttpRequestSpec {
        HttpRequestSpec {
            method,
            url: format!("{}{path}", self.base),
            headers: self.headers(idem),
            body: body.map(|b| b.to_string()).unwrap_or_default(),
        }
    }

    pub fn verify(&self, h: &Headers, body: &[u8]) -> Result<(), GatewayError> {
        let sig = header(h, "cko-signature").ok_or(GatewayError::InvalidSignature)?;
        let want = hmac_sha256(self.webhook_key.as_bytes(), body);
        match hex::decode(sig.trim()) {
            Ok(b) if ct_eq(&b, &want) => Ok(()),
            _ => Err(GatewayError::InvalidSignature),
        }
    }

    /// Hosted Payments Page ids (`hpp_…`) resolve to the captured payment id.
    async fn payment_id_for(&self, provider_ref: &str) -> Result<String, GatewayError> {
        if !provider_ref.starts_with("hpp_") {
            return Ok(provider_ref.to_string());
        }
        let v = send_json(
            self.t.as_ref(),
            self.spec(
                "GET",
                &format!("/hosted-payments/{}", url_encode(provider_ref)),
                None,
                None,
            ),
        )
        .await?;
        v["payment_id"]
            .as_str()
            .or_else(|| v["id"].as_str().filter(|id| id.starts_with("pay_")))
            .map(str::to_string)
            .ok_or_else(|| GatewayError::Provider("hosted payment has no payment_id".into()))
    }
}

fn customer_email(r: &PaymentRequest) -> Option<String> {
    r.customer_email
        .as_deref()
        .map(str::trim)
        .filter(|e| !e.is_empty())
        .map(str::to_string)
}

fn event_type_kind(raw: &str) -> WebhookKind {
    let t = raw.rsplit('.').next().unwrap_or(raw);
    match t {
        "payment_approved" | "payment_captured" | "payment_paid" => WebhookKind::PaymentSucceeded,
        "payment_declined" | "payment_expired" | "payment_canceled" | "payment_cancelled"
        | "payment_voided" => WebhookKind::PaymentFailed,
        "payment_refunded" => WebhookKind::Refunded,
        "dispute_received" | "dispute_evidence_required" | "dispute_lost" => WebhookKind::Disputed,
        _ => WebhookKind::Ignored,
    }
}

impl PaymentGateway for CheckoutGateway {
    fn id(&self) -> &'static str {
        "checkout"
    }
    fn display_name(&self) -> &'static str {
        "Checkout.com"
    }
    fn capabilities(&self) -> Capabilities {
        descriptor().capabilities
    }
    fn create_payment<'a>(
        &'a self,
        r: &'a PaymentRequest,
    ) -> BoxFuture<'a, Result<PaymentInit, GatewayError>> {
        Box::pin(async move {
            let mut body = serde_json::json!({
                "amount": minor_units(r.amount)?,
                "currency": r.amount.currency.as_str(),
                "reference": r.payment_id,
                "billing": { "address": { "country": self.billing_country } },
                "success_url": r.success_url,
                "cancel_url": r.cancel_url,
                "failure_url": r.cancel_url,
                "metadata": {
                    "pelty_payment_id": r.payment_id,
                    "invoice": r.reference,
                },
            });
            if let Some(email) = customer_email(r) {
                body["customer"] = serde_json::json!({ "email": email });
            }
            if let Some(pc) = &self.processing_channel_id {
                body["processing_channel_id"] = serde_json::Value::String(pc.clone());
            }
            let v = send_json(
                self.t.as_ref(),
                self.spec(
                    "POST",
                    "/hosted-payments",
                    Some(body),
                    Some(&r.idempotency_key),
                ),
            )
            .await?;
            match (
                v["id"].as_str(),
                v["_links"]["redirect"]["href"]
                    .as_str()
                    .or_else(|| v["_links"]["redirect"]["url"].as_str()),
            ) {
                (Some(id), Some(url)) => Ok(PaymentInit::Redirect {
                    url: url.into(),
                    provider_ref: id.into(),
                }),
                _ => Err(GatewayError::Provider(
                    "missing id/_links.redirect.href".into(),
                )),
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
        let ev = v["type"]
            .as_str()
            .ok_or(GatewayError::MalformedPayload)?
            .to_string();
        let data = &v["data"];
        let kind = event_type_kind(&ev);
        let provider_ref = data["id"]
            .as_str()
            .or_else(|| data["payment_id"].as_str())
            .map(str::to_string);
        let id = v["id"]
            .as_str()
            .map(str::to_string)
            .or_else(|| provider_ref.clone().map(|r| format!("{r}:{ev}")))
            .ok_or(GatewayError::MalformedPayload)?;
        let mut e = WebhookEvent::new(id, ev, kind, provider_ref);
        e.payment_id = data["metadata"]["pelty_payment_id"]
            .as_str()
            .or_else(|| data["reference"].as_str())
            .map(str::to_string);
        Ok(e)
    }
    fn complete_payment<'a>(
        &'a self,
        id: &'a str,
        _q: &'a HashMap<String, String>,
    ) -> BoxFuture<'a, Result<CompleteStatus, GatewayError>> {
        Box::pin(async move {
            let path = if id.starts_with("hpp_") {
                format!("/hosted-payments/{}", url_encode(id))
            } else {
                format!("/payments/{}", url_encode(id))
            };
            let v = send_json(self.t.as_ref(), self.spec("GET", &path, None, None)).await?;
            let status = v["status"]
                .as_str()
                .or_else(|| v["payment_status"].as_str())
                .unwrap_or("unknown");
            Ok(match status {
                "Payment Received" | "Captured" | "Paid" | "Authorized" | "Card Verified" => {
                    CompleteStatus::Succeeded
                }
                "Expired" | "Declined" | "Canceled" | "Cancelled" | "Voided" => {
                    CompleteStatus::Failed
                }
                _ => CompleteStatus::Pending,
            })
        })
    }
    fn refund<'a>(
        &'a self,
        r: &'a str,
        amount: Money,
        idem: &'a str,
    ) -> BoxFuture<'a, Result<RefundResult, GatewayError>> {
        Box::pin(async move {
            let pay_id = self.payment_id_for(r).await?;
            let body = serde_json::json!({
                "amount": minor_units(amount)?,
                "reference": idem,
                "metadata": { "idempotency_key": idem },
            });
            let v = send_json(
                self.t.as_ref(),
                self.spec(
                    "POST",
                    &format!("/payments/{}/refunds", url_encode(&pay_id)),
                    Some(body),
                    Some(idem),
                ),
            )
            .await?;
            Ok(RefundResult {
                provider_ref: v["action_id"]
                    .as_str()
                    .or_else(|| v["id"].as_str())
                    .map(str::to_string),
                status: "pending".into(),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pelty_payments::test_util::*;

    fn g(t: &MockTransport) -> Box<dyn PaymentGateway> {
        factory(&cfg(
            "checkout",
            serde_json::json!({}),
            &[
                ("secret_key", "sk_sbox_x"),
                ("webhook_signature_key", "whsec_x"),
            ],
            t,
        ))
        .unwrap()
    }

    #[tokio::test]
    async fn hpp_webhook_refund() {
        let t = MockTransport::new();
        let gw = g(&t);
        t.push(
            201,
            r#"{"id":"hpp_1","_links":{"redirect":{"href":"https://pay.sandbox.checkout.com/page/hpp_1"}}}"#,
        );
        let mut request = req("10.00", "GBP");
        request.customer_email = Some("buyer@example.com".into());
        assert_eq!(
            gw.create_payment(&request).await.unwrap(),
            PaymentInit::Redirect {
                url: "https://pay.sandbox.checkout.com/page/hpp_1".into(),
                provider_ref: "hpp_1".into()
            }
        );
        let v: serde_json::Value = serde_json::from_str(&t.requests()[0].body).unwrap();
        assert_eq!(v["amount"], 1000);
        assert_eq!(v["currency"], "GBP");
        assert_eq!(v["billing"]["address"]["country"], "GB");
        assert_eq!(v["customer"]["email"], "buyer@example.com");
        assert_eq!(
            t.requests()[0].header("authorization"),
            Some("Bearer sk_sbox_x")
        );
        assert!(t.requests()[0]
            .url
            .starts_with("https://api.sandbox.checkout.com"));

        let body = r#"{"id":"evt_1","type":"payment_approved","data":{"id":"pay_1","reference":"pay_1","metadata":{"pelty_payment_id":"pay_1"}}}"#;
        let sig = hex::encode(hmac_sha256(b"whsec_x", body.as_bytes()));
        let h = hdrs(&[("cko-signature", &sig)]);
        let e = gw.parse_webhook(&h, body.as_bytes(), 0).unwrap();
        assert_eq!(
            (
                e.kind.clone(),
                e.provider_ref.as_deref(),
                e.payment_id.as_deref(),
                e.event_id.as_str()
            ),
            (
                WebhookKind::PaymentSucceeded,
                Some("pay_1"),
                Some("pay_1"),
                "evt_1"
            )
        );
        assert_eq!(
            gw.parse_webhook(&h, body.replace("pay_1", "pay_2").as_bytes(), 0)
                .unwrap_err(),
            GatewayError::InvalidSignature
        );

        t.push(
            200,
            r#"{"id":"hpp_1","status":"Payment Received","payment_id":"pay_1"}"#,
        );
        assert_eq!(
            gw.complete_payment("hpp_1", &HashMap::new()).await.unwrap(),
            CompleteStatus::Succeeded
        );

        t.push(
            200,
            r#"{"id":"hpp_1","status":"Payment Received","payment_id":"pay_1"}"#,
        );
        t.push(202, r#"{"action_id":"act_1","reference":"rk"}"#);
        let r = gw
            .refund("hpp_1", money("4.00", "GBP"), "rk")
            .await
            .unwrap();
        assert_eq!(r.status, "pending");
        assert_eq!(r.provider_ref.as_deref(), Some("act_1"));
        assert!(t
            .requests()
            .last()
            .unwrap()
            .url
            .ends_with("/payments/pay_1/refunds"));

        assert_eq!(
            factory(&cfg(
                "checkout",
                serde_json::json!({"billing_country": "USA"}),
                &[
                    ("secret_key", "sk_sbox_x"),
                    ("webhook_signature_key", "whsec_x"),
                ],
                t,
            ))
            .unwrap_err(),
            GatewayError::Config("billing_country must be a 2-letter ISO code".into())
        );
    }
}
