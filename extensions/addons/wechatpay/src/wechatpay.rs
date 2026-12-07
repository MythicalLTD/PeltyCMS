//! WeChat Pay APIv3 H5 (sandbox-first scaffold).
//!
//! Checkout posts `POST /v3/pay/transactions/h5` and redirects to `h5_url`.
//! Notification bodies are HMAC-signed for the scaffold
//! (`Wechatpay-Signature` = base64(HMAC-SHA256(api_v3_key, body))); production
//! uses WECHATPAY2-SHA256-RSA2048. [`handle_webhook`](PaymentGateway::handle_webhook)
//! re-fetches `GET /v3/pay/transactions/out-trade-no/{out_trade_no}`.
//! Refunds use `POST /v3/refund/domestic/refunds`.
//! Mock-tested only — not verified against WeChat Pay sandbox or live.
use base64::Engine;
use pelty_payments::http::{api_base, ct_eq, hmac_sha256, send_json, url_encode};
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

pub const API_BASE: &str = "https://api.mch.weixin.qq.com";
pub const API_BASE_HK: &str = "https://apihk.mch.weixin.qq.com";

pub struct WechatpayGateway {
    app_id: String,
    mch_id: String,
    api_v3_key: String,
    serial_no: String,
    base: String,
    t: Arc<dyn HttpTransport>,
}

const SETTINGS: &[SettingField] = &[
    SettingField::of("live", "bool"),
    SettingField::of("api_base", "url"),
    SettingField {
        key: "region",
        kind: "select",
        required: false,
        options: &["cn", "hk"],
    },
];

pub fn descriptor() -> GatewayDescriptor {
    GatewayDescriptor {
        id: "wechatpay",
        name: "WeChat Pay",
        capabilities: Capabilities {
            checkout: true,
            webhooks: true,
            refunds: true,
            recurring: false,
        },
        secrets: &["app_id", "mch_id", "api_v3_key", "serial_no"],
        settings: SETTINGS,
        currencies: &[
            "CNY", "HKD", "USD", "EUR", "GBP", "JPY", "SGD", "AUD", "CAD", "NZD",
        ],
    }
}

pub fn factory(cfg: &GatewayConfig) -> Result<Box<dyn PaymentGateway>, GatewayError> {
    let default = match cfg.str("region") {
        Some("hk") => API_BASE_HK,
        _ => API_BASE,
    };
    // `live` is reserved for operators flipping production merchant credentials;
    // WeChat has no separate H5 sandbox host, so both modes share the API base.
    let _live = cfg.bool("live");
    Ok(Box::new(WechatpayGateway {
        app_id: cfg.secret("app_id")?.into(),
        mch_id: cfg.secret("mch_id")?.into(),
        api_v3_key: cfg.secret("api_v3_key")?.into(),
        serial_no: cfg.secret("serial_no")?.into(),
        base: api_base(&cfg.config, default)?,
        t: cfg.transport.clone(),
    }))
}

impl WechatpayGateway {
    fn auth_header(&self, method: &str, path: &str, body: &str) -> String {
        let ts = "0";
        let nonce = "peltynonce";
        let message = format!("{method}\n{path}\n{ts}\n{nonce}\n{body}\n");
        let sig = base64::engine::general_purpose::STANDARD
            .encode(hmac_sha256(self.api_v3_key.as_bytes(), message.as_bytes()));
        format!(
            "WECHATPAY2-SHA256-RSA2048 mchid=\"{}\",nonce_str=\"{nonce}\",signature=\"{sig}\",timestamp=\"{ts}\",serial_no=\"{}\"",
            self.mch_id, self.serial_no
        )
    }

    fn spec(&self, method: &'static str, path: &str, body: &str) -> HttpRequestSpec {
        HttpRequestSpec {
            method,
            url: format!("{}{path}", self.base),
            headers: vec![
                ("Authorization".into(), self.auth_header(method, path, body)),
                ("Content-Type".into(), "application/json".into()),
                ("Accept".into(), "application/json".into()),
            ],
            body: body.to_string(),
        }
    }

    async fn fetch_out_trade(&self, out_trade_no: &str) -> Result<serde_json::Value, GatewayError> {
        let path = format!(
            "/v3/pay/transactions/out-trade-no/{}?mchid={}",
            url_encode(out_trade_no),
            url_encode(&self.mch_id)
        );
        send_json(self.t.as_ref(), self.spec("GET", &path, "")).await
    }

