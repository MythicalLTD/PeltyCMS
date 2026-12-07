//! Outbound email: a tiny template renderer, the `Mailer` trait and its
//! SMTP / HTTP (Mailgun, Brevo) / log / in-memory implementations. Delivery
//! runs through the job queue (see `pelty-api::worker`), never inline in a request.
pub mod mailer;
pub mod providers;
pub mod template;

pub use mailer::{Email, LogMailer, Mailer, MemoryMailer};
#[cfg(not(target_family = "wasm"))]
pub use mailer::{SmtpMailer, SmtpSecurity};
pub use providers::brevo::{BounceEvent as BrevoBounceEvent, BrevoMailer};
pub use providers::mailgun::{BounceEvent as MailgunBounceEvent, MailgunMailer};
pub use template::{render, render_html, TemplateDef, TEMPLATES};
