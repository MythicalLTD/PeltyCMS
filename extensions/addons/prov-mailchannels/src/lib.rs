//! MailChannels Inbound Filtering provisioning addon.
//! The whole module lives in [`mailchannels`]; this file only exports it to the host.
pub mod mailchannels;

#[cfg(all(target_family = "wasm", feature = "export"))]
pelty_addon_sdk::provisioning_addon!(mailchannels::MailChannels);
