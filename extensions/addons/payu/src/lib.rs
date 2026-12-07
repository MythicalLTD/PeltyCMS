//! PayU (OpenPayU Europe / Romania-style) redirect checkout gateway addon.
//! The whole gateway lives in [`payu`]; this file only exports it to the host.
pub mod payu;

#[cfg(all(target_family = "wasm", feature = "export"))]
pelty_addon_sdk::gateway_addon!(payu::descriptor, payu::factory);
