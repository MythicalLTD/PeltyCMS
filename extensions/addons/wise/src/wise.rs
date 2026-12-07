//! Wise (TransferWise) Platform API — quotes, transfers/payouts, webhook stub.
//!
//! Checkout creates an authenticated quote (`POST /v3/profiles/{id}/quotes`).
//! When a pay-in URI is present the payer is redirected; otherwise the gateway
//! returns bank-transfer [`Instructions`](PaymentInit::Instructions). Refunds
//! create an outbound transfer funded from `BALANCE` (payout path).
//!
//! [`parse_webhook`](PaymentGateway::parse_webhook) is an **unsigned stub** for
//! `transfers#state-change` / `balances#credit` envelopes. Production must
//! verify `X-Signature-SHA256` (RSA). [`handle_webhook`] re-fetches the transfer
//! when an id is present.
//!
//! Mock-tested only — sandbox by default. Not verified against Wise sandbox or live.
use pelty_payments::http::{api_base, send_json, url_encode};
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

pub const SANDBOX_BASE: &str = "https://api.wise-sandbox.com";
pub const LIVE_BASE: &str = "https://api.wise.com";

pub struct WiseGateway {
    token: String,
    profile_id: String,
    /// Recipient account id used for outbound refunds/payouts (optional).
    recipient_account_id: Option<String>,
    base: String,
    t: Arc<dyn HttpTransport>,
}

const SETTINGS: &[SettingField] = &[
    SettingField::of("sandbox", "bool"),
    SettingField::text("profile_id", true),
    SettingField::text("recipient_account_id", false),
    SettingField::of("api_base", "url"),
];

pub fn descriptor() -> GatewayDescriptor {
    GatewayDescriptor {
        id: "wise",
        name: "Wise",
        capabilities: Capabilities {
            checkout: true,
            webhooks: true,
            refunds: true,
            recurring: false,
        },
        secrets: &["api_token"],
        settings: SETTINGS,
        currencies: &[
            "AUD", "BGN", "BRL", "CAD", "CHF", "CZK", "DKK", "EUR", "GBP", "HKD", "HUF", "IDR",
            "ILS", "INR", "JPY", "KRW", "MXN", "MYR", "NOK", "NZD", "PHP", "PLN", "RON", "SEK",
            "SGD", "THB", "TRY", "USD", "ZAR",
        ],
    }
}

pub fn factory(cfg: &GatewayConfig) -> Result<Box<dyn PaymentGateway>, GatewayError> {
    // Sandbox unless the operator explicitly sets {"sandbox": false} — and
    // `sandbox: true` (or omitted with no live flag) keeps the sandbox host.
    // Default: sandbox on when the key is missing OR true; live only when
    // sandbox is explicitly false.
    let sandbox = cfg
        .config
        .get("sandbox")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let default = if sandbox { SANDBOX_BASE } else { LIVE_BASE };
    let profile_id = cfg
        .str("profile_id")
        .filter(|s| !s.is_empty())
        .ok_or_else(|| GatewayError::Config("profile_id".into()))?
        .to_string();
    let recipient_account_id = cfg
        .str("recipient_account_id")
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    Ok(Box::new(WiseGateway {
        token: cfg.secret("api_token")?.into(),
        profile_id,
        recipient_account_id,
        base: api_base(&cfg.config, default)?,
        t: cfg.transport.clone(),
    }))
}

fn amount_f64(m: Money) -> Result<f64, GatewayError> {
    decimal_str(m)?
        .parse()
        .map_err(|_| GatewayError::Provider("invalid amount".into()))
}

