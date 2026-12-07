//! Amazon Pay Checkout v2 scaffold (sandbox-first).
//!
//! Creates a Checkout Session (`POST /checkoutSessions`) and redirects to
//! `webCheckoutDetails.amazonPayRedirectUrl`. Instant Payment Notifications are
//! verified with a shared-secret HMAC stub
//! (`x-amz-pay-webhook-signature` = hex(HMAC-SHA256(body, webhook_secret))) —
//! standing in for SNS certificate verification until sandbox-proven.
//! Refunds call `POST /charges/{chargeId}/refunds`.
//!
//! Request `Authorization` uses a scaffold HMAC over the body keyed by the
//! private key material (not full AMZN-PAY-RSASSA-PSS-V2). Mock-tested only —
//! not verified against Amazon Pay sandbox or live.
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

pub const SANDBOX_BASE: &str = "https://pay-api.amazon.com/sandbox/v2";
pub const LIVE_BASE: &str = "https://pay-api.amazon.com/live/v2";

pub struct AmazonPayGateway {
    store_id: String,
    public_key_id: String,
    private_key: String,
    secret: String,
    region: String,
    base: String,
    t: Arc<dyn HttpTransport>,
}

const SETTINGS: &[SettingField] = &[
    SettingField::text("store_id", true),
    SettingField::text("region", false),
    SettingField::of("live", "bool"),
    SettingField::of("api_base", "url"),
];

pub fn descriptor() -> GatewayDescriptor {
    GatewayDescriptor {
        id: "amazon-pay",
        name: "Amazon Pay",
        capabilities: Capabilities {
            checkout: true,
            webhooks: true,
            refunds: true,
            recurring: false,
        },
        secrets: &["public_key_id", "private_key", "webhook_secret"],
        settings: SETTINGS,
        currencies: &[
            "AUD", "GBP", "DKK", "EUR", "HKD", "JPY", "NZD", "NOK", "ZAR", "SEK", "CHF", "USD",
        ],
    }
}

fn region_host(region: &str) -> &'static str {
    match region.trim().to_ascii_lowercase().as_str() {
        "eu" => "pay-api.amazon.eu",
        "uk" => "pay-api.amazon.co.uk",
        "jp" => "pay-api.amazon.co.jp",
        _ => "pay-api.amazon.com",
    }
}

fn default_base(live: bool, region: &str) -> String {
    let env = if live { "live" } else { "sandbox" };
    format!("https://{}/{env}/v2", region_host(region))
}

pub fn factory(cfg: &GatewayConfig) -> Result<Box<dyn PaymentGateway>, GatewayError> {
    let region = cfg.str("region").unwrap_or("na").to_string();
    let store_id = cfg
        .str("store_id")
        .filter(|s| !s.is_empty())
        .ok_or_else(|| GatewayError::Config("store_id".into()))?
        .to_string();
    let default = default_base(cfg.bool("live"), &region);
    Ok(Box::new(AmazonPayGateway {
        store_id,
        public_key_id: cfg.secret("public_key_id")?.into(),
        private_key: cfg.secret("private_key")?.into(),
        secret: cfg.secret("webhook_secret")?.into(),
        region,
        base: api_base(&cfg.config, &default)?,
        t: cfg.transport.clone(),
    }))
}

impl AmazonPayGateway {
    fn host(&self) -> String {
        self.base
            .trim_start_matches("https://")
            .trim_start_matches("http://")
            .split('/')
            .next()
            .unwrap_or(region_host(&self.region))
            .to_string()
    }

    /// Scaffold Authorization header (HMAC stand-in for RSASSA-PSS-V2).
    fn authorization(&self, body: &str) -> String {
        let sig = hex::encode(hmac_sha256(self.private_key.as_bytes(), body.as_bytes()));
        format!(
            "AMZN-PAY-RSASSA-PSS-V2 PublicKeyId={}, SignedHeaders=accept;content-type;x-amz-pay-host;x-amz-pay-region, Signature={sig}",
            self.public_key_id
        )
    }

    fn headers(&self, body: &str, idem: Option<&str>) -> Vec<(String, String)> {
        let mut h = vec![
            ("Accept".into(), "application/json".into()),
            ("Content-Type".into(), "application/json".into()),
            ("x-amz-pay-host".into(), self.host()),
            ("x-amz-pay-region".into(), self.region.clone()),
            ("Authorization".into(), self.authorization(body)),
        ];
        if let Some(k) = idem {
            h.push(("x-amz-pay-idempotency-key".into(), k.into()));
        }
        h
    }

    fn post(&self, path: &str, body: serde_json::Value, idem: Option<&str>) -> HttpRequestSpec {
        let body = body.to_string();
        HttpRequestSpec {
            method: "POST",
            url: format!("{}{path}", self.base),
            headers: self.headers(&body, idem),
            body,
        }
    }

