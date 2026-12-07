//! Braintree GraphQL gateway stub: hosted PayPal one-time redirect checkout
//! (`createPayPalOneTimePayment` → `approvalUrl`), return-time tokenize +
//! charge, form-urlencoded webhooks (`bt_signature` / `bt_payload` verified
//! with HMAC-SHA1), and `refundTransaction`. Sandbox by default. Mock-tested
//! only — not verified against Braintree sandbox or live.
use base64::Engine;
use pelty_payments::http::{api_base, ct_eq, form_decode, send_json};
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

pub const LIVE_BASE: &str = "https://payments.braintree-api.com/graphql";
pub const SANDBOX_BASE: &str = "https://payments.sandbox.braintree-api.com/graphql";
pub const BRAINTREE_VERSION: &str = "2019-01-01";

pub struct BraintreeGateway {
    public_key: String,
    private_key: String,
    merchant_id: String,
    base: String,
    t: Arc<dyn HttpTransport>,
}

const SETTINGS: &[SettingField] = &[
    SettingField::of("live", "bool"),
    SettingField::of("api_base", "url"),
];

pub fn descriptor() -> GatewayDescriptor {
    GatewayDescriptor {
        id: "braintree",
        name: "Braintree",
        capabilities: Capabilities {
            checkout: true,
            webhooks: true,
            refunds: true,
            recurring: false,
        },
        secrets: &["public_key", "private_key", "merchant_id"],
        settings: SETTINGS,
        currencies: &[],
    }
}

pub fn factory(cfg: &GatewayConfig) -> Result<Box<dyn PaymentGateway>, GatewayError> {
    let default = if cfg.bool("live") {
        LIVE_BASE
    } else {
        SANDBOX_BASE
    };
    Ok(Box::new(BraintreeGateway {
        public_key: cfg.secret("public_key")?.into(),
        private_key: cfg.secret("private_key")?.into(),
        merchant_id: cfg.secret("merchant_id")?.into(),
        base: api_base(&cfg.config, default)?,
        t: cfg.transport.clone(),
    }))
}

fn hmac_sha1(key: &[u8], msg: &[u8]) -> Vec<u8> {
    use hmac::{digest::KeyInit, Hmac, Mac};
    let mut m = match Hmac::<sha1::Sha1>::new_from_slice(key) {
        Ok(m) => m,
        Err(_) => return Vec::new(),
    };
    m.update(msg);
    m.finalize().into_bytes().to_vec()
}

fn xml_tag<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&close)? + start;
    Some(xml[start..end].trim())
}

impl BraintreeGateway {
    fn auth_header(&self) -> String {
        let basic = base64::engine::general_purpose::STANDARD
            .encode(format!("{}:{}", self.public_key, self.private_key));
        format!("Basic {basic}")
    }

    fn gql(&self, query: &str, variables: serde_json::Value) -> HttpRequestSpec {
        HttpRequestSpec {
            method: "POST",
            url: self.base.clone(),
            headers: vec![
                ("Authorization".into(), self.auth_header()),
                ("Content-Type".into(), "application/json".into()),
                ("Braintree-Version".into(), BRAINTREE_VERSION.into()),
            ],
            body: serde_json::json!({ "query": query, "variables": variables }).to_string(),
        }
    }

    /// `bt_signature` = `public_key|hex(HMAC-SHA1(private_key, bt_payload))`
    /// (also accept payload + trailing newline, per Braintree SDKs).
    pub fn verify(&self, signature: &str, payload: &str) -> Result<(), GatewayError> {
        let matching = signature
            .split('&')
            .filter_map(|pair| pair.split_once('|'))
            .find(|(pk, _)| *pk == self.public_key)
            .map(|(_, sig)| sig.trim())
            .ok_or(GatewayError::InvalidSignature)?;
        let got = hex::decode(matching).map_err(|_| GatewayError::InvalidSignature)?;
        let a = hmac_sha1(self.private_key.as_bytes(), payload.as_bytes());
        let mut with_nl = payload.as_bytes().to_vec();
        with_nl.push(b'\n');
        let b = hmac_sha1(self.private_key.as_bytes(), &with_nl);
        if ct_eq(&got, &a) || ct_eq(&got, &b) {
            Ok(())
        } else {
            Err(GatewayError::InvalidSignature)
        }
    }
}

