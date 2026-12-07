//! Outbound SMS: a pluggable [`SmsSender`] trait with Twilio, generic HTTP,
//! log and in-memory implementations. Delivery is queued by `pelty-api`
//! (`sms.send`); providers here only build/send HTTP.
use serde::{Deserialize, Serialize};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// One outbound SMS (GSM-7 / UCS-2 length is the caller's concern).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmsMessage {
    pub to: String,
    pub body: String,
}

/// Pluggable SMS transport. Implementations must not dial when given a mock
/// HTTP client — production wiring injects the shared SSRF-guarded transport.
pub trait SmsSender: Send + Sync {
    fn send<'a>(&'a self, msg: &'a SmsMessage) -> BoxFuture<'a, Result<(), String>>;
    fn name(&self) -> &'static str;
}

/// Minimal HTTP client surface so this crate does not depend on payments.
pub trait SmsHttp: Send + Sync {
    fn send(
        &self,
        method: &'static str,
        url: String,
        headers: Vec<(String, String)>,
        body: String,
    ) -> BoxFuture<'_, Result<(u16, String), String>>;
}

/// Twilio Messages API (`POST /2010-04-01/Accounts/{sid}/Messages.json`).
pub struct TwilioSms {
    account_sid: String,
    auth_token: String,
    from: String,
    /// Override for tests / regional proxies. Default: Twilio US API.
    api_base: String,
    http: Arc<dyn SmsHttp>,
}

impl TwilioSms {
    pub fn new(
        account_sid: impl Into<String>,
        auth_token: impl Into<String>,
        from: impl Into<String>,
        http: Arc<dyn SmsHttp>,
    ) -> Self {
        Self {
            account_sid: account_sid.into(),
            auth_token: auth_token.into(),
            from: from.into(),
            api_base: "https://api.twilio.com".into(),
            http,
        }
    }

    pub fn with_base(mut self, base: impl Into<String>) -> Self {
        self.api_base = base.into().trim_end_matches('/').to_string();
        self
    }

    fn auth_header(&self) -> String {
        use base64::Engine;
        format!(
            "Basic {}",
            base64::engine::general_purpose::STANDARD.encode(format!(
                "{}:{}",
                self.account_sid, self.auth_token
            ))
        )
    }

    pub fn request_parts(&self, msg: &SmsMessage) -> (String, Vec<(String, String)>, String) {
        let url = format!(
            "{}/2010-04-01/Accounts/{}/Messages.json",
            self.api_base,
            percent_encode(&self.account_sid)
        );
        let body = form_encode(&[
            ("To", msg.to.clone()),
            ("From", self.from.clone()),
            ("Body", msg.body.clone()),
        ]);
        let headers = vec![
            ("Authorization".into(), self.auth_header()),
            (
                "Content-Type".into(),
                "application/x-www-form-urlencoded".into(),
            ),
        ];
        (url, headers, body)
    }
}

impl SmsSender for TwilioSms {
    fn send<'a>(&'a self, msg: &'a SmsMessage) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            let (url, headers, body) = self.request_parts(msg);
            let (status, resp) = self.http.send("POST", url, headers, body).await?;
            if (200..300).contains(&status) {
                Ok(())
            } else {
                Err(format!(
                    "twilio HTTP {status}: {}",
                    resp.chars().take(200).collect::<String>()
                ))
            }
        })
    }
    fn name(&self) -> &'static str {
        "twilio"
    }
}

/// Generic HTTP SMS gateway: `POST` JSON `{"to","body"}` to a configured URL.
pub struct HttpSms {
    url: String,
    /// Optional `Authorization` header value (e.g. `Bearer …`).
    auth_header: Option<String>,
    http: Arc<dyn SmsHttp>,
}

impl HttpSms {
    pub fn new(
        url: impl Into<String>,
        auth_header: Option<String>,
        http: Arc<dyn SmsHttp>,
    ) -> Self {
        Self {
            url: url.into(),
            auth_header,
            http,
        }
    }

    pub fn request_parts(&self, msg: &SmsMessage) -> (String, Vec<(String, String)>, String) {
        let mut headers = vec![("Content-Type".into(), "application/json".into())];
        if let Some(a) = &self.auth_header {
            if !a.is_empty() {
                headers.push(("Authorization".into(), a.clone()));
            }
        }
        let body = serde_json::json!({ "to": msg.to, "body": msg.body }).to_string();
        (self.url.clone(), headers, body)
    }
}

impl SmsSender for HttpSms {
    fn send<'a>(&'a self, msg: &'a SmsMessage) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            let (url, headers, body) = self.request_parts(msg);
            let (status, resp) = self.http.send("POST", url, headers, body).await?;
            if (200..300).contains(&status) {
                Ok(())
            } else {
                Err(format!(
                    "sms_http HTTP {status}: {}",
                    resp.chars().take(200).collect::<String>()
                ))
            }
        })
    }
    fn name(&self) -> &'static str {
        "http"
    }
}

