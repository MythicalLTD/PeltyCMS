//! Mailgun HTTP Messages API (`POST /v3/{domain}/messages`) and signed bounce
//! webhooks. Mock-tested only — not verified against Mailgun sandbox or live.
use crate::mailer::{BoxFuture, Email, Mailer};
use hmac::{Hmac, KeyInit, Mac};
use pelty_payments::http::{form_encode, hmac_sha256, url_encode, HttpRequestSpec, HttpTransport};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::collections::HashMap;
use std::sync::Arc;
use subtle::ConstantTimeEq;

pub const US_BASE: &str = "https://api.mailgun.net";
pub const EU_BASE: &str = "https://api.eu.mailgun.net";

/// Parsed provider bounce / complaint from a Mailgun event webhook.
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

pub struct MailgunMailer {
    api_key: String,
    domain: String,
    from: String,
    base: String,
    t: Arc<dyn HttpTransport>,
}

impl MailgunMailer {
    pub fn new(
        api_key: impl Into<String>,
        domain: impl Into<String>,
        from: impl Into<String>,
        eu: bool,
        transport: Arc<dyn HttpTransport>,
    ) -> Self {
        Self {
            api_key: api_key.into(),
            domain: domain.into(),
            from: from.into(),
            base: if eu { EU_BASE } else { US_BASE }.into(),
            t: transport,
        }
    }

    pub fn with_base(mut self, base: impl Into<String>) -> Self {
        self.base = base.into().trim_end_matches('/').to_string();
        self
    }

    fn auth(&self) -> String {
        use base64::Engine;
        format!(
            "Basic {}",
            base64::engine::general_purpose::STANDARD
                .encode(format!("api:{}", self.api_key).as_bytes())
        )
    }

    pub fn send_spec(&self, e: &Email) -> HttpRequestSpec {
        let mut pairs = vec![
            ("from", self.from.clone()),
            ("to", e.to.clone()),
            ("subject", e.subject.clone()),
            ("text", e.text.clone()),
            ("html", e.html.clone()),
        ];
        if let Some(u) = &e.list_unsubscribe {
            pairs.push(("h:List-Unsubscribe", format!("<{u}>")));
            pairs.push((
                "h:List-Unsubscribe-Post",
                "List-Unsubscribe=One-Click".into(),
            ));
        }
        HttpRequestSpec {
            method: "POST",
            url: format!("{}/v3/{}/messages", self.base, url_encode(&self.domain)),
            headers: vec![
                ("Authorization".into(), self.auth()),
                (
                    "Content-Type".into(),
                    "application/x-www-form-urlencoded".into(),
                ),
            ],
            body: form_encode(&pairs),
        }
    }
}

impl Mailer for MailgunMailer {
    fn send<'a>(&'a self, e: &'a Email) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            let (status, body) = self.t.send(self.send_spec(e)).await?;
            if (200..300).contains(&status) {
                Ok(())
            } else {
                Err(format!(
                    "mailgun HTTP {status}: {}",
                    body.chars().take(200).collect::<String>()
                ))
            }
        })
    }
    fn name(&self) -> &'static str {
        "mailgun"
    }
}

/// Verify Mailgun webhook signature: HMAC-SHA256(signing_key, timestamp + token).
pub fn verify_signature(signing_key: &str, timestamp: &str, token: &str, signature: &str) -> bool {
    if signing_key.is_empty() || timestamp.is_empty() || token.is_empty() || signature.is_empty() {
        return false;
    }
    let mut mac = match Hmac::<Sha256>::new_from_slice(signing_key.as_bytes()) {
        Ok(m) => m,
        Err(_) => return false,
    };
    mac.update(timestamp.as_bytes());
    mac.update(token.as_bytes());
    let expect = hex::encode(mac.finalize().into_bytes());
    expect.as_bytes().ct_eq(signature.as_bytes()).into()
}

fn form_fields(body: &[u8]) -> HashMap<String, String> {
    pelty_payments::http::form_decode(body)
        .into_iter()
        .collect()
}

/// Parse a Mailgun event webhook (form-urlencoded legacy or JSON event-data).
/// Requires a valid signature when `signing_key` is non-empty.
pub fn parse_bounce(
    headers: &HashMap<String, String>,
    body: &[u8],
    signing_key: &str,
) -> Result<BounceEvent, String> {
    let _ = headers;
    let text = std::str::from_utf8(body).map_err(|_| "mailgun: body not utf-8")?;
    if text.trim_start().starts_with('{') {
        return parse_bounce_json(text, signing_key);
    }
    let fields = form_fields(body);
    if !signing_key.is_empty() {
        let ts = fields.get("timestamp").map(String::as_str).unwrap_or("");
        let token = fields.get("token").map(String::as_str).unwrap_or("");
        let sig = fields.get("signature").map(String::as_str).unwrap_or("");
        if !verify_signature(signing_key, ts, token, sig) {
            return Err("mailgun: invalid signature".into());
        }
    }
    let event = fields
        .get("event")
        .cloned()
        .unwrap_or_else(|| "unknown".into());
    let recipient = fields
        .get("recipient")
        .cloned()
        .filter(|s| !s.is_empty())
        .ok_or("mailgun: missing recipient")?;
    let severity = fields.get("severity").map(String::as_str).unwrap_or("");
    let kind = bounce_kind(&event, severity);
    let event_id = fields
        .get("Message-Id")
        .or_else(|| fields.get("message-id"))
        .or_else(|| fields.get("token"))
        .cloned()
        .unwrap_or_else(|| format!("{event}:{recipient}"));
    Ok(BounceEvent {
        event_id,
        event_type: event,
        recipient,
        kind,
        reason: fields
            .get("reason")
            .cloned()
            .or_else(|| fields.get("error").cloned()),
    })
}

