//! Realtime Register registrar addon.
//! The whole registrar lives in [`realtimeregister`]; this file only exports it to the host.
pub mod realtimeregister;

#[cfg(all(target_family = "wasm", feature = "export"))]
static M: std::sync::LazyLock<realtimeregister::RealtimeRegister> =
    std::sync::LazyLock::new(|| {
        realtimeregister::RealtimeRegister::new(pelty_provisioning::registrars::default_transport())
    });
#[cfg(all(target_family = "wasm", feature = "export"))]
pelty_addon_sdk::registrar_addon!(
    *M,
    pelty_addon_sdk::serde_json::json!(realtimeregister::settings())
);
