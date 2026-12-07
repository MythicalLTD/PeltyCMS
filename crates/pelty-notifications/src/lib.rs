//! Outbound email and SMS: template renderer, `Mailer` / `SmsSender` traits
//! and SMTP / Twilio / HTTP / log / in-memory implementations. Delivery runs
//! through the job queue (see `pelty-api::worker`), never inline in a request.
pub mod mailer;
pub mod sms;
pub mod template;

pub use mailer::{Email, LogMailer, Mailer, MemoryMailer, SmtpMailer, SmtpSecurity};
pub use sms::{
    truncate_body, HttpSms, LogSms, MemorySms, MemorySmsHttp, SmsHttp, SmsMessage, SmsSender,
    TwilioSms,
};
pub use template::{render, render_html, TemplateDef, TEMPLATES};
