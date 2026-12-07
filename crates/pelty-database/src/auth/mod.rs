//! Identity repositories: users, staff, sessions, MFA, passkeys, API keys, OAuth, SAML/SSO and security settings.
//!
//! Re-exported at the crate root. Covered by the auth_* integration tests.

pub mod api_keys;
pub mod mfa;
pub mod oauth_provider;
pub mod passkeys;
pub mod password_expiry;
pub mod saml;
pub mod security;
pub mod security_questions;
pub mod sessions;
pub mod sso;
pub mod staff;
pub mod user_tokens;
pub mod users;
