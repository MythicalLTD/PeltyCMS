//! PaySafeCard gateway addon: REST v1 initiate payment, capture, notifications.
//! The whole gateway lives in [`paysafecard`]; this file only exports it to the host.
pub mod paysafecard;

#[cfg(all(target_family = "wasm", feature = "export"))]
pelty_addon_sdk::gateway_addon!(paysafecard::descriptor, paysafecard::factory);