fn parse_bounce_json(text: &str, signing_key: &str) -> Result<BounceEvent, String> {
    let v: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("mailgun: bad json: {e}"))?;
    if !signing_key.is_empty() {
        let sig = &v["signature"];
        let ts = sig["timestamp"].as_str().unwrap_or("");
        let token = sig["token"].as_str().unwrap_or("");
        let signature = sig["signature"].as_str().unwrap_or("");
        if !verify_signature(signing_key, ts, token, signature) {
            return Err("mailgun: invalid signature".into());
        }
    }
    let ev = &v["event-data"];
    let event = ev["event"].as_str().unwrap_or("unknown").to_string();
    let recipient = ev["recipient"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or("mailgun: missing recipient")?
        .to_string();
    let severity = ev["severity"].as_str().unwrap_or("");
    let event_id = ev["id"]
        .as_str()
        .or_else(|| ev["message"]["headers"]["message-id"].as_str())
        .unwrap_or(&recipient)
        .to_string();
    Ok(BounceEvent {
        event_id,
        event_type: event.clone(),
        recipient,
        kind: bounce_kind(&event, severity),
        reason: ev["delivery-status"]["message"]
            .as_str()
            .or_else(|| ev["reason"].as_str())
            .map(str::to_string),
    })
}

fn bounce_kind(event: &str, severity: &str) -> String {
    match event {
        "failed" if severity == "permanent" || severity.is_empty() => "hard".into(),
        "failed" => "soft".into(),
        "rejected" | "bounced" => "hard".into(),
        "complained" => "complaint".into(),
        _ => "other".into(),
    }
}

/// Constant-time helper used by tests to build expected signatures.
pub fn sign_for_tests(signing_key: &str, timestamp: &str, token: &str) -> String {
    hex::encode(hmac_sha256(
        signing_key.as_bytes(),
        format!("{timestamp}{token}").as_bytes(),
    ))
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
    async fn send_posts_form_to_messages() {
        let t = MockTransport::new();
        t.push(200, r#"{"id":"<msg@mailgun>","message":"Queued"}"#);
        let m = MailgunMailer::new(
            "key-test",
            "mg.example.test",
            "Pelty <noreply@example.test>",
            false,
            Arc::new(t.clone()),
        );
        m.send(&email()).await.unwrap();
        let r = &t.requests()[0];
        assert_eq!(r.method, "POST");
        assert_eq!(r.url, "https://api.mailgun.net/v3/mg.example.test/messages");
        assert!(r.header("Authorization").unwrap().starts_with("Basic "));
        assert!(r.body.contains("to=ana%40example.test"));
        assert!(r.body.contains("subject=Hello"));
        assert!(r.body.contains("html=%3Cp%3Ehi%3C%2Fp%3E"));
    }

    #[tokio::test]
    async fn eu_region_and_sandbox_base_override() {
        let t = MockTransport::new();
        t.push(200, "{}");
        let m = MailgunMailer::new("k", "d.example", "a@b.c", true, Arc::new(t.clone()))
            .with_base("http://127.0.0.1:9");
        // with_base wins over eu default
        let _ = m.send(&email()).await;
        assert!(t.requests()[0].url.starts_with("http://127.0.0.1:9/v3/"));
    }

    #[tokio::test]
    async fn provider_errors_surface() {
        let t = MockTransport::new();
        t.push(401, r#"{"message":"Unauthorized"}"#);
        let m = MailgunMailer::new("bad", "d.example", "a@b.c", false, Arc::new(t));
        let err = m.send(&email()).await.unwrap_err();
        assert!(err.contains("401"), "{err}");
    }

    #[test]
    fn bounce_form_signature_and_hard_fail() {
        let key = "whsec_test";
        let ts = "1700000000";
        let token = "tok123";
        let sig = sign_for_tests(key, ts, token);
        let body = form_encode(&[
            ("timestamp", ts.into()),
            ("token", token.into()),
            ("signature", sig),
            ("event", "failed".into()),
            ("severity", "permanent".into()),
            ("recipient", "bad@example.test".into()),
            ("reason", "mailbox missing".into()),
            ("Message-Id", "<id1>".into()),
        ]);
        let ev = parse_bounce(&HashMap::new(), body.as_bytes(), key).unwrap();
        assert_eq!(ev.kind, "hard");
        assert_eq!(ev.recipient, "bad@example.test");
        assert_eq!(ev.event_id, "<id1>");
        assert!(parse_bounce(&HashMap::new(), body.as_bytes(), "wrong").is_err());
    }

    #[test]
    fn bounce_json_event_data() {
        let key = "k";
        let ts = "1";
        let token = "t";
        let sig = sign_for_tests(key, ts, token);
        let body = format!(
            r#"{{"signature":{{"timestamp":"{ts}","token":"{token}","signature":"{sig}"}},"event-data":{{"event":"complained","id":"ev9","recipient":"x@y.z","severity":"permanent"}}}}"#
        );
        let ev = parse_bounce(&HashMap::new(), body.as_bytes(), key).unwrap();
        assert_eq!(ev.kind, "complaint");
        assert_eq!(ev.event_id, "ev9");
    }
}
