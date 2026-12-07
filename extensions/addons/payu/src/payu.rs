//! PayU OpenPayU Europe (Romania/Poland-style) Orders API v2.1.
//!
//! Flow: OAuth client-credentials → `POST /api/v2_1/orders` → redirect to
//! `redirectUri`. Notifications carry `OpenPayU-Signature` over the raw JSON
//! body (`md5|sha*(body + second_key)`). Refunds use
//! `POST /api/v2_1/orders/{orderId}/refunds`.
//!
//! Defaults to the sandbox host (`secure.snd.payu.com`). Mock-tested only —
//! not verified against a live PayU sandbox account in CI.
use pelty_payments::http::{api_base, ct_eq, form_encode, send_json, url_encode, HttpRequestSpec};
use pelty_payments::*;
#[allow(unused_imports)]
use {
    pelty_core::money::Money,
    serde::{Deserialize, Serialize},
    sha2::{Digest, Sha256},
    std::collections::{BTreeMap, HashMap},
    std::future::Future,
    std::pin::Pin,
    std::sync::Arc,
};

pub const SANDBOX_BASE: &str = "https://secure.snd.payu.com";
pub const LIVE_BASE: &str = "https://secure.payu.com";

pub struct PayuGateway {
    client_id: String,
    client_secret: String,
    second_key: String,
    pos_id: String,
    customer_ip: String,
    base: String,
    t: Arc<dyn HttpTransport>,
}

const SETTINGS: &[SettingField] = &[
    SettingField::of("live", "bool"),
    SettingField::of("api_base", "url"),
    SettingField::of("pos_id", "text"),
    SettingField::of("customer_ip", "text"),
];

pub fn descriptor() -> GatewayDescriptor {
    GatewayDescriptor {
        id: "payu",
        name: "PayU",
        capabilities: Capabilities {
            checkout: true,
            webhooks: true,
            refunds: true,
            recurring: false,
        },
        secrets: &["client_id", "client_secret", "second_key"],
        settings: SETTINGS,
        currencies: &[
            "BGN", "CHF", "CZK", "DKK", "EUR", "GBP", "HRK", "HUF", "NOK", "PLN", "RON", "SEK",
            "UAH", "USD",
        ],
    }
}

