//! Messaging HTTP routes: email templates and log, SMTP, HTTP mail providers, campaigns, link tracking, webhook endpoints and inbound webhooks.
//!
//! Each submodule exposes `router()`-style functions merged in `routes::api_router`; old paths like
//! `crate::routes::<module>` keep working through re-exports in `routes/mod.rs`.
//! Covered by the pelty-api integration tests for these domains and by pelty-docs route inventory tests.

pub mod campaigns;
pub mod email_log;
pub mod email_templates;
pub mod link_tracking;
pub mod mail_providers;
pub mod smtp;
pub mod webhook_endpoints;
pub mod webhooks;
//! Messaging HTTP routes: email templates and log, SMTP, SMS, campaigns, link tracking, webhook endpoints and inbound webhooks.
pub mod sms_settings;
pub mod sms_log;
