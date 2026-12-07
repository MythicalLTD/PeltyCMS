//! Brevo (Sendinblue) Transactional email API (`POST /v3/smtp/email`) and
//! bounce webhooks. Mock-tested only — not verified against Brevo sandbox or live.
use crate::mailer::{BoxFuture, Email, Mailer};
use hmac::{Hmac, KeyInit, Mac};
use pelty_payments::http::{hmac_sha256, HttpRequestSpec, HttpTransport};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::collections::HashMap;
use std::sync::Arc;
use subtle::ConstantTimeEq;

pub const LIVE_BASE: &str = "https://api.brevo.com";
/// Brevo has no separate sandbox host; use live with a test key, or override `api_base`.
pub const SANDBOX_BASE: &str = "https://api.brevo.com";

/// Parsed provider bounce / complaint from a Brevo webhook.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BounceEvent {
    pub event_id: String,
    pub event_type: String,
    pub recipient: String,
    /// `hard` | `soft` | `complaint` | `other`
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

pub struct BrevoMailer {
    api_key: String,
    from_email: String,
    from_name: String,
    base: String,
    t: Arc<dyn HttpTransport>,
}

impl BrevoMailer {
    pub fn new(
        api_key: impl Into<String>,
        from_email: impl Into<String>,
        from_name: impl Into<String>,
        transport: Arc<dyn HttpTransport>,
    ) -> Self {
        Self {
            api_key: api_key.into(),
            from_email: from_email.into(),
            from_name: from_name.into(),
            base: LIVE_BASE.into(),
            t: transport,
        }
    }

    pub fn with_base(mut self, base: impl Into<String>) -> Self {
        self.base = base.into().trim_end_matches('/').to_string();
        self
    }

    pub fn send_spec(&self, e: &Email) -> HttpRequestSpec {
        let mut sender = serde_json::json!({ "email": self.from_email });
        if !self.from_name.trim().is_empty() {
            sender["name"] = serde_json::json!(self.from_name);
        }
        let mut body = serde_json::json!({
            "sender": sender,
            "to": [{ "email": e.to }],
            "subject": e.subject,
            "textContent": e.text,
            "htmlContent": e.html,
        });
        if let Some(u) = &e.list_unsubscribe {
            body["headers"] = serde_json::json!({
                "List-Unsubscribe": format!("<{u}>"),
                "List-Unsubscribe-Post": "List-Unsubscribe=One-Click",
            });
        }
        HttpRequestSpec {
            method: "POST",
            url: format!("{}/v3/smtp/email", self.base),
            headers: vec![
                ("api-key".into(), self.api_key.clone()),
                ("Content-Type".into(), "application/json".into()),
                ("Accept".into(), "application/json".into()),
            ],
            body: body.to_string(),
        }
    }
}

impl Mailer for BrevoMailer {
    fn send<'a>(&'a self, e: &'a Email) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            let (status, body) = self.t.send(self.send_spec(e)).await?;
            if (200..300).contains(&status) {
                Ok(())
            } else {
                Err(format!(
                    "brevo HTTP {status}: {}",
                    body.chars().take(200).collect::<String>()
                ))
            }
        })
    }
    fn name(&self) -> &'static str {
        "brevo"
    }
}

/// Constant-time compare of a shared webhook secret (Authorization Bearer or X-Webhook-Secret).
pub fn verify_secret(expected: &str, headers: &HashMap<String, String>) -> bool {
    if expected.is_empty() {
        return true;
    }
    let provided = headers
        .get("x-webhook-secret")
        .or_else(|| headers.get("x-sib-signature"))
        .cloned()
        .or_else(|| {
            headers.get("authorization").and_then(|v| {
                v.strip_prefix("Bearer ")
                    .or_else(|| v.strip_prefix("bearer "))
                    .map(str::to_string)
            })
        })
        .unwrap_or_default();
    if provided.is_empty() {
        return false;
    }
    provided.as_bytes().ct_eq(expected.as_bytes()).into()
}

/// Optional HMAC-SHA256 of the raw body (hex), when providers configure body signing.
pub fn verify_body_hmac(secret: &str, body: &[u8], signature_hex: &str) -> bool {
    if secret.is_empty() || signature_hex.is_empty() {
        return false;
    }
    let mut mac = match Hmac::<Sha256>::new_from_slice(secret.as_bytes()) {
        Ok(m) => m,
        Err(_) => return false,
    };
    mac.update(body);
    let expect = hex::encode(mac.finalize().into_bytes());
    expect.as_bytes().ct_eq(signature_hex.as_bytes()).into()
}

fn bounce_kind(event: &str) -> String {
    match event {
        "hard_bounce" | "hardBounce" | "blocked" => "hard".into(),
        "soft_bounce" | "softBounce" | "deferred" => "soft".into(),
        "spam" | "complaint" | "spamReport" => "complaint".into(),
        _ => "other".into(),
    }
}

