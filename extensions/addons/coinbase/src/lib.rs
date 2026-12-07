//! Coinbase Commerce gateway addon: charges, signed webhooks.
//! The whole gateway lives in [`coinbase`]; this file only exports it to the host.
pub mod coinbase;

#[cfg(all(target_family = "wasm", feature = "export"))]
pelty_addon_sdk::gateway_addon!(coinbase::descriptor, coinbase::factory);
