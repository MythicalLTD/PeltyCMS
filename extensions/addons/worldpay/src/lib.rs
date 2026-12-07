//! Access Worldpay hosted payment pages gateway addon.
//! The whole gateway lives in [`worldpay`]; this file only exports it to the host.
pub mod worldpay;

#[cfg(all(target_family = "wasm", feature = "export"))]
pelty_addon_sdk::gateway_addon!(worldpay::descriptor, worldpay::factory);
