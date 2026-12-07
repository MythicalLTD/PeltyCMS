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
//! Outbound email and SMS: template renderer, `Mailer` / `SmsSender` traits
//! and SMTP / Twilio / HTTP / log / in-memory implementations. Delivery runs
//! through the job queue (see `pelty-api::worker`), never inline in a request.
pub mod sms;
pub use mailer::{Email, LogMailer, Mailer, MemoryMailer, SmtpMailer, SmtpSecurity};
pub use sms::{
    truncate_body, HttpSms, LogSms, MemorySms, MemorySmsHttp, SmsHttp, SmsMessage, SmsSender,
    TwilioSms,
};
