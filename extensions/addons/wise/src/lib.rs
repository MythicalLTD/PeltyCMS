//! Wise (TransferWise) gateway addon: quotes, payouts/transfers, webhook stub.
//! The whole gateway lives in [`wise`]; this file only exports it to the host.
pub mod wise;

#[cfg(all(target_family = "wasm", feature = "export"))]
pelty_addon_sdk::gateway_addon!(wise::descriptor, wise::factory);
