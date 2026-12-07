//! Skrill (Moneybookers) gateway addon: Quick Checkout prepare, MD5 status
//! callbacks, and MQI refunds. The whole gateway lives in [`skrill`]; this
//! file only exports it to the host.
pub mod skrill;

#[cfg(all(target_family = "wasm", feature = "export"))]
pelty_addon_sdk::gateway_addon!(skrill::descriptor, skrill::factory);
