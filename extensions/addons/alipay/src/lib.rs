//! Alipay gateway addon: OpenAPI page-pay + trade query/refund (sandbox-first).
//! The whole gateway lives in [`alipay`]; this file only exports it to the host.
pub mod alipay;

#[cfg(all(target_family = "wasm", feature = "export"))]
pelty_addon_sdk::gateway_addon!(alipay::descriptor, alipay::factory);
