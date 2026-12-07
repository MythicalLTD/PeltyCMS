//! Checkout.com Hosted Payments Page gateway addon.
//! The whole gateway lives in [`checkout`]; this file only exports it to the host.
pub mod checkout;

#[cfg(all(target_family = "wasm", feature = "export"))]
pelty_addon_sdk::gateway_addon!(checkout::descriptor, checkout::factory);
