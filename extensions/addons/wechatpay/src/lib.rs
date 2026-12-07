//! WeChat Pay gateway addon: APIv3 H5 transactions + refunds (sandbox-first).
//! The whole gateway lives in [`wechatpay`]; this file only exports it to the host.
pub mod wechatpay;

#[cfg(all(target_family = "wasm", feature = "export"))]
pelty_addon_sdk::gateway_addon!(wechatpay::descriptor, wechatpay::factory);
