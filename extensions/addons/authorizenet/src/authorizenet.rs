//! Authorize.net Accept Hosted + CIM stubs (WHMCS-parity shaped):
//! getHostedPaymentPageRequest, signed webhook, refund, `save_method`
//! (createCustomerProfile from Accept.js opaque data) and `charge_saved`
//! (profile authCapture). Checkout stores our payment id as `provider_ref`
//! and echoes it via `refId` / `userFields`; payment webhooks carry the ANET
//! transaction id so the host can promote `provider_ref` for refunds
//! (`refTransId`). Saved methods store `customerProfileId|paymentProfileId`.
//! Mock-tested only — not verified against Authorize.net sandbox or live.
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
    live: bool,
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
            recurring: true,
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
        live,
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

    /// CIM: Accept.js opaqueData → customer + payment profile.
    fn create_profile_body(
        &self,
        email: &str,
        idem: &str,
        token: &str,
    ) -> Result<Value, GatewayError> {
        let (descriptor, value) = opaque_parts(token)?;
        let mid: String = idem
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .take(20)
            .collect();
        Ok(json!({
            "createCustomerProfileRequest": {
                "merchantAuthentication": self.auth(),
                "profile": {
                    "merchantCustomerId": if mid.is_empty() { "pelty".into() } else { mid },
                    "email": email,
                    "paymentProfiles": {
                        "customerType": "individual",
                        "payment": {
                            "opaqueData": {
                                "dataDescriptor": descriptor,
                                "dataValue": value,
                            }
                        }
                    }
                },
                "validationMode": if self.live { "liveMode" } else { "testMode" }
            }
        }))
    }

    fn get_payment_profile_body(&self, customer: &str, payment: &str) -> Value {
        json!({
            "getCustomerPaymentProfileRequest": {
                "merchantAuthentication": self.auth(),
                "customerProfileId": customer,
                "customerPaymentProfileId": payment,
            }
        })
    }

    /// Off-session charge against a stored CIM payment profile.
    fn charge_profile_body(
        &self,
        customer: &str,
        payment: &str,
        req: &PaymentRequest,
    ) -> Result<Value, GatewayError> {
        let amount = decimal_str(req.amount)?;
        let ref_id: String = req.payment_id.chars().take(20).collect();
        Ok(json!({
            "createTransactionRequest": {
                "merchantAuthentication": self.auth(),
                "refId": ref_id,
                "transactionRequest": {
                    "transactionType": "authCaptureTransaction",
                    "amount": amount,
                    "profile": {
                        "customerProfileId": customer,
                        "paymentProfile": { "paymentProfileId": payment }
                    },
                    "order": {
                        "invoiceNumber": req.reference.chars().take(20).collect::<String>(),
                        "description": req.description.chars().take(255).collect::<String>(),
                    },
                    "userFields": {
                        "userField": [
                            { "name": "pelty_payment_id", "value": req.payment_id },
                        ]
                    }
                }
            }
        }))
    }
}

/// Accept.js opaque token: `COMMON.…|dataValue`, or a bare dataValue.
fn opaque_parts(token: &str) -> Result<(String, String), GatewayError> {
    let token = token.trim();
    if token.is_empty() || token.len() > 8192 {
        return Err(GatewayError::Config("invalid opaque token".into()));
    }
    if let Some((desc, val)) = token.split_once('|') {
        if desc.starts_with("COMMON.") && !val.is_empty() {
            return Ok((desc.into(), val.into()));
        }
    }
    Ok(("COMMON.ACCEPT.INAPP.PAYMENT".into(), token.into()))
}

/// Saved method token: `customerProfileId|customerPaymentProfileId`.
fn profile_parts(token: &str) -> Result<(&str, &str), GatewayError> {
    let (c, p) = token
        .split_once('|')
        .ok_or_else(|| GatewayError::Config("invalid saved token".into()))?;
    let ok = |s: &str| !s.is_empty() && s.len() <= 32 && s.chars().all(|c| c.is_ascii_digit());
    if ok(c) && ok(p) {
        Ok((c, p))
    } else {
        Err(GatewayError::Config("invalid saved token".into()))
    }
}

