//! SEPA Direct Debit (WHMCS-parity starter).
//!
//! Checkout returns bank [`Instructions`] with the operator's creditor
//! IBAN/BIC/CI and a generated mandate reference (`SEPA-{payment_id}`).
//! Collection clears days later; [`complete_payment`] is always `Pending`
//! until a signed settlement webhook arrives.
//!
//! Webhooks: `X-Sepa-Signature` = hex(HMAC-SHA256(body, webhook_secret)).
//! Body is JSON `{ "id", "event", "mandate_ref", "payment_id"? }` where
//! `event` is `sepa.settled` / `sepa.failed` / `sepa.chargeback` /
//! `sepa.refunded`. No outbound provider HTTP — unit-tested only.
use pelty_payments::http::{ct_eq, hmac_sha256};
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

pub struct SepaGateway {
    creditor_name: String,
    creditor_iban: String,
    creditor_bic: String,
    creditor_id: String,
    bank_name: String,
    extra: String,
    webhook_secret: String,
}

const SETTINGS: &[SettingField] = &[
    SettingField::text("creditor_name", true),
    SettingField::text("creditor_iban", true),
    SettingField::text("creditor_bic", false),
    SettingField::text("creditor_id", true),
    SettingField::text("bank_name", false),
    SettingField::of("instructions", "textarea"),
];

pub fn descriptor() -> GatewayDescriptor {
    GatewayDescriptor {
        id: "sepa",
        name: "SEPA Direct Debit",
        capabilities: Capabilities {
            checkout: true,
            webhooks: true,
            refunds: false,
            recurring: false,
        },
        secrets: &["webhook_secret"],
        settings: SETTINGS,
        // SEPA Core is EUR-only; other scheme currencies are a later stretch.
        currencies: &["EUR"],
    }
}

pub fn factory(cfg: &GatewayConfig) -> Result<Box<dyn PaymentGateway>, GatewayError> {
    let required = |k: &str| -> Result<String, GatewayError> {
        cfg.str(k)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .ok_or_else(|| GatewayError::Config(k.into()))
    };
    Ok(Box::new(SepaGateway {
        creditor_name: required("creditor_name")?,
        creditor_iban: required("creditor_iban")?,
        creditor_bic: cfg
            .str("creditor_bic")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("")
            .to_string(),
        creditor_id: required("creditor_id")?,
        bank_name: cfg
            .str("bank_name")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("")
            .to_string(),
        extra: cfg.str("instructions").unwrap_or("").trim().to_string(),
        webhook_secret: cfg.secret("webhook_secret")?.into(),
    }))
}

/// Mandate reference stored / echoed on webhooks.
pub fn mandate_ref(payment_id: &str) -> String {
    format!("SEPA-{payment_id}")
}

/// Webhook `event` → kind.
pub fn classify(event: &str) -> WebhookKind {
    match event {
        "sepa.settled" => WebhookKind::PaymentSucceeded,
        "sepa.failed" => WebhookKind::PaymentFailed,
        "sepa.chargeback" => WebhookKind::Disputed,
        "sepa.refunded" => WebhookKind::Refunded,
        _ => WebhookKind::Ignored,
    }
}

impl SepaGateway {
    fn instructions_text(&self, mandate: &str) -> String {
        let mut lines = vec![
            "SEPA Direct Debit mandate".to_string(),
            format!("Creditor: {}", self.creditor_name),
            format!("Creditor ID (CI): {}", self.creditor_id),
            format!("IBAN: {}", self.creditor_iban),
        ];
        if !self.creditor_bic.is_empty() {
            lines.push(format!("BIC: {}", self.creditor_bic));
        }
        if !self.bank_name.is_empty() {
            lines.push(format!("Bank: {}", self.bank_name));
        }
        lines.push(format!("Mandate reference: {mandate}"));
        lines.push(
            "The amount will be collected from your bank account under this mandate. Settlement typically takes a few business days.".into(),
        );
        if !self.extra.is_empty() {
            lines.push(String::new());
            lines.push(self.extra.clone());
        }
        lines.join("\n")
    }

    pub fn verify(&self, h: &Headers, body: &[u8]) -> Result<(), GatewayError> {
        let sig = header(h, "x-sepa-signature").ok_or(GatewayError::InvalidSignature)?;
        let want = hmac_sha256(self.webhook_secret.as_bytes(), body);
        match hex::decode(sig.trim()) {
            Ok(b) if ct_eq(&b, &want) => Ok(()),
            _ => Err(GatewayError::InvalidSignature),
        }
    }
}

