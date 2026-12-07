//! Alipay OpenAPI page-pay (sandbox-first).
//!
//! Checkout posts `method=alipay.trade.page.pay` to `{base}/gateway.do` and
//! reads a JSON scaffold body with `payment_url` / `out_trade_no` (real
//! pageExecute returns an HTML form or GET cashier URL — maturity: sandbox).
//! Notify payloads are HMAC-signed (`sign` = hex(HMAC-SHA256(canonical,
//! app_secret))); [`handle_webhook`](PaymentGateway::handle_webhook) re-queries
//! `alipay.trade.query`. Refunds use `alipay.trade.refund`.
//! Mock-tested only — not verified against Alipay sandbox or live (RSA2 later).
use pelty_payments::http::{api_base, ct_eq, form_decode, form_encode, hmac_sha256, send_json};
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

pub const SANDBOX_BASE: &str = "https://openapi-sandbox.dl.alipaydev.com";
pub const LIVE_BASE: &str = "https://openapi.alipay.com";

pub struct AlipayGateway {
    app_id: String,
    secret: String,
    base: String,
    t: Arc<dyn HttpTransport>,
}

const SETTINGS: &[SettingField] = &[
    SettingField::of("live", "bool"),
    SettingField::of("api_base", "url"),
];

pub fn descriptor() -> GatewayDescriptor {
    GatewayDescriptor {
        id: "alipay",
        name: "Alipay",
        capabilities: Capabilities {
            checkout: true,
            webhooks: true,
            refunds: true,
            recurring: false,
        },
        secrets: &["app_id", "app_secret"],
        settings: SETTINGS,
        currencies: &[
            "AUD", "CAD", "CHF", "CNY", "EUR", "GBP", "HKD", "JPY", "KRW", "NZD", "SGD", "THB",
            "USD",
        ],
    }
}

pub fn factory(cfg: &GatewayConfig) -> Result<Box<dyn PaymentGateway>, GatewayError> {
    let default = if cfg.bool("live") {
        LIVE_BASE
    } else {
        SANDBOX_BASE
    };
    Ok(Box::new(AlipayGateway {
        app_id: cfg.secret("app_id")?.into(),
        secret: cfg.secret("app_secret")?.into(),
        base: api_base(&cfg.config, default)?,
        t: cfg.transport.clone(),
    }))
}

impl AlipayGateway {
    fn sign_map(&self, mut params: BTreeMap<String, String>) -> BTreeMap<String, String> {
        params.insert("app_id".into(), self.app_id.clone());
        params.insert("charset".into(), "utf-8".into());
        params.insert("sign_type".into(), "HMAC-SHA256".into());
        params.insert("version".into(), "1.0".into());
        params.insert("format".into(), "JSON".into());
        let canonical = params
            .iter()
            .filter(|(k, v)| k.as_str() != "sign" && !v.is_empty())
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("&");
        let sign = hex::encode(hmac_sha256(self.secret.as_bytes(), canonical.as_bytes()));
        params.insert("sign".into(), sign);
        params
    }

    fn gateway_spec(&self, params: BTreeMap<String, String>) -> HttpRequestSpec {
        let pairs: Vec<(&str, String)> = params
            .iter()
            .map(|(k, v)| (k.as_str(), v.clone()))
            .collect();
        HttpRequestSpec {
            method: "POST",
            url: format!("{}/gateway.do", self.base),
            headers: vec![(
                "Content-Type".into(),
                "application/x-www-form-urlencoded".into(),
            )],
            body: form_encode(&pairs),
        }
    }

    async fn trade_query(&self, out_trade_no: &str) -> Result<serde_json::Value, GatewayError> {
        let mut p = BTreeMap::new();
        p.insert("method".into(), "alipay.trade.query".into());
        p.insert(
            "biz_content".into(),
            serde_json::json!({ "out_trade_no": out_trade_no }).to_string(),
        );
        let v = send_json(self.t.as_ref(), self.gateway_spec(self.sign_map(p))).await?;
        Ok(v["alipay_trade_query_response"].clone())
    }

    fn verify_notify(&self, fields: &BTreeMap<String, String>) -> Result<(), GatewayError> {
        let got = fields.get("sign").ok_or(GatewayError::InvalidSignature)?;
        let canonical = fields
            .iter()
            .filter(|(k, v)| k.as_str() != "sign" && k.as_str() != "sign_type" && !v.is_empty())
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("&");
        let want = hmac_sha256(self.secret.as_bytes(), canonical.as_bytes());
        if hex::decode(got.trim()).is_ok_and(|b| ct_eq(&b, &want)) {
            Ok(())
        } else {
            Err(GatewayError::InvalidSignature)
        }
    }

