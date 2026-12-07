//! Klarna Payments + Hosted Payment Page (sandbox-first).
//!
//! Checkout creates a KP session then an HPP session and redirects to
//! `redirect_url`. HPP `status_update` callbacks are unsigned; [`handle_webhook`]
//! re-fetches the HPP session and, on `COMPLETED`, places an Order Management
//! order with `auto_capture`. [`parse_webhook`] is a stub for the same JSON
//! shape without API I/O. Refunds use `POST /ordermanagement/v1/orders/…/refunds`.
//! Mock-tested only — not verified against Klarna playground or live.
use base64::Engine;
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

pub const SANDBOX_BASE: &str = "https://api.playground.klarna.com";
pub const LIVE_BASE: &str = "https://api.klarna.com";

pub struct KlarnaGateway {
    user: String,
    pass: String,
    base: String,
    t: Arc<dyn HttpTransport>,
}

const SETTINGS: &[SettingField] = &[
    SettingField::of("live", "bool"),
    SettingField::of("api_base", "url"),
];

pub fn descriptor() -> GatewayDescriptor {
    GatewayDescriptor {
        id: "klarna",
        name: "Klarna",
        capabilities: Capabilities {
            checkout: true,
            webhooks: true,
            refunds: true,
            recurring: false,
        },
        secrets: &["username", "password"],
        settings: SETTINGS,
        currencies: &[
            "AUD", "CAD", "CHF", "CZK", "DKK", "EUR", "GBP", "NOK", "NZD", "PLN", "SEK", "USD",
        ],
    }
}

pub fn factory(cfg: &GatewayConfig) -> Result<Box<dyn PaymentGateway>, GatewayError> {
    let default = if cfg.bool("live") {
        LIVE_BASE
    } else {
        SANDBOX_BASE
    };
    Ok(Box::new(KlarnaGateway {
        user: cfg.secret("username")?.into(),
        pass: cfg.secret("password")?.into(),
        base: api_base(&cfg.config, default)?,
        t: cfg.transport.clone(),
    }))
}

fn auth_header(user: &str, pass: &str) -> String {
    format!(
        "Basic {}",
        base64::engine::general_purpose::STANDARD.encode(format!("{user}:{pass}").as_bytes())
    )
}

impl KlarnaGateway {
    fn headers(&self, idem: Option<&str>) -> Vec<(String, String)> {
        let mut h = vec![
            ("Authorization".into(), auth_header(&self.user, &self.pass)),
            ("Content-Type".into(), "application/json".into()),
        ];
        if let Some(k) = idem {
            h.push(("Klarna-Idempotency-Key".into(), k.into()));
        }
        h
    }

    fn spec(
        &self,
        method: &'static str,
        path: &str,
        body: Option<&str>,
        idem: Option<&str>,
    ) -> HttpRequestSpec {
        HttpRequestSpec {
            method,
            url: format!("{}{path}", self.base),
            headers: self.headers(idem),
            body: body.unwrap_or_default().to_string(),
        }
    }

    async fn fetch_hpp(&self, id: &str) -> Result<serde_json::Value, GatewayError> {
        send_json(
            self.t.as_ref(),
            self.spec(
                "GET",
                &format!("/hpp/v1/sessions/{}", url_encode(id)),
                None,
                None,
            ),
        )
        .await
    }

    async fn fetch_kp(&self, id: &str) -> Result<serde_json::Value, GatewayError> {
        send_json(
            self.t.as_ref(),
            self.spec(
                "GET",
                &format!("/payments/v1/sessions/{}", url_encode(id)),
                None,
                None,
            ),
        )
        .await
    }

    async fn place_order(
        &self,
        auth_token: &str,
        kp: &serde_json::Value,
        payment_id: &str,
        idem: &str,
    ) -> Result<serde_json::Value, GatewayError> {
        let body = serde_json::json!({
            "purchase_currency": kp["purchase_currency"],
            "order_amount": kp["order_amount"],
            "order_tax_amount": kp["order_tax_amount"].as_i64().unwrap_or(0),
            "order_lines": kp["order_lines"],
            "merchant_reference": payment_id,
            "auto_capture": true,
        });
        send_json(
            self.t.as_ref(),
            self.spec(
                "POST",
                &format!(
                    "/payments/v1/authorizations/{}/order",
                    url_encode(auth_token)
                ),
                Some(&body.to_string()),
                Some(idem),
            ),
        )
        .await
    }

