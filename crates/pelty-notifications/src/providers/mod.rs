//! HTTP API mail providers (Mailgun, Brevo). Used when admin settings select
//! an HTTP transport instead of SMTP. Mock-tested with [`pelty_payments::http::MockTransport`].
pub mod brevo;
pub mod mailgun;
