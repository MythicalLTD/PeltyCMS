//! Authorize.net Accept Hosted: getHostedPaymentPageRequest, signed webhook,
//! refund. Checkout stores our payment id as `provider_ref` and echoes it via
//! `refId` / `userFields`; payment webhooks carry the ANET transaction id so
//! the host can promote `provider_ref` for refunds (`refTransId`). Mock-tested
//! only — not verified against Authorize.net sandbox or live.
use pelty_core::money::Money;
use pelty_payments::http::{api_base, ct_eq, hmac_sha512, send_json, HttpRequestSpec};
use pelty_payments::*;
use serde_json::{json, Value};
use std::sync::Arc;

pub const API_LIVE: &str = "https://api.authorize.net/xml/v1/request.api";
pub const API_SANDBOX: &str = "https://apitest.authorize.net/xml/v1/request.api";
pub const PAY_LIVE: &str = "https://accept.authorize.net/payment/payment";
pub const PAY_SANDBOX: &str = "https://test.authorize.net/payment/payment";

pub struct AuthorizeNetGateway {
    login: String,
    key: String,
    signature_key: String,
    api: String,
    pay: String,
    t: Arc<dyn HttpTransport>,
}

const SETTINGS: &[SettingField] = &[
    SettingField::of("live", "bool"),
    SettingField::of("api_base", "url"),
];

pub fn descriptor() -> GatewayDescriptor {
    GatewayDescriptor {
        id: "authorizenet",
        name: "Authorize.net",
        capabilities: Capabilities {
            checkout: true,
            webhooks: true,
            refunds: true,
            recurring: false,
        },
        secrets: &["api_login_id", "transaction_key", "signature_key"],
        settings: SETTINGS,
        currencies: &["USD", "CAD", "GBP", "EUR", "AUD"],
    }
}

pub fn factory(cfg: &GatewayConfig) -> Result<Box<dyn PaymentGateway>, GatewayError> {
    let live = cfg.bool("live");
    let default_api = if live { API_LIVE } else { API_SANDBOX };
    Ok(Box::new(AuthorizeNetGateway {
        login: cfg.secret("api_login_id")?.into(),
        key: cfg.secret("transaction_key")?.into(),
        signature_key: cfg.secret("signature_key")?.into(),
        api: api_base(&cfg.config, default_api)?,
        pay: if live { PAY_LIVE } else { PAY_SANDBOX }.into(),
        t: cfg.transport.clone(),
    }))
}

impl AuthorizeNetGateway {
    fn auth(&self) -> Value {
        json!({ "name": self.login, "transactionKey": self.key })
    }
    fn post(&self, body: Value) -> HttpRequestSpec {
        HttpRequestSpec {
            method: "POST",
            url: self.api.clone(),
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: body.to_string(),
        }
    }

    /// `X-ANET-Signature: sha512=<hex(HMAC-SHA512(signature_key, body))>`.
    fn verify(&self, h: &Headers, body: &[u8]) -> Result<(), GatewayError> {
        let raw = header(h, "x-anet-signature").ok_or(GatewayError::InvalidSignature)?;
        let hex_sig = raw
            .strip_prefix("sha512=")
            .or_else(|| raw.strip_prefix("SHA512="))
            .unwrap_or(raw)
            .trim();
        let got = hex::decode(hex_sig).map_err(|_| GatewayError::InvalidSignature)?;
        let want = hmac_sha512(self.signature_key.as_bytes(), body);
        if ct_eq(&got, &want) {
            Ok(())
        } else {
            Err(GatewayError::InvalidSignature)
        }
    }
}

