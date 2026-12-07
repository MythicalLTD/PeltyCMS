//! Adyen-style generic redirect gateway: Pay by Link (`POST /paymentLinks`,
//! `X-API-Key`), standard notifications with per-item HMAC
//! (`additionalData.hmacSignature` = base64(HMAC-SHA256 with the hex-decoded
//! key over the escaped, colon-joined fields)), and Checkout refunds
//! (`POST /payments/{pspReference}/refunds`).
//!
//! Checkout stores our payment id as the merchant reference and as the initial
//! `provider_ref`. AUTHORISATION notifications expose the PSP reference; the
//! host promotes `provider_ref` to that PSP so refunds can target it. Mock-
//! tested only — not verified against Adyen sandbox or live.
use base64::Engine;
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

pub const API_BASE: &str = "https://checkout-test.adyen.com/v71";

pub struct AdyenGateway {
    key: String,
    hmac_key: Vec<u8>,
    merchant: String,
    base: String,
    t: Arc<dyn HttpTransport>,
}

const SETTINGS: &[SettingField] = &[
    SettingField::text("merchant_account", true),
    SettingField::of("api_base", "url"),
];

pub fn descriptor() -> GatewayDescriptor {
    GatewayDescriptor {
        id: "adyen",
        name: "Adyen-style redirect",
        capabilities: Capabilities {
            checkout: true,
            webhooks: true,
            refunds: true,
            recurring: false,
        },
        secrets: &["api_key", "hmac_key"],
        settings: SETTINGS,
        currencies: &[],
    }
}

pub fn factory(cfg: &GatewayConfig) -> Result<Box<dyn PaymentGateway>, GatewayError> {
    Ok(Box::new(AdyenGateway {
        key: cfg.secret("api_key")?.into(),
        hmac_key: hex::decode(cfg.secret("hmac_key")?)
            .map_err(|_| GatewayError::Config("hmac_key must be hex".into()))?,
        merchant: cfg
            .str("merchant_account")
            .filter(|s| !s.is_empty())
            .ok_or_else(|| GatewayError::Config("merchant_account".into()))?
            .into(),
        // Test endpoint unless the operator sets the live URL explicitly.
        base: api_base(&cfg.config, API_BASE)?,
        t: cfg.transport.clone(),
    }))
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace(':', "\\:")
}

/// Signing string for one NotificationRequestItem.
pub fn signing_string(i: &serde_json::Value) -> String {
    let f = |p: &str| obj_str(i, p).unwrap_or_default();
    [
        f("pspReference"),
        f("originalReference"),
        f("merchantAccountCode"),
        f("merchantReference"),
        f("amount.value"),
        f("amount.currency"),
        f("eventCode"),
        f("success"),
    ]
    .iter()
    .map(|s| esc(s))
    .collect::<Vec<_>>()
    .join(":")
}

impl AdyenGateway {
    fn auth_headers(&self, idem: Option<&str>) -> Vec<(String, String)> {
        let mut h = vec![
            ("X-API-Key".into(), self.key.clone()),
            ("Content-Type".into(), "application/json".into()),
        ];
        if let Some(k) = idem {
            h.push(("Idempotency-Key".into(), k.into()));
        }
        h
    }
}