/// Parse a Brevo transactional webhook payload (single object or `{events:[…]}`).
pub fn parse_bounce(
    headers: &HashMap<String, String>,
    body: &[u8],
    webhook_secret: &str,
) -> Result<BounceEvent, String> {
    if !webhook_secret.is_empty() {
        let sig = headers
            .get("x-brevo-signature")
            .or_else(|| headers.get("x-sib-signature"))
            .map(String::as_str)
            .unwrap_or("");
        let ok = if !sig.is_empty() && sig.chars().all(|c| c.is_ascii_hexdigit()) {
            verify_body_hmac(webhook_secret, body, sig)
        } else {
            verify_secret(webhook_secret, headers)
        };
        if !ok {
            return Err("brevo: invalid signature".into());
        }
    }
    let v: serde_json::Value =
        serde_json::from_slice(body).map_err(|e| format!("brevo: bad json: {e}"))?;
    let ev = if let Some(arr) = v["events"].as_array().filter(|a| !a.is_empty()) {
        &arr[0]
    } else {
        &v
    };
    let event = ev["event"]
        .as_str()
        .or_else(|| ev["event_type"].as_str())
        .unwrap_or("unknown")
        .to_string();
    let recipient = ev["email"]
        .as_str()
        .or_else(|| ev["recipient"].as_str())
        .filter(|s| !s.is_empty())
        .ok_or("brevo: missing recipient")?
        .to_string();
    let event_id = ev["id"]
        .as_u64()
        .map(|n| n.to_string())
        .or_else(|| ev["message-id"].as_str().map(str::to_string))
        .or_else(|| ev["messageId"].as_str().map(str::to_string))
        .unwrap_or_else(|| format!("{event}:{recipient}"));
    Ok(BounceEvent {
        event_id,
        event_type: event.clone(),
        recipient,
        kind: bounce_kind(&event),
        reason: ev["reason"]
            .as_str()
            .or_else(|| ev["tag"].as_str())
            .map(str::to_string),
    })
}

pub fn sign_body_for_tests(secret: &str, body: &[u8]) -> String {
    hex::encode(hmac_sha256(secret.as_bytes(), body))
}

#[cfg(test)]
mod tests {
    use super::*;
    use pelty_payments::http::MockTransport;

    fn email() -> Email {
        Email {
            to: "ana@example.test".into(),
            subject: "Hello".into(),
            text: "hi".into(),
            html: "<p>hi</p>".into(),
            list_unsubscribe: None,
        }
    }

    #[tokio::test]
    async fn send_posts_json_smtp_email() {
        let t = MockTransport::new();
        t.push(201, r#"{"messageId":"<msg@brevo>"}"#);
        let m = BrevoMailer::new(
            "xkeysib-test",
            "noreply@example.test",
            "Pelty",
            Arc::new(t.clone()),
        );
        m.send(&email()).await.unwrap();
        let r = &t.requests()[0];
        assert_eq!(r.method, "POST");
        assert_eq!(r.url, "https://api.brevo.com/v3/smtp/email");
        assert_eq!(r.header("api-key"), Some("xkeysib-test"));
        let v: serde_json::Value = serde_json::from_str(&r.body).unwrap();
        assert_eq!(v["to"][0]["email"], "ana@example.test");
        assert_eq!(v["sender"]["email"], "noreply@example.test");
        assert_eq!(v["subject"], "Hello");
        assert_eq!(v["htmlContent"], "<p>hi</p>");
    }

    #[tokio::test]
    async fn api_base_override_for_local_mock() {
        let t = MockTransport::new();
        t.push(200, "{}");
        let m =
            BrevoMailer::new("k", "a@b.c", "", Arc::new(t.clone())).with_base("http://127.0.0.1:9");
        let _ = m.send(&email()).await;
        assert!(t.requests()[0]
            .url
            .starts_with("http://127.0.0.1:9/v3/smtp/email"));
    }

    #[test]
    fn bounce_hard_with_bearer_secret() {
        let body =
            br#"{"event":"hard_bounce","email":"bad@example.test","id":42,"reason":"invalid"}"#;
        let mut h = HashMap::new();
        h.insert("authorization".into(), "Bearer s3cret".into());
        let ev = parse_bounce(&h, body, "s3cret").unwrap();
        assert_eq!(ev.kind, "hard");
        assert_eq!(ev.event_id, "42");
        assert!(parse_bounce(&h, body, "wrong").is_err());
    }

    #[test]
    fn bounce_events_array_and_body_hmac() {
        let body = br#"{"events":[{"event":"softBounce","email":"x@y.z","messageId":"m1"}]}"#;
        let sig = sign_body_for_tests("wh", body);
        let mut h = HashMap::new();
        h.insert("x-brevo-signature".into(), sig);
        let ev = parse_bounce(&h, body, "wh").unwrap();
        assert_eq!(ev.kind, "soft");
        assert_eq!(ev.event_id, "m1");
    }
}
