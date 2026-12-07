//! cPanel / WHM provisioning addon.
//! The whole module lives in [`cpanel`]; Softaculous/Installatron helpers in [`installer`].
pub mod cpanel;
pub mod installer;

#[cfg(all(target_family = "wasm", feature = "export"))]
pelty_addon_sdk::provisioning_addon!(cpanel::Cpanel);