    /// Re-fetch HPP (+ KP) and place the OM order when the session is completed.
    async fn resolve(
        &self,
        hpp_id: &str,
        auth_hint: Option<&str>,
    ) -> Result<(WebhookKind, String, Option<String>, Option<String>), GatewayError> {
        let hpp = self.fetch_hpp(hpp_id).await?;
        let status = hpp["status"].as_str().unwrap_or_default();
        let kind = status_kind(status);
        if kind != WebhookKind::PaymentSucceeded {
            return Ok((kind, status.into(), Some(hpp_id.into()), None));
        }
        let token = hpp["authorization_token"]
            .as_str()
            .or(auth_hint)
            .filter(|t| !t.is_empty())
            .ok_or_else(|| GatewayError::Provider("missing authorization_token".into()))?;
        let kp_id = kp_session_id(&hpp).ok_or_else(|| {
            GatewayError::Provider("missing payment session id on HPP session".into())
        })?;
        let kp = self.fetch_kp(&kp_id).await?;
        let payment_id = kp_payment_id(&kp).unwrap_or_default();
        let order = self
            .place_order(token, &kp, &payment_id, &format!("klarna-order-{hpp_id}"))
            .await?;
        let order_id = order["order_id"]
            .as_str()
            .ok_or_else(|| GatewayError::Provider("missing order_id".into()))?
            .to_string();
        Ok((
            WebhookKind::PaymentSucceeded,
            status.into(),
            Some(order_id),
            if payment_id.is_empty() {
                None
            } else {
                Some(payment_id)
            },
        ))
    }
}

fn status_kind(status: &str) -> WebhookKind {
    match status {
        "COMPLETED" => WebhookKind::PaymentSucceeded,
        "CANCELLED" | "FAILED" | "ERROR" => WebhookKind::PaymentFailed,
        _ => WebhookKind::Ignored,
    }
}

fn kp_session_id(hpp: &serde_json::Value) -> Option<String> {
    if let Some(id) = hpp["payment_session_id"].as_str() {
        return Some(id.into());
    }
    let url = hpp["payment_session_url"].as_str()?;
    url.rsplit('/').next().map(str::to_string)
}

fn kp_payment_id(kp: &serde_json::Value) -> Option<String> {
    kp["merchant_data"]
        .as_str()
        .map(str::to_string)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            kp["merchant_reference1"]
                .as_str()
                .map(str::to_string)
                .filter(|s| !s.is_empty())
        })
}

