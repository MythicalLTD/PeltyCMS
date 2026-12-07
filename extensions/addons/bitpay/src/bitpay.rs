//! BitPay invoice API (sandbox-first): `POST /invoices` returns a hosted
//! checkout URL; IPNs are verified with a shared-secret HMAC stub
//! (`x-signature` = hex(HMAC-SHA256(body, webhook_secret))); refunds use
//! `POST /refunds`. Mock-tested only — not verified against BitPay test or live.
use pelty_payments::http::{api_base, ct_eq, hmac_sha256, send_json};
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

pub const API_BASE: &str = "https://bitpay.com";
pub const SANDBOX_BASE: &str = "https://test.bitpay.com";

pub struct BitpayGateway {
    token: String,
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
        id: "bitpay",
        name: "BitPay",
        capabilities: Capabilities {
            checkout: true,
            webhooks: true,
            refunds: true,
            recurring: false,
        },
        secrets: &["api_token", "webhook_secret"],
        settings: SETTINGS,
        currencies: &[],
    }
}

pub fn factory(cfg: &GatewayConfig) -> Result<Box<dyn PaymentGateway>, GatewayError> {
    let default = if cfg.bool("live") {
        API_BASE
    } else {
        SANDBOX_BASE
    };
    Ok(Box::new(BitpayGateway {
        token: cfg.secret("api_token")?.into(),
        secret: cfg.secret("webhook_secret")?.into(),
        base: api_base(&cfg.config, default)?,
        t: cfg.transport.clone(),
    }))
}

impl BitpayGateway {
    fn post(&self, path: &str, body: serde_json::Value) -> HttpRequestSpec {
        HttpRequestSpec {
            method: "POST",
            url: format!("{}{path}", self.base),
            headers: vec![
                ("Content-Type".into(), "application/json".into()),
                ("X-Accept-Version".into(), "2.0.0".into()),
            ],
            body: body.to_string(),
        }
    }

    pub fn verify(&self, h: &Headers, body: &[u8]) -> Result<(), GatewayError> {
        let sig = header(h, "x-signature").ok_or(GatewayError::InvalidSignature)?;
        let want = hmac_sha256(self.secret.as_bytes(), body);
        if hex::decode(sig.trim()).is_ok_and(|b| ct_eq(&b, &want)) {
            Ok(())
        } else {
            Err(GatewayError::InvalidSignature)
        }
    }
}

fn status_kind(status: &str) -> WebhookKind {
    match status {
        "paid" | "confirmed" | "complete" => WebhookKind::PaymentSucceeded,
        "expired" | "invalid" => WebhookKind::PaymentFailed,
        "refunded" => WebhookKind::Refunded,
        _ => WebhookKind::Ignored,
    }
}

