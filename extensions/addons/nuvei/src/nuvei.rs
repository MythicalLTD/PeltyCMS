//! Nuvei / SafeCharge Payment Page (sandbox-first).
//!
//! Checkout calls `/openOrder.do` (checksum-authenticated), then redirects to
//! `{page_base}/ppp/purchase.do?sessionToken=…`. Payment DMNs are verified with
//! `advanceResponseChecksum` = hex(SHA-256(secret + totalAmount + currency +
//! responseTimeStamp + ppp_TransactionID + Status + productId)). Refunds use
//! `/refundTransaction.do`. Mock-tested only — not verified against Nuvei
//! sandbox or live.
use pelty_payments::http::{api_base, ct_eq, form_decode, send_json, sha256, url_encode};
use pelty_payments::*;
#[allow(unused_imports)]
use {
    pelty_core::money::Money,
    serde::{Deserialize, Serialize},
    std::collections::{BTreeMap, HashMap},
    std::future::Future,
    std::pin::Pin,
    std::sync::Arc,
    std::time::{SystemTime, UNIX_EPOCH},
};

pub const SANDBOX_API: &str = "https://ppp-test.nuvei.com/ppp/api/v1";
pub const LIVE_API: &str = "https://secure.safecharge.com/ppp/api/v1";
pub const SANDBOX_PAGE: &str = "https://ppp-test.nuvei.com";
pub const LIVE_PAGE: &str = "https://secure.safecharge.com";

pub struct NuveiGateway {
    merchant_id: String,
    merchant_site_id: String,
    secret: String,
    base: String,
    page_base: String,
    t: Arc<dyn HttpTransport>,
}

const SETTINGS: &[SettingField] = &[
    SettingField::of("live", "bool"),
    SettingField::of("api_base", "url"),
    SettingField::of("page_base", "url"),
    SettingField::text("merchant_id", true),
    SettingField::text("merchant_site_id", true),
];

pub fn descriptor() -> GatewayDescriptor {
    GatewayDescriptor {
        id: "nuvei",
        name: "Nuvei",
        capabilities: Capabilities {
            checkout: true,
            webhooks: true,
            refunds: true,
            recurring: false,
        },
        secrets: &["merchant_secret_key"],
        settings: SETTINGS,
        currencies: &[
            "AUD", "CAD", "CHF", "CZK", "DKK", "EUR", "GBP", "HKD", "HUF", "ILS", "JPY", "MXN",
            "NOK", "NZD", "PLN", "RON", "RUB", "SEK", "SGD", "TRY", "USD", "ZAR",
        ],
    }
}

pub fn factory(cfg: &GatewayConfig) -> Result<Box<dyn PaymentGateway>, GatewayError> {
    let live = cfg.bool("live");
    let api_default = if live { LIVE_API } else { SANDBOX_API };
    let page_default = if live { LIVE_PAGE } else { SANDBOX_PAGE };
    let merchant_id = cfg
        .str("merchant_id")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| GatewayError::Config("missing merchant_id".into()))?
        .to_string();
    let merchant_site_id = cfg
        .str("merchant_site_id")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| GatewayError::Config("missing merchant_site_id".into()))?
        .to_string();
    let page_cfg = match cfg
        .str("page_base")
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(b) => serde_json::json!({ "api_base": b }),
        None => serde_json::json!({}),
    };
    Ok(Box::new(NuveiGateway {
        merchant_id,
        merchant_site_id,
        secret: cfg.secret("merchant_secret_key")?.into(),
        base: api_base(&cfg.config, api_default)?,
        page_base: api_base(&page_cfg, page_default)?,
        t: cfg.transport.clone(),
    }))
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Format unix seconds as `YYYYMMDDHHmmss` UTC (Nuvei `timeStamp`).
fn format_ts(secs: i64) -> String {
    let secs = secs.max(0) as u64;
    let days = secs / 86_400;
    let tod = secs % 86_400;
    let hour = tod / 3600;
    let min = (tod % 3600) / 60;
    let sec = tod % 60;
    // Civil from days since 1970-01-01 (Howard Hinnant algorithm).
    let z = days as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}{m:02}{d:02}{hour:02}{min:02}{sec:02}")
}

fn checksum(parts: &[&str]) -> String {
    hex::encode(sha256(parts.concat().as_bytes()))
}

fn map_get<'a>(m: &'a HashMap<String, String>, keys: &[&str]) -> Option<&'a str> {
    keys.iter()
        .find_map(|k| m.get(*k).map(String::as_str))
        .filter(|s| !s.is_empty())
}

