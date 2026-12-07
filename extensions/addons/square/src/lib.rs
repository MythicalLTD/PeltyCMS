//! Square gateway addon: Checkout payment links, signed webhooks, refunds.
//! The whole gateway lives in [`square`]; this file only exports it to the host.
pub mod square;

#[cfg(all(target_family = "wasm", feature = "export"))]
pelty_addon_sdk::gateway_addon!(square::descriptor, square::factory);
