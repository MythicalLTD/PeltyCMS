//! Shared PeltyCMS CLI library: styled help, addon packaging and signing.
//!
//! The lightweight `pelty-cli` binary exposes addon tooling. The unified
//! `pelty` / `pelty-server` binary reuses this crate for the same commands
//! plus server and user operations.
pub mod addon;
pub mod help;
pub mod style;
pub mod wasm_scaffold;

use std::path::Path;
use std::process::ExitCode;

/// Basename of `argv[0]` (`pelty`, `pelty-server`, `pelty-cli`, …).
pub fn bin_name() -> String {
    std::env::args_os()
        .next()
        .as_ref()
        .map(Path::new)
        .and_then(Path::file_stem)
        .and_then(|s| s.to_str())
        .unwrap_or("pelty")
        .to_string()
}

pub fn wants_help(args: &[String]) -> bool {
    matches!(
        args.first().map(String::as_str),
        None | Some("help") | Some("--help") | Some("-h")
    )
}

/// Run addon tooling and print styled success / failure. Empty error → usage.
pub fn run_addon_cli(bin: &str, args: &[String]) -> ExitCode {
    match addon::run(args) {
        Ok(msg) => {
            style::success(&msg);
            ExitCode::SUCCESS
        }
        Err(e) if e.is_empty() => {
            eprintln!("{}", help::addon_usage_line(bin));
            ExitCode::from(2)
        }
        Err(e) => {
            style::failure(&e);
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_flags() {
        assert!(wants_help(&[]));
        assert!(wants_help(&["help".into()]));
        assert!(wants_help(&["--help".into()]));
        assert!(wants_help(&["-h".into()]));
        assert!(!wants_help(&["addon".into(), "pack".into()]));
    }
}
