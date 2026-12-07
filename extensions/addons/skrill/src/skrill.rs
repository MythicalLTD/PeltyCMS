//! Skrill / Moneybookers Quick Checkout + MQI refunds.
//!
//! Flow: `POST` form to `pay.skrill.com` with `prepare_only=1` → plain-text
//! `SESSION_ID` → redirect `/?sid=…`. Status callbacks are form-urlencoded and
//! signed with uppercase MD5:
//! `md5(merchant_id + transaction_id + upper(md5(secret_word)) + mb_amount +
//! mb_currency + status)`. Refunds use two-step `refund.pl` (prepare → execute)
//! with lowercase MD5 of the API/MQI password.
//!
//! Defaults to the live Skrill hosts; merchants should use a **test** Skrill
//! account first (same URLs). Mock-tested only — not verified against a live
//! Skrill sandbox merchant in CI.
use pelty_payments::http::{api_base, ct_eq, form_decode, form_encode, HttpRequestSpec};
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

pub const PAY_BASE: &str = "https://pay.skrill.com";
pub const REFUND_BASE: &str = "https://www.skrill.com/app/refund.pl";

pub struct SkrillGateway {
    pay_to_email: String,
    merchant_id: String,
    secret_word: String,
    api_password: String,
    language: String,
    base: String,
    refund_base: String,
    t: Arc<dyn HttpTransport>,
}

const SETTINGS: &[SettingField] = &[
    SettingField::of("api_base", "url"),
    SettingField::of("refund_base", "url"),
    SettingField::of("language", "text"),
];

pub fn descriptor() -> GatewayDescriptor {
    GatewayDescriptor {
        id: "skrill",
        name: "Skrill",
        capabilities: Capabilities {
            checkout: true,
            webhooks: true,
            refunds: true,
            recurring: false,
        },
        secrets: &["pay_to_email", "merchant_id", "secret_word", "api_password"],
        settings: SETTINGS,
        currencies: &[
            "AED", "AUD", "BGN", "CAD", "CHF", "CZK", "DKK", "EEK", "EUR", "GBP", "HKD", "HRK",
            "HUF", "ILS", "INR", "ISK", "JPY", "KRW", "LTL", "LVL", "MAD", "MYR", "NOK", "NZD",
            "OMR", "PLN", "QAR", "RON", "RSD", "RUB", "SAR", "SEK", "SGD", "SKK", "THB", "TND",
            "TRY", "TWD", "USD", "ZAR",
        ],
    }
}

pub fn factory(cfg: &GatewayConfig) -> Result<Box<dyn PaymentGateway>, GatewayError> {
    let language = cfg
        .str("language")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("EN")
        .to_string();
    Ok(Box::new(SkrillGateway {
        pay_to_email: cfg.secret("pay_to_email")?.into(),
        merchant_id: cfg.secret("merchant_id")?.into(),
        secret_word: cfg.secret("secret_word")?.into(),
        api_password: cfg.secret("api_password")?.into(),
        language,
        base: api_base(&cfg.config, PAY_BASE)?,
        refund_base: api_base(
            &serde_json::json!({
                "api_base": cfg.str("refund_base").unwrap_or("")
            }),
            REFUND_BASE,
        )?,
        t: cfg.transport.clone(),
    }))
}

fn md5_hex_upper(data: &[u8]) -> String {
    format!("{:X}", md5::compute(data))
}

fn md5_hex_lower(data: &[u8]) -> String {
    format!("{:x}", md5::compute(data))
}

/// Skrill status `md5sig` (uppercase hex).
pub fn status_md5sig(
    merchant_id: &str,
    transaction_id: &str,
    secret_word: &str,
    mb_amount: &str,
    mb_currency: &str,
    status: &str,
) -> String {
    let secret_hash = md5_hex_upper(secret_word.as_bytes());
    let concat =
        format!("{merchant_id}{transaction_id}{secret_hash}{mb_amount}{mb_currency}{status}");
    md5_hex_upper(concat.as_bytes())
}

fn form_map(body: &[u8]) -> HashMap<String, String> {
    form_decode(body).into_iter().collect()
}

fn form_get<'a>(m: &'a HashMap<String, String>, key: &str) -> Option<&'a str> {
    m.iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| v.as_str())
}

fn xml_tag(body: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = body.find(&open)? + open.len();
    let end = body[start..].find(&close)? + start;
    Some(body[start..end].trim().to_string())
}

