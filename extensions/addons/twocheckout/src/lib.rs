//! 2Checkout (Verifone) REST 6.0 gateway addon.
//! The whole gateway lives in [`twocheckout`]; this file only exports it to the host.
pub mod twocheckout;

#[cfg(all(target_family = "wasm", feature = "export"))]
pelty_addon_sdk::gateway_addon!(twocheckout::descriptor, twocheckout::factory);
