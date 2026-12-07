//! BitPay gateway addon: invoice checkout, IPN stubs, refund stubs.
//! The whole gateway lives in [`bitpay`]; this file only exports it to the host.
pub mod bitpay;

#[cfg(all(target_family = "wasm", feature = "export"))]
pelty_addon_sdk::gateway_addon!(bitpay::descriptor, bitpay::factory);
