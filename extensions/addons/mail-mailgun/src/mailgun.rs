//! Re-export Mailgun HTTP mailer + bounce parsing from core (`pelty-notifications`).
//! Addon crates keep a local module path so WASM export and marketplace packaging
//! match peer gateways; implementation lives in the host crate and is mock-tested there.
pub use pelty_notifications::providers::mailgun::*;

#[cfg(test)]
mod tests {
    use super::*;
    use pelty_notifications::mailer::{Email, Mailer};
    use pelty_payments::http::MockTransport;
    use std::sync::Arc;

    #[tokio::test]
    async fn reexport_send_and_bounce() {
        let t = MockTransport::new();
        t.push(200, r#"{"id":"<x>"}"#);
        let m = MailgunMailer::new("k", "mg.example", "a@b.c", false, Arc::new(t.clone()));
        m.send(&Email {
            to: "ana@example.test".into(),
            subject: "s".into(),
            text: "t".into(),
            html: "<p>t</p>".into(),
            list_unsubscribe: None,
        })
        .await
        .unwrap();
        assert!(t.requests()[0].url.contains("/v3/mg.example/messages"));
        let sig = sign_for_tests("wh", "1", "tok");
        let body = pelty_payments::http::form_encode(&[
            ("timestamp", "1".into()),
            ("token", "tok".into()),
            ("signature", sig),
            ("event", "failed".into()),
            ("severity", "permanent".into()),
            ("recipient", "bad@example.test".into()),
        ]);
        let ev = parse_bounce(&Default::default(), body.as_bytes(), "wh").unwrap();
        assert_eq!(ev.kind, "hard");
    }
}
