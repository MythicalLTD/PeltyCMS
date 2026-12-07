//! Client repositories: customers, workspaces, groups, KYC, GDPR, fraud checks and affiliates.
//!
//! Re-exported at the crate root. Covered by the clients/customers integration tests.

pub mod affiliate_extras;
pub mod affiliate_fields;
pub mod affiliates;
pub mod avatars;
pub mod banned_emails;
pub mod client_documents;
pub mod client_extras;
pub mod client_group_rules;
pub mod client_groups;
pub mod customer_workspace;
pub mod customers;
pub mod customers_service;
pub mod fraud;
pub mod gdpr;
pub mod inactive_clients;
pub mod kyc;
pub mod login_history;
pub use customers_service::ClientService;
