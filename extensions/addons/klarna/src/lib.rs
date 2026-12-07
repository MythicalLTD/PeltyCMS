//! Klarna gateway addon: Payments + Hosted Payment Page + Order Management.
//! The whole gateway lives in [`klarna`]; this file only exports it to the host.
pub mod klarna;

#[cfg(all(target_family = "wasm", feature = "export"))]
pelty_addon_sdk::gateway_addon!(klarna::descriptor, klarna::factory);
