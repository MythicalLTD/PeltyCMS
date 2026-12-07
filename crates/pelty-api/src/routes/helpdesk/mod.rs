//! Support HTTP routes: tickets (statuses, SLA, macros, attachments, AI), live chat, network status, downloads, knowledge content and projects.
//!
//! Each submodule exposes `router()`-style functions merged in `routes::api_router`; old paths like
//! `crate::routes::<module>` keep working through re-exports in `routes/mod.rs`.
//! Covered by the pelty-api integration tests for these domains and by pelty-docs route inventory tests.

pub mod appointments;
pub mod content;
pub mod downloads;
pub mod live_chat;
pub mod network_status;
pub mod projects;
pub mod support;
pub mod support_ext;
pub mod ticket_ai;
pub mod ticket_attachments;
pub mod ticket_followups;
pub mod ticket_macros;
pub mod ticket_sla;
pub mod ticket_statuses;
pub mod ticket_tags;
pub mod tickets;
//! Support HTTP routes: tickets (statuses, SLA, macros, attachments, AI), live chat, network status, downloads, knowledge content, client announcements and projects.
pub mod client_announcements;
pub mod attachment_scan;
pub mod client_banners;
pub mod ticket_cc;
