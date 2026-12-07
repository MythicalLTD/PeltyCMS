//! PaySafeCard REST API v1 (`POST/GET /payments`, `POST …/capture`).
//! Payment notifications are unsigned URL-encoded bodies (`mtid`, `eventType`);
//! [`handle_webhook`](PaymentGateway::handle_webhook) re-fetches the payment
//! and captures `AUTHORIZED` transactions before treating `SUCCESS` as paid.
//! [`parse_webhook`] is a stub for the same payload shape without API I/O.
//! Mock-tested only — not verified against PaySafeCard sandbox or live.
use base64::Engine;
use pelty_payments::http::{api_base, form_decode, send_json, url_encode};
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

pub const SANDBOX_BASE: &str = "https://apitest.paysafecard.com/v1";
pub const LIVE_BASE: &str = "https://api.paysafecard.com/v1";

pub struct PaysafecardGateway {
    key: String,
    base: String,
    t: Arc<dyn HttpTransport>,
}

const SETTINGS: &[SettingField] = &[
    SettingField::of("live", "bool"),
    SettingField::of("api_base", "url"),
];

pub fn descriptor() -> GatewayDescriptor {
    GatewayDescriptor {
        id: "paysafecard",
        name: "PaySafeCard",
        capabilities: Capabilities {
            checkout: true,
            webhooks: true,
            refunds: false,
            recurring: false,
        },
        secrets: &["api_key"],
        settings: SETTINGS,
        currencies: &[
            "AUD", "CAD", "CHF", "CZK", "DKK", "EUR", "GBP", "HUF", "NOK", "NZD", "PLN", "RON",
            "SEK", "USD",
        ],
    }
}

pub fn factory(cfg: &GatewayConfig) -> Result<Box<dyn PaymentGateway>, GatewayError> {
    let default = if cfg.bool("live") {
        LIVE_BASE
    } else {
        SANDBOX_BASE
    };
    Ok(Box::new(PaysafecardGateway {
        key: cfg.secret("api_key")?.into(),
        base: api_base(&cfg.config, default)?,
        t: cfg.transport.clone(),
    }))
}

fn auth_header(key: &str) -> String {
    format!(
        "Basic {}",
        base64::engine::general_purpose::STANDARD.encode(key.as_bytes())
    )
}

fn amount_f64(m: Money) -> Result<f64, GatewayError> {
    decimal_str(m)?
        .parse()
        .map_err(|_| GatewayError::Provider("invalid amount".into()))
}

impl PaysafecardGateway {
    fn spec(&self, method: &'static str, path: &str, body: Option<&str>) -> HttpRequestSpec {
        HttpRequestSpec {
            method,
            url: format!("{}{path}", self.base),
            headers: vec![
                ("Authorization".into(), auth_header(&self.key)),
                ("Content-Type".into(), "application/json".into()),
            ],
            body: body.unwrap_or_default().to_string(),
        }
    }

    async fn fetch(&self, id: &str) -> Result<serde_json::Value, GatewayError> {
        send_json(
            self.t.as_ref(),
            HttpRequestSpec {
                method: "GET",
                url: format!("{}/payments/{}", self.base, url_encode(id)),
                headers: vec![("Authorization".into(), auth_header(&self.key))],
                body: String::new(),
            },
        )
        .await
    }

    async fn capture(&self, id: &str) -> Result<serde_json::Value, GatewayError> {
        send_json(
            self.t.as_ref(),
            self.spec(
                "POST",
                &format!("/payments/{}/capture", url_encode(id)),
                None,
            ),
        )
        .await
    }

    /// After notification or return URL: capture when needed, then classify status.
    async fn resolve(&self, id: &str) -> Result<(WebhookKind, serde_json::Value), GatewayError> {
        let mut v = self.fetch(id).await?;
        let status = v["status"].as_str().unwrap_or_default();
        if status == "AUTHORIZED" {
            v = self.capture(id).await?;
        }
        Ok((status_kind(&v), v))
    }

    fn notification_fields(body: &[u8]) -> Result<(String, String), GatewayError> {
        let fields: BTreeMap<String, String> = form_decode(body).into_iter().collect();
        let mtid = fields
            .get("mtid")
            .cloned()
            .filter(|m| m.starts_with("pay_"))
            .ok_or(GatewayError::MalformedPayload)?;
        let event = fields.get("eventType").cloned().unwrap_or_default();
        Ok((mtid, event))
    }
}

fn status_kind(v: &serde_json::Value) -> WebhookKind {
    match v["status"].as_str() {
        Some("SUCCESS") => WebhookKind::PaymentSucceeded,
        Some("CANCELED_CUSTOMER") | Some("CANCELED_MERCHANT") | Some("EXPIRED") => {
            WebhookKind::PaymentFailed
        }
        _ => WebhookKind::Ignored,
    }
}

fn customer_payment_id(v: &serde_json::Value) -> Option<String> {
    v["customer"]["id"].as_str().map(str::to_string)
}

