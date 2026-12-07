//! Softaculous Remote provisioning addon.
//! The whole module lives in [`softaculous`]; this file only exports it to the host.
pub mod installer;
pub mod softaculous;

#[cfg(all(target_family = "wasm", feature = "export"))]
pelty_addon_sdk::provisioning_addon!(softaculous::Softaculous);