fn status_kind(status: &str) -> WebhookKind {
    match status.trim() {
        "2" => WebhookKind::PaymentSucceeded,
        "0" => WebhookKind::Ignored, // pending
        "-1" | "-2" => WebhookKind::PaymentFailed,
        "-3" => WebhookKind::Ignored, // chargeback — host may treat specially later
        _ => WebhookKind::Ignored,
    }
}

impl SkrillGateway {
    fn form_spec(&self, url: String, pairs: &[(&str, String)]) -> HttpRequestSpec {
        HttpRequestSpec {
            method: "POST",
            url,
            headers: vec![(
                "Content-Type".into(),
                "application/x-www-form-urlencoded".into(),
            )],
            body: form_encode(pairs),
        }
    }

    pub fn verify_status(&self, fields: &HashMap<String, String>) -> Result<(), GatewayError> {
        let got = form_get(fields, "md5sig").ok_or(GatewayError::InvalidSignature)?;
        let merchant_id = form_get(fields, "merchant_id").unwrap_or(self.merchant_id.as_str());
        let transaction_id = form_get(fields, "transaction_id").unwrap_or("");
        let mb_amount = form_get(fields, "mb_amount").unwrap_or("");
        let mb_currency = form_get(fields, "mb_currency").unwrap_or("");
        let status = form_get(fields, "status").unwrap_or("");
        let want = status_md5sig(
            merchant_id,
            transaction_id,
            &self.secret_word,
            mb_amount,
            mb_currency,
            status,
        );
        if ct_eq(want.as_bytes(), got.trim().as_bytes()) {
            Ok(())
        } else {
            Err(GatewayError::InvalidSignature)
        }
    }

    async fn send_text(&self, spec: HttpRequestSpec) -> Result<(u16, String), GatewayError> {
        let (status, body) = self.t.send(spec).await.map_err(GatewayError::Provider)?;
        if !(200..300).contains(&status) {
            return Err(GatewayError::Provider(format!(
                "HTTP {status}: {}",
                body.chars().take(200).collect::<String>()
            )));
        }
        Ok((status, body))
    }
}