    pub fn verify(&self, h: &Headers, body: &[u8]) -> Result<(), GatewayError> {
        let sig = header(h, "wechatpay-signature").ok_or(GatewayError::InvalidSignature)?;
        let want = base64::engine::general_purpose::STANDARD
            .encode(hmac_sha256(self.api_v3_key.as_bytes(), body));
        let got = sig.trim();
        if got == want
            || (hex::decode(got)
                .ok()
                .is_some_and(|b| ct_eq(&b, &hmac_sha256(self.api_v3_key.as_bytes(), body))))
        {
            Ok(())
        } else {
            Err(GatewayError::InvalidSignature)
        }
    }
}

fn trade_kind(status: &str) -> WebhookKind {
    match status {
        "SUCCESS" => WebhookKind::PaymentSucceeded,
        "CLOSED" | "PAYERROR" | "REVOKED" => WebhookKind::PaymentFailed,
        "REFUND" => WebhookKind::Refunded,
        _ => WebhookKind::Ignored,
    }
}

fn notify_out_trade_no(v: &serde_json::Value) -> Option<String> {
    obj_str(v, "resource.ciphertext.out_trade_no")
        .or_else(|| obj_str(v, "out_trade_no"))
        .or_else(|| {
            v["resource"]["ciphertext"]
                .as_str()
                .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
                .and_then(|c| c["out_trade_no"].as_str().map(str::to_string))
        })
}

