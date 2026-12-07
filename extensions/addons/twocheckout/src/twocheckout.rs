//! 2Checkout / Verifone REST API 6.0 orders (`POST /rest/6.0/orders/`).
//! Auth uses `X-Avangate-Authentication` with HMAC-SHA256 over
//! `merchantCode + date` (algo sha256). Checkout returns `RedirectURL`.
//! IPN form bodies are verified with length-prefixed HMAC-SHA256 against
//! `SIGNATURE_SHA2_256` (or legacy `HASH`). Sandbox-first via `TestOrder`
//! / `TEST` payment type when `live` is unset. Mock-tested only — not
//! verified against 2Checkout sandbox or live credentials.
use pelty_payments::http::{api_base, ct_eq, form_decode, hmac_sha256, send_json};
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

pub const API_BASE: &str = "https://api.2checkout.com";

pub struct TwocheckoutGateway {
    merchant: String,
    secret: String,
    live: bool,
    billing_country: String,
    base: String,
    t: Arc<dyn HttpTransport>,
}

const SETTINGS: &[SettingField] = &[
    SettingField::text("merchant_code", true),
    SettingField::text("billing_country", false),
    SettingField::of("live", "bool"),
    SettingField::of("api_base", "url"),
];

pub fn descriptor() -> GatewayDescriptor {
    GatewayDescriptor {
        id: "twocheckout",
        name: "2Checkout (Verifone)",
        capabilities: Capabilities {
            checkout: true,
            webhooks: true,
            refunds: true,
            recurring: false,
        },
        secrets: &["secret_key"],
        settings: SETTINGS,
        currencies: &[
            "AED", "ARS", "AUD", "BRL", "CAD", "CHF", "CNY", "CZK", "DKK", "EUR", "GBP", "HKD",
            "HUF", "ILS", "INR", "JPY", "KRW", "MXN", "MYR", "NOK", "NZD", "PLN", "RON", "RUB",
            "SEK", "SGD", "THB", "TRY", "TWD", "USD", "ZAR",
        ],
    }
}

pub fn factory(cfg: &GatewayConfig) -> Result<Box<dyn PaymentGateway>, GatewayError> {
    let country = cfg
        .str("billing_country")
        .map(str::trim)
        .filter(|c| !c.is_empty())
        .unwrap_or("US")
        .to_uppercase();
    if country.len() != 2 || !country.chars().all(|c| c.is_ascii_alphabetic()) {
        return Err(GatewayError::Config(
            "billing_country must be a 2-letter ISO code".into(),
        ));
    }
    Ok(Box::new(TwocheckoutGateway {
        merchant: cfg
            .str("merchant_code")
            .filter(|s| !s.is_empty())
            .ok_or_else(|| GatewayError::Config("merchant_code".into()))?
            .into(),
        secret: cfg.secret("secret_key")?.into(),
        live: cfg.bool("live"),
        billing_country: country,
        base: api_base(&cfg.config, API_BASE)?,
        t: cfg.transport.clone(),
    }))
}

/// Length-prefixed HMAC source string used by 2Checkout IPN signatures.
pub fn ipn_source(fields: &[(String, String)]) -> String {
    fields
        .iter()
        .filter(|(k, _)| {
            let u = k.to_ascii_uppercase();
            u != "HASH"
                && u != "SIGNATURE_SHA2_256"
                && u != "SIGNATURE_SHA3_256"
                && !u.starts_with("SIGNATURE_")
        })
        .map(|(_, v)| {
            if v.is_empty() {
                "0".to_string()
            } else {
                format!("{}{}", v.len(), v)
            }
        })
        .collect()
}

/// GMT `YYYY-MM-DD HH:MM:SS` for `X-Avangate-Authentication`.
fn gmt_now() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = secs / 86400;
    let tod = secs % 86400;
    let hour = tod / 3600;
    let min = (tod % 3600) / 60;
    let sec = tod % 60;
    // Civil date from Unix day count (Howard Hinnant algorithm).
    let z = days as i64 + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02} {hour:02}:{min:02}:{sec:02}")
}

impl TwocheckoutGateway {
    fn auth_header(&self, date: &str) -> String {
        let msg = format!("{}{}", self.merchant, date);
        let hash = hex::encode(hmac_sha256(self.secret.as_bytes(), msg.as_bytes()));
        format!(
            "code=\"{}\" date=\"{}\" hash=\"{}\" algo=\"sha256\"",
            self.merchant, date, hash
        )
    }

    fn post(&self, path: &str, body: serde_json::Value) -> HttpRequestSpec {
        let date = gmt_now();
        HttpRequestSpec {
            method: "POST",
            url: format!("{}{path}", self.base),
            headers: vec![
                ("Content-Type".into(), "application/json".into()),
                ("Accept".into(), "application/json".into()),
                ("X-Avangate-Authentication".into(), self.auth_header(&date)),
            ],
            body: body.to_string(),
        }
    }

