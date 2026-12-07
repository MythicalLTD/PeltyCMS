//! Paystack (Transaction Initialize API). Webhooks: `x-paystack-signature` =
//! hex(HMAC-SHA512(body, secret_key)). Same API host for test and live keys
//! (`sk_test_…` / `sk_live_…`). Verified with mocked HTTP only.
use pelty_payments::http::{api_base, ct_eq, hmac_sha512, send_json, url_encode};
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

pub const API_BASE: &str = "https://api.paystack.co";

pub struct PaystackGateway {
    secret_key: String,
    base: String,
    t: Arc<dyn HttpTransport>,
}

const SETTINGS: &[SettingField] = &[SettingField::of("api_base", "url")];

pub fn descriptor() -> GatewayDescriptor {
    GatewayDescriptor {
        id: "paystack",
        name: "Paystack",
        capabilities: Capabilities {
            checkout: true,
            webhooks: true,
            refunds: true,
            recurring: false,
        },
        secrets: &["secret_key"],
        settings: SETTINGS,
        currencies: &[
            "NGN", "GHS", "ZAR", "USD", "KES", "XOF", "EGP", "RWF", "XAF", "TZS", "UGX",
        ],
    }
}

pub fn factory(cfg: &GatewayConfig) -> Result<Box<dyn PaymentGateway>, GatewayError> {
    Ok(Box::new(PaystackGateway {
        secret_key: cfg.secret("secret_key")?.into(),
        base: api_base(&cfg.config, API_BASE)?,
        t: cfg.transport.clone(),
    }))
}

impl PaystackGateway {
    fn spec(
        &self,
        method: &'static str,
        path: &str,
        body: Option<serde_json::Value>,
    ) -> HttpRequestSpec {
        let mut headers = vec![(
            "Authorization".into(),
            format!("Bearer {}", self.secret_key),
        )];
        if body.is_some() {
            headers.push(("Content-Type".into(), "application/json".into()));
        }
        HttpRequestSpec {
            method,
            url: format!("{}{path}", self.base),
            headers,
            body: body.map(|b| b.to_string()).unwrap_or_default(),
        }
    }

    pub fn verify(&self, h: &Headers, body: &[u8]) -> Result<(), GatewayError> {
        let sig = header(h, "x-paystack-signature").ok_or(GatewayError::InvalidSignature)?;
        let want = hmac_sha512(self.secret_key.as_bytes(), body);
        match hex::decode(sig.trim()) {
            Ok(b) if ct_eq(&b, &want) => Ok(()),
            _ => Err(GatewayError::InvalidSignature),
        }
    }

    async fn verify_transaction(&self, reference: &str) -> Result<serde_json::Value, GatewayError> {
        send_json(
            self.t.as_ref(),
            self.spec(
                "GET",
                &format!("/transaction/verify/{}", url_encode(reference)),
                None,
            ),
        )
        .await
    }
}

fn customer_email(r: &PaymentRequest) -> String {
    r.customer_email
        .as_deref()
        .map(str::trim)
        .filter(|e| !e.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("{}@customer.invalid", r.payment_id))
}

fn status_kind(status: &str) -> WebhookKind {
    match status {
        "success" => WebhookKind::PaymentSucceeded,
        "failed" | "abandoned" => WebhookKind::PaymentFailed,
        _ => WebhookKind::Ignored,
    }
}