/// Prefer wrapped `*Response` objects when Authorize.net nests them.
fn anet_body<'a>(v: &'a Value, wrap: &str) -> &'a Value {
    v.get(wrap).unwrap_or(v)
}

fn anet_error(v: &Value) -> Option<String> {
    let code = v
        .pointer("/messages/resultCode")
        .and_then(|c| c.as_str())
        .unwrap_or("Ok");
    if code.eq_ignore_ascii_case("Ok") {
        return None;
    }
    Some(
        v.pointer("/messages/message/0/text")
            .and_then(|t| t.as_str())
            .or_else(|| {
                v.pointer("/messages/message/0/code")
                    .and_then(|t| t.as_str())
            })
            .unwrap_or("Authorize.net error")
            .into(),
    )
}

fn first_payment_profile_id(v: &Value) -> Option<String> {
    if let Some(s) = obj_str(v, "customerPaymentProfileIdList.0") {
        return Some(s);
    }
    v.get("customerPaymentProfileIdList")
        .and_then(|a| a.as_array())
        .and_then(|a| a.first())
        .and_then(|x| match x {
            Value::String(s) => Some(s.clone()),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        })
}

fn card_from_payment_profile(v: &Value) -> (String, String, u8, u16) {
    let card = v
        .pointer("/paymentProfile/payment/creditCard")
        .or_else(|| v.pointer("/payment/creditCard"))
        .cloned()
        .unwrap_or(Value::Null);
    let brand = card
        .get("cardType")
        .and_then(|t| t.as_str())
        .unwrap_or("card")
        .chars()
        .take(30)
        .collect::<String>()
        .to_ascii_lowercase();
    let last4: String = card
        .get("cardNumber")
        .and_then(|n| n.as_str())
        .unwrap_or("")
        .chars()
        .filter(|c| c.is_ascii_digit())
        .rev()
        .take(4)
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    let exp = card
        .get("expirationDate")
        .and_then(|e| e.as_str())
        .unwrap_or("");
    let (exp_year, exp_month) = parse_exp(exp);
    (brand, last4, exp_month, exp_year)
}

fn parse_exp(s: &str) -> (u16, u8) {
    // YYYY-MM or MM/YYYY or MMYY
    if let Some((y, m)) = s.split_once('-') {
        let year = y.parse().unwrap_or(0);
        let month = m.parse().unwrap_or(1);
        return (year, month.clamp(1, 12));
    }
    if let Some((m, y)) = s.split_once('/') {
        let month = m.parse().unwrap_or(1);
        let year = y.parse::<u16>().unwrap_or(0);
        let year = if year < 100 { 2000 + year } else { year };
        return (year, month.clamp(1, 12));
    }
    (0, 1)
}