    pub fn verify_ipn(&self, body: &[u8]) -> Result<BTreeMap<String, String>, GatewayError> {
        let pairs = form_decode(body);
        let fields: BTreeMap<String, String> = pairs.iter().cloned().collect();
        let sig = fields
            .get("SIGNATURE_SHA2_256")
            .or_else(|| fields.get("HASH"))
            .cloned()
            .ok_or(GatewayError::InvalidSignature)?;
        let src = ipn_source(&pairs);
        let want = hmac_sha256(self.secret.as_bytes(), src.as_bytes());
        if hex::decode(sig.trim()).is_ok_and(|b| ct_eq(&b, &want)) {
            Ok(fields)
        } else {
            Err(GatewayError::InvalidSignature)
        }
    }
}

fn order_status_kind(status: &str) -> WebhookKind {
    let u = status.to_ascii_uppercase();
    if u != "REFUNDABLE" && u.contains("REFUND") {
        return WebhookKind::Refunded;
    }
    match u.as_str() {
        "COMPLETE" | "AUTHRECEIVED" | "PAYMENT_AUTHORIZED" => WebhookKind::PaymentSucceeded,
        "CANCELED" | "CANCELLED" | "REVERSED" => WebhookKind::PaymentFailed,
        "REFUNDABLE" => WebhookKind::Ignored,
        _ => WebhookKind::Ignored,
    }
}