impl PaymentGateway for BitpayGateway {
    fn id(&self) -> &'static str {
        "bitpay"
    }
    fn display_name(&self) -> &'static str {
        "BitPay"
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
                "token": self.token,
                "price": decimal_str(r.amount)?.parse::<f64>().map_err(|_| GatewayError::Provider("invalid amount".into()))?,
                "currency": r.amount.currency.as_str(),
                "orderId": r.payment_id,
                "itemDesc": r.description,
                "redirectURL": r.success_url,
                "closeURL": r.cancel_url,
                "notificationURL": r.webhook_url,
                "posData": serde_json::json!({"pelty_payment_id": r.payment_id}).to_string(),
                "fullNotifications": true,
            });
            let v = send_json(self.t.as_ref(), self.post("/invoices", body)).await?;
            match (obj_str(&v, "data.id"), obj_str(&v, "data.url")) {
                (Some(id), Some(url)) => Ok(PaymentInit::Redirect {
                    url,
                    provider_ref: id,
                }),
                _ => Err(GatewayError::Provider("missing data.id/url".into())),
            }
        })
    }
    fn parse_webhook(
        &self,
        h: &Headers,
        body: &[u8],
        _now: i64,
    ) -> Result<WebhookEvent, GatewayError> {
        self.verify(h, body)?;
        let v: serde_json::Value =
            serde_json::from_slice(body).map_err(|_| GatewayError::MalformedPayload)?;
        let data = &v["data"];
        let id = obj_str(data, "id").ok_or(GatewayError::MalformedPayload)?;
        let status = obj_str(data, "status").unwrap_or_default();
        let kind = status_kind(&status);
        let mut e = WebhookEvent::new(format!("{id}:{status}"), status, kind, Some(id));
        e.payment_id = obj_str(data, "orderId").or_else(|| {
            data["posData"]
                .as_str()
                .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
                .and_then(|p| p["pelty_payment_id"].as_str().map(str::to_string))
        });
        Ok(e)
    }
    fn refund<'a>(
        &'a self,
        txn: &'a str,
        amount: Money,
        _idem: &'a str,
    ) -> BoxFuture<'a, Result<RefundResult, GatewayError>> {
        Box::pin(async move {
            let body = serde_json::json!({
                "token": self.token,
                "invoiceId": txn,
                "amount": decimal_str(amount)?,
                "currency": amount.currency.as_str(),
            });
            let v = send_json(self.t.as_ref(), self.post("/refunds", body)).await?;
            let status = match obj_str(&v, "data.status").as_deref() {
                Some("success") | Some("complete") => "succeeded",
                Some("failed") => "failed",
                _ => "pending",
            };
            Ok(RefundResult {
                provider_ref: obj_str(&v, "data.id"),
                status: status.into(),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pelty_payments::test_util::*;

    #[tokio::test]
    async fn invoice_webhook_refund() {
        let t = MockTransport::new();
        let gw = factory(&cfg(
            "bitpay",
            serde_json::json!({}),
            &[("api_token", "tok"), ("webhook_secret", "whs")],
            &t,
        ))
        .unwrap();
        t.push(
            200,
            r#"{"data":{"id":"inv_1","url":"https://test.bitpay.com/invoice?id=inv_1","status":"new"}}"#,
        );
        assert_eq!(
            gw.create_payment(&req("25", "USD")).await.unwrap(),
            PaymentInit::Redirect {
                url: "https://test.bitpay.com/invoice?id=inv_1".into(),
                provider_ref: "inv_1".into()
            }
        );
        assert!(
            t.requests()[0].url.starts_with(SANDBOX_BASE),
            "sandbox by default"
        );
        let v: serde_json::Value = serde_json::from_str(&t.requests()[0].body).unwrap();
        assert_eq!(v["price"], 25.0);
        assert_eq!(v["orderId"], "pay_1");

        let body = r#"{"data":{"id":"inv_1","status":"confirmed","orderId":"p1","price":25,"currency":"USD"}}"#;
        // python3: hmac.new(b"whs", body, sha256).hexdigest()
        let sig = "2c803d0ee5ee22cfa5f903eeb084cbd9e25fd611c29c02abf2f5d3ed3a877804";
        let e = gw
            .parse_webhook(&hdrs(&[("x-signature", sig)]), body.as_bytes(), 0)
            .unwrap();
        assert_eq!(
            (e.kind, e.provider_ref.as_deref(), e.payment_id.as_deref()),
            (WebhookKind::PaymentSucceeded, Some("inv_1"), Some("p1"))
        );
        assert!(gw
            .parse_webhook(&hdrs(&[("x-signature", "00")]), body.as_bytes(), 0)
            .is_err());

        t.push(200, r#"{"data":{"id":"rf_1","status":"success"}}"#);
        let r = gw.refund("inv_1", money("5", "USD"), "k").await.unwrap();
        assert_eq!(
            r,
            RefundResult {
                provider_ref: Some("rf_1".into()),
                status: "succeeded".into()
            }
        );
        let v: serde_json::Value =
            serde_json::from_str(&t.requests().last().unwrap().body).unwrap();
        assert_eq!(
            (v["invoiceId"].as_str(), v["amount"].as_str()),
            (Some("inv_1"), Some("5.00"))
        );
    }
}
