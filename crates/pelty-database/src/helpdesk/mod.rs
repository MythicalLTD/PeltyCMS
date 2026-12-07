//! Support repositories: tickets and their statuses/SLA/macros/attachments, live chat, satisfaction, network status, announcements, downloads and projects.
//!
//! Re-exported at the crate root. Covered by the support/tickets integration tests.

pub mod appointments;
pub mod downloads;
pub mod live_chat;
pub(crate) mod live_chat_ext;
pub mod network_status;
pub mod network_status_subs;
pub mod noticeboard;
pub mod projects;
pub mod satisfaction;
pub mod support;
pub mod support_ext;
pub mod ticket_attachments;
pub mod ticket_followups;
pub mod ticket_macros;
pub mod ticket_sla;
pub mod ticket_statuses;
pub mod ticket_tags;
pub mod tickets;
pub mod tickets_service;
pub use tickets_service::TicketService;
//! Support repositories: tickets and their statuses/SLA/macros/attachments, live chat, satisfaction, network status, client announcements, downloads and projects.
pub mod client_announcements;
pub mod department_hours;
pub mod client_banners;
pub mod ticket_cc;