fn status_kind(status: &str) -> WebhookKind {
    match status.to_ascii_uppercase().as_str() {
        "APPROVED" | "SUCCESS" | "OK" | "PAID" => WebhookKind::PaymentSucceeded,
        "DECLINED" | "ERROR" | "FAIL" | "FAILED" | "CANCELLED" | "CANCELED" | "VOID" => {
            WebhookKind::PaymentFailed
        }
        "PENDING" | "UPDATE" => WebhookKind::Ignored,
        _ => WebhookKind::Ignored,
    }
}

impl NuveiGateway {
    fn open_order_checksum(
        &self,
        client_request_id: &str,
        amount: &str,
        currency: &str,
        ts: &str,
    ) -> String {
        checksum(&[
            &self.merchant_id,
            &self.merchant_site_id,
            client_request_id,
            amount,
            currency,
            ts,
            &self.secret,
        ])
    }

    fn refund_checksum(
        &self,
        client_request_id: &str,
        client_unique_id: &str,
        amount: &str,
        currency: &str,
        related: &str,
        ts: &str,
    ) -> String {
        checksum(&[
            &self.merchant_id,
            &self.merchant_site_id,
            client_request_id,
            client_unique_id,
            amount,
            currency,
            related,
            ts,
            &self.secret,
        ])
    }

    pub fn verify_dmn(&self, fields: &HashMap<String, String>) -> Result<(), GatewayError> {
        let got = map_get(
            fields,
            &["advanceResponseChecksum", "advanceResponsechecksum"],
        )
        .ok_or(GatewayError::InvalidSignature)?;
        let total = map_get(fields, &["totalAmount", "total_amount", "amount"])
            .ok_or(GatewayError::MalformedPayload)?;
        let currency = map_get(fields, &["currency"]).ok_or(GatewayError::MalformedPayload)?;
        let ts = map_get(
            fields,
            &[
                "responseTimeStamp",
                "response_time_stamp",
                "responseTimestamp",
            ],
        )
        .ok_or(GatewayError::MalformedPayload)?;
        let ppp = map_get(
            fields,
            &["ppp_TransactionID", "PPP_TransactionID", "pppTransactionId"],
        )
        .unwrap_or("");
        let status = map_get(fields, &["Status", "status"]).unwrap_or("");
        let product = map_get(fields, &["productId", "product_id"]).unwrap_or("");
        let want = checksum(&[&self.secret, total, currency, ts, ppp, status, product]);
        let want_b = hex::decode(&want).map_err(|_| GatewayError::InvalidSignature)?;
        let got_b = hex::decode(got.trim()).map_err(|_| GatewayError::InvalidSignature)?;
        if ct_eq(&got_b, &want_b) {
            Ok(())
        } else {
            Err(GatewayError::InvalidSignature)
        }
    }
}