impl PaymentGateway for BraintreeGateway {
    fn id(&self) -> &'static str {
        "braintree"
    }
    fn display_name(&self) -> &'static str {
        "Braintree"
    }
    fn capabilities(&self) -> Capabilities {
        descriptor().capabilities
    }
    fn create_payment<'a>(
        &'a self,
        r: &'a PaymentRequest,
    ) -> BoxFuture<'a, Result<PaymentInit, GatewayError>> {
        Box::pin(async move {
            // Full-page redirect checkout (PayPal via Braintree GraphQL).
            let query = r#"mutation ($input: CreatePayPalOneTimePaymentInput!) {
              createPayPalOneTimePayment(input: $input) {
                approvalUrl
                paymentId
              }
            }"#;
            let variables = serde_json::json!({
                "input": {
                    "merchantAccountId": self.merchant_id,
                    "amount": {
                        "value": decimal_str(r.amount)?,
                        "currencyCode": r.amount.currency.as_str(),
                    },
                    "returnUrl": r.success_url,
                    "cancelUrl": r.cancel_url,
                    "intent": "SALE",
                    "payerEmail": r.customer_email,
                    "lineItems": [{
                        "name": r.reference,
                        "quantity": 1,
                        "unitAmount": decimal_str(r.amount)?,
                        "type": "DEBIT",
                        "description": r.description,
                    }],
                    "clientMutationId": r.payment_id,
                }
            });
            let v = send_json(self.t.as_ref(), self.gql(query, variables)).await?;
            let node = &v["data"]["createPayPalOneTimePayment"];
            match (node["paymentId"].as_str(), node["approvalUrl"].as_str()) {
                (Some(id), Some(url)) => Ok(PaymentInit::Redirect {
                    url: url.into(),
                    provider_ref: id.into(),
                }),
                _ => Err(GatewayError::Provider(
                    "missing paymentId/approvalUrl".into(),
                )),
            }
        })
    }
    fn complete_payment<'a>(
        &'a self,
        provider_ref: &'a str,
        query: &'a HashMap<String, String>,
    ) -> BoxFuture<'a, Result<CompleteStatus, GatewayError>> {
        Box::pin(async move {
            let payer_id = query
                .get("PayerID")
                .or_else(|| query.get("payerId"))
                .or_else(|| query.get("payer_id"))
                .ok_or_else(|| GatewayError::Provider("missing payer id".into()))?;
            let payment_id = query
                .get("paymentId")
                .or_else(|| query.get("token"))
                .map(String::as_str)
                .unwrap_or(provider_ref);

            let tokenize = r#"mutation ($input: TokenizePayPalOneTimePaymentInput!) {
              tokenizePayPalOneTimePayment(input: $input) {
                paymentMethod { id }
              }
            }"#;
            let tok = send_json(
                self.t.as_ref(),
                self.gql(
                    tokenize,
                    serde_json::json!({
                        "input": {
                            "merchantAccountId": self.merchant_id,
                            "paypalOneTimePayment": {
                                "payerId": payer_id,
                                "paymentId": payment_id,
                            }
                        }
                    }),
                ),
            )
            .await?;
            let pm = tok["data"]["tokenizePayPalOneTimePayment"]["paymentMethod"]["id"]
                .as_str()
                .ok_or_else(|| GatewayError::Provider("missing payment method id".into()))?
                .to_string();

            let charge = r#"mutation ($input: ChargePaymentMethodInput!) {
              chargePaymentMethod(input: $input) {
                transaction { id status }
              }
            }"#;
            // Amount is not re-sent here; Braintree ties the charge to the
            // tokenized one-time payment. Tests script the GraphQL response.
            let charged = send_json(
                self.t.as_ref(),
                self.gql(
                    charge,
                    serde_json::json!({
                        "input": {
                            "paymentMethodId": pm,
                            "transaction": {
                                "merchantAccountId": self.merchant_id,
                                "orderId": provider_ref,
                            }
                        }
                    }),
                ),
            )
            .await?;
            let status = charged["data"]["chargePaymentMethod"]["transaction"]["status"]
                .as_str()
                .unwrap_or_default();
            Ok(match status {
                "SUBMITTED_FOR_SETTLEMENT" | "SETTLING" | "SETTLED" | "SETTLEMENT_PENDING" => {
                    CompleteStatus::Succeeded
                }
                "FAILED" | "GATEWAY_REJECTED" | "PROCESSOR_DECLINED" | "VOIDED" => {
                    CompleteStatus::Failed
                }
                _ => CompleteStatus::Pending,
            })
        })
    }
    fn parse_webhook(
        &self,
        _h: &Headers,
        body: &[u8],
        _now: i64,
    ) -> Result<WebhookEvent, GatewayError> {
        let form = form_decode(body);
        let signature = form
            .iter()
            .find(|(k, _)| k == "bt_signature")
            .map(|(_, v)| v.as_str())
            .ok_or(GatewayError::InvalidSignature)?;
        let payload = form
            .iter()
            .find(|(k, _)| k == "bt_payload")
            .map(|(_, v)| v.as_str())
            .ok_or(GatewayError::MalformedPayload)?;
        self.verify(signature, payload)?;
        let xml = String::from_utf8(
            base64::engine::general_purpose::STANDARD
                .decode(payload.trim())
                .map_err(|_| GatewayError::MalformedPayload)?,
        )
        .map_err(|_| GatewayError::MalformedPayload)?;
        let kind_s = xml_tag(&xml, "kind").ok_or(GatewayError::MalformedPayload)?;
        let txn_id = xml_tag(&xml, "id").map(str::to_string);
        let (kind, r) = match kind_s {
            "transaction_settled"
            | "transaction_settlement_declined"
            | "check_transaction_settled" => {
                if kind_s.ends_with("declined") {
                    (WebhookKind::PaymentFailed, txn_id)
                } else {
                    (WebhookKind::PaymentSucceeded, txn_id)
                }
            }
            "transaction_went_to_settling" | "transaction_disbursed" => {
                (WebhookKind::PaymentSucceeded, txn_id)
            }
            "dispute_opened" | "dispute_lost" => (WebhookKind::Disputed, txn_id),
            // Refunds surface as credit transactions / disbursements in some
            // accounts; treat explicit refund-ish kinds as Refunded.
            k if k.contains("refund") => (WebhookKind::Refunded, txn_id),
            _ => (WebhookKind::Ignored, txn_id),
        };
        let event_id = format!("{}:{}", r.as_deref().unwrap_or("unknown"), kind_s);
        Ok(WebhookEvent::new(event_id, kind_s, kind, r))
    }
    fn refund<'a>(
        &'a self,
        txn: &'a str,
        amount: Money,
        idem: &'a str,
    ) -> BoxFuture<'a, Result<RefundResult, GatewayError>> {
        Box::pin(async move {
            let query = r#"mutation ($input: RefundTransactionInput!) {
              refundTransaction(input: $input) {
                refund { id status }
              }
            }"#;
            let v = send_json(
                self.t.as_ref(),
                self.gql(
                    query,
                    serde_json::json!({
                        "input": {
                            "transactionId": txn,
                            "refund": {
                                "amount": decimal_str(amount)?,
                                "orderId": idem,
                            },
                            "clientMutationId": idem,
                        }
                    }),
                ),
            )
            .await?;
            let refund = &v["data"]["refundTransaction"]["refund"];
            let status = match refund["status"].as_str() {
                Some("SUBMITTED_FOR_SETTLEMENT")
                | Some("SETTLING")
                | Some("SETTLED")
                | Some("SETTLEMENT_PENDING") => "succeeded",
                Some("FAILED") | Some("PROCESSOR_DECLINED") | Some("GATEWAY_REJECTED") => "failed",
                _ => "pending",
            };
            Ok(RefundResult {
                provider_ref: refund["id"].as_str().map(str::to_string),
                status: status.into(),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pelty_payments::test_util::*;

    fn gw(t: &MockTransport) -> Box<dyn PaymentGateway> {
        factory(&cfg(
            "braintree",
            serde_json::json!({}),
            &[
                ("public_key", "pk_test"),
                ("private_key", "sk_test"),
                ("merchant_id", "merchant_1"),
            ],
            t,
        ))
        .unwrap()
    }

    fn signed_form(payload_b64: &str) -> (Headers, Vec<u8>) {
        let dig = hmac_sha1(b"sk_test", payload_b64.as_bytes());
        let sig = format!("pk_test|{}", hex::encode(dig));
        let body = pelty_payments::http::form_encode(&[
            ("bt_signature", sig),
            ("bt_payload", payload_b64.into()),
        ]);
        (Headers::new(), body.into_bytes())
    }

    #[tokio::test]
    async fn redirect_complete_webhook_refund() {
        let t = MockTransport::new();
        let g = gw(&t);
        t.push(
            200,
            r#"{"data":{"createPayPalOneTimePayment":{"paymentId":"PAYID-1","approvalUrl":"https://www.sandbox.paypal.com/checkoutnow?token=PAYID-1"}}}"#,
        );
        assert_eq!(
            g.create_payment(&req("10.00", "USD")).await.unwrap(),
            PaymentInit::Redirect {
                url: "https://www.sandbox.paypal.com/checkoutnow?token=PAYID-1".into(),
                provider_ref: "PAYID-1".into()
            }
        );
        assert!(
            t.requests()[0]
                .url
                .starts_with("https://payments.sandbox.braintree-api.com"),
            "sandbox by default"
        );
        assert_eq!(
            t.requests()[0].header("Braintree-Version"),
            Some(BRAINTREE_VERSION)
        );

        t.push(
            200,
            r#"{"data":{"tokenizePayPalOneTimePayment":{"paymentMethod":{"id":"pm_1"}}}}"#,
        )
        .push(
            200,
            r#"{"data":{"chargePaymentMethod":{"transaction":{"id":"txn_1","status":"SUBMITTED_FOR_SETTLEMENT"}}}}"#,
        );
        let mut q = HashMap::new();
        q.insert("PayerID".into(), "PAYER1".into());
        q.insert("paymentId".into(), "PAYID-1".into());
        assert_eq!(
            g.complete_payment("PAYID-1", &q).await.unwrap(),
            CompleteStatus::Succeeded
        );

        let xml = r#"<?xml version="1.0"?><notification><kind>transaction_settled</kind><subject><transaction><id>txn_1</id></transaction></subject></notification>"#;
        let payload = base64::engine::general_purpose::STANDARD.encode(xml);
        let (_h, body) = signed_form(&payload);
        let e = g.parse_webhook(&Headers::new(), &body, 0).unwrap();
        assert_eq!(
            (e.kind, e.provider_ref.as_deref()),
            (WebhookKind::PaymentSucceeded, Some("txn_1"))
        );
        // Tampered payload.
        let mut bad = body.clone();
        bad.extend_from_slice(b"x");
        assert!(g.parse_webhook(&Headers::new(), &bad, 0).is_err());

        t.push(
            200,
            r#"{"data":{"refundTransaction":{"refund":{"id":"rf_1","status":"SUBMITTED_FOR_SETTLEMENT"}}}}"#,
        );
        let r = g
            .refund("txn_1", money("2.00", "USD"), "idem-r")
            .await
            .unwrap();
        assert_eq!(r.status, "succeeded");
        assert_eq!(r.provider_ref.as_deref(), Some("rf_1"));
    }

    #[test]
    fn advertises_refunds_and_mock_maturity() {
        assert!(descriptor().capabilities.refunds);
        let addon: serde_json::Value = serde_json::from_str(include_str!("../addon.json")).unwrap();
        assert_eq!(addon["maturity"], "mock");
    }
}
