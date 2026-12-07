//! SpamExperts / N-able Mail Assure filtering provisioning addon.
//! The whole module lives in [`spamexperts`]; this file only exports it to the host.
pub mod spamexperts;

#[cfg(all(target_family = "wasm", feature = "export"))]
pelty_addon_sdk::provisioning_addon!(spamexperts::SpamExperts);
