//! `pelty-cli` — lightweight addon packaging CLI.
//!
//! Prefer the unified `pelty` / `pelty-server` binary for server ops, users and
//! the same addon commands. This binary stays for developer / xtask workflows.
//!
//! ```text
//! pelty-cli addon scaffold <id> [--kind plugin] [--engine <engine>] [--name "My addon"] [--dir .]
//! pelty-cli addon wasm-scaffold <id> --kind K [--lang rust|c|tinygo] [--name N] [--dir D] [--sdk PATH]
//! pelty-cli addon hash <dir>
//! pelty-cli addon validate <dir|zip>
//! pelty-cli addon pack <dir> [-o out.zip]
//! pelty-cli addon keygen <private.pk8> --key-id ID --public-out trusted-keys.json
//! pelty-cli addon sign <dir> --key <private.pk8> --key-id ID
//! pelty-cli addon verify <dir|zip> --trusted-keys trusted-keys.json [--require-signed]
//! ```
use pelty_cli::{addon, bin_name, help, run_addon_cli, style, wants_help};
use std::process::ExitCode;

fn main() -> ExitCode {
    let bin = bin_name();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if wants_help(&args) {
        help::print(&bin, env!("CARGO_PKG_VERSION"), help::HelpScope::AddonOnly);
        return ExitCode::SUCCESS;
    }
    if matches!(
        args.first().map(String::as_str),
        Some("--version") | Some("-V") | Some("version")
    ) {
        println!("pelty-cli {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    if !addon::is_addon_invocation(&args) {
        style::failure(&format!(
            "unknown command; {bin} only ships addon tooling — use `pelty` / `pelty-server` for everything else"
        ));
        help::print(&bin, env!("CARGO_PKG_VERSION"), help::HelpScope::AddonOnly);
        return ExitCode::from(2);
    }
    run_addon_cli(&bin, &args)
}