impl PaymentGateway for TwocheckoutGateway {
    fn id(&self) -> &'static str {
        "twocheckout"
    }
    fn display_name(&self) -> &'static str {
        "2Checkout (Verifone)"
    }
    fn capabilities(&self) -> Capabilities {
        descriptor().capabilities
    }
    fn create_payment<'a>(
        &'a self,
        r: &'a PaymentRequest,
    ) -> BoxFuture<'a, Result<PaymentInit, GatewayError>> {
        Box::pin(async move {
            let email = r
                .customer_email
                .as_deref()
                .map(str::trim)
                .filter(|e| !e.is_empty())
                .unwrap_or("customer@example.test");
            let mut body = serde_json::json!({
                "Currency": r.amount.currency.as_str(),
                "ExternalReference": r.payment_id,
                "Language": "en",
                "Country": self.billing_country,
                "CustomerIP": "127.0.0.1",
                "Source": "PeltyCMS",
                "Items": [{
                    "Code": r.reference,
                    "Name": r.description,
                    "Quantity": 1,
                    "IsDynamic": true,
                    "Tangible": false,
                    "PurchaseType": "PRODUCT",
                    "Price": {
                        "Amount": decimal_str(r.amount)?.parse::<f64>().map_err(|_| GatewayError::Provider("invalid amount".into()))?,
                        "Type": "CUSTOM",
                    },
                }],
                "BillingDetails": {
                    "Email": email,
                    "FirstName": "Customer",
                    "LastName": "Pelty",
                    "CountryCode": self.billing_country,
                },
                "PaymentDetails": {
                    "Type": if self.live { "PAYMENT_METHOD_LIST" } else { "TEST" },
                    "Currency": r.amount.currency.as_str(),
                    "CustomerIP": "127.0.0.1",
                    "PaymentMethod": {
                        "ReturnURL": r.success_url,
                        "CancelURL": r.cancel_url,
                    },
                },
            });
            if !self.live {
                body["TestOrder"] = serde_json::Value::Bool(true);
            }
            let v = send_json(self.t.as_ref(), self.post("/rest/6.0/orders/", body)).await?;
            let url = obj_str(&v, "RedirectURL")
                .or_else(|| obj_str(&v, "PaymentDetails.PaymentMethod.RedirectURL"))
                .ok_or_else(|| GatewayError::Provider("missing RedirectURL".into()))?;
            let provider_ref = obj_str(&v, "RefNo")
                .or_else(|| obj_str(&v, "OrderNo"))
                .unwrap_or_else(|| r.payment_id.clone());
            Ok(PaymentInit::Redirect { url, provider_ref })
        })
    }
    fn parse_webhook(
        &self,
        _h: &Headers,
        body: &[u8],
        _now: i64,
    ) -> Result<WebhookEvent, GatewayError> {
        let fields = self.verify_ipn(body)?;
        let refno = fields
            .get("REFNO")
            .cloned()
            .ok_or(GatewayError::MalformedPayload)?;
        let status = fields.get("ORDERSTATUS").cloned().unwrap_or_default();
        let kind = order_status_kind(&status);
        let mut e = WebhookEvent::new(format!("{refno}:{status}"), status, kind, Some(refno));
        e.payment_id = fields.get("REFNOEXT").filter(|s| !s.is_empty()).cloned();
        Ok(e)
    }
    fn refund<'a>(
        &'a self,
        txn: &'a str,
        amount: Money,
        _idem: &'a str,
    ) -> BoxFuture<'a, Result<RefundResult, GatewayError>> {
        Box::pin(async move {
            let body = serde_json::json!({
                "RefNo": txn,
                "amount": decimal_str(amount)?,
                "comment": "PeltyCMS refund",
            });
            let path = format!("/rest/6.0/orders/{txn}/refund/");
            let v = send_json(self.t.as_ref(), self.post(&path, body)).await?;
            Ok(RefundResult {
                provider_ref: obj_str(&v, "RefNo").or_else(|| Some(txn.into())),
                status: "succeeded".into(),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pelty_payments::test_util::*;

    #[tokio::test]
    async fn order_ipn_refund() {
        let t = MockTransport::new();
        let gw = factory(&cfg(
            "twocheckout",
            serde_json::json!({"merchant_code": "DEMO"}),
            &[("secret_key", "test_key_replace_me")],
            &t,
        ))
        .unwrap();
        t.push(
            201,
            r#"{"RefNo":"1000037","RedirectURL":"https://secure.2checkout.com/checkout/payment/1000037"}"#,
        );
        assert_eq!(
            gw.create_payment(&req("25", "USD")).await.unwrap(),
            PaymentInit::Redirect {
                url: "https://secure.2checkout.com/checkout/payment/1000037".into(),
                provider_ref: "1000037".into()
            }
        );
        assert!(t.requests()[0].url.starts_with(API_BASE));
        assert!(t.requests()[0]
            .header("x-avangate-authentication")
            .is_some_and(|h| h.contains("code=\"DEMO\"") && h.contains("algo=\"sha256\"")));
        let v: serde_json::Value = serde_json::from_str(&t.requests()[0].body).unwrap();
        assert_eq!(v["ExternalReference"], "pay_1");
        assert_eq!(v["PaymentDetails"]["Type"], "TEST");
        assert_eq!(v["TestOrder"], true);
        assert_eq!(v["Items"][0]["Price"]["Amount"], 25.0);

        // Length-prefixed IPN source over ordered form fields (excluding HASH).
        let pairs = vec![
            ("REFNO".into(), "1000037".into()),
            ("REFNOEXT".into(), "pay_1".into()),
            ("ORDERSTATUS".into(), "COMPLETE".into()),
            ("IPN_TOTALGENERAL".into(), "25.00".into()),
        ];
        let src = ipn_source(&pairs);
        assert_eq!(src, "710000375pay_18COMPLETE525.00");
        let sig = hex::encode(hmac_sha256(b"test_key_replace_me", src.as_bytes()));
        let mut form = String::new();
        for (k, v) in &pairs {
            if !form.is_empty() {
                form.push('&');
            }
            form.push_str(&format!("{k}={v}"));
        }
        form.push_str(&format!("&SIGNATURE_SHA2_256={sig}"));
        let e = gw
            .parse_webhook(&Headers::new(), form.as_bytes(), 0)
            .unwrap();
        assert_eq!(
            (e.kind, e.provider_ref.as_deref(), e.payment_id.as_deref()),
            (
                WebhookKind::PaymentSucceeded,
                Some("1000037"),
                Some("pay_1")
            )
        );
        assert!(gw
            .parse_webhook(
                &Headers::new(),
                b"REFNO=1&ORDERSTATUS=COMPLETE&SIGNATURE_SHA2_256=00",
                0
            )
            .is_err());

        let pairs_refund = vec![
            ("REFNO".into(), "1000037".into()),
            ("REFNOEXT".into(), "pay_1".into()),
            ("ORDERSTATUS".into(), "REFUND".into()),
        ];
        let src_r = ipn_source(&pairs_refund);
        let sig_r = hex::encode(hmac_sha256(b"test_key_replace_me", src_r.as_bytes()));
        let mut form_r = String::new();
        for (k, v) in &pairs_refund {
            if !form_r.is_empty() {
                form_r.push('&');
            }
            form_r.push_str(&format!("{k}={v}"));
        }
        form_r.push_str(&format!("&SIGNATURE_SHA2_256={sig_r}"));
        let e_r = gw
            .parse_webhook(&Headers::new(), form_r.as_bytes(), 0)
            .unwrap();
        assert_eq!(e_r.kind, WebhookKind::Refunded);

        t.push(200, r#"{"RefNo":"1000037"}"#);
        let r = gw.refund("1000037", money("5", "USD"), "k").await.unwrap();
        assert_eq!(r.status, "succeeded");
        assert!(t
            .requests()
            .last()
            .unwrap()
            .url
            .ends_with("/rest/6.0/orders/1000037/refund/"));
    }

    #[test]
    fn invalid_billing_country_rejected() {
        let t = MockTransport::new();
        let err = factory(&cfg(
            "twocheckout",
            serde_json::json!({"merchant_code": "DEMO", "billing_country": "USA"}),
            &[("secret_key", "test_key_replace_me")],
            &t,
        ))
        .unwrap_err();
        assert!(matches!(err, GatewayError::Config(_)));
    }

    #[test]
    fn auth_header_matches_known_vector() {
        let gw = TwocheckoutGateway {
            merchant: "DEMO".into(),
            secret: "test_key_replace_me".into(),
            live: false,
            billing_country: "US".into(),
            base: API_BASE.into(),
            t: Arc::new(MockTransport::new()),
        };
        let date = "2024-01-01 12:00:00";
        let h = gw.auth_header(date);
        let want = hex::encode(hmac_sha256(
            b"test_key_replace_me",
            format!("DEMO{date}").as_bytes(),
        ));
        assert!(h.contains(&format!("hash=\"{want}\"")));
    }
}