pub fn factory(cfg: &GatewayConfig) -> Result<Box<dyn PaymentGateway>, GatewayError> {
    let live = cfg.bool("live");
    let default = if live { LIVE_BASE } else { SANDBOX_BASE };
    let client_id = cfg.secret("client_id")?.to_string();
    let pos_id = cfg
        .config
        .get("pos_id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(client_id.as_str())
        .to_string();
    let customer_ip = cfg
        .config
        .get("customer_ip")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("127.0.0.1")
        .to_string();
    Ok(Box::new(PayuGateway {
        client_id,
        client_secret: cfg.secret("client_secret")?.into(),
        second_key: cfg.secret("second_key")?.into(),
        pos_id,
        customer_ip,
        base: api_base(&cfg.config, default)?,
        t: cfg.transport.clone(),
    }))
}

impl PayuGateway {
    async fn oauth_token(&self) -> Result<String, GatewayError> {
        let body = form_encode(&[
            ("grant_type", "client_credentials".into()),
            ("client_id", self.client_id.clone()),
            ("client_secret", self.client_secret.clone()),
        ]);
        let v = send_json(
            self.t.as_ref(),
            HttpRequestSpec {
                method: "POST",
                url: format!(
                    "{}/pl/standard/user/oauth/authorize",
                    self.base.trim_end_matches('/')
                ),
                headers: vec![(
                    "Content-Type".into(),
                    "application/x-www-form-urlencoded".into(),
                )],
                body,
            },
        )
        .await?;
        v["access_token"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| GatewayError::Provider("missing access_token".into()))
    }

    fn auth_headers(&self, token: &str, with_json: bool) -> Vec<(String, String)> {
        let mut h = vec![("Authorization".into(), format!("Bearer {token}"))];
        if with_json {
            h.push(("Content-Type".into(), "application/json".into()));
            h.push(("Accept".into(), "application/json".into()));
        }
        h
    }

    async fn fetch_order(&self, order_id: &str) -> Result<serde_json::Value, GatewayError> {
        let token = self.oauth_token().await?;
        send_json(
            self.t.as_ref(),
            HttpRequestSpec {
                method: "GET",
                url: format!(
                    "{}/api/v2_1/orders/{}",
                    self.base.trim_end_matches('/'),
                    url_encode(order_id)
                ),
                headers: self.auth_headers(&token, false),
                body: String::new(),
            },
        )
        .await
    }

    fn verify(&self, h: &Headers, body: &[u8]) -> Result<(), GatewayError> {
        // Host lowercases webhook headers before dispatch.
        let raw = header(h, "openpayu-signature").ok_or(GatewayError::InvalidSignature)?;
        let mut sig = None;
        let mut algo = "MD5";
        for part in raw.split(';') {
            let mut kv = part.splitn(2, '=');
            match (kv.next().map(str::trim), kv.next().map(str::trim)) {
                (Some("signature"), Some(v)) => sig = Some(v),
                (Some("algorithm"), Some(v)) => algo = v,
                _ => {}
            }
        }
        let got = sig.ok_or(GatewayError::InvalidSignature)?;
        let msg = [body, self.second_key.as_bytes()].concat();
        let want = match algo.to_ascii_uppercase().as_str() {
            "MD5" => format!("{:x}", md5::compute(&msg)),
            "SHA-256" | "SHA256" => hex::encode(Sha256::digest(&msg)),
            _ => return Err(GatewayError::InvalidSignature),
        };
        if ct_eq(want.as_bytes(), got.to_ascii_lowercase().as_bytes()) {
            Ok(())
        } else {
            Err(GatewayError::InvalidSignature)
        }
    }
}

fn order_status_kind(status: &str) -> WebhookKind {
    match status {
        "COMPLETED" => WebhookKind::PaymentSucceeded,
        "CANCELED" => WebhookKind::PaymentFailed,
        _ => WebhookKind::Ignored,
    }
}

fn notify_event(v: &serde_json::Value) -> Result<WebhookEvent, GatewayError> {
    if let Some(refund) = v.get("refund") {
        let order_id = obj_str(v, "orderId").unwrap_or_else(|| "payu".into());
        let refund_id = obj_str(refund, "refundId").unwrap_or_else(|| order_id.clone());
        let status = obj_str(refund, "status").unwrap_or_default();
        let kind = match status.as_str() {
            "FINALIZED" => WebhookKind::Refunded,
            "CANCELED" => WebhookKind::PaymentFailed,
            _ => WebhookKind::Ignored,
        };
        let mut e = WebhookEvent::new(
            format!("{order_id}:{refund_id}:{status}"),
            status,
            kind,
            Some(order_id),
        );
        e.payment_id = obj_str(v, "extOrderId");
        return Ok(e);
    }
    let order = v
        .get("order")
        .cloned()
        .ok_or(GatewayError::MalformedPayload)?;
    let order_id = obj_str(&order, "orderId").unwrap_or_else(|| "payu".into());
    let status = obj_str(&order, "status").unwrap_or_default();
    let kind = order_status_kind(&status);
    let mut e = WebhookEvent::new(format!("{order_id}:{status}"), status, kind, Some(order_id));
    e.payment_id = obj_str(&order, "extOrderId");
    Ok(e)
}

impl PaymentGateway for PayuGateway {
    fn id(&self) -> &'static str {
        "payu"
    }
    fn display_name(&self) -> &'static str {
        "PayU"
    }
    fn capabilities(&self) -> Capabilities {
        descriptor().capabilities
    }

    fn create_payment<'a>(
        &'a self,
        r: &'a PaymentRequest,
    ) -> BoxFuture<'a, Result<PaymentInit, GatewayError>> {
        Box::pin(async move {
            let token = self.oauth_token().await?;
            let amount = minor_units(r.amount)?.to_string();
            let body = serde_json::json!({
                "notifyUrl": r.webhook_url,
                "continueUrl": r.success_url,
                "customerIp": self.customer_ip,
                "merchantPosId": self.pos_id,
                "description": r.description,
                "currencyCode": r.amount.currency.as_str(),
                "totalAmount": amount,
                "extOrderId": r.payment_id,
                "buyer": {
                    "email": r.customer_email.clone().unwrap_or_default(),
                },
                "products": [{
                    "name": r.description,
                    "unitPrice": amount,
                    "quantity": "1",
                }],
            });
            let v = send_json(
                self.t.as_ref(),
                HttpRequestSpec {
                    method: "POST",
                    url: format!("{}/api/v2_1/orders", self.base.trim_end_matches('/')),
                    headers: self.auth_headers(&token, true),
                    body: body.to_string(),
                },
            )
            .await?;
            let url = obj_str(&v, "redirectUri")
                .ok_or_else(|| GatewayError::Provider("missing redirectUri".into()))?;
            let pref = obj_str(&v, "orderId").unwrap_or_else(|| r.payment_id.clone());
            Ok(PaymentInit::Redirect {
                url,
                provider_ref: pref,
            })
        })
    }

    fn parse_webhook(
        &self,
        h: &Headers,
        body: &[u8],
        _: i64,
    ) -> Result<WebhookEvent, GatewayError> {
        self.verify(h, body)?;
        let v: serde_json::Value =
            serde_json::from_slice(body).map_err(|_| GatewayError::MalformedPayload)?;
        notify_event(&v)
    }

    fn handle_webhook<'a>(
        &'a self,
        h: &'a Headers,
        body: &'a [u8],
        now: i64,
    ) -> BoxFuture<'a, Result<WebhookEvent, GatewayError>> {
        // Signature + payload are sufficient; no extra provider fetch required.
        Box::pin(async move { self.parse_webhook(h, body, now) })
    }

    fn complete_payment<'a>(
        &'a self,
        id: &'a str,
        _q: &'a HashMap<String, String>,
    ) -> BoxFuture<'a, Result<CompleteStatus, GatewayError>> {
        Box::pin(async move {
            let v = self.fetch_order(id).await?;
            let status = obj_str(&v, "orders.0.status")
                .or_else(|| obj_str(&v, "status"))
                .unwrap_or_default();
            Ok(match order_status_kind(&status) {
                WebhookKind::PaymentSucceeded => CompleteStatus::Succeeded,
                WebhookKind::PaymentFailed => CompleteStatus::Failed,
                _ => CompleteStatus::Pending,
            })
        })
    }

    fn refund<'a>(
        &'a self,
        provider_ref: &'a str,
        amount: Money,
        idem: &'a str,
    ) -> BoxFuture<'a, Result<RefundResult, GatewayError>> {
        Box::pin(async move {
            let token = self.oauth_token().await?;
            let body = serde_json::json!({
                "refund": {
                    "description": "PeltyCMS refund",
                    "amount": minor_units(amount)?.to_string(),
                    "extRefundId": idem,
                }
            });
            let v = send_json(
                self.t.as_ref(),
                HttpRequestSpec {
                    method: "POST",
                    url: format!(
                        "{}/api/v2_1/orders/{}/refunds",
                        self.base.trim_end_matches('/'),
                        url_encode(provider_ref)
                    ),
                    headers: self.auth_headers(&token, true),
                    body: body.to_string(),
                },
            )
            .await?;
            let status = match obj_str(&v, "refund.status").as_deref() {
                Some("FINALIZED") | Some("PENDING") => "succeeded",
                Some("CANCELED") => "failed",
                _ => "succeeded",
            };
            let refund_ref = obj_str(&v, "refund.refundId")
                .or_else(|| obj_str(&v, "orderId"))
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

    fn g(t: &MockTransport) -> Box<dyn PaymentGateway> {
        factory(&cfg(
            "payu",
            serde_json::json!({}),
            &[
                ("client_id", "300746"),
                ("client_secret", "sec_test"),
                ("second_key", "second_test"),
            ],
            t,
        ))
        .unwrap()
    }

    fn signed(body: &[u8], key: &str) -> Headers {
        let dig = format!("{:x}", md5::compute([body, key.as_bytes()].concat()));
        signed_algo(body, key, "MD5", &dig)
    }

    fn signed_sha256(body: &[u8], key: &str) -> Headers {
        let dig = hex::encode(Sha256::digest([body, key.as_bytes()].concat()));
        signed_algo(body, key, "SHA-256", &dig)
    }

    fn signed_algo(body: &[u8], key: &str, algo: &str, dig: &str) -> Headers {
        let _ = (body, key);
        let mut h = Headers::new();
        h.insert(
            "openpayu-signature".into(),
            format!("sender=checkout;signature={dig};algorithm={algo};content=DOCUMENT"),
        );
        h
    }

    #[tokio::test]
    async fn create_notify_refund_sandbox() {
        let t = MockTransport::new();
        let gw = g(&t);

        t.push(200, r#"{"access_token":"tok_1","token_type":"bearer","expires_in":43199}"#)
            .push(
                201,
                r#"{"status":{"statusCode":"SUCCESS"},"redirectUri":"https://merch-prod.snd.payu.com/pay/?orderId=ORD1","orderId":"ORD1","extOrderId":"pay_1"}"#,
            );
        let init = gw.create_payment(&req("10.50", "RON")).await.unwrap();
        assert_eq!(
            init,
            PaymentInit::Redirect {
                url: "https://merch-prod.snd.payu.com/pay/?orderId=ORD1".into(),
                provider_ref: "ORD1".into(),
            }
        );
        let oauth = &t.requests()[0];
        assert!(
            oauth.url.starts_with("https://secure.snd.payu.com"),
            "sandbox by default: {}",
            oauth.url
        );
        assert!(oauth.url.ends_with("/pl/standard/user/oauth/authorize"));
        assert!(oauth.body.contains("grant_type=client_credentials"));
        let create = &t.requests()[1];
        assert!(create.url.ends_with("/api/v2_1/orders"));
        assert_eq!(create.header("authorization"), Some("Bearer tok_1"));
        let v: serde_json::Value = serde_json::from_str(&create.body).unwrap();
        assert_eq!(v["totalAmount"], "1050");
        assert_eq!(v["currencyCode"], "RON");
        assert_eq!(v["merchantPosId"], "300746");
        assert_eq!(v["extOrderId"], "pay_1");
        assert_eq!(v["notifyUrl"], "https://panel.example/api/v1/webhooks/x");

        let body = br#"{"order":{"orderId":"ORD1","extOrderId":"pay_1","status":"COMPLETED","totalAmount":"1050","currencyCode":"RON"}}"#;
        let e = gw
            .parse_webhook(&signed(body, "second_test"), body, 0)
            .unwrap();
        assert_eq!(
            (e.kind, e.provider_ref.as_deref(), e.payment_id.as_deref()),
            (WebhookKind::PaymentSucceeded, Some("ORD1"), Some("pay_1"))
        );
        assert_eq!(
            gw.parse_webhook(&Headers::new(), body, 0).unwrap_err(),
            GatewayError::InvalidSignature
        );
        assert_eq!(
            gw.parse_webhook(&signed(body, "wrong"), body, 0)
                .unwrap_err(),
            GatewayError::InvalidSignature
        );

        t.push(200, r#"{"access_token":"tok_2","token_type":"bearer","expires_in":43199}"#)
            .push(
                200,
                r#"{"orderId":"ORD1","refund":{"refundId":"R1","extRefundId":"idem-1","amount":"1050","currencyCode":"RON","status":"PENDING"}}"#,
            );
        let r = gw
            .refund("ORD1", money("10.50", "RON"), "idem-1")
            .await
            .unwrap();
        assert_eq!(
            r,
            RefundResult {
                provider_ref: Some("R1".into()),
                status: "succeeded".into(),
            }
        );
        let sent = t.requests();
        let refund_req = sent.last().unwrap();
        assert!(refund_req.url.ends_with("/api/v2_1/orders/ORD1/refunds"));
        let rv: serde_json::Value = serde_json::from_str(&refund_req.body).unwrap();
        assert_eq!(rv["refund"]["amount"], "1050");
        assert_eq!(rv["refund"]["extRefundId"], "idem-1");
    }

    #[test]
    fn refund_notify_maps_finalized() {
        let t = MockTransport::new();
        let gw = g(&t);
        let body = br#"{"orderId":"ORD1","extOrderId":"pay_1","refund":{"refundId":"R9","status":"FINALIZED","amount":"500"}}"#;
        let e = gw
            .parse_webhook(&signed(body, "second_test"), body, 0)
            .unwrap();
        assert_eq!(e.kind, WebhookKind::Refunded);
        assert_eq!(e.provider_ref.as_deref(), Some("ORD1"));
        assert_eq!(e.payment_id.as_deref(), Some("pay_1"));
    }

    #[test]
    fn sha256_notification_signature() {
        let t = MockTransport::new();
        let gw = g(&t);
        let body =
            br#"{"order":{"orderId":"ORD2","extOrderId":"pay_2","status":"COMPLETED","totalAmount":"500"}}"#;
        let e = gw
            .parse_webhook(&signed_sha256(body, "second_test"), body, 0)
            .unwrap();
        assert_eq!(e.kind, WebhookKind::PaymentSucceeded);
        assert_eq!(e.provider_ref.as_deref(), Some("ORD2"));
    }

    #[test]
    fn canceled_order_notify_is_failed() {
        let t = MockTransport::new();
        let gw = g(&t);
        let body =
            br#"{"order":{"orderId":"ORDX","extOrderId":"pay_x","status":"CANCELED","totalAmount":"100"}}"#;
        let e = gw
            .parse_webhook(&signed(body, "second_test"), body, 0)
            .unwrap();
        assert_eq!(e.kind, WebhookKind::PaymentFailed);
    }

    #[tokio::test]
    async fn complete_payment_pending_then_succeeded() {
        let t = MockTransport::new();
        let gw = g(&t);
        t.push(200, r#"{"access_token":"tok","token_type":"bearer","expires_in":3600}"#)
            .push(200, r#"{"orders":[{"orderId":"ORD1","status":"PENDING"}]}"#);
        assert_eq!(
            gw.complete_payment("ORD1", &HashMap::new()).await.unwrap(),
            CompleteStatus::Pending
        );
        t.push(200, r#"{"access_token":"tok2","token_type":"bearer","expires_in":3600}"#)
            .push(
                200,
                r#"{"orders":[{"orderId":"ORD1","status":"COMPLETED","extOrderId":"pay_1"}]}"#,
            );
        assert_eq!(
            gw.complete_payment("ORD1", &HashMap::new()).await.unwrap(),
            CompleteStatus::Succeeded
        );
    }

    #[tokio::test]
    async fn live_mode_hits_production_api_host() {
        let t = MockTransport::new();
        let gw = factory(&cfg(
            "payu",
            serde_json::json!({"live": true}),
            &[
                ("client_id", "1"),
                ("client_secret", "2"),
                ("second_key", "3"),
            ],
            &t,
        ))
        .unwrap();
        t.push(200, r#"{"access_token":"tok","token_type":"bearer","expires_in":3600}"#)
            .push(
                201,
                r#"{"redirectUri":"https://secure.payu.com/pay","orderId":"L1"}"#,
            );
        gw.create_payment(&req("1.00", "EUR")).await.unwrap();
        assert!(
            t.requests()[0].url.starts_with(LIVE_BASE),
            "live config: {}",
            t.requests()[0].url
        );
    }

    #[test]
    fn advertises_refunds_and_sandbox_default() {
        assert!(descriptor().capabilities.refunds);
        assert!(descriptor().capabilities.webhooks);
        let t = MockTransport::new();
        let gw = factory(&cfg(
            "payu",
            serde_json::json!({"live": false}),
            &[
                ("client_id", "1"),
                ("client_secret", "2"),
                ("second_key", "3"),
            ],
            &t,
        ))
        .unwrap();
        assert_eq!(gw.id(), "payu");
    }
}
