//! Amazon Pay (Checkout v2) gateway addon.
//! The whole gateway lives in [`amazon_pay`]; this file only exports it to the host.
pub mod amazon_pay;

#[cfg(all(target_family = "wasm", feature = "export"))]
pelty_addon_sdk::gateway_addon!(amazon_pay::descriptor, amazon_pay::factory);
