//! Nuvei (SafeCharge) Payment Page gateway addon.
//! The whole gateway lives in [`nuvei`]; this file only exports it to the host.
pub mod nuvei;

#[cfg(all(target_family = "wasm", feature = "export"))]
pelty_addon_sdk::gateway_addon!(nuvei::descriptor, nuvei::factory);
