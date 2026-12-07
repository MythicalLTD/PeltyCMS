//! HEXONET registrar addon.
//! The whole registrar lives in [`hexonet`]; this file only exports it to the host.
pub mod hexonet;

#[cfg(all(target_family = "wasm", feature = "export"))]
static M: std::sync::LazyLock<hexonet::Hexonet> = std::sync::LazyLock::new(|| {
    hexonet::Hexonet::new(pelty_provisioning::registrars::default_transport())
});
#[cfg(all(target_family = "wasm", feature = "export"))]
pelty_addon_sdk::registrar_addon!(*M, pelty_addon_sdk::serde_json::json!(hexonet::settings()));