    pub fn verify(&self, h: &Headers, body: &[u8]) -> Result<(), GatewayError> {
        let sig = header(h, "x-amz-pay-webhook-signature").ok_or(GatewayError::InvalidSignature)?;
        let want = hmac_sha256(self.secret.as_bytes(), body);
        if hex::decode(sig.trim()).is_ok_and(|b| ct_eq(&b, &want)) {
            Ok(())
        } else {
            Err(GatewayError::InvalidSignature)
        }
    }
}

fn charge_kind(state: &str) -> WebhookKind {
    match state {
        "Captured" | "Completed" | "Authorized" => WebhookKind::PaymentSucceeded,
        "Declined" | "Canceled" | "Cancelled" => WebhookKind::PaymentFailed,
        "Refunded" => WebhookKind::Refunded,
        _ => WebhookKind::Ignored,
    }
}

impl PaymentGateway for AmazonPayGateway {
    fn id(&self) -> &'static str {
        "amazon-pay"
    }
    fn display_name(&self) -> &'static str {
        "Amazon Pay"
    }
    fn capabilities(&self) -> Capabilities {
        descriptor().capabilities
    }
    fn create_payment<'a>(
        &'a self,
        r: &'a PaymentRequest,
    ) -> BoxFuture<'a, Result<PaymentInit, GatewayError>> {
        Box::pin(async move {
            let amount = decimal_str(r.amount)?;
            let body = serde_json::json!({
                "webCheckoutDetails": {
                    "checkoutResultReturnUrl": r.success_url,
                    "checkoutCancelUrl": r.cancel_url,
                },
                "storeId": self.store_id,
                "paymentDetails": {
                    "paymentIntent": "AuthorizeWithCapture",
                    "chargeAmount": {
                        "amount": amount,
                        "currencyCode": r.amount.currency.as_str(),
                    },
                },
                "merchantMetadata": {
                    "merchantReferenceId": r.payment_id,
                    "noteToBuyer": r.description,
                },
            });
            let v = send_json(
                self.t.as_ref(),
                self.post("/checkoutSessions", body, Some(&r.idempotency_key)),
            )
            .await?;
            match (
                obj_str(&v, "checkoutSessionId"),
                obj_str(&v, "webCheckoutDetails.amazonPayRedirectUrl"),
            ) {
                (Some(id), Some(url)) => Ok(PaymentInit::Redirect {
                    url,
                    provider_ref: id,
                }),
                _ => Err(GatewayError::Provider(
                    "missing checkoutSessionId/amazonPayRedirectUrl".into(),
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
        // SNS envelopes wrap the charge payload in `Message`; accept both shapes.
        let payload = if let Some(msg) = v["Message"].as_str() {
            serde_json::from_str(msg).map_err(|_| GatewayError::MalformedPayload)?
        } else {
            v
        };
        let object_type = obj_str(&payload, "ObjectType").unwrap_or_default();
        let object_id = obj_str(&payload, "ObjectId").ok_or(GatewayError::MalformedPayload)?;
        let notification_id =
            obj_str(&payload, "NotificationId").unwrap_or_else(|| object_id.clone());
        let notification_type = obj_str(&payload, "NotificationType").unwrap_or_default();
        let (kind, provider_ref) = match object_type.as_str() {
            "REFUND" => {
                let state = obj_str(&payload, "RefundState").unwrap_or_default();
                let charge = obj_str(&payload, "ChargeId").unwrap_or_else(|| object_id.clone());
                (charge_kind(&state), Some(charge))
            }
            _ => {
                let state = obj_str(&payload, "ChargeState")
                    .or_else(|| obj_str(&payload, "CheckoutSessionState"))
                    .unwrap_or_default();
                (charge_kind(&state), Some(object_id.clone()))
            }
        };
        let mut e = WebhookEvent::new(notification_id, notification_type, kind, provider_ref);
        e.payment_id = obj_str(&payload, "MerchantMetadata.merchantReferenceId");
        Ok(e)
    }
    fn complete_payment<'a>(
        &'a self,
        session_id: &'a str,
        _q: &'a HashMap<String, String>,
    ) -> BoxFuture<'a, Result<CompleteStatus, GatewayError>> {
        Box::pin(async move {
            let body = serde_json::json!({});
            // Complete Checkout Session finalises the charge after return URL.
            let v = send_json(
                self.t.as_ref(),
                self.post(
                    &format!("/checkoutSessions/{}/complete", url_encode(session_id)),
                    body,
                    None,
                ),
            )
            .await?;
            let state = obj_str(&v, "statusDetails.state").unwrap_or_default();
            Ok(match state.as_str() {
                "Completed" => CompleteStatus::Succeeded,
                "Canceled" | "Cancelled" => CompleteStatus::Failed,
                _ if obj_str(&v, "chargeId").is_some() => CompleteStatus::Succeeded,
                _ => CompleteStatus::Pending,
            })
        })
    }
    fn refund<'a>(
        &'a self,
        charge_id: &'a str,
        amount: Money,
        idem: &'a str,
    ) -> BoxFuture<'a, Result<RefundResult, GatewayError>> {
        Box::pin(async move {
            let body = serde_json::json!({
                "refundAmount": {
                    "amount": decimal_str(amount)?,
                    "currencyCode": amount.currency.as_str(),
                },
            });
            let v = send_json(
                self.t.as_ref(),
                self.post(
                    &format!("/charges/{}/refunds", url_encode(charge_id)),
                    body,
                    Some(idem),
                ),
            )
            .await?;
            let status = match obj_str(&v, "statusDetails.state").as_deref() {
                Some("Refunded") | Some("Completed") => "succeeded",
                Some("Declined") => "failed",
                _ => "pending",
            };
            Ok(RefundResult {
                provider_ref: obj_str(&v, "refundId"),
                status: status.into(),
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
            "amazon-pay",
            serde_json::json!({"store_id": "amzn1.application-oa2-client.test"}),
            &[
                ("public_key_id", "PUBLICKEYID"),
                ("private_key", "PEM_STUB"),
                ("webhook_secret", "whs"),
            ],
            t,
        ))
        .unwrap()
    }

    #[tokio::test]
    async fn checkout_session_webhook_refund() {
        let t = MockTransport::new();
        assert!(
            t.offline(),
            "MockTransport must advertise offline for WASM SSRF skip"
        );
        let gw = g(&t);
        t.push(
            201,
            r#"{"checkoutSessionId":"cs_1","webCheckoutDetails":{"amazonPayRedirectUrl":"https://payments.amazon.com/checkout/cs_1"}}"#,
        );
        assert_eq!(
            gw.create_payment(&req("19.99", "USD")).await.unwrap(),
            PaymentInit::Redirect {
                url: "https://payments.amazon.com/checkout/cs_1".into(),
                provider_ref: "cs_1".into()
            }
        );
        assert!(
            t.requests()[0].url.starts_with(SANDBOX_BASE),
            "sandbox by default"
        );
        let v: serde_json::Value = serde_json::from_str(&t.requests()[0].body).unwrap();
        assert_eq!(v["paymentDetails"]["chargeAmount"]["amount"], "19.99");
        assert_eq!(v["merchantMetadata"]["merchantReferenceId"], "pay_1");
        assert_eq!(v["storeId"], "amzn1.application-oa2-client.test");
        assert!(t.requests()[0]
            .header("authorization")
            .unwrap()
            .contains("PublicKeyId=PUBLICKEYID"));
        assert_eq!(
            t.requests()[0].header("x-amz-pay-idempotency-key"),
            Some("idem-1")
        );

        let body = r#"{"NotificationType":"STATE_CHANGE","ObjectType":"CHARGE","ObjectId":"charge_1","ChargePermissionId":"C01","NotificationId":"nid_1","ChargeState":"Captured","MerchantMetadata":{"merchantReferenceId":"p1"}}"#;
        // python3: hmac.new(b"whs", body, sha256).hexdigest()
        let sig = "2d5a50d0124ff1e445864f07067be7234471bb13e4c974657e7f52106c850e64";
        let e = gw
            .parse_webhook(
                &hdrs(&[("x-amz-pay-webhook-signature", sig)]),
                body.as_bytes(),
                0,
            )
            .unwrap();
        assert_eq!(
            (e.kind, e.provider_ref.as_deref(), e.payment_id.as_deref()),
            (WebhookKind::PaymentSucceeded, Some("charge_1"), Some("p1"))
        );
        assert!(gw
            .parse_webhook(
                &hdrs(&[("x-amz-pay-webhook-signature", "00")]),
                body.as_bytes(),
                0
            )
            .is_err());

        t.push(
            200,
            r#"{"checkoutSessionId":"cs_1","statusDetails":{"state":"Completed"},"chargeId":"charge_1"}"#,
        );
        assert_eq!(
            gw.complete_payment("cs_1", &HashMap::new()).await.unwrap(),
            CompleteStatus::Succeeded
        );

        t.push(
            201,
            r#"{"refundId":"refund_1","statusDetails":{"state":"Refunded"}}"#,
        );
        let r = gw
            .refund("charge_1", money("5.00", "USD"), "rk")
            .await
            .unwrap();
        assert_eq!(
            r,
            RefundResult {
                provider_ref: Some("refund_1".into()),
                status: "succeeded".into()
            }
        );
        let reqs = t.requests();
        let last = reqs.last().unwrap();
        assert!(last.url.ends_with("/charges/charge_1/refunds"));
        let rv: serde_json::Value = serde_json::from_str(&last.body).unwrap();
        assert_eq!(rv["refundAmount"]["amount"], "5.00");
    }

    #[test]
    fn advertises_refunds_and_webhooks() {
        let c = descriptor().capabilities;
        assert!(c.refunds && c.webhooks && c.checkout);
    }

    #[test]
    fn refuses_non_https_api_base() {
        let t = MockTransport::new();
        let err = factory(&cfg(
            "amazon-pay",
            serde_json::json!({
                "store_id": "store",
                "api_base": "http://evil.example"
            }),
            &[
                ("public_key_id", "k"),
                ("private_key", "p"),
                ("webhook_secret", "s"),
            ],
            &t,
        ))
        .err()
        .expect("api_base guard");
        assert!(matches!(err, GatewayError::Config(_)));
    }
}