/// Parse Klarna HPP status_update JSON without contacting Klarna.
fn callback_fields(body: &[u8]) -> Result<(String, String, Option<String>), GatewayError> {
    let v: serde_json::Value =
        serde_json::from_slice(body).map_err(|_| GatewayError::MalformedPayload)?;
    let event_id = v["event_id"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or(GatewayError::MalformedPayload)?
        .to_string();
    let session = &v["session"];
    let hpp_id = session["session_id"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or(GatewayError::MalformedPayload)?
        .to_string();
    let auth = session["authorization_token"].as_str().map(str::to_string);
    Ok((event_id, hpp_id, auth))
}

impl PaymentGateway for KlarnaGateway {
    fn id(&self) -> &'static str {
        "klarna"
    }
    fn display_name(&self) -> &'static str {
        "Klarna"
    }
    fn capabilities(&self) -> Capabilities {
        descriptor().capabilities
    }
    fn create_payment<'a>(
        &'a self,
        r: &'a PaymentRequest,
    ) -> BoxFuture<'a, Result<PaymentInit, GatewayError>> {
        Box::pin(async move {
            let amount = minor_units(r.amount)?;
            let currency = r.amount.currency.as_str();
            let kp_body = serde_json::json!({
                "purchase_currency": currency,
                "order_amount": amount,
                "order_tax_amount": 0,
                "order_lines": [{
                    "type": "digital",
                    "name": r.description,
                    "quantity": 1,
                    "unit_price": amount,
                    "total_amount": amount,
                }],
                "intent": "buy",
                "merchant_data": r.payment_id,
                "merchant_reference1": r.payment_id,
            });
            let kp = send_json(
                self.t.as_ref(),
                self.spec(
                    "POST",
                    "/payments/v1/sessions",
                    Some(&kp_body.to_string()),
                    Some(&r.idempotency_key),
                ),
            )
            .await?;
            let kp_id = kp["session_id"].as_str().ok_or_else(|| {
                GatewayError::Provider("missing Klarna payment session_id".into())
            })?;
            let hpp_body = serde_json::json!({
                "payment_session_url": format!("{}/payments/v1/sessions/{}", self.base, kp_id),
                "merchant_urls": {
                    "success": r.success_url,
                    "cancel": r.cancel_url,
                    "back": r.cancel_url,
                    "failure": r.cancel_url,
                    "error": r.cancel_url,
                    "status_update": r.webhook_url,
                },
            });
            let hpp = send_json(
                self.t.as_ref(),
                self.spec(
                    "POST",
                    "/hpp/v1/sessions",
                    Some(&hpp_body.to_string()),
                    None,
                ),
            )
            .await?;
            let hpp_id = hpp["session_id"]
                .as_str()
                .ok_or_else(|| GatewayError::Provider("missing HPP session_id".into()))?;
            let url = hpp["redirect_url"]
                .as_str()
                .ok_or_else(|| GatewayError::Provider("missing redirect_url".into()))?;
            Ok(PaymentInit::Redirect {
                url: url.into(),
                provider_ref: hpp_id.into(),
            })
        })
    }

    /// Unsigned status_update stub (production uses [`handle_webhook`]).
    fn parse_webhook(
        &self,
        _: &Headers,
        body: &[u8],
        _: i64,
    ) -> Result<WebhookEvent, GatewayError> {
        let (event_id, hpp_id, _) = callback_fields(body)?;
        let v: serde_json::Value =
            serde_json::from_slice(body).map_err(|_| GatewayError::MalformedPayload)?;
        let status = v["session"]["status"].as_str().unwrap_or_default();
        Ok(WebhookEvent::new(
            event_id,
            format!("hpp.{status}"),
            status_kind(status),
            Some(hpp_id),
        ))
    }

    fn handle_webhook<'a>(
        &'a self,
        _: &'a Headers,
        body: &'a [u8],
        _: i64,
    ) -> BoxFuture<'a, Result<WebhookEvent, GatewayError>> {
        Box::pin(async move {
            let (event_id, hpp_id, auth) = callback_fields(body)?;
            let (kind, status, provider_ref, payment_id) = self
                .resolve(&hpp_id, auth.as_deref())
                .await
                .map_err(|e| match e {
                    GatewayError::Provider(m) if m.starts_with("HTTP 404") => {
                        GatewayError::InvalidSignature
                    }
                    e => e,
                })?;
            let mut e = WebhookEvent::new(
                format!("{event_id}:{status}"),
                format!("hpp.{status}"),
                kind,
                provider_ref,
            );
            e.payment_id = payment_id;
            Ok(e)
        })
    }

    fn complete_payment<'a>(
        &'a self,
        id: &'a str,
        q: &'a HashMap<String, String>,
    ) -> BoxFuture<'a, Result<CompleteStatus, GatewayError>> {
        Box::pin(async move {
            let token = q.get("token").map(String::as_str);
            let (kind, _, _, _) = self.resolve(id, token).await?;
            Ok(match kind {
                WebhookKind::PaymentSucceeded => CompleteStatus::Succeeded,
                WebhookKind::PaymentFailed => CompleteStatus::Failed,
                _ => CompleteStatus::Pending,
            })
        })
    }

    fn refund<'a>(
        &'a self,
        order_id: &'a str,
        amount: Money,
        idem: &'a str,
    ) -> BoxFuture<'a, Result<RefundResult, GatewayError>> {
        Box::pin(async move {
            let body = serde_json::json!({
                "refunded_amount": minor_units(amount)?,
                "description": "PeltyCMS refund",
            });
            let v = send_json(
                self.t.as_ref(),
                self.spec(
                    "POST",
                    &format!(
                        "/ordermanagement/v1/orders/{}/refunds",
                        url_encode(order_id)
                    ),
                    Some(&body.to_string()),
                    Some(idem),
                ),
            )
            .await?;
            Ok(RefundResult {
                provider_ref: v["refund_id"].as_str().map(str::to_string),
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
            "klarna",
            serde_json::json!({}),
            &[("username", "uid"), ("password", "secret")],
            t,
        ))
        .unwrap()
    }

    #[tokio::test]
    async fn create_webhook_refund() {
        let t = MockTransport::new();
        let gw = g(&t);
        t.push(
            200,
            r#"{"session_id":"kp_1","purchase_currency":"EUR","order_amount":1000}"#,
        )
        .push(
            201,
            r#"{"session_id":"hpp_1","redirect_url":"https://pay.playground.klarna.com/eu/hpp/payments/hpp_1"}"#,
        );
        let init = gw.create_payment(&req("10", "EUR")).await.unwrap();
        assert_eq!(
            init,
            PaymentInit::Redirect {
                url: "https://pay.playground.klarna.com/eu/hpp/payments/hpp_1".into(),
                provider_ref: "hpp_1".into()
            }
        );
        let kp_req = &t.requests()[0];
        let kp: serde_json::Value = serde_json::from_str(&kp_req.body).unwrap();
        assert_eq!(kp["order_amount"], 1000);
        assert_eq!(kp["merchant_data"], "pay_1");
        assert_eq!(
            kp_req.header("authorization"),
            Some("Basic dWlkOnNlY3JldA==")
        );
        assert!(
            kp_req.url.starts_with("https://api.playground.klarna.com"),
            "sandbox by default"
        );
        let hpp: serde_json::Value = serde_json::from_str(&t.requests()[1].body).unwrap();
        assert_eq!(
            hpp["merchant_urls"]["status_update"],
            "https://panel.example/api/v1/webhooks/x"
        );
        assert!(hpp["payment_session_url"]
            .as_str()
            .unwrap()
            .ends_with("/payments/v1/sessions/kp_1"));

        let body = br#"{"event_id":"evt_1","session":{"session_id":"hpp_1","status":"COMPLETED","authorization_token":"auth_1","payment_session_id":"kp_1"}}"#;
        let stub = gw.parse_webhook(&Headers::new(), body, 0).expect("stub");
        assert_eq!(
            (stub.kind, stub.provider_ref.as_deref()),
            (WebhookKind::PaymentSucceeded, Some("hpp_1"))
        );

        t.push(
            200,
            r#"{"session_id":"hpp_1","status":"COMPLETED","authorization_token":"auth_1","payment_session_id":"kp_1"}"#,
        )
        .push(
            200,
            r#"{"session_id":"kp_1","purchase_currency":"EUR","order_amount":1000,"order_tax_amount":0,"order_lines":[{"name":"Invoice INV-7","quantity":1,"unit_price":1000,"total_amount":1000}],"merchant_data":"pay_1"}"#,
        )
        .push(200, r#"{"order_id":"ord_1","fraud_status":"ACCEPTED"}"#);
        let e = gw.handle_webhook(&Headers::new(), body, 0).await.unwrap();
        assert_eq!(
            (e.kind, e.provider_ref.as_deref(), e.payment_id.as_deref()),
            (WebhookKind::PaymentSucceeded, Some("ord_1"), Some("pay_1"))
        );
        assert!(t
            .requests()
            .iter()
            .any(|r| r.url.contains("/authorizations/auth_1/order")));

        t.push(404, r#"{"error_code":"NOT_FOUND"}"#);
        assert_eq!(
            gw.handle_webhook(
                &Headers::new(),
                br#"{"event_id":"evt_x","session":{"session_id":"hpp_missing","status":"COMPLETED"}}"#,
                0
            )
            .await
            .unwrap_err(),
            GatewayError::InvalidSignature
        );
        assert_eq!(
            gw.handle_webhook(&Headers::new(), b"{}", 0)
                .await
                .unwrap_err(),
            GatewayError::MalformedPayload
        );

        t.push(201, r#"{"refund_id":"re_1"}"#);
        let r = gw
            .refund("ord_1", money("4.00", "EUR"), "rk")
            .await
            .unwrap();
        assert_eq!(r.status, "pending");
        assert_eq!(r.provider_ref.as_deref(), Some("re_1"));
        let reqs = t.requests();
        let last = reqs.last().unwrap();
        assert!(last
            .url
            .ends_with("/ordermanagement/v1/orders/ord_1/refunds"));
        assert_eq!(last.header("Klarna-Idempotency-Key"), Some("rk"));
        let rv: serde_json::Value = serde_json::from_str(&last.body).unwrap();
        assert_eq!(rv["refunded_amount"], 400);
    }

    #[test]
    fn advertises_refunds_and_webhooks() {
        let c = descriptor().capabilities;
        assert!(c.refunds && c.webhooks && c.checkout);
    }
}