    fn notify_fields(body: &[u8]) -> Result<BTreeMap<String, String>, GatewayError> {
        let fields: BTreeMap<String, String> = form_decode(body).into_iter().collect();
        if fields
            .get("out_trade_no")
            .map(String::as_str)
            .unwrap_or("")
            .is_empty()
        {
            return Err(GatewayError::MalformedPayload);
        }
        Ok(fields)
    }
}

fn trade_kind(status: &str) -> WebhookKind {
    match status {
        "TRADE_SUCCESS" | "TRADE_FINISHED" => WebhookKind::PaymentSucceeded,
        "TRADE_CLOSED" => WebhookKind::PaymentFailed,
        _ => WebhookKind::Ignored,
    }
}

impl PaymentGateway for AlipayGateway {
    fn id(&self) -> &'static str {
        "alipay"
    }
    fn display_name(&self) -> &'static str {
        "Alipay"
    }
    fn capabilities(&self) -> Capabilities {
        descriptor().capabilities
    }
    fn create_payment<'a>(
        &'a self,
        r: &'a PaymentRequest,
    ) -> BoxFuture<'a, Result<PaymentInit, GatewayError>> {
        Box::pin(async move {
            let biz = serde_json::json!({
                "out_trade_no": r.payment_id,
                "product_code": "FAST_INSTANT_TRADE_PAY",
                "total_amount": decimal_str(r.amount)?,
                "subject": r.description,
                "body": r.reference,
            });
            let mut p = BTreeMap::new();
            p.insert("method".into(), "alipay.trade.page.pay".into());
            p.insert("biz_content".into(), biz.to_string());
            p.insert("notify_url".into(), r.webhook_url.clone());
            p.insert("return_url".into(), r.success_url.clone());
            let v = send_json(self.t.as_ref(), self.gateway_spec(self.sign_map(p))).await?;
            let resp = &v["alipay_trade_page_pay_response"];
            let out = resp["out_trade_no"]
                .as_str()
                .or(v["out_trade_no"].as_str())
                .unwrap_or(&r.payment_id);
            let url = resp["payment_url"]
                .as_str()
                .or(resp["pageRedirectionData"].as_str())
                .or(v["payment_url"].as_str())
                .ok_or_else(|| GatewayError::Provider("missing payment_url".into()))?;
            Ok(PaymentInit::Redirect {
                url: url.into(),
                provider_ref: out.into(),
            })
        })
    }

    /// Signed notify stub (production uses [`handle_webhook`] + trade query).
    fn parse_webhook(
        &self,
        _: &Headers,
        body: &[u8],
        _: i64,
    ) -> Result<WebhookEvent, GatewayError> {
        let fields = Self::notify_fields(body)?;
        self.verify_notify(&fields)?;
        let out = fields["out_trade_no"].clone();
        let status = fields
            .get("trade_status")
            .cloned()
            .unwrap_or_else(|| "WAIT_BUYER_PAY".into());
        let mut e = WebhookEvent::new(
            format!("{out}:{status}"),
            status.clone(),
            trade_kind(&status),
            Some(out),
        );
        e.payment_id = fields.get("out_trade_no").cloned();
        Ok(e)
    }

    fn handle_webhook<'a>(
        &'a self,
        _: &'a Headers,
        body: &'a [u8],
        _: i64,
    ) -> BoxFuture<'a, Result<WebhookEvent, GatewayError>> {
        Box::pin(async move {
            let fields = Self::notify_fields(body)?;
            self.verify_notify(&fields)?;
            let out = fields["out_trade_no"].clone();
            let q = self.trade_query(&out).await.map_err(|e| match e {
                GatewayError::Provider(m) if m.starts_with("HTTP 404") => {
                    GatewayError::InvalidSignature
                }
                e => e,
            })?;
            let status = q["trade_status"].as_str().unwrap_or_default();
            let trade_no = q["trade_no"].as_str().map(str::to_string);
            let mut e = WebhookEvent::new(
                format!("{out}:{status}"),
                status.to_string(),
                trade_kind(status),
                trade_no.or(Some(out.clone())),
            );
            e.payment_id = Some(out);
            Ok(e)
        })
    }

    fn complete_payment<'a>(
        &'a self,
        id: &'a str,
        _q: &'a HashMap<String, String>,
    ) -> BoxFuture<'a, Result<CompleteStatus, GatewayError>> {
        Box::pin(async move {
            let q = self.trade_query(id).await?;
            Ok(
                match trade_kind(q["trade_status"].as_str().unwrap_or_default()) {
                    WebhookKind::PaymentSucceeded => CompleteStatus::Succeeded,
                    WebhookKind::PaymentFailed => CompleteStatus::Failed,
                    _ => CompleteStatus::Pending,
                },
            )
        })
    }

    fn refund<'a>(
        &'a self,
        out_trade_no: &'a str,
        amount: Money,
        idem: &'a str,
    ) -> BoxFuture<'a, Result<RefundResult, GatewayError>> {
        Box::pin(async move {
            let biz = serde_json::json!({
                "out_trade_no": out_trade_no,
                "refund_amount": decimal_str(amount)?,
                "out_request_no": idem,
            });
            let mut p = BTreeMap::new();
            p.insert("method".into(), "alipay.trade.refund".into());
            p.insert("biz_content".into(), biz.to_string());
            let v = send_json(self.t.as_ref(), self.gateway_spec(self.sign_map(p))).await?;
            let resp = &v["alipay_trade_refund_response"];
            let status = match resp["fund_change"].as_str() {
                Some("Y") => "succeeded",
                Some("N") => "pending",
                _ if resp["code"].as_str() == Some("10000") => "succeeded",
                _ => "pending",
            };
            Ok(RefundResult {
                provider_ref: resp["trade_no"].as_str().map(str::to_string),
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
            "alipay",
            serde_json::json!({}),
            &[("app_id", "2021000000000000"), ("app_secret", "sekrit")],
            t,
        ))
        .unwrap()
    }

    fn sign_body(secret: &str, pairs: &[(&str, &str)]) -> String {
        let mut m: BTreeMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).into(), (*v).into()))
            .collect();
        let canonical = m
            .iter()
            .filter(|(k, v)| k.as_str() != "sign" && !v.is_empty())
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("&");
        let sign = hex::encode(hmac_sha256(secret.as_bytes(), canonical.as_bytes()));
        m.insert("sign".into(), sign);
        m.iter()
            .map(|(k, v)| format!("{k}={}", url_encode(v)))
            .collect::<Vec<_>>()
            .join("&")
    }

    use pelty_payments::http::url_encode;

    #[tokio::test]
    async fn create_notify_query_refund() {
        let t = MockTransport::new();
        assert!(t.offline(), "unit tests stay offline");
        let gw = g(&t);
        t.push(
            200,
            r#"{"alipay_trade_page_pay_response":{"code":"10000","out_trade_no":"pay_1","payment_url":"https://openapi-sandbox.dl.alipaydev.com/cashier?out_trade_no=pay_1"}}"#,
        );
        assert_eq!(
            gw.create_payment(&req("10.00", "CNY")).await.unwrap(),
            PaymentInit::Redirect {
                url: "https://openapi-sandbox.dl.alipaydev.com/cashier?out_trade_no=pay_1".into(),
                provider_ref: "pay_1".into()
            }
        );
        assert!(
            t.requests()[0]
                .url
                .starts_with("https://openapi-sandbox.dl.alipaydev.com"),
            "sandbox by default"
        );
        assert!(t.requests()[0].body.contains("alipay.trade.page.pay"));
        assert!(t.requests()[0].body.contains("app_id=2021000000000000"));

        let body = sign_body(
            "sekrit",
            &[
                ("out_trade_no", "pay_1"),
                ("trade_no", "2023120100001"),
                ("trade_status", "TRADE_SUCCESS"),
            ],
        );
        let stub = gw
            .parse_webhook(&Headers::new(), body.as_bytes(), 0)
            .expect("stub");
        assert_eq!(
            (stub.kind, stub.provider_ref.as_deref()),
            (WebhookKind::PaymentSucceeded, Some("pay_1"))
        );
        assert!(gw
            .parse_webhook(
                &Headers::new(),
                b"out_trade_no=pay_1&trade_status=TRADE_SUCCESS&sign=00",
                0
            )
            .is_err());

        t.push(
            200,
            r#"{"alipay_trade_query_response":{"code":"10000","out_trade_no":"pay_1","trade_no":"2023120100001","trade_status":"TRADE_SUCCESS"}}"#,
        );
        let e = gw
            .handle_webhook(&Headers::new(), body.as_bytes(), 0)
            .await
            .unwrap();
        assert_eq!(
            (e.kind, e.payment_id.as_deref()),
            (WebhookKind::PaymentSucceeded, Some("pay_1"))
        );
        assert!(t
            .requests()
            .iter()
            .any(|r| r.body.contains("alipay.trade.query")));

        t.push(
            200,
            r#"{"alipay_trade_refund_response":{"code":"10000","fund_change":"Y","trade_no":"RF1"}}"#,
        );
        let r = gw
            .refund("pay_1", money("4.00", "CNY"), "rk")
            .await
            .unwrap();
        assert_eq!(
            r,
            RefundResult {
                provider_ref: Some("RF1".into()),
                status: "succeeded".into()
            }
        );
        assert!(t
            .requests()
            .last()
            .unwrap()
            .body
            .contains("alipay.trade.refund"));
    }

    #[test]
    fn advertises_refunds_and_webhooks() {
        let c = descriptor().capabilities;
        assert!(c.refunds && c.webhooks && c.checkout);
    }
}