impl PaymentGateway for PaysafecardGateway {
    fn id(&self) -> &'static str {
        "paysafecard"
    }
    fn display_name(&self) -> &'static str {
        "PaySafeCard"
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
                "type": "PAYSAFECARD",
                "amount": amount_f64(r.amount)?,
                "currency": r.amount.currency.as_str(),
                "redirect": {
                    "success_url": r.success_url,
                    "failure_url": r.cancel_url,
                },
                "notification_url": r.webhook_url,
                "customer": {"id": r.payment_id},
            });
            let v = send_json(
                self.t.as_ref(),
                self.spec("POST", "/payments", Some(&body.to_string())),
            )
            .await?;
            let id = v["id"]
                .as_str()
                .ok_or_else(|| GatewayError::Provider("missing id".into()))?;
            let url = v["redirect"]["auth_url"]
                .as_str()
                .ok_or_else(|| GatewayError::Provider("missing auth_url".into()))?;
            Ok(PaymentInit::Redirect {
                url: url.into(),
                provider_ref: id.into(),
            })
        })
    }

    /// Unsigned notification stub (production uses [`handle_webhook`]).
    fn parse_webhook(
        &self,
        _: &Headers,
        body: &[u8],
        _: i64,
    ) -> Result<WebhookEvent, GatewayError> {
        let (mtid, event) = Self::notification_fields(body)?;
        let kind = match event.as_str() {
            "ASSIGN_CARDS" => WebhookKind::PaymentSucceeded,
            "CANCEL" | "EXPIRED" => WebhookKind::PaymentFailed,
            _ => WebhookKind::Ignored,
        };
        Ok(WebhookEvent::new(
            format!("{mtid}:{event}"),
            event,
            kind,
            Some(mtid),
        ))
    }

    fn handle_webhook<'a>(
        &'a self,
        _: &'a Headers,
        body: &'a [u8],
        _: i64,
    ) -> BoxFuture<'a, Result<WebhookEvent, GatewayError>> {
        Box::pin(async move {
            let (mtid, event) = Self::notification_fields(body)?;
            let (kind, v) = self.resolve(&mtid).await.map_err(|e| match e {
                GatewayError::Provider(m) if m.starts_with("HTTP 404") => {
                    GatewayError::InvalidSignature
                }
                e => e,
            })?;
            let status = v["status"].as_str().unwrap_or("unknown");
            let mut e =
                WebhookEvent::new(format!("{mtid}:{event}:{status}"), event, kind, Some(mtid));
            e.payment_id = customer_payment_id(&v);
            Ok(e)
        })
    }

    fn complete_payment<'a>(
        &'a self,
        id: &'a str,
        _q: &'a HashMap<String, String>,
    ) -> BoxFuture<'a, Result<CompleteStatus, GatewayError>> {
        Box::pin(async move {
            let (kind, _) = self.resolve(id).await?;
            Ok(match kind {
                WebhookKind::PaymentSucceeded => CompleteStatus::Succeeded,
                WebhookKind::PaymentFailed => CompleteStatus::Failed,
                _ => CompleteStatus::Pending,
            })
        })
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

    fn g(t: &MockTransport) -> Box<dyn PaymentGateway> {
        factory(&cfg(
            "paysafecard",
            serde_json::json!({}),
            &[("api_key", "psc_test_key")],
            t,
        ))
        .unwrap()
    }

    #[tokio::test]
    async fn create_notification_capture() {
        let t = MockTransport::new();
        let gw = g(&t);
        t.push(201, r#"{"id":"pay_test_EUR","status":"INITIATED","redirect":{"auth_url":"https://customer.paysafecard.com/pay/pay_test_EUR"}}"#);
        let init = gw.create_payment(&req("10", "EUR")).await.unwrap();
        assert_eq!(
            init,
            PaymentInit::Redirect {
                url: "https://customer.paysafecard.com/pay/pay_test_EUR".into(),
                provider_ref: "pay_test_EUR".into()
            }
        );
        let v: serde_json::Value = serde_json::from_str(&t.requests()[0].body).unwrap();
        assert_eq!(v["amount"], 10.0);
        assert_eq!(v["customer"]["id"], "pay_1");
        assert_eq!(
            v["notification_url"],
            "https://panel.example/api/v1/webhooks/x"
        );
        assert_eq!(
            t.requests()[0].header("authorization"),
            Some("Basic cHNjX3Rlc3Rfa2V5")
        );
        assert!(
            t.requests()[0]
                .url
                .starts_with("https://apitest.paysafecard.com"),
            "sandbox by default"
        );

        let body = b"mtid=pay_test_EUR&eventType=ASSIGN_CARDS";
        let stub = gw.parse_webhook(&Headers::new(), body, 0).expect("stub");
        assert_eq!(
            (stub.kind, stub.provider_ref.as_deref()),
            (WebhookKind::PaymentSucceeded, Some("pay_test_EUR"))
        );

        t.push(
            200,
            r#"{"id":"pay_test_EUR","status":"AUTHORIZED","customer":{"id":"p1"}}"#,
        )
        .push(
            200,
            r#"{"id":"pay_test_EUR","status":"SUCCESS","customer":{"id":"p1"}}"#,
        );
        let e = gw.handle_webhook(&Headers::new(), body, 0).await.unwrap();
        assert_eq!(
            (e.kind, e.provider_ref.as_deref(), e.payment_id.as_deref()),
            (
                WebhookKind::PaymentSucceeded,
                Some("pay_test_EUR"),
                Some("p1")
            )
        );
        assert!(t.requests().iter().any(|r| r.url.contains("/capture")));

        t.push(404, r#"{"code":404}"#);
        assert_eq!(
            gw.handle_webhook(
                &Headers::new(),
                b"mtid=pay_missing&eventType=ASSIGN_CARDS",
                0
            )
            .await
            .unwrap_err(),
            GatewayError::InvalidSignature
        );
        assert_eq!(
            gw.handle_webhook(&Headers::new(), b"foo=bar", 0)
                .await
                .unwrap_err(),
            GatewayError::MalformedPayload
        );
    }
}