impl PaymentGateway for AdyenGateway {
    fn id(&self) -> &'static str {
        "adyen"
    }
    fn display_name(&self) -> &'static str {
        "Adyen"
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
                "reference": r.payment_id,
                "amount": {"value": minor_units(r.amount)?, "currency": r.amount.currency.as_str()},
                "merchantAccount": self.merchant,
                "returnUrl": r.success_url,
                "description": r.description,
                "shopperEmail": r.customer_email,
            });
            let spec = HttpRequestSpec {
                method: "POST",
                url: format!("{}/paymentLinks", self.base),
                headers: self.auth_headers(Some(&r.idempotency_key)),
                body: body.to_string(),
            };
            let v = send_json(self.t.as_ref(), spec).await?;
            let url = v["url"]
                .as_str()
                .ok_or_else(|| GatewayError::Provider("missing url".into()))?;
            // Merchant reference until AUTHORISATION promotes to pspReference.
            Ok(PaymentInit::Redirect {
                url: url.into(),
                provider_ref: r.payment_id.clone(),
            })
        })
    }
    fn parse_webhook(
        &self,
        _h: &Headers,
        body: &[u8],
        _now: i64,
    ) -> Result<WebhookEvent, GatewayError> {
        let v: serde_json::Value =
            serde_json::from_slice(body).map_err(|_| GatewayError::MalformedPayload)?;
        let item = &v["notificationItems"][0]["NotificationRequestItem"];
        if !item.is_object() {
            return Err(GatewayError::MalformedPayload);
        }
        let sig =
            obj_str(item, "additionalData.hmacSignature").ok_or(GatewayError::InvalidSignature)?;
        let want = hmac_sha256(&self.hmac_key, signing_string(item).as_bytes());
        let got = base64::engine::general_purpose::STANDARD
            .decode(sig)
            .map_err(|_| GatewayError::InvalidSignature)?;
        if !ct_eq(&got, &want) {
            return Err(GatewayError::InvalidSignature);
        }
        let code = obj_str(item, "eventCode").unwrap_or_default();
        let ok = obj_str(item, "success").as_deref() == Some("true");
        let kind = match (code.as_str(), ok) {
            ("AUTHORISATION", true) => WebhookKind::PaymentSucceeded,
            ("AUTHORISATION", false) => WebhookKind::PaymentFailed,
            ("REFUND", true) => WebhookKind::Refunded,
            ("CHARGEBACK", _) | ("NOTIFICATION_OF_CHARGEBACK", _) => WebhookKind::Disputed,
            _ => WebhookKind::Ignored,
        };
        let psp = obj_str(item, "pspReference").ok_or(GatewayError::MalformedPayload)?;
        let merchant = obj_str(item, "merchantReference");
        let original = obj_str(item, "originalReference");
        // AUTHORISATION: provider_ref = PSP (host promotes stored merchant ref).
        // REFUND/CHARGEBACK: match the payment via originalReference (PSP) with
        // merchantReference as payment_id fallback.
        let provider_ref = match kind {
            WebhookKind::Refunded | WebhookKind::Disputed => {
                original.or_else(|| merchant.clone()).or(Some(psp.clone()))
            }
            _ => Some(psp.clone()),
        };
        let mut e = WebhookEvent::new(format!("{psp}:{code}:{ok}"), code, kind, provider_ref);
        e.payment_id = merchant;
        Ok(e)
    }
    fn refund<'a>(
        &'a self,
        provider_ref: &'a str,
        amount: Money,
        idem: &'a str,
    ) -> BoxFuture<'a, Result<RefundResult, GatewayError>> {
        Box::pin(async move {
            let body = serde_json::json!({
                "merchantAccount": self.merchant,
                "amount": {
                    "currency": amount.currency.as_str(),
                    "value": minor_units(amount)?,
                },
                "reference": idem,
            });
            let v = send_json(
                self.t.as_ref(),
                HttpRequestSpec {
                    method: "POST",
                    url: format!(
                        "{}/payments/{}/refunds",
                        self.base,
                        url_encode(provider_ref)
                    ),
                    headers: self.auth_headers(Some(idem)),
                    body: body.to_string(),
                },
            )
            .await?;
            // Checkout refunds return the modification pspReference; status is
            // finalised by a later REFUND notification.
            let refund_psp = v["pspReference"]
                .as_str()
                .or_else(|| v["paymentPspReference"].as_str())
                .map(str::to_string);
            Ok(RefundResult {
                provider_ref: refund_psp,
                status: "pending".into(),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pelty_payments::test_util::*;

    const KEY: &str = "44782DEF547AAA06C910C43932B1EB0C71FC68D9D0C057550C48EC2ACF6BA056";

    fn gw(t: &MockTransport) -> Box<dyn PaymentGateway> {
        factory(&cfg(
            "adyen",
            serde_json::json!({"merchant_account": "TestMerchant"}),
            &[("api_key", "AQE"), ("hmac_key", KEY)],
            t,
        ))
        .unwrap()
    }

    #[tokio::test]
    async fn link_and_hmac_notification() {
        let t = MockTransport::new();
        let gw = gw(&t);
        t.push(201, r#"{"id":"PL1","url":"https://test.adyen.link/PL1"}"#);
        assert_eq!(
            gw.create_payment(&req("10.5", "EUR")).await.unwrap(),
            PaymentInit::Redirect {
                url: "https://test.adyen.link/PL1".into(),
                provider_ref: "pay_1".into()
            }
        );
        let v: serde_json::Value = serde_json::from_str(&t.requests()[0].body).unwrap();
        assert_eq!(v["amount"]["value"], 1050);
        assert!(t.requests()[0]
            .url
            .starts_with("https://checkout-test.adyen.com"));

        // Signature computed independently in Python:
        // base64(hmac(bytes.fromhex(KEY), b"7914073381342284::TestMerchant:pay_1:1050:EUR:AUTHORISATION:true", sha256))
        let sig = "6JAYqENwSbDKqOxEv30u+mCNiKBur7xF1Et9vViwkK4=";
        let body = format!(
            r#"{{"live":"false","notificationItems":[{{"NotificationRequestItem":{{"additionalData":{{"hmacSignature":"{sig}"}},"amount":{{"currency":"EUR","value":1050}},"eventCode":"AUTHORISATION","merchantAccountCode":"TestMerchant","merchantReference":"pay_1","pspReference":"7914073381342284","success":"true"}}}}]}}"#
        );
        let e = gw
            .parse_webhook(&Headers::new(), body.as_bytes(), 0)
            .unwrap();
        assert_eq!(
            (e.kind, e.provider_ref.as_deref(), e.payment_id.as_deref()),
            (
                WebhookKind::PaymentSucceeded,
                Some("7914073381342284"),
                Some("pay_1")
            )
        );
        assert_eq!(
            gw.parse_webhook(&Headers::new(), body.replace("1050", "1").as_bytes(), 0)
                .unwrap_err(),
            GatewayError::InvalidSignature
        );
    }

    #[tokio::test]
    async fn refund_posts_to_psp() {
        let t = MockTransport::new();
        let gw = gw(&t);
        t.push(201, r#"{"pspReference":"RF-9","status":"received"}"#);
        let r = gw
            .refund("7914073381342284", money("2.50", "EUR"), "rk")
            .await
            .unwrap();
        assert_eq!(
            r,
            RefundResult {
                provider_ref: Some("RF-9".into()),
                status: "pending".into()
            }
        );
        let last = &t.requests()[0];
        assert!(last.url.ends_with("/payments/7914073381342284/refunds"));
        assert_eq!(last.header("Idempotency-Key"), Some("rk"));
        assert_eq!(last.header("X-API-Key"), Some("AQE"));
        let v: serde_json::Value = serde_json::from_str(&last.body).unwrap();
        assert_eq!(v["amount"]["value"], 250);
        assert_eq!(v["merchantAccount"], "TestMerchant");
        assert_eq!(v["reference"], "rk");
    }

    #[tokio::test]
    async fn refund_notification_uses_original_reference() {
        let t = MockTransport::new();
        let gw = gw(&t);
        // originalReference=payment PSP; pspReference=refund PSP.
        // Signing string: "RF1:7914073381342284:TestMerchant:pay_1:250:EUR:REFUND:true"
        let sig = {
            let raw = hmac_sha256(
                &hex::decode(KEY).unwrap(),
                b"RF1:7914073381342284:TestMerchant:pay_1:250:EUR:REFUND:true",
            );
            base64::engine::general_purpose::STANDARD.encode(raw)
        };
        let body = format!(
            r#"{{"live":"false","notificationItems":[{{"NotificationRequestItem":{{"additionalData":{{"hmacSignature":"{sig}"}},"amount":{{"currency":"EUR","value":250}},"eventCode":"REFUND","merchantAccountCode":"TestMerchant","merchantReference":"pay_1","originalReference":"7914073381342284","pspReference":"RF1","success":"true"}}}}]}}"#
        );
        let e = gw
            .parse_webhook(&Headers::new(), body.as_bytes(), 0)
            .unwrap();
        assert_eq!(
            (e.kind, e.provider_ref.as_deref(), e.payment_id.as_deref()),
            (
                WebhookKind::Refunded,
                Some("7914073381342284"),
                Some("pay_1")
            )
        );
    }

    #[test]
    fn escapes_colons_and_backslashes() {
        let i = serde_json::json!({"pspReference": "a:b", "merchantReference": "c\\d", "amount": {"value": 1, "currency": "EUR"}, "eventCode": "X", "success": "true"});
        assert_eq!(signing_string(&i), "a\\:b:::c\\\\d:1:EUR:X:true");
    }

    #[test]
    fn advertises_refunds() {
        assert!(descriptor().capabilities.refunds);
    }
}
