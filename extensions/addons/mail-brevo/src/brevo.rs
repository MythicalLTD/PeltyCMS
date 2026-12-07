//! Re-export Brevo HTTP mailer + bounce parsing from core (`pelty-notifications`).
//! Addon crates keep a local module path so WASM export and marketplace packaging
//! match peer gateways; implementation lives in the host crate and is mock-tested there.
pub use pelty_notifications::providers::brevo::*;

#[cfg(test)]
mod tests {
    use super::*;
    use pelty_notifications::mailer::{Email, Mailer};
    use pelty_payments::http::MockTransport;
    use std::collections::HashMap;
    use std::sync::Arc;

    #[tokio::test]
    async fn reexport_send_and_bounce() {
        let t = MockTransport::new();
        t.push(201, r#"{"messageId":"<x>"}"#);
        let m = BrevoMailer::new("k", "a@b.c", "Pelty", Arc::new(t.clone()));
        m.send(&Email {
            to: "ana@example.test".into(),
            subject: "s".into(),
            text: "t".into(),
            html: "<p>t</p>".into(),
            list_unsubscribe: None,
        })
        .await
        .unwrap();
        assert!(t.requests()[0].url.ends_with("/v3/smtp/email"));
        let mut h = HashMap::new();
        h.insert("authorization".into(), "Bearer secret".into());
        let ev = parse_bounce(
            &h,
            br#"{"event":"hard_bounce","email":"bad@example.test","id":7}"#,
            "secret",
        )
        .unwrap();
        assert_eq!(ev.kind, "hard");
        assert_eq!(ev.event_id, "7");
    }
}