impl PaymentGateway for NuveiGateway {
    fn id(&self) -> &'static str {
        "nuvei"
    }
    fn display_name(&self) -> &'static str {
        "Nuvei"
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
            let currency = r.amount.currency.as_str();
            let ts = format_ts(unix_now());
            let client_request_id = r.idempotency_key.clone();
            let body = serde_json::json!({
                "merchantId": self.merchant_id,
                "merchantSiteId": self.merchant_site_id,
                "clientRequestId": client_request_id,
                "clientUniqueId": r.payment_id,
                "currency": currency,
                "amount": amount,
                "timeStamp": ts,
                "checksum": self.open_order_checksum(&client_request_id, &amount, currency, &ts),
                "urlDetails": {
                    "notificationUrl": r.webhook_url,
                    "successUrl": r.success_url,
                    "failureUrl": r.cancel_url,
                    "pendingUrl": r.success_url,
                },
                "userDetails": {
                    "email": r.customer_email,
                },
            });
            let v = send_json(
                self.t.as_ref(),
                HttpRequestSpec {
                    method: "POST",
                    url: format!("{}/openOrder.do", self.base),
                    headers: vec![("Content-Type".into(), "application/json".into())],
                    body: body.to_string(),
                },
            )
            .await?;
            let status_ok = v["status"].as_str().unwrap_or("SUCCESS") == "SUCCESS";
            let err = v["errCode"].as_i64().unwrap_or(0);
            if !status_ok || err != 0 {
                return Err(GatewayError::Provider(format!(
                    "openOrder: {}",
                    v["reason"]
                        .as_str()
                        .or_else(|| v["errReason"].as_str())
                        .unwrap_or("error")
                )));
            }
            let session = v["sessionToken"]
                .as_str()
                .ok_or_else(|| GatewayError::Provider("missing sessionToken".into()))?;
            let provider_ref = v["orderId"].as_str().or(Some(session)).unwrap().to_string();
            let url = format!(
                "{}/ppp/purchase.do?sessionToken={}",
                self.page_base,
                url_encode(session)
            );
            Ok(PaymentInit::Redirect { url, provider_ref })
        })
    }
    fn parse_webhook(
        &self,
        _h: &Headers,
        body: &[u8],
        _now: i64,
    ) -> Result<WebhookEvent, GatewayError> {
        // Prefer form-encoded DMNs; fall back to JSON for local tests / REST 2.0.
        let fields: HashMap<String, String> = if body.starts_with(b"{") {
            let v: serde_json::Value =
                serde_json::from_slice(body).map_err(|_| GatewayError::MalformedPayload)?;
            v.as_object()
                .ok_or(GatewayError::MalformedPayload)?
                .iter()
                .map(|(k, val)| {
                    let s = match val {
                        serde_json::Value::String(s) => s.clone(),
                        serde_json::Value::Null => String::new(),
                        other => other.to_string(),
                    };
                    (k.clone(), s)
                })
                .collect()
        } else {
            form_decode(body).into_iter().collect()
        };
        self.verify_dmn(&fields)?;
        let status = map_get(&fields, &["Status", "status"])
            .unwrap_or("")
            .to_string();
        let kind = status_kind(&status);
        let provider_ref = map_get(
            &fields,
            &[
                "TransactionID",
                "transactionId",
                "transaction_id",
                "ppp_TransactionID",
                "PPP_TransactionID",
            ],
        )
        .map(str::to_string);
        let payment_id = map_get(
            &fields,
            &[
                "merchant_unique_id",
                "clientUniqueId",
                "client_unique_id",
                "customField1",
                "customData",
            ],
        )
        .map(str::to_string);
        let event_id = map_get(
            &fields,
            &[
                "PPP_TransactionID",
                "ppp_TransactionID",
                "TransactionID",
                "transactionId",
            ],
        )
        .map(|id| format!("{id}:{status}"))
        .or_else(|| provider_ref.clone())
        .ok_or(GatewayError::MalformedPayload)?;
        let mut e = WebhookEvent::new(event_id, status, kind, provider_ref);
        e.payment_id = payment_id;
        Ok(e)
    }
    fn complete_payment<'a>(
        &'a self,
        provider_ref: &'a str,
        _q: &'a HashMap<String, String>,
    ) -> BoxFuture<'a, Result<CompleteStatus, GatewayError>> {
        Box::pin(async move {
            let mut body = serde_json::json!({
                "merchantId": self.merchant_id,
                "merchantSiteId": self.merchant_site_id,
            });
            if provider_ref.starts_with("ord_") {
                body["orderId"] = serde_json::Value::String(provider_ref.into());
            } else {
                body["sessionToken"] = serde_json::Value::String(provider_ref.into());
            }
            let v = send_json(
                self.t.as_ref(),
                HttpRequestSpec {
                    method: "POST",
                    url: format!("{}/getSessionStatus.do", self.base),
                    headers: vec![("Content-Type".into(), "application/json".into())],
                    body: body.to_string(),
                },
            )
            .await?;
            let status = v["transactionStatus"]
                .as_str()
                .or_else(|| v["status"].as_str())
                .unwrap_or("");
            Ok(match status.to_ascii_uppercase().as_str() {
                "APPROVED" | "SUCCESS" | "OK" | "PAID" => CompleteStatus::Succeeded,
                "DECLINED" | "ERROR" | "FAIL" | "FAILED" | "CANCELLED" | "CANCELED" | "VOID" => {
                    CompleteStatus::Failed
                }
                _ => CompleteStatus::Pending,
            })
        })
    }
    fn refund<'a>(
        &'a self,
        r: &'a str,
        amount: Money,
        idem: &'a str,
    ) -> BoxFuture<'a, Result<RefundResult, GatewayError>> {
        Box::pin(async move {
            let amt = decimal_str(amount)?;
            let currency = amount.currency.as_str();
            let ts = format_ts(unix_now());
            let body = serde_json::json!({
                "merchantId": self.merchant_id,
                "merchantSiteId": self.merchant_site_id,
                "clientRequestId": idem,
                "clientUniqueId": idem,
                "amount": amt,
                "currency": currency,
                "relatedTransactionId": r,
                "timeStamp": ts,
                "checksum": self.refund_checksum(idem, idem, &amt, currency, r, &ts),
            });
            let v = send_json(
                self.t.as_ref(),
                HttpRequestSpec {
                    method: "POST",
                    url: format!("{}/refundTransaction.do", self.base),
                    headers: vec![("Content-Type".into(), "application/json".into())],
                    body: body.to_string(),
                },
            )
            .await?;
            let tx_status = v["transactionStatus"]
                .as_str()
                .or_else(|| v["status"].as_str())
                .unwrap_or("PENDING");
            let status = match tx_status.to_ascii_uppercase().as_str() {
                "APPROVED" | "SUCCESS" => "succeeded",
                "DECLINED" | "ERROR" | "FAIL" | "FAILED" => "failed",
                _ => "pending",
            };
            Ok(RefundResult {
                provider_ref: v["transactionId"]
                    .as_str()
                    .or_else(|| v["transaction_id"].as_str())
                    .map(str::to_string),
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
            "nuvei",
            serde_json::json!({
                "merchant_id": "mid_1",
                "merchant_site_id": "site_1",
            }),
            &[("merchant_secret_key", "sekret")],
            t,
        ))
        .unwrap()
    }

    #[test]
    fn format_ts_epoch() {
        assert_eq!(format_ts(0), "19700101000000");
        assert_eq!(format_ts(1_704_067_200), "20240101000000"); // 2024-01-01 UTC
    }

    #[tokio::test]
    async fn open_order_dmn_refund() {
        let t = MockTransport::new();
        let gw = g(&t);
        t.push(
            200,
            r#"{"status":"SUCCESS","errCode":0,"sessionToken":"sess_1","orderId":"ord_1"}"#,
        );
        let mut request = req("20.00", "USD");
        request.customer_email = Some("buyer@example.com".into());
        assert_eq!(
            gw.create_payment(&request).await.unwrap(),
            PaymentInit::Redirect {
                url: "https://ppp-test.nuvei.com/ppp/purchase.do?sessionToken=sess_1".into(),
                provider_ref: "ord_1".into()
            }
        );
        let v: serde_json::Value = serde_json::from_str(&t.requests()[0].body).unwrap();
        assert_eq!(v["merchantId"], "mid_1");
        assert_eq!(v["amount"], "20.00");
        assert_eq!(v["currency"], "USD");
        assert_eq!(v["clientUniqueId"], "pay_1");
        assert!(t.requests()[0].url.ends_with("/openOrder.do"));

        let total = "20.00";
        let currency = "USD";
        let ts = "2020-03-14.16:22:34";
        let ppp = "3453459";
        let status = "APPROVED";
        let product = "Hosting";
        let adv = hex::encode(sha256(
            format!("sekret{total}{currency}{ts}{ppp}{status}{product}").as_bytes(),
        ));
        let body = format!(
            "totalAmount={total}&currency={currency}&responseTimeStamp={ts}&ppp_TransactionID={ppp}&Status={status}&productId={product}&TransactionID=tx_9&merchant_unique_id=pay_1&advanceResponseChecksum={adv}"
        );
        let e = gw
            .parse_webhook(&Headers::new(), body.as_bytes(), 0)
            .unwrap();
        assert_eq!(
            (
                e.kind.clone(),
                e.provider_ref.as_deref(),
                e.payment_id.as_deref()
            ),
            (WebhookKind::PaymentSucceeded, Some("tx_9"), Some("pay_1"))
        );
        assert_eq!(
            gw.parse_webhook(
                &Headers::new(),
                body.replace(&adv, "deadbeef").as_bytes(),
                0
            )
            .unwrap_err(),
            GatewayError::InvalidSignature
        );

        t.push(
            200,
            r#"{"status":"SUCCESS","transactionStatus":"APPROVED","transactionId":"rf_1"}"#,
        );
        let r = gw.refund("tx_9", money("5.00", "USD"), "rk").await.unwrap();
        assert_eq!(r.status, "succeeded");
        assert_eq!(r.provider_ref.as_deref(), Some("rf_1"));
        assert!(t
            .requests()
            .last()
            .unwrap()
            .url
            .ends_with("/refundTransaction.do"));

        t.push(
            200,
            r#"{"status":"SUCCESS","transactionStatus":"APPROVED"}"#,
        );
        assert_eq!(
            gw.complete_payment("ord_1", &HashMap::new()).await.unwrap(),
            CompleteStatus::Succeeded
        );
        let body: serde_json::Value =
            serde_json::from_str(&t.requests().last().unwrap().body).unwrap();
        assert_eq!(body["orderId"], "ord_1");
        assert!(t.requests().last().unwrap().url.ends_with("/getSessionStatus.do"));
    }

    #[tokio::test]
    async fn missing_merchant_id() {
        assert_eq!(
            factory(&cfg(
                "nuvei",
                serde_json::json!({"merchant_site_id": "site_1"}),
                &[("merchant_secret_key", "sekret")],
                &MockTransport::new(),
            ))
            .unwrap_err(),
            GatewayError::Config("missing merchant_id".into())
        );
    }
}
