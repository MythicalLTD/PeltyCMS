//! SEPA Direct Debit gateway addon (WHMCS-parity starter): local mandate
//! instructions, signed settlement webhook stub. The whole gateway lives in
//! [`sepa`]; this file only exports it to the host.
pub mod sepa;

#[cfg(all(target_family = "wasm", feature = "export"))]
pelty_addon_sdk::gateway_addon!(sepa::descriptor, sepa::factory);