impl PaymentGateway for SepaGateway {
    fn id(&self) -> &'static str {
        "sepa"
    }
    fn display_name(&self) -> &'static str {
        "SEPA Direct Debit"
    }
    fn capabilities(&self) -> Capabilities {
        descriptor().capabilities
    }

    fn create_payment<'a>(
        &'a self,
        r: &'a PaymentRequest,
    ) -> BoxFuture<'a, Result<PaymentInit, GatewayError>> {
        Box::pin(async move {
            if r.amount.currency.as_str() != "EUR" {
                return Err(GatewayError::Provider(
                    "SEPA Direct Debit accepts EUR only".into(),
                ));
            }
            let mandate = mandate_ref(&r.payment_id);
            Ok(PaymentInit::Instructions {
                text: self.instructions_text(&mandate),
                reference: r.reference.clone(),
                amount: r.amount.rounded().amount.to_string(),
                currency: r.amount.currency.as_str().to_string(),
            })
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
        let event = v["event"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or(GatewayError::MalformedPayload)?
            .to_string();
        let mandate = obj_str(&v, "mandate_ref").ok_or(GatewayError::MalformedPayload)?;
        let event_id = v["id"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("{mandate}:{event}"));
        let kind = classify(&event);
        let mut out = WebhookEvent::new(event_id, event, kind, Some(mandate));
        out.payment_id = obj_str(&v, "payment_id");
        Ok(out)
    }

    fn complete_payment<'a>(
        &'a self,
        _provider_ref: &'a str,
        _q: &'a HashMap<String, String>,
    ) -> BoxFuture<'a, Result<CompleteStatus, GatewayError>> {
        // Direct Debit settles days later; return is always pending.
        Box::pin(async { Ok(CompleteStatus::Pending) })
    }

    fn refund<'a>(
        &'a self,
        _: &'a str,
        _: Money,
        _: &'a str,
    ) -> BoxFuture<'a, Result<RefundResult, GatewayError>> {
        Box::pin(async { Err(GatewayError::Unsupported) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pelty_payments::test_util::*;

    fn conf() -> serde_json::Value {
        serde_json::json!({
            "creditor_name": "Acme Hosting SRL",
            "creditor_iban": "DE89370400440532013000",
            "creditor_bic": "COBADEFFXXX",
            "creditor_id": "DE98ZZZ09999999999",
            "bank_name": "Commerzbank",
            "instructions": "Keep this mandate for your records.",
        })
    }

    fn g() -> Box<dyn PaymentGateway> {
        factory(&cfg(
            "sepa",
            conf(),
            &[("webhook_secret", "whs")],
            &MockTransport::new(),
        ))
        .unwrap()
    }

    #[tokio::test]
    async fn instructions_and_pending_return() {
        let gw = g();
        match gw.create_payment(&req("12.34", "EUR")).await.unwrap() {
            PaymentInit::Instructions {
                text,
                reference,
                amount,
                currency,
            } => {
                assert!(text.contains("DE89370400440532013000"));
                assert!(text.contains("DE98ZZZ09999999999"));
                assert!(text.contains("SEPA-pay_1"));
                assert!(text.contains("Keep this mandate"));
                assert_eq!(reference, "INV-7");
                assert_eq!((amount.as_str(), currency.as_str()), ("12.34", "EUR"));
            }
            other => panic!("unexpected {other:?}"),
        }
        assert_eq!(
            gw.create_payment(&req("1", "USD")).await.unwrap_err(),
            GatewayError::Provider("SEPA Direct Debit accepts EUR only".into())
        );
        assert_eq!(
            gw.complete_payment("SEPA-pay_1", &HashMap::new())
                .await
                .unwrap(),
            CompleteStatus::Pending
        );
        assert_eq!(
            gw.refund("SEPA-pay_1", money("1", "EUR"), "k")
                .await
                .unwrap_err(),
            GatewayError::Unsupported
        );
    }

    // Signatures computed independently:
    // python3 -c 'import hmac,hashlib;print(hmac.new(b"whs",open(0,"rb").read(),hashlib.sha256).hexdigest())'
    pub const SETTLED: &str =
        r#"{"id":"evt_1","event":"sepa.settled","mandate_ref":"SEPA-pay_1","payment_id":"pay_1"}"#;
    pub const SETTLED_SIG: &str =
        "4f3fa447b66bd144b23249b87fe14a2aa0f49921bd61cfe5e1db5115d7d904f2";
    pub const CHARGEBACK: &str = r#"{"id":"evt_2","event":"sepa.chargeback","mandate_ref":"SEPA-pay_1","payment_id":"pay_1"}"#;
    pub const CHARGEBACK_SIG: &str =
        "46d98859771f182234122225fd87ed2f8cbfd33e66e3151765d39c5be509ddf7";

    #[test]
    fn webhooks() {
        let gw = g();
        let e = gw
            .parse_webhook(
                &hdrs(&[("x-sepa-signature", SETTLED_SIG)]),
                SETTLED.as_bytes(),
                0,
            )
            .unwrap();
        assert_eq!(
            (
                e.kind.clone(),
                e.provider_ref.as_deref(),
                e.payment_id.as_deref(),
                e.event_id.as_str(),
                e.event_type.as_str()
            ),
            (
                WebhookKind::PaymentSucceeded,
                Some("SEPA-pay_1"),
                Some("pay_1"),
                "evt_1",
                "sepa.settled"
            )
        );
        let e = gw
            .parse_webhook(
                &hdrs(&[("x-sepa-signature", CHARGEBACK_SIG)]),
                CHARGEBACK.as_bytes(),
                0,
            )
            .unwrap();
        assert_eq!(e.kind, WebhookKind::Disputed);
        assert_eq!(
            gw.parse_webhook(
                &hdrs(&[("x-sepa-signature", SETTLED_SIG)]),
                SETTLED.replace("pay_1", "pay_9").as_bytes(),
                0
            )
            .unwrap_err(),
            GatewayError::InvalidSignature
        );
        assert_eq!(
            gw.parse_webhook(&hdrs(&[]), SETTLED.as_bytes(), 0)
                .unwrap_err(),
            GatewayError::InvalidSignature
        );
        assert_eq!(classify("sepa.failed"), WebhookKind::PaymentFailed);
        assert_eq!(classify("sepa.refunded"), WebhookKind::Refunded);
        assert_eq!(classify("noop"), WebhookKind::Ignored);
        assert_eq!(mandate_ref("abc"), "SEPA-abc");
    }

    #[test]
    fn missing_creditor_config() {
        assert!(factory(&cfg(
            "sepa",
            serde_json::json!({"creditor_name": "X"}),
            &[("webhook_secret", "whs")],
            &MockTransport::new(),
        ))
        .is_err());
    }
}