impl PaymentGateway for WechatpayGateway {
    fn id(&self) -> &'static str {
        "wechatpay"
    }
    fn display_name(&self) -> &'static str {
        "WeChat Pay"
    }
    fn capabilities(&self) -> Capabilities {
        descriptor().capabilities
    }
    fn create_payment<'a>(
        &'a self,
        r: &'a PaymentRequest,
    ) -> BoxFuture<'a, Result<PaymentInit, GatewayError>> {
        Box::pin(async move {
            let total = minor_units(r.amount)?;
            let body = serde_json::json!({
                "appid": self.app_id,
                "mchid": self.mch_id,
                "description": r.description,
                "out_trade_no": r.payment_id,
                "notify_url": r.webhook_url,
                "amount": {
                    "total": total,
                    "currency": r.amount.currency.as_str(),
                },
                "scene_info": {
                    "payer_client_ip": "127.0.0.1",
                    "h5_info": { "type": "Wap" }
                },
            });
            let path = "/v3/pay/transactions/h5";
            let v = send_json(self.t.as_ref(), self.spec("POST", path, &body.to_string())).await?;
            let url = v["h5_url"]
                .as_str()
                .ok_or_else(|| GatewayError::Provider("missing h5_url".into()))?;
            Ok(PaymentInit::Redirect {
                url: url.into(),
                provider_ref: r.payment_id.clone(),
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
        let out = notify_out_trade_no(&v).ok_or(GatewayError::MalformedPayload)?;
        let event_type = obj_str(&v, "event_type").unwrap_or_else(|| "TRANSACTION.SUCCESS".into());
        let kind = if event_type.contains("SUCCESS") {
            WebhookKind::PaymentSucceeded
        } else if event_type.contains("CLOSED") || event_type.contains("FAIL") {
            WebhookKind::PaymentFailed
        } else {
            WebhookKind::Ignored
        };
        let mut e = WebhookEvent::new(
            format!("{out}:{event_type}"),
            event_type,
            kind,
            Some(out.clone()),
        );
        e.payment_id = Some(out);
        Ok(e)
    }

    fn handle_webhook<'a>(
        &'a self,
        h: &'a Headers,
        body: &'a [u8],
        now: i64,
    ) -> BoxFuture<'a, Result<WebhookEvent, GatewayError>> {
        Box::pin(async move {
            let stub = self.parse_webhook(h, body, now)?;
            let out = stub
                .provider_ref
                .clone()
                .ok_or(GatewayError::MalformedPayload)?;
            let q = self.fetch_out_trade(&out).await.map_err(|e| match e {
                GatewayError::Provider(m) if m.starts_with("HTTP 404") => {
                    GatewayError::InvalidSignature
                }
                e => e,
            })?;
            let status = q["trade_state"].as_str().unwrap_or_default();
            let txn = q["transaction_id"].as_str().map(str::to_string);
            let mut e = WebhookEvent::new(
                format!("{out}:{status}"),
                status.to_string(),
                trade_kind(status),
                txn.or(Some(out.clone())),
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
            let q = self.fetch_out_trade(id).await?;
            Ok(
                match trade_kind(q["trade_state"].as_str().unwrap_or_default()) {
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
            let total = minor_units(amount)?;
            let body = serde_json::json!({
                "out_trade_no": out_trade_no,
                "out_refund_no": idem,
                "amount": {
                    "refund": total,
                    "total": total,
                    "currency": amount.currency.as_str(),
                }
            });
            let path = "/v3/refund/domestic/refunds";
            let v = send_json(self.t.as_ref(), self.spec("POST", path, &body.to_string())).await?;
            let status = match v["status"].as_str() {
                Some("SUCCESS") => "succeeded",
                Some("CLOSED") | Some("ABNORMAL") => "failed",
                _ => "pending",
            };
            Ok(RefundResult {
                provider_ref: v["refund_id"].as_str().map(str::to_string),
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
            "wechatpay",
            serde_json::json!({}),
            &[
                ("app_id", "wx123"),
                ("mch_id", "1900000000"),
                ("api_v3_key", "v3key"),
                ("serial_no", "SERIAL1"),
            ],
            t,
        ))
        .unwrap()
    }

    fn sig(secret: &str, body: &str) -> String {
        base64::engine::general_purpose::STANDARD
            .encode(hmac_sha256(secret.as_bytes(), body.as_bytes()))
    }

    #[tokio::test]
    async fn h5_notify_query_refund() {
        let t = MockTransport::new();
        assert!(t.offline(), "unit tests stay offline");
        let gw = g(&t);
        t.push(
            200,
            r#"{"h5_url":"https://wx.tenpay.com/cgi-bin/mmpayweb-bin/checkmweb?prepay_id=wx1"}"#,
        );
        assert_eq!(
            gw.create_payment(&req("10.00", "CNY")).await.unwrap(),
            PaymentInit::Redirect {
                url: "https://wx.tenpay.com/cgi-bin/mmpayweb-bin/checkmweb?prepay_id=wx1".into(),
                provider_ref: "pay_1".into()
            }
        );
        assert!(
            t.requests()[0]
                .url
                .starts_with("https://api.mch.weixin.qq.com/v3/pay/transactions/h5"),
            "default CN API host"
        );
        let body_req: serde_json::Value = serde_json::from_str(&t.requests()[0].body).unwrap();
        assert_eq!(body_req["amount"]["total"], 1000);
        assert_eq!(body_req["out_trade_no"], "pay_1");
        assert!(t.requests()[0]
            .header("authorization")
            .unwrap()
            .contains("WECHATPAY2-SHA256-RSA2048"));

        let body = r#"{"event_type":"TRANSACTION.SUCCESS","out_trade_no":"pay_1"}"#;
        let e = gw
            .parse_webhook(
                &hdrs(&[("wechatpay-signature", &sig("v3key", body))]),
                body.as_bytes(),
                0,
            )
            .unwrap();
        assert_eq!(
            (e.kind, e.provider_ref.as_deref()),
            (WebhookKind::PaymentSucceeded, Some("pay_1"))
        );
        assert!(gw
            .parse_webhook(
                &hdrs(&[("wechatpay-signature", "nope")]),
                body.as_bytes(),
                0
            )
            .is_err());

        t.push(
            200,
            r#"{"out_trade_no":"pay_1","trade_state":"SUCCESS","transaction_id":"4200001"}"#,
        );
        let e = gw
            .handle_webhook(
                &hdrs(&[("wechatpay-signature", &sig("v3key", body))]),
                body.as_bytes(),
                0,
            )
            .await
            .unwrap();
        assert_eq!(
            (e.kind, e.provider_ref.as_deref(), e.payment_id.as_deref()),
            (
                WebhookKind::PaymentSucceeded,
                Some("4200001"),
                Some("pay_1")
            )
        );

        t.push(200, r#"{"refund_id":"RF1","status":"SUCCESS"}"#);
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
            .url
            .ends_with("/v3/refund/domestic/refunds"));
    }

    #[test]
    fn advertises_refunds_and_webhooks() {
        let c = descriptor().capabilities;
        assert!(c.refunds && c.webhooks && c.checkout);
    }
}