fn payin_uri(v: &serde_json::Value) -> Option<String> {
    v["paymentOptions"].as_array()?.iter().find_map(|o| {
        o["uri"]
            .as_str()
            .or_else(|| o["url"].as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    })
}

/// Map Wise transfer / balance event status → webhook kind.
pub fn classify(event_type: &str, status: &str) -> WebhookKind {
    let ty = event_type.to_ascii_lowercase();
    let st = status.to_ascii_lowercase();
    if ty.contains("balances#credit") || ty == "balances#credit" {
        return WebhookKind::PaymentSucceeded;
    }
    match st.as_str() {
        "outgoing_payment_sent" | "funds_converted" | "incoming_payment_initiated" => {
            WebhookKind::PaymentSucceeded
        }
        "charged_back" => WebhookKind::Disputed,
        "funds_refunded" | "refunded" => WebhookKind::Refunded,
        "cancelled" | "canceled" | "bounced_back" => WebhookKind::PaymentFailed,
        _ => WebhookKind::Ignored,
    }
}

impl WiseGateway {
    fn headers(&self, idem: Option<&str>) -> Vec<(String, String)> {
        let mut h = vec![
            ("Authorization".into(), format!("Bearer {}", self.token)),
            ("Content-Type".into(), "application/json".into()),
            ("Accept".into(), "application/json".into()),
        ];
        if let Some(k) = idem {
            h.push(("X-Idempotence-Uuid".into(), k.into()));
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

    async fn fetch_transfer(&self, id: &str) -> Result<serde_json::Value, GatewayError> {
        send_json(
            self.t.as_ref(),
            self.spec(
                "GET",
                &format!("/v1/transfers/{}", url_encode(id)),
                None,
                None,
            ),
        )
        .await
    }

    /// Unsigned notification stub — production verifies `X-Signature-SHA256`.
    fn parse_event(body: &[u8]) -> Result<WebhookEvent, GatewayError> {
        let v: serde_json::Value =
            serde_json::from_slice(body).map_err(|_| GatewayError::MalformedPayload)?;
        let event_type = v["event_type"]
            .as_str()
            .or_else(|| v["subscription"].as_str())
            .unwrap_or("")
            .to_string();
        if event_type.is_empty() {
            return Err(GatewayError::MalformedPayload);
        }
        let data = &v["data"];
        let resource = if data["resource"].is_object() {
            &data["resource"]
        } else {
            data
        };
        let transfer_id = resource["id"]
            .as_i64()
            .map(|i| i.to_string())
            .or_else(|| resource["id"].as_str().map(str::to_string))
            .or_else(|| data["transfer_id"].as_str().map(str::to_string));
        let status = resource["status"]
            .as_str()
            .or_else(|| data["current_state"].as_str())
            .unwrap_or("");
        let delivery = v["delivery"]["id"]
            .as_str()
            .or_else(|| v["event_id"].as_str())
            .map(str::to_string)
            .unwrap_or_else(|| {
                format!(
                    "{}:{}:{}",
                    event_type,
                    transfer_id.as_deref().unwrap_or("-"),
                    status
                )
            });
        let kind = classify(&event_type, status);
        let mut e = WebhookEvent::new(delivery, event_type, kind, transfer_id);
        e.payment_id = resource["customerTransactionId"]
            .as_str()
            .or_else(|| resource["customer_transaction_id"].as_str())
            .or_else(|| data["customerTransactionId"].as_str())
            .map(str::to_string);
        Ok(e)
    }
}

impl PaymentGateway for WiseGateway {
    fn id(&self) -> &'static str {
        "wise"
    }
    fn display_name(&self) -> &'static str {
        "Wise"
    }
    fn capabilities(&self) -> Capabilities {
        descriptor().capabilities
    }

    fn create_payment<'a>(
        &'a self,
        r: &'a PaymentRequest,
    ) -> BoxFuture<'a, Result<PaymentInit, GatewayError>> {
        Box::pin(async move {
            let cur = r.amount.currency.as_str();
            let body = serde_json::json!({
                "sourceCurrency": cur,
                "targetCurrency": cur,
                "targetAmount": amount_f64(r.amount)?,
                "payOut": "BALANCE",
            });
            let v = send_json(
                self.t.as_ref(),
                self.spec(
                    "POST",
                    &format!("/v3/profiles/{}/quotes", url_encode(&self.profile_id)),
                    Some(body),
                    Some(&r.idempotency_key),
                ),
            )
            .await?;
            let quote_id = v["id"]
                .as_str()
                .ok_or_else(|| GatewayError::Provider("missing quote id".into()))?;
            if let Some(url) = payin_uri(&v) {
                return Ok(PaymentInit::Redirect {
                    url,
                    provider_ref: quote_id.into(),
                });
            }
            let fee = v["fee"]
                .as_f64()
                .or_else(|| v["fee"].as_str().and_then(|s| s.parse().ok()))
                .unwrap_or(0.0);
            let text = format!(
                "Pay with Wise / bank transfer. Quote {quote_id}; fee ≈ {fee}. Use payment reference {}.",
                r.payment_id
            );
            // Instructions do not carry provider_ref in the host; embed the
            // quote id in `text` and keep invoice reference for the payer.
            Ok(PaymentInit::Instructions {
                text,
                reference: r.reference.clone(),
                amount: decimal_str(r.amount)?,
                currency: cur.into(),
            })
        })
    }

    fn parse_webhook(
        &self,
        _: &Headers,
        body: &[u8],
        _: i64,
    ) -> Result<WebhookEvent, GatewayError> {
        Self::parse_event(body)
    }

    fn handle_webhook<'a>(
        &'a self,
        _: &'a Headers,
        body: &'a [u8],
        _: i64,
    ) -> BoxFuture<'a, Result<WebhookEvent, GatewayError>> {
        Box::pin(async move {
            let mut e = Self::parse_event(body)?;
            if let Some(id) = e.provider_ref.clone() {
                match self.fetch_transfer(&id).await {
                    Ok(v) => {
                        let status = v["status"].as_str().unwrap_or("");
                        e.kind = classify(&e.event_type, status);
                        if e.payment_id.is_none() {
                            e.payment_id = v["customerTransactionId"].as_str().map(str::to_string);
                        }
                        e.event_id = format!("{}:{}:{}", e.event_type, id, status);
                    }
                    Err(GatewayError::Provider(m)) if m.starts_with("HTTP 404") => {
                        return Err(GatewayError::InvalidSignature);
                    }
                    Err(err) => return Err(err),
                }
            }
            Ok(e)
        })
    }

    fn complete_payment<'a>(
        &'a self,
        id: &'a str,
        _q: &'a HashMap<String, String>,
    ) -> BoxFuture<'a, Result<CompleteStatus, GatewayError>> {
        Box::pin(async move {
            // Quotes are not transfers; treat unknown/quote ids as pending unless
            // a transfer fetch succeeds.
            match self.fetch_transfer(id).await {
                Ok(v) => {
                    let kind =
                        classify("transfers#state-change", v["status"].as_str().unwrap_or(""));
                    Ok(match kind {
                        WebhookKind::PaymentSucceeded => CompleteStatus::Succeeded,
                        WebhookKind::PaymentFailed => CompleteStatus::Failed,
                        _ => CompleteStatus::Pending,
                    })
                }
                Err(_) => Ok(CompleteStatus::Pending),
            }
        })
    }

    fn refund<'a>(
        &'a self,
        provider_ref: &'a str,
        amount: Money,
        idempotency_key: &'a str,
    ) -> BoxFuture<'a, Result<RefundResult, GatewayError>> {
        Box::pin(async move {
            let recipient = self.recipient_account_id.as_deref().ok_or_else(|| {
                GatewayError::Config("recipient_account_id required for refunds".into())
            })?;
            let cur = amount.currency.as_str();
            let quote_body = serde_json::json!({
                "sourceCurrency": cur,
                "targetCurrency": cur,
                "targetAmount": amount_f64(amount)?,
                "payOut": "BANK_TRANSFER",
            });
            let quote = send_json(
                self.t.as_ref(),
                self.spec(
                    "POST",
                    &format!("/v3/profiles/{}/quotes", url_encode(&self.profile_id)),
                    Some(quote_body),
                    Some(idempotency_key),
                ),
            )
            .await?;
            let quote_id = quote["id"]
                .as_str()
                .ok_or_else(|| GatewayError::Provider("missing quote id".into()))?;
            // Wise accepts a numeric account id; keep non-numeric settings as strings.
            let target_account = match recipient.parse::<i64>() {
                Ok(n) => serde_json::json!(n),
                Err(_) => serde_json::json!(recipient),
            };
            let transfer_body = serde_json::json!({
                "targetAccount": target_account,
                "quoteUuid": quote_id,
                "customerTransactionId": provider_ref,
                "details": { "reference": provider_ref },
            });
            let tr = send_json(
                self.t.as_ref(),
                self.spec(
                    "POST",
                    "/v1/transfers",
                    Some(transfer_body),
                    Some(idempotency_key),
                ),
            )
            .await?;
            let transfer_id = tr["id"]
                .as_i64()
                .map(|i| i.to_string())
                .or_else(|| tr["id"].as_str().map(str::to_string))
                .ok_or_else(|| GatewayError::Provider("missing transfer id".into()))?;
            let fund = serde_json::json!({ "type": "BALANCE" });
            let funded = send_json(
                self.t.as_ref(),
                self.spec(
                    "POST",
                    &format!(
                        "/v3/profiles/{}/transfers/{}/payments",
                        url_encode(&self.profile_id),
                        url_encode(&transfer_id)
                    ),
                    Some(fund),
                    Some(idempotency_key),
                ),
            )
            .await?;
            let status = match funded["status"].as_str().or_else(|| tr["status"].as_str()) {
                Some("COMPLETED") | Some("outgoing_payment_sent") => "succeeded",
                Some("REJECTED") | Some("failed") | Some("cancelled") => "failed",
                _ => "pending",
            };
            Ok(RefundResult {
                provider_ref: Some(transfer_id),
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
            "wise",
            serde_json::json!({
                "sandbox": true,
                "profile_id": "12345",
                "recipient_account_id": "998877",
            }),
            &[("api_token", "wise_test_token")],
            t,
        ))
        .unwrap()
    }

    #[tokio::test]
    async fn quote_instructions_webhook_refund() {
        assert!(
            MockTransport::new().offline(),
            "MockTransport must report offline so StateHttp/WASM SSRF skips DNS"
        );

        let t = MockTransport::new();
        let gw = g(&t);
        t.push(
            200,
            r#"{"id":"quote-uuid-1","fee":0.5,"paymentOptions":[]}"#,
        );
        match gw.create_payment(&req("25.00", "EUR")).await.unwrap() {
            PaymentInit::Instructions {
                text,
                reference,
                amount,
                currency,
            } => {
                assert!(text.contains("quote-uuid-1"), "{text}");
                assert_eq!(reference, "INV-7");
                assert_eq!((amount.as_str(), currency.as_str()), ("25.00", "EUR"));
            }
            other => panic!("expected Instructions, got {other:?}"),
        }
        assert!(
            t.requests()[0]
                .url
                .starts_with("https://api.wise-sandbox.com/v3/profiles/12345/quotes"),
            "sandbox by default: {}",
            t.requests()[0].url
        );
        assert_eq!(
            t.requests()[0].header("authorization"),
            Some("Bearer wise_test_token")
        );
        let body: serde_json::Value = serde_json::from_str(&t.requests()[0].body).unwrap();
        assert_eq!(body["targetAmount"], 25.0);
        assert_eq!(body["sourceCurrency"], "EUR");

        t.push(
            200,
            r#"{"id":"quote-uuid-2","paymentOptions":[{"uri":"https://wise.com/pay/q2"}]}"#,
        );
        assert_eq!(
            gw.create_payment(&req("10.00", "USD")).await.unwrap(),
            PaymentInit::Redirect {
                url: "https://wise.com/pay/q2".into(),
                provider_ref: "quote-uuid-2".into()
            }
        );

        let wh = r#"{"event_type":"transfers#state-change","event_id":"evt_1","data":{"resource":{"id":555,"status":"processing","customerTransactionId":"pay_1"},"current_state":"processing"}}"#;
        let stub = gw
            .parse_webhook(&Headers::new(), wh.as_bytes(), 0)
            .expect("stub");
        assert_eq!(
            (
                stub.kind,
                stub.provider_ref.as_deref(),
                stub.payment_id.as_deref()
            ),
            (WebhookKind::Ignored, Some("555"), Some("pay_1"))
        );

        t.push(
            200,
            r#"{"id":555,"status":"outgoing_payment_sent","customerTransactionId":"pay_1"}"#,
        );
        let e = gw
            .handle_webhook(&Headers::new(), wh.as_bytes(), 0)
            .await
            .unwrap();
        assert_eq!(
            (e.kind, e.provider_ref.as_deref(), e.payment_id.as_deref()),
            (WebhookKind::PaymentSucceeded, Some("555"), Some("pay_1"))
        );
        assert!(t
            .requests()
            .iter()
            .any(|r| r.url.contains("/v1/transfers/555")));

        t.push(404, r#"{"error":"not found"}"#);
        assert_eq!(
            gw.handle_webhook(&Headers::new(), wh.as_bytes(), 0)
                .await
                .unwrap_err(),
            GatewayError::InvalidSignature
        );
        assert_eq!(
            gw.parse_webhook(&Headers::new(), b"{}", 0).unwrap_err(),
            GatewayError::MalformedPayload
        );

        t.push(200, r#"{"id":"quote-ref"}"#)
            .push(200, r#"{"id":777,"status":"incoming_payment_waiting"}"#)
            .push(201, r#"{"type":"BALANCE","status":"COMPLETED"}"#);
        let r = gw
            .refund("quote-uuid-2", money("5.00", "EUR"), "idem-r1")
            .await
            .unwrap();
        assert_eq!(
            r,
            RefundResult {
                provider_ref: Some("777".into()),
                status: "succeeded".into()
            }
        );
        let urls: Vec<_> = t.requests().iter().map(|x| x.url.clone()).collect();
        assert!(urls.iter().any(|u| u.ends_with("/v1/transfers")));
        assert!(urls.iter().any(|u| u.contains("/transfers/777/payments")));
    }

    #[test]
    fn classify_and_mock_maturity() {
        assert_eq!(
            classify("transfers#state-change", "outgoing_payment_sent"),
            WebhookKind::PaymentSucceeded
        );
        assert_eq!(
            classify("balances#credit", ""),
            WebhookKind::PaymentSucceeded
        );
        assert_eq!(
            classify("transfers#state-change", "cancelled"),
            WebhookKind::PaymentFailed
        );
        assert_eq!(
            classify("transfers#state-change", "charged_back"),
            WebhookKind::Disputed
        );
        let addon: serde_json::Value = serde_json::from_str(include_str!("../addon.json")).unwrap();
        assert_eq!(addon["maturity"], "mock");
        assert!(descriptor().capabilities.refunds);
    }

    #[tokio::test]
    async fn live_base_when_sandbox_false() {
        let t = MockTransport::new();
        let gw = factory(&cfg(
            "wise",
            serde_json::json!({"sandbox": false, "profile_id": "1"}),
            &[("api_token", "tok")],
            &t,
        ))
        .unwrap();
        t.push(200, r#"{"id":"q","paymentOptions":[{"uri":"https://x"}]}"#);
        let _ = gw.create_payment(&req("1.00", "USD")).await.unwrap();
        assert!(
            t.requests()[0].url.starts_with(LIVE_BASE),
            "{}",
            t.requests()[0].url
        );
    }
}
