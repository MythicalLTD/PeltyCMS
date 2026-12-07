//! Braintree gateway addon: GraphQL redirect checkout, signed webhooks, refunds.
//! The whole gateway lives in [`braintree`]; this file only exports it to the host.
pub mod braintree;

#[cfg(all(target_family = "wasm", feature = "export"))]
pelty_addon_sdk::gateway_addon!(braintree::descriptor, braintree::factory);