/// Our payment id when Authorize.net echoes it back (custom / refId / invoice).
fn payment_id_from(payload: &Value) -> Option<String> {
    const KEYS: &[&str] = &["pelty_payment_id", "payment_id", "peltyPaymentId"];
    // Prefer explicit custom/user fields (full UUID) over truncated refId.
    if let Some(arr) = payload
        .pointer("/userFields/userField")
        .or_else(|| payload.get("userFields"))
        .and_then(|v| v.as_array())
    {
        for item in arr {
            let name = item
                .get("name")
                .or_else(|| item.get("Name"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if KEYS.iter().any(|k| name.eq_ignore_ascii_case(k)) {
                if let Some(v) = item
                    .get("value")
                    .or_else(|| item.get("Value"))
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                {
                    return Some(v.into());
                }
            }
        }
    }
    if let Some(obj) = payload.get("userFields").and_then(|v| v.as_object()) {
        for k in KEYS {
            if let Some(v) = obj
                .get(*k)
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
            {
                return Some(v.into());
            }
        }
    }
    if let Some(obj) = payload.get("customFields").and_then(|v| v.as_object()) {
        for k in KEYS {
            if let Some(v) = obj
                .get(*k)
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
            {
                return Some(v.into());
            }
        }
    }
    for path in [
        "merchantReferenceId",
        "invoiceNumber",
        "order.invoiceNumber",
        "order.purchaseOrderNumber",
    ] {
        if let Some(s) = obj_str(payload, path).filter(|s| !s.is_empty()) {
            return Some(s);
        }
    }
    None
}

impl PaymentGateway for AuthorizeNetGateway {
    fn id(&self) -> &'static str {
        "authorizenet"
    }
    fn display_name(&self) -> &'static str {
        "Authorize.net"
    }
    fn capabilities(&self) -> Capabilities {
        descriptor().capabilities
    }

    fn create_payment<'a>(
        &'a self,
        req: &'a PaymentRequest,
    ) -> BoxFuture<'a, Result<PaymentInit, GatewayError>> {
        Box::pin(async move {
            let amount = decimal_str(req.amount)?;
            // refId (merchantReferenceId in webhooks) is capped at 20 chars.
            let ref_id: String = req.payment_id.chars().take(20).collect();
            let body = json!({
                "getHostedPaymentPageRequest": {
                    "merchantAuthentication": self.auth(),
                    "refId": ref_id,
                    "transactionRequest": {
                        "transactionType": "authCaptureTransaction",
                        "amount": amount,
                        "order": {
                            "invoiceNumber": req.reference.chars().take(20).collect::<String>(),
                            "description": req.description.chars().take(255).collect::<String>(),
                        },
                        "customer": { "email": req.customer_email },
                        "userFields": {
                            "userField": [
                                { "name": "pelty_payment_id", "value": req.payment_id },
                            ]
                        }
                    },
                    "hostedPaymentSettings": {
                        "setting": [
                            { "settingName": "hostedPaymentReturnOptions",
                              "settingValue": format!(
                                "{{\"showReceipt\": false,\"url\":\"{}\",\"cancelUrl\":\"{}\"}}",
                                req.success_url, req.cancel_url
                              ) },
                            { "settingName": "hostedPaymentButtonOptions",
                              "settingValue": "{\"text\":\"Pay\"}" },
                        ]
                    }
                }
            });
            let resp = send_json(self.t.as_ref(), self.post(body)).await?;
            let token = resp
                .pointer("/token")
                .or_else(|| resp.pointer("/getHostedPaymentPageResponse/token"))
                .and_then(|t| t.as_str())
                .ok_or_else(|| {
                    GatewayError::Provider(
                        resp.pointer("/messages/message/0/text")
                            .and_then(|t| t.as_str())
                            .unwrap_or("Authorize.net did not return a token")
                            .into(),
                    )
                })?;
            // Merchant payment id until the webhook promotes to ANET transId.
            Ok(PaymentInit::Redirect {
                url: format!("{}?token={}", self.pay, token),
                provider_ref: req.payment_id.clone(),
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
        let v: Value = serde_json::from_slice(body).map_err(|_| GatewayError::MalformedPayload)?;
        let event = v["eventType"].as_str().unwrap_or("unknown").to_string();
        let payload = &v["payload"];
        let trans_id = payload["id"].as_str().map(str::to_string);
        let event_id = v["notificationId"]
            .as_str()
            .map(str::to_string)
            .or_else(|| trans_id.clone())
            .unwrap_or_else(|| event.clone());
        let kind = match event.as_str() {
            "net.authorize.payment.authcapture.created"
            | "net.authorize.payment.capture.created"
            | "net.authorize.payment.fraud.approved" => WebhookKind::PaymentSucceeded,
            "net.authorize.payment.authcapture.declined"
            | "net.authorize.payment.fraud.declined" => WebhookKind::PaymentFailed,
            "net.authorize.payment.void.created" | "net.authorize.payment.refund.created" => {
                WebhookKind::Refunded
            }
            _ => WebhookKind::Ignored,
        };
        // Capture/auth: provider_ref = ANET trans id (host promotes).
        // Refund/void: prefer originalReference when present; else trans id
        // with payment_id so the host can still resolve the row.
        let original = obj_str(payload, "originalReference")
            .or_else(|| obj_str(payload, "refTransId"))
            .or_else(|| obj_str(payload, "originalTransId"));
        let provider_ref = match kind {
            WebhookKind::Refunded => original.or_else(|| trans_id.clone()),
            _ => trans_id.clone(),
        };
        let mut e = WebhookEvent::new(event_id, event, kind, provider_ref);
        e.payment_id = payment_id_from(payload);
        Ok(e)
    }

    fn refund<'a>(
        &'a self,
        provider_ref: &'a str,
        amount: Money,
        _: &'a str,
    ) -> BoxFuture<'a, Result<RefundResult, GatewayError>> {
        Box::pin(async move {
            let body = json!({
                "createTransactionRequest": {
                    "merchantAuthentication": self.auth(),
                    "transactionRequest": {
                        "transactionType": "refundTransaction",
                        "amount": decimal_str(amount)?,
                        "refTransId": provider_ref,
                    }
                }
            });
            let resp = send_json(self.t.as_ref(), self.post(body)).await?;
            let id = resp
                .pointer("/transactionResponse/transId")
                .and_then(|t| t.as_str())
                .unwrap_or(provider_ref);
            Ok(RefundResult {
                provider_ref: Some(id.into()),
                status: "refunded".into(),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pelty_payments::test_util::*;

    const SIG_KEY: &str = "anet-test-signature-key";

    fn gw(t: &MockTransport) -> Box<dyn PaymentGateway> {
        factory(&cfg(
            "authorizenet",
            serde_json::json!({"live": false}),
            &[
                ("api_login_id", "login"),
                ("transaction_key", "key"),
                ("signature_key", SIG_KEY),
            ],
            t,
        ))
        .unwrap()
    }

    fn signed(body: &[u8]) -> Headers {
        let mac = hmac_sha512(SIG_KEY.as_bytes(), body);
        hdrs(&[("x-anet-signature", &format!("sha512={}", hex::encode(mac)))])
    }

    #[tokio::test]
    async fn hosted_page_redirect_stores_payment_id() {
        let t = MockTransport::new();
        t.push(200, r#"{"token":"tok-abc"}"#);
        let g = gw(&t);
        match g.create_payment(&req("19.99", "USD")).await.unwrap() {
            PaymentInit::Redirect { url, provider_ref } => {
                assert!(url.contains("token=tok-abc"));
                assert!(url.starts_with(PAY_SANDBOX));
                assert_eq!(provider_ref, "pay_1");
            }
            other => panic!("{other:?}"),
        }
        let body: Value = serde_json::from_str(&t.requests()[0].body).unwrap();
        let page = &body["getHostedPaymentPageRequest"];
        assert_eq!(page["refId"], "pay_1");
        assert_eq!(
            page["transactionRequest"]["userFields"]["userField"][0]["value"],
            "pay_1"
        );
    }

    #[test]
    fn webhook_accepts_valid_signature_and_promotes() {
        let t = MockTransport::new();
        let g = gw(&t);
        let body = r#"{"notificationId":"n1","eventType":"net.authorize.payment.authcapture.created","payload":{"id":"60033434731","merchantReferenceId":"pay_1","invoiceNumber":"INV-7","authAmount":19.99}}"#;
        let e = g
            .parse_webhook(&signed(body.as_bytes()), body.as_bytes(), 0)
            .unwrap();
        assert_eq!(
            (e.kind, e.provider_ref.as_deref(), e.payment_id.as_deref()),
            (
                WebhookKind::PaymentSucceeded,
                Some("60033434731"),
                Some("pay_1")
            )
        );
    }

    #[test]
    fn webhook_payment_id_from_user_fields() {
        let t = MockTransport::new();
        let g = gw(&t);
        let body = r#"{"notificationId":"n2","eventType":"net.authorize.payment.capture.created","payload":{"id":"TX-9","userFields":{"userField":[{"name":"pelty_payment_id","value":"pay_uuid"}]}}}"#;
        let e = g
            .parse_webhook(&signed(body.as_bytes()), body.as_bytes(), 0)
            .unwrap();
        assert_eq!(e.payment_id.as_deref(), Some("pay_uuid"));
        assert_eq!(e.provider_ref.as_deref(), Some("TX-9"));
    }

    #[test]
    fn webhook_rejects_bad_signature() {
        let t = MockTransport::new();
        let g = gw(&t);
        let body = r#"{"eventType":"net.authorize.payment.authcapture.created","payload":{"id":"1","merchantReferenceId":"pay_1"}}"#;
        assert_eq!(
            g.parse_webhook(&signed(b"tampered"), body.as_bytes(), 0)
                .unwrap_err(),
            GatewayError::InvalidSignature
        );
        assert_eq!(
            g.parse_webhook(&Headers::new(), body.as_bytes(), 0)
                .unwrap_err(),
            GatewayError::InvalidSignature
        );
        let mut bad = signed(body.as_bytes());
        bad.insert(
            "x-anet-signature".into(),
            "sha512=00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000".into(),
        );
        assert_eq!(
            g.parse_webhook(&bad, body.as_bytes(), 0).unwrap_err(),
            GatewayError::InvalidSignature
        );
    }

    #[test]
    fn refund_webhook_uses_original_reference() {
        let t = MockTransport::new();
        let g = gw(&t);
        let body = r#"{"notificationId":"n3","eventType":"net.authorize.payment.refund.created","payload":{"id":"RF-1","refTransId":"60033434731","merchantReferenceId":"pay_1"}}"#;
        let e = g
            .parse_webhook(&signed(body.as_bytes()), body.as_bytes(), 0)
            .unwrap();
        assert_eq!(
            (e.kind, e.provider_ref.as_deref(), e.payment_id.as_deref()),
            (WebhookKind::Refunded, Some("60033434731"), Some("pay_1"))
        );
    }

    #[tokio::test]
    async fn refund_posts_ref_trans_id() {
        let t = MockTransport::new();
        let g = gw(&t);
        t.push(
            200,
            r#"{"transactionResponse":{"transId":"RF-9","responseCode":"1"}}"#,
        );
        let r = g
            .refund("60033434731", money("5.00", "USD"), "rk")
            .await
            .unwrap();
        assert_eq!(
            r,
            RefundResult {
                provider_ref: Some("RF-9".into()),
                status: "refunded".into()
            }
        );
        let v: Value = serde_json::from_str(&t.requests()[0].body).unwrap();
        assert_eq!(
            v["createTransactionRequest"]["transactionRequest"]["refTransId"],
            "60033434731"
        );
    }

    #[test]
    fn advertises_refunds() {
        assert!(descriptor().capabilities.refunds);
    }
}
