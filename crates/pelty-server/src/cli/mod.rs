//! Unified CLI surface shared by the `pelty` and `pelty-server` binaries.
//!
//! Addon packaging is delegated to `pelty_cli`; user management, settings,
//! backups, audit, extensions and status live here.
pub mod audit;
pub mod backups;
pub mod extensions;
pub mod login;
pub mod settings;
pub mod status;
pub mod users;

use pelty_cli::help;
use pelty_core::config::Config;
use std::process::ExitCode;

pub fn print_help(bin: &str) {
    help::print(bin, env!("CARGO_PKG_VERSION"));
}

pub fn print_version(bin: &str) {
    println!(
        "{} {} ({})",
        bin,
        env!("CARGO_PKG_VERSION"),
        crate::update::TARGET
    );
}

/// Handle `help` / `--help` / `-h` without touching the database.
/// Bare argv (no args) still means `serve`, so it is not treated as help.
pub fn maybe_help(bin: &str, args: &[String]) -> Option<ExitCode> {
    match args.first().map(String::as_str) {
        Some("help") | Some("--help") | Some("-h") => {
            print_help(bin);
            Some(ExitCode::SUCCESS)
        }
        _ => None,
    }
}

/// Handle `addon …` without bootstrap / database.
pub fn maybe_addon(bin: &str, args: &[String]) -> Option<ExitCode> {
    if pelty_cli::addon::is_addon_invocation(args) {
        return Some(pelty_cli::run_addon_cli(bin, args));
    }
    None
}

type BoxErr = Box<dyn std::error::Error + Send + Sync>;

/// Dispatch one-shot management commands that need a database.
pub async fn dispatch_manage(cfg: Config, args: &[&str]) -> Result<(), BoxErr> {
    if args == ["tui"] {
        return crate::tui::run(cfg).await;
    }
    if users::is_user_invocation(args) {
        return users::exec(cfg, users::parse(args)?).await;
    }
    if settings::is_settings_invocation(args) {
        return settings::exec(cfg, settings::parse(args)?).await;
    }
    if backups::is_backup_invocation(args) {
        return backups::exec(cfg, backups::parse(args)?).await;
    }
    if audit::is_audit_invocation(args) {
        return audit::exec(cfg, audit::parse(args)?).await;
    }
    if extensions::is_extensions_invocation(args) {
        return extensions::exec(cfg, extensions::parse(args)?).await;
    }
    if status::is_status_invocation(args) {
        return status::exec(cfg).await;
    }
    Err(String::new().into())
}

pub fn is_manage_invocation(args: &[&str]) -> bool {
    args == ["tui"]
        || users::is_user_invocation(args)
        || settings::is_settings_invocation(args)
        || backups::is_backup_invocation(args)
        || audit::is_audit_invocation(args)
        || extensions::is_extensions_invocation(args)
        || status::is_status_invocation(args)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_short_circuits() {
        assert!(
            maybe_help("pelty", &[]).is_none(),
            "no args still means serve"
        );
        assert!(maybe_help("pelty", &["--help".into()]).is_some());
        assert!(maybe_help("pelty", &["help".into()]).is_some());
        assert!(maybe_help("pelty", &["serve".into()]).is_none());
    }

    #[test]
    fn addon_short_circuits() {
        let args = vec!["addon".to_string(), "hash".to_string()];
        assert!(maybe_addon("pelty", &args).is_some());
        assert!(maybe_addon("pelty", &["user".into(), "list".into()]).is_none());
    }

    #[test]
    fn manage_detection() {
        assert!(is_manage_invocation(&["user", "list"]));
        assert!(is_manage_invocation(&["settings", "get", "x"]));
        assert!(is_manage_invocation(&["setting", "list"]));
        assert!(is_manage_invocation(&["backup", "create"]));
        assert!(is_manage_invocation(&["backups", "list"]));
        assert!(is_manage_invocation(&["audit", "list"]));
        assert!(is_manage_invocation(&["extensions", "list"]));
        assert!(is_manage_invocation(&["ext", "enable", "stripe"]));
        assert!(is_manage_invocation(&["installed-addons", "list"]));
        assert!(is_manage_invocation(&["status"]));
        assert!(is_manage_invocation(&["doctor"]));
        assert!(is_manage_invocation(&["admin", "create", "a@b.co"]));
        assert!(is_manage_invocation(&["admin", "login"]));
        assert!(!is_manage_invocation(&["serve"]));
        assert!(!is_manage_invocation(&["migrate"]));
        assert!(!is_manage_invocation(&["admin", "migrate"]));
        assert!(!is_manage_invocation(&[]));
    }

    #[test]
    fn version_prints() {
        print_version("pelty");
        print_version("pelty-server");
    }

    #[test]
    fn help_aliases() {
        assert!(maybe_help("pelty", &["-h".into()]).is_some());
        assert!(maybe_help("pelty", &["user".into(), "list".into()]).is_none());
    }

    #[test]
    fn print_help_does_not_panic() {
        print_help("pelty");
        print_help("pelty-server");
    }

    #[test]
    fn addon_bare_invocation_is_handled() {
        assert!(maybe_addon("pelty", &["addon".into()]).is_some());
        assert!(maybe_addon("pelty", &["addon".into(), "hash".into()]).is_some());
    }
}