/// Development fallback when SMS is disabled: accepts and logs.
pub struct LogSms;
impl SmsSender for LogSms {
    fn send<'a>(&'a self, msg: &'a SmsMessage) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            tracing::warn!(to = %msg.to, "SMS not configured; message not delivered");
            Ok(())
        })
    }
    fn name(&self) -> &'static str {
        "log"
    }
}

/// Test sender: records messages in memory.
#[derive(Default, Clone)]
pub struct MemorySms {
    pub sent: Arc<Mutex<Vec<SmsMessage>>>,
    pub fail: Arc<Mutex<Option<String>>>,
}

impl MemorySms {
    pub fn take(&self) -> Vec<SmsMessage> {
        std::mem::take(&mut *self.sent.lock().unwrap_or_else(|p| p.into_inner()))
    }
}

impl SmsSender for MemorySms {
    fn send<'a>(&'a self, msg: &'a SmsMessage) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            if let Some(err) = self
                .fail
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .clone()
            {
                return Err(err);
            }
            self.sent
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .push(msg.clone());
            Ok(())
        })
    }
    fn name(&self) -> &'static str {
        "memory"
    }
}

/// In-memory HTTP for unit tests of Twilio / HTTP builders.
#[derive(Default, Clone)]
pub struct MemorySmsHttp {
    pub sent: Arc<Mutex<Vec<(String, String, Vec<(String, String)>, String)>>>,
    pub status: u16,
    pub body: String,
}

impl MemorySmsHttp {
    pub fn ok() -> Self {
        Self {
            status: 200,
            body: "{}".into(),
            ..Default::default()
        }
    }
}

impl SmsHttp for MemorySmsHttp {
    fn send(
        &self,
        method: &'static str,
        url: String,
        headers: Vec<(String, String)>,
        body: String,
    ) -> BoxFuture<'_, Result<(u16, String), String>> {
        Box::pin(async move {
            self.sent
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .push((method.into(), url, headers, body));
            Ok((self.status, self.body.clone()))
        })
    }
}

fn form_encode(pairs: &[(&str, String)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", percent_encode(k), percent_encode(v)))
        .collect::<Vec<_>>()
        .join("&")
}

fn percent_encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            b' ' => "+".into(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Cap SMS body length (WHMCS-style single segment budget).
pub fn truncate_body(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn twilio_builds_form_and_posts() {
        let http = Arc::new(MemorySmsHttp::ok());
        let sms = TwilioSms::new("ACsid", "tok", "+15551234567", http.clone())
            .with_base("https://sms.test");
        let msg = SmsMessage {
            to: "+40712345678".into(),
            body: "Invoice 1 is due".into(),
        };
        sms.send(&msg).await.unwrap();
        let sent = http.sent.lock().unwrap().clone();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].0, "POST");
        assert!(sent[0].1.contains("/Accounts/ACsid/Messages.json"));
        assert!(sent[0].3.contains("To=%2B40712345678"));
        assert!(sent[0].3.contains("From=%2B15551234567"));
        assert!(sent[0].3.contains("Body=Invoice+1+is+due"));
        let auth = sent[0]
            .2
            .iter()
            .find(|(k, _)| k == "Authorization")
            .map(|(_, v)| v.clone())
            .unwrap();
        assert!(auth.starts_with("Basic "));
    }

    #[tokio::test]
    async fn http_sms_posts_json() {
        let http = Arc::new(MemorySmsHttp::ok());
        let sms = HttpSms::new(
            "https://gateway.example/sms",
            Some("Bearer secret".into()),
            http.clone(),
        );
        sms.send(&SmsMessage {
            to: "+1".into(),
            body: "hi".into(),
        })
        .await
        .unwrap();
        let sent = http.sent.lock().unwrap().clone();
        assert_eq!(sent[0].1, "https://gateway.example/sms");
        assert!(sent[0]
            .2
            .iter()
            .any(|(k, v)| k == "Authorization" && v == "Bearer secret"));
        let v: serde_json::Value = serde_json::from_str(&sent[0].3).unwrap();
        assert_eq!(v["to"], "+1");
        assert_eq!(v["body"], "hi");
    }

    #[tokio::test]
    async fn twilio_surfaces_http_errors() {
        let http = Arc::new(MemorySmsHttp {
            status: 401,
            body: r#"{"message":"bad"}"#.into(),
            ..Default::default()
        });
        let sms = TwilioSms::new("AC", "t", "+1", http);
        let err = sms
            .send(&SmsMessage {
                to: "+2".into(),
                body: "x".into(),
            })
            .await
            .unwrap_err();
        assert!(err.contains("401"), "{err}");
    }

    #[tokio::test]
    async fn memory_sms_records() {
        let m = MemorySms::default();
        m.send(&SmsMessage {
            to: "+1".into(),
            body: "a".into(),
        })
        .await
        .unwrap();
        assert_eq!(m.take().len(), 1);
    }

    #[test]
    fn truncates() {
        assert_eq!(truncate_body("abcdef", 3), "abc");
    }
}