impl PaymentGateway for PaystackGateway {
    fn id(&self) -> &'static str {
        "paystack"
    }
    fn display_name(&self) -> &'static str {
        "Paystack"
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
                "email": customer_email(r),
                "amount": minor_units(r.amount)?,
                "currency": r.amount.currency.as_str(),
                "reference": r.payment_id,
                "callback_url": r.success_url,
                "metadata": {
                    "pelty_payment_id": r.payment_id,
                    "invoice": r.reference,
                    "cancel_action": r.cancel_url,
                },
            });
            let v = send_json(
                self.t.as_ref(),
                self.spec("POST", "/transaction/initialize", Some(body)),
            )
            .await?;
            let data = &v["data"];
            match (
                data["reference"].as_str(),
                data["authorization_url"].as_str(),
            ) {
                (Some(reference), Some(url)) => Ok(PaymentInit::Redirect {
                    url: url.into(),
                    provider_ref: reference.into(),
                }),
                _ => Err(GatewayError::Provider(
                    "missing data.reference/authorization_url".into(),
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
        let ev = v["event"]
            .as_str()
            .ok_or(GatewayError::MalformedPayload)?
            .to_string();
        let data = &v["data"];
        let (kind, provider_ref) = match ev.as_str() {
            "charge.success" => (
                WebhookKind::PaymentSucceeded,
                data["reference"].as_str().map(str::to_string),
            ),
            "charge.failed" => (
                WebhookKind::PaymentFailed,
                data["reference"].as_str().map(str::to_string),
            ),
            "refund.processed" | "refund.failed" => (
                if ev == "refund.processed" {
                    WebhookKind::Refunded
                } else {
                    WebhookKind::Ignored
                },
                data["transaction_reference"]
                    .as_str()
                    .or_else(|| data["reference"].as_str())
                    .map(str::to_string),
            ),
            _ => (WebhookKind::Ignored, None),
        };
        let id = data["id"]
            .as_i64()
            .map(|n| n.to_string())
            .or_else(|| data["id"].as_str().map(str::to_string))
            .or_else(|| provider_ref.clone().map(|r| format!("{r}:{ev}")))
            .ok_or(GatewayError::MalformedPayload)?;
        let mut e = WebhookEvent::new(id, ev, kind, provider_ref);
        e.payment_id = data["metadata"]["pelty_payment_id"]
            .as_str()
            .map(str::to_string);
        Ok(e)
    }
    fn complete_payment<'a>(
        &'a self,
        id: &'a str,
        _q: &'a HashMap<String, String>,
    ) -> BoxFuture<'a, Result<CompleteStatus, GatewayError>> {
        Box::pin(async move {
            let v = self.verify_transaction(id).await?;
            let status = v["data"]["status"].as_str().unwrap_or("unknown");
            Ok(match status_kind(status) {
                WebhookKind::PaymentSucceeded => CompleteStatus::Succeeded,
                WebhookKind::PaymentFailed => CompleteStatus::Failed,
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
            let body = serde_json::json!({
                "transaction": r,
                "amount": minor_units(amount)?,
                "merchant_note": idem,
                "reference": idem,
            });
            let v = send_json(self.t.as_ref(), self.spec("POST", "/refund", Some(body))).await?;
            let data = &v["data"];
            let status = match data["status"].as_str() {
                Some("processed") => "succeeded",
                Some("failed") => "failed",
                Some("pending") | Some("processing") => "pending",
                _ => "pending",
            };
            Ok(RefundResult {
                provider_ref: data["id"]
                    .as_i64()
                    .map(|n| n.to_string())
                    .or_else(|| data["id"].as_str().map(str::to_string))
                    .or_else(|| data["transaction_reference"].as_str().map(str::to_string)),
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
            "paystack",
            serde_json::json!({}),
            &[("secret_key", "sk_test_x")],
            t,
        ))
        .unwrap()
    }

    #[tokio::test]
    async fn initialize_webhook_refund() {
        let t = MockTransport::new();
        let gw = g(&t);
        t.push(
            200,
            r#"{"status":true,"data":{"authorization_url":"https://checkout.paystack.com/abc","access_code":"abc","reference":"pay_1"}}"#,
        );
        let mut request = req("500", "NGN");
        request.customer_email = Some("buyer@example.com".into());
        assert_eq!(
            gw.create_payment(&request).await.unwrap(),
            PaymentInit::Redirect {
                url: "https://checkout.paystack.com/abc".into(),
                provider_ref: "pay_1".into()
            }
        );
        let v: serde_json::Value = serde_json::from_str(&t.requests()[0].body).unwrap();
        assert_eq!(v["amount"], 50000);
        assert_eq!(v["email"], "buyer@example.com");
        assert_eq!(v["currency"], "NGN");
        assert_eq!(v["reference"], "pay_1");
        assert_eq!(
            t.requests()[0].header("authorization"),
            Some("Bearer sk_test_x")
        );
        assert!(
            t.requests()[0].url.starts_with("https://api.paystack.co"),
            "default Paystack API host"
        );

        let body = r#"{"event":"charge.success","data":{"id":99,"reference":"pay_1","status":"success","metadata":{"pelty_payment_id":"pay_1"}}}"#;
        let sig = hex::encode(hmac_sha512(b"sk_test_x", body.as_bytes()));
        let h = hdrs(&[("x-paystack-signature", &sig)]);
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
                "99"
            )
        );
        assert_eq!(
            gw.parse_webhook(&h, body.replace("pay_1", "pay_2").as_bytes(), 0)
                .unwrap_err(),
            GatewayError::InvalidSignature
        );

        t.push(
            200,
            r#"{"status":true,"data":{"status":"success","reference":"pay_1"}}"#,
        );
        assert_eq!(
            gw.complete_payment("pay_1", &HashMap::new()).await.unwrap(),
            CompleteStatus::Succeeded
        );

        t.push(
            200,
            r#"{"status":true,"data":{"id":7,"status":"processed","transaction_reference":"pay_1"}}"#,
        );
        let r = gw.refund("pay_1", money("100", "NGN"), "rk").await.unwrap();
        assert_eq!(r.status, "succeeded");
        assert_eq!(r.provider_ref.as_deref(), Some("7"));
        assert!(t.requests().last().unwrap().url.ends_with("/refund"));
    }
}