impl PaymentGateway for SkrillGateway {
    fn id(&self) -> &'static str {
        "skrill"
    }
    fn display_name(&self) -> &'static str {
        "Skrill"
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
            let mut pairs: Vec<(&str, String)> = vec![
                ("pay_to_email", self.pay_to_email.clone()),
                ("merchant_id", self.merchant_id.clone()),
                ("amount", amount),
                ("currency", r.amount.currency.as_str().into()),
                ("transaction_id", r.payment_id.clone()),
                ("return_url", r.success_url.clone()),
                ("cancel_url", r.cancel_url.clone()),
                ("status_url", r.webhook_url.clone()),
                ("language", self.language.clone()),
                ("prepare_only", "1".into()),
                ("detail1_description", "Invoice".into()),
                ("detail1_text", r.reference.clone()),
                ("merchant_fields", "pelty_payment_id".into()),
                ("pelty_payment_id", r.payment_id.clone()),
            ];
            if let Some(email) = r
                .customer_email
                .as_deref()
                .map(str::trim)
                .filter(|e| !e.is_empty())
            {
                pairs.push(("pay_from_email", email.into()));
            }
            let (_, body) = self
                .send_text(self.form_spec(self.base.clone(), &pairs))
                .await?;
            let sid = body.trim();
            if sid.is_empty() || sid.contains('<') || sid.to_ascii_lowercase().contains("error") {
                return Err(GatewayError::Provider(format!(
                    "missing SESSION_ID: {}",
                    sid.chars().take(120).collect::<String>()
                )));
            }
            let url = format!("{}/?sid={sid}", self.base.trim_end_matches('/'));
            Ok(PaymentInit::Redirect {
                url,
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
        let fields = form_map(body);
        if fields.is_empty() {
            return Err(GatewayError::MalformedPayload);
        }
        self.verify_status(&fields)?;
        if let Some(mid) = form_get(&fields, "merchant_id") {
            if !ct_eq(mid.as_bytes(), self.merchant_id.as_bytes()) {
                return Err(GatewayError::InvalidSignature);
            }
        }
        let status = form_get(&fields, "status")
            .ok_or(GatewayError::MalformedPayload)?
            .to_string();
        let transaction_id = form_get(&fields, "transaction_id").map(str::to_string);
        let mb_transaction_id = form_get(&fields, "mb_transaction_id").map(str::to_string);
        let kind = status_kind(&status);
        let provider_ref = mb_transaction_id.clone().or_else(|| transaction_id.clone());
        let event_id = mb_transaction_id
            .clone()
            .or_else(|| transaction_id.clone())
            .map(|id| format!("{id}:{status}"))
            .ok_or(GatewayError::MalformedPayload)?;
        let mut e = WebhookEvent::new(event_id, status, kind, provider_ref);
        e.payment_id = form_get(&fields, "pelty_payment_id")
            .map(str::to_string)
            .or(transaction_id);
        Ok(e)
    }

    fn complete_payment<'a>(
        &'a self,
        _id: &'a str,
        _q: &'a HashMap<String, String>,
    ) -> BoxFuture<'a, Result<CompleteStatus, GatewayError>> {
        // Quick Checkout relies on status_url; no lightweight query in this scaffold.
        Box::pin(async move { Ok(CompleteStatus::Pending) })
    }

    fn refund<'a>(
        &'a self,
        provider_ref: &'a str,
        amount: Money,
        idem: &'a str,
    ) -> BoxFuture<'a, Result<RefundResult, GatewayError>> {
        Box::pin(async move {
            let password = md5_hex_lower(self.api_password.as_bytes());
            let prepare = self.form_spec(
                self.refund_base.clone(),
                &[
                    ("action", "prepare".into()),
                    ("email", self.pay_to_email.clone()),
                    ("password", password),
                    ("transaction_id", provider_ref.into()),
                    ("amount", decimal_str(amount)?),
                    ("refund_note", idem.into()),
                ],
            );
            let (_, prep_body) = self.send_text(prepare).await?;
            if let Some(err) = xml_tag(&prep_body, "error_msg") {
                return Err(GatewayError::Provider(err));
            }
            let sid = xml_tag(&prep_body, "sid").ok_or_else(|| {
                GatewayError::Provider(format!(
                    "missing refund sid: {}",
                    prep_body.chars().take(160).collect::<String>()
                ))
            })?;
            let exec = self.form_spec(
                self.refund_base.clone(),
                &[("action", "refund".into()), ("sid", sid)],
            );
            let (_, exec_body) = self.send_text(exec).await?;
            if let Some(err) = xml_tag(&exec_body, "error_msg") {
                return Err(GatewayError::Provider(err));
            }
            let status_code = xml_tag(&exec_body, "status").unwrap_or_default();
            let status = match status_code.as_str() {
                "2" => "succeeded",
                "-2" => "failed",
                "0" => "pending",
                _ => "pending",
            };
            let refund_ref = xml_tag(&exec_body, "mb_transaction_id")
                .or_else(|| xml_tag(&exec_body, "id"))
                .unwrap_or_else(|| provider_ref.to_string());
            Ok(RefundResult {
                provider_ref: Some(refund_ref),
                status: status.into(),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pelty_payments::test_util::*;

    fn secrets() -> [(&'static str, &'static str); 4] {
        [
            ("pay_to_email", "merchant@example.test"),
            ("merchant_id", "100005"),
            ("secret_word", "unit-test-only"),
            ("api_password", "unit-test-mqi-cred"),
        ]
    }

    fn g(t: &MockTransport) -> Box<dyn PaymentGateway> {
        factory(&cfg("skrill", serde_json::json!({}), &secrets(), t)).unwrap()
    }

    fn status_body(
        merchant_id: &str,
        transaction_id: &str,
        mb_amount: &str,
        mb_currency: &str,
        status: &str,
        secret: &str,
        payment_id: &str,
    ) -> String {
        let sig = status_md5sig(
            merchant_id,
            transaction_id,
            secret,
            mb_amount,
            mb_currency,
            status,
        );
        form_encode(&[
            ("merchant_id", merchant_id.into()),
            ("transaction_id", transaction_id.into()),
            ("mb_transaction_id", "4585262".into()),
            ("mb_amount", mb_amount.into()),
            ("mb_currency", mb_currency.into()),
            ("status", status.into()),
            ("md5sig", sig),
            ("pelty_payment_id", payment_id.into()),
        ])
    }

    #[test]
    fn md5sig_matches_known_construction() {
        // merchant_id + transaction_id + upper(md5(secret)) + amount + currency + status
        let secret_hash = md5_hex_upper(b"unit-test-only");
        assert_eq!(secret_hash.len(), 32);
        let sig = status_md5sig("100005", "pay_1", "unit-test-only", "19.99", "EUR", "2");
        let concat = format!("100005pay_1{secret_hash}19.99EUR2");
        assert_eq!(sig, md5_hex_upper(concat.as_bytes()));
        assert_eq!(sig, sig.to_ascii_uppercase());
    }

    #[tokio::test]
    async fn prepare_status_refund_sandbox_hosts() {
        let t = MockTransport::new();
        let gw = g(&t);

        t.push(200, "d831e9072e8b89c57a3654ddf5fcb907");
        let init = gw.create_payment(&req("19.99", "EUR")).await.unwrap();
        assert_eq!(
            init,
            PaymentInit::Redirect {
                url: "https://pay.skrill.com/?sid=d831e9072e8b89c57a3654ddf5fcb907".into(),
                provider_ref: "pay_1".into(),
            }
        );
        let prep = &t.requests()[0];
        assert_eq!(prep.url, "https://pay.skrill.com");
        assert!(prep.body.contains("prepare_only=1"));
        assert!(prep.body.contains("pay_to_email=merchant%40example.test"));
        assert!(prep.body.contains("merchant_id=100005"));
        assert!(prep.body.contains("amount=19.99"));
        assert!(prep.body.contains("currency=EUR"));
        assert!(prep.body.contains("transaction_id=pay_1"));
        assert!(prep.body.contains("merchant_fields=pelty_payment_id"));

        let body = status_body(
            "100005",
            "pay_1",
            "19.99",
            "EUR",
            "2",
            "unit-test-only",
            "pay_1",
        );
        let e = gw
            .parse_webhook(&Headers::new(), body.as_bytes(), 0)
            .unwrap();
        assert_eq!(
            (e.kind, e.provider_ref.as_deref(), e.payment_id.as_deref()),
            (
                WebhookKind::PaymentSucceeded,
                Some("4585262"),
                Some("pay_1")
            )
        );
        let bad = body.replace("19.99", "20.00");
        assert_eq!(
            gw.parse_webhook(&Headers::new(), bad.as_bytes(), 0)
                .unwrap_err(),
            GatewayError::InvalidSignature
        );

        assert_eq!(
            gw.complete_payment("pay_1", &HashMap::new()).await.unwrap(),
            CompleteStatus::Pending
        );

        t.push(
            200,
            r#"<?xml version="1.0" encoding="UTF-8"?><response><sid>refund-sid-1</sid></response>"#,
        )
        .push(
            200,
            r#"<?xml version="1.0" encoding="UTF-8"?><response><transaction><mb_transaction_id>5585262</mb_transaction_id><status>2</status><amount>19.99</amount></transaction></response>"#,
        );
        let r = gw
            .refund("pay_1", money("19.99", "EUR"), "rk")
            .await
            .unwrap();
        assert_eq!(
            r,
            RefundResult {
                provider_ref: Some("5585262".into()),
                status: "succeeded".into(),
            }
        );
        let sent = t.requests();
        let prepare = &sent[sent.len() - 2];
        assert_eq!(prepare.url, "https://www.skrill.com/app/refund.pl");
        assert!(prepare.body.contains("action=prepare"));
        assert!(prepare.body.contains(&format!(
            "password={}",
            md5_hex_lower(b"unit-test-mqi-cred")
        )));
        let exec = sent.last().unwrap();
        assert!(exec.body.contains("action=refund"));
        assert!(exec.body.contains("sid=refund-sid-1"));
    }

    #[test]
    fn advertises_refunds_and_webhooks() {
        assert!(descriptor().capabilities.refunds);
        assert!(descriptor().capabilities.webhooks);
        assert_eq!(descriptor().id, "skrill");
        assert_eq!(descriptor().name, "Skrill");
    }

    #[tokio::test]
    async fn failed_status_maps() {
        let t = MockTransport::new();
        let gw = g(&t);
        let body = status_body(
            "100005",
            "pay_1",
            "19.99",
            "EUR",
            "-2",
            "unit-test-only",
            "pay_1",
        );
        let e = gw
            .parse_webhook(&Headers::new(), body.as_bytes(), 0)
            .unwrap();
        assert_eq!(e.kind, WebhookKind::PaymentFailed);
    }
}
