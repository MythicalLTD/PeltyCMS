//! Paystack gateway addon: Transaction Initialize, signed webhooks, refunds.
//! The whole gateway lives in [`paystack`]; this file only exports it to the host.
pub mod paystack;

#[cfg(all(target_family = "wasm", feature = "export"))]
pelty_addon_sdk::gateway_addon!(paystack::descriptor, paystack::factory);