fn decline_reason(tr: &Value) -> String {
    tr.pointer("/transactionResponse/errors/0/errorText")
        .and_then(|t| t.as_str())
        .or_else(|| {
            tr.pointer("/transactionResponse/messages/0/description")
                .and_then(|t| t.as_str())
        })
        .or_else(|| {
            tr.pointer("/messages/message/0/text")
                .and_then(|t| t.as_str())
        })
        .unwrap_or("declined")
        .chars()
        .take(120)
        .collect()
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

    fn save_method<'a>(
        &'a self,
        token: &'a str,
        email: &'a str,
        idem: &'a str,
    ) -> BoxFuture<'a, Result<SavedMethod, GatewayError>> {
        Box::pin(async move {
            let body = self.create_profile_body(email, idem, token)?;
            let resp = send_json(self.t.as_ref(), self.post(body)).await?;
            let created = anet_body(&resp, "createCustomerProfileResponse");
            if let Some(err) = anet_error(created) {
                return Err(GatewayError::Provider(err));
            }
            let customer = obj_str(created, "customerProfileId").ok_or_else(|| {
                GatewayError::Provider("Authorize.net did not return a customer profile id".into())
            })?;
            let payment = first_payment_profile_id(created).ok_or_else(|| {
                GatewayError::Provider("Authorize.net did not return a payment profile id".into())
            })?;
            let (brand, last4, exp_month, exp_year) = match send_json(
                self.t.as_ref(),
                self.post(self.get_payment_profile_body(&customer, &payment)),
            )
            .await
            {
                Ok(raw) => {
                    let got = anet_body(&raw, "getCustomerPaymentProfileResponse");
                    if anet_error(got).is_some() {
                        ("card".into(), String::new(), 1, 0)
                    } else {
                        card_from_payment_profile(got)
                    }
                }
                Err(_) => ("card".into(), String::new(), 1, 0),
            };
            Ok(SavedMethod {
                token: format!("{customer}|{payment}"),
                brand,
                last4,
                exp_month,
                exp_year,
            })
        })
    }

    fn charge_saved<'a>(
        &'a self,
        token: &'a str,
        req: &'a PaymentRequest,
    ) -> BoxFuture<'a, Result<ChargeOutcome, GatewayError>> {
        Box::pin(async move {
            let (customer, payment) = profile_parts(token)?;
            let body = self.charge_profile_body(customer, payment, req)?;
            let resp = send_json(self.t.as_ref(), self.post(body)).await?;
            let tr = anet_body(&resp, "createTransactionResponse");
            if let Some(err) = anet_error(tr) {
                // Soft declines still carry responseCode "2" under Ok; hard
                // envelope errors (bad profile id, …) surface as Provider.
                let code = tr
                    .pointer("/transactionResponse/responseCode")
                    .and_then(|c| c.as_str())
                    .unwrap_or("");
                if code == "2" {
                    return Ok(ChargeOutcome::Declined {
                        reason: decline_reason(tr),
                    });
                }
                return Err(GatewayError::Provider(err));
            }
            let code = tr
                .pointer("/transactionResponse/responseCode")
                .and_then(|c| c.as_str())
                .unwrap_or("");
            let id = tr
                .pointer("/transactionResponse/transId")
                .and_then(|t| t.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("")
                .to_string();
            Ok(match code {
                "1" if !id.is_empty() => ChargeOutcome::Succeeded { provider_ref: id },
                "4" if !id.is_empty() => ChargeOutcome::Pending { provider_ref: id },
                "2" => ChargeOutcome::Declined {
                    reason: decline_reason(tr),
                },
                _ => ChargeOutcome::Declined {
                    reason: decline_reason(tr),
                },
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
    fn advertises_refunds_and_recurring() {
        let c = descriptor().capabilities;
        assert!(c.refunds && c.recurring);
    }

    #[tokio::test]
    async fn save_method_creates_cim_profile() {
        let t = MockTransport::new();
        t.push(
            200,
            r#"{"customerProfileId":"9001","customerPaymentProfileIdList":["7002"],"messages":{"resultCode":"Ok"}}"#,
        )
        .push(
            200,
            r#"{"paymentProfile":{"payment":{"creditCard":{"cardNumber":"XXXX4242","expirationDate":"2030-12","cardType":"Visa"}}},"messages":{"resultCode":"Ok"}}"#,
        );
        let g = gw(&t);
        let m = g
            .save_method(
                "COMMON.ACCEPT.INAPP.PAYMENT|opaque-nonce-1",
                "a@example.test",
                "pm:cus:opaque-nonce-1",
            )
            .await
            .unwrap();
        assert_eq!(
            (
                m.token.as_str(),
                m.brand.as_str(),
                m.last4.as_str(),
                m.exp_month,
                m.exp_year
            ),
            ("9001|7002", "visa", "4242", 12, 2030)
        );
        let reqs = t.requests();
        assert_eq!(reqs.len(), 2);
        let create: Value = serde_json::from_str(&reqs[0].body).unwrap();
        let profile = &create["createCustomerProfileRequest"]["profile"];
        assert_eq!(profile["email"], "a@example.test");
        assert_eq!(
            profile["paymentProfiles"]["payment"]["opaqueData"]["dataValue"],
            "opaque-nonce-1"
        );
        let get: Value = serde_json::from_str(&reqs[1].body).unwrap();
        assert_eq!(
            get["getCustomerPaymentProfileRequest"]["customerProfileId"],
            "9001"
        );
        assert_eq!(
            get["getCustomerPaymentProfileRequest"]["customerPaymentProfileId"],
            "7002"
        );
        assert_eq!(
            create["createCustomerProfileRequest"]["validationMode"],
            "testMode"
        );
    }

    #[tokio::test]
    async fn save_method_bare_opaque_and_provider_error() {
        let t = MockTransport::new();
        t.push(
            200,
            r#"{"messages":{"resultCode":"Error","message":[{"code":"E00027","text":"bad opaque data"}]}}"#,
        );
        let g = gw(&t);
        assert_eq!(
            g.save_method("eyJhbGciOi.opaque", "a@x", "k")
                .await
                .unwrap_err(),
            GatewayError::Provider("bad opaque data".into())
        );
        let body: Value = serde_json::from_str(&t.requests()[0].body).unwrap();
        assert_eq!(
            body["createCustomerProfileRequest"]["profile"]["paymentProfiles"]["payment"]
                ["opaqueData"]["dataDescriptor"],
            "COMMON.ACCEPT.INAPP.PAYMENT"
        );
        assert_eq!(
            body["createCustomerProfileRequest"]["profile"]["paymentProfiles"]["payment"]
                ["opaqueData"]["dataValue"],
            "eyJhbGciOi.opaque"
        );
    }

    #[tokio::test]
    async fn charge_saved_profile_auth_capture() {
        let t = MockTransport::new();
        t.push(
            200,
            r#"{"transactionResponse":{"responseCode":"1","transId":"TX-CIM-1"},"messages":{"resultCode":"Ok"}}"#,
        );
        let g = gw(&t);
        assert_eq!(
            g.charge_saved("9001|7002", &req("19.99", "USD"))
                .await
                .unwrap(),
            ChargeOutcome::Succeeded {
                provider_ref: "TX-CIM-1".into()
            }
        );
        let v: Value = serde_json::from_str(&t.requests()[0].body).unwrap();
        let tr = &v["createTransactionRequest"]["transactionRequest"];
        assert_eq!(tr["transactionType"], "authCaptureTransaction");
        assert_eq!(tr["amount"], "19.99");
        assert_eq!(tr["profile"]["customerProfileId"], "9001");
        assert_eq!(tr["profile"]["paymentProfile"]["paymentProfileId"], "7002");
        assert_eq!(tr["userFields"]["userField"][0]["value"], "pay_1");
    }

    #[tokio::test]
    async fn charge_saved_decline_and_pending() {
        let t = MockTransport::new();
        let g = gw(&t);
        t.push(
            200,
            r#"{"transactionResponse":{"responseCode":"2","transId":"0","errors":[{"errorText":"The credit card has expired"}]},"messages":{"resultCode":"Ok"}}"#,
        );
        assert_eq!(
            g.charge_saved("9001|7002", &req("5.00", "USD"))
                .await
                .unwrap(),
            ChargeOutcome::Declined {
                reason: "The credit card has expired".into()
            }
        );
        t.push(
            200,
            r#"{"transactionResponse":{"responseCode":"4","transId":"TX-HOLD"},"messages":{"resultCode":"Ok"}}"#,
        );
        assert_eq!(
            g.charge_saved("9001|7002", &req("5.00", "USD"))
                .await
                .unwrap(),
            ChargeOutcome::Pending {
                provider_ref: "TX-HOLD".into()
            }
        );
        assert!(g
            .charge_saved("not-a-profile", &req("5.00", "USD"))
            .await
            .is_err());
        assert!(g
            .charge_saved("abc|def", &req("5.00", "USD"))
            .await
            .is_err());
    }

    #[test]
    fn opaque_and_profile_token_helpers() {
        assert_eq!(
            opaque_parts("COMMON.ACCEPT.INAPP.PAYMENT|nonce").unwrap(),
            ("COMMON.ACCEPT.INAPP.PAYMENT".into(), "nonce".into())
        );
        assert_eq!(
            opaque_parts("bare-nonce").unwrap().0,
            "COMMON.ACCEPT.INAPP.PAYMENT"
        );
        assert!(opaque_parts("").is_err());
        assert_eq!(profile_parts("12|34").unwrap(), ("12", "34"));
        assert!(profile_parts("12").is_err());
        assert!(profile_parts("a|b").is_err());
    }
}
