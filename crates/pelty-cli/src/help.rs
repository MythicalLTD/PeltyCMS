//! Unified help text for `pelty` / `pelty-server` / `pelty-cli`.
use crate::style;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HelpScope {
    /// Full product CLI (`pelty` / `pelty-server`).
    All,
    /// Lightweight addon binary only.
    AddonOnly,
}

pub fn print(bin: &str, version: &str, scope: HelpScope) {
    style::print_banner(bin, version);
    match scope {
        HelpScope::All => print_all(bin),
        HelpScope::AddonOnly => print_addon_only(bin),
    }
    println!();
    style::tip(
        "Unknown flags print usage. Interactive prompts use the same ColorfulTheme as `setup`.",
    );
    style::tip(
        "Packages (root): `curl …/install.sh | sudo sh -s -- --package` or apt/dnf `peltycms`.",
    );
}

fn print_all(bin: &str) {
    style::print_section("Server");
    style::print_cmd(
        &format!("{bin} [serve]"),
        "run the HTTP API + UI (migrations first)",
    );
    style::print_cmd(
        &format!("{bin} setup [--yes]"),
        "interactive / headless install wizard",
    );
    style::print_cmd(
        &format!("{bin} migrate"),
        "apply database migrations and exit",
    );
    style::print_cmd(
        &format!("{bin} status"),
        "one-shot health (DB, Redis, counts)",
    );
    style::print_cmd(
        &format!("{bin} pg start|stop|status|download"),
        "manage the local PostgreSQL sidecar",
    );
    style::print_cmd(
        &format!("{bin} update [--check] [--yes]"),
        "check for / install a release",
    );
    style::print_cmd(
        &format!("{bin} template list|apply <id>"),
        "ready-made Minecraft / FiveM / Rust stores",
    );
    style::print_cmd(
        &format!("{bin} cron run [<task>|--schedule-only]"),
        "one scheduler pass (system cron mode)",
    );
    style::print_cmd(
        &format!("{bin} mail pipe --department <uuid>"),
        "ingest a ticket email from stdin",
    );
    style::print_cmd(
        &format!("{bin} import whmcs|blesta|paymenter …"),
        "import another billing panel",
    );
    style::print_cmd(
        &format!("{bin} import tebex|craftingstore …"),
        "migrate a game store (API key or JSON export)",
    );
    println!();

    style::print_section("Users");
    style::print_cmd(
        &format!("{bin} user create <email> [--role R] [--name N]"),
        "create user (customer|staff|admin)",
    );
    style::print_cmd(&format!("{bin} user list [n]"), "newest users");
    style::print_cmd(
        &format!("{bin} user show <email>"),
        "roles, permissions, status",
    );
    style::print_cmd(
        &format!("{bin} user enable|disable <email>"),
        "activate / deactivate (disable revokes sessions)",
    );
    style::print_cmd(
        &format!("{bin} user set-name <email> <name>"),
        "change display name",
    );
    style::print_cmd(
        &format!("{bin} user set-roles <email> <role…>"),
        "replace roles (customer staff admin)",
    );
    style::print_cmd(
        &format!("{bin} user verify-email <email>"),
        "mark email verified",
    );
    style::print_cmd(
        &format!("{bin} user unlock <email>"),
        "clear lockout / failures",
    );
    style::print_cmd(
        &format!("{bin} user reset-password <email>"),
        "new password + sign out everywhere",
    );
    style::print_cmd(
        &format!("{bin} admin create <email>"),
        "alias for user create --role admin",
    );
    println!();

    style::print_section("Settings & ops");
    style::print_cmd(
        &format!("{bin} settings list [prefix]"),
        "list system_settings keys",
    );
    style::print_cmd(
        &format!("{bin} settings get <key>"),
        "print one setting as JSON",
    );
    style::print_cmd(
        &format!("{bin} settings set <key> <json|text>"),
        "write a system setting",
    );
    style::print_cmd(&format!("{bin} backup list"), "list site backups");
    style::print_cmd(
        &format!("{bin} backup create"),
        "create a site backup (pg_dump + files)",
    );
    style::print_cmd(
        &format!("{bin} backup delete <uuid>"),
        "delete a backup by id",
    );
    style::print_cmd(&format!("{bin} audit list [n]"), "recent audit log entries");
    style::print_cmd(
        &format!("{bin} extensions list"),
        "installed addon packages",
    );
    style::print_cmd(
        &format!("{bin} extensions enable|disable <id>"),
        "toggle an installed addon",
    );
    println!();

    style::print_section("Addons (packaging)");
    print_addon_cmds(bin);
    println!();

    style::print_section("Console");
    style::print_cmd(
        &format!("{bin} serve"),
        "opens an interactive console on a TTY (help, addons, cron, …)",
    );
}

fn print_addon_only(bin: &str) {
    style::print_section("Addon tooling");
    print_addon_cmds(bin);
    println!();
    style::tip("Server, users, settings, backups and imports: use `pelty` / `pelty-server`.");
}

fn print_addon_cmds(bin: &str) {
    style::print_cmd(
        &format!("{bin} addon scaffold <id> [--kind K]"),
        "native addon skeleton",
    );
    style::print_cmd(
        &format!("{bin} addon wasm-scaffold <id> --kind K"),
        "WASM addon skeleton (rust|c|tinygo)",
    );
    style::print_cmd(
        &format!("{bin} addon hash <dir>"),
        "recompute the files sha256 map",
    );
    style::print_cmd(
        &format!("{bin} addon validate <dir|zip>"),
        "structure, ids, paths, hashes",
    );
    style::print_cmd(
        &format!("{bin} addon pack <dir> [-o out.zip]"),
        "build an installable zip",
    );
    style::print_cmd(
        &format!("{bin} addon keygen <private.pk8> --key-id ID --public-out F"),
        "create a signing keypair",
    );
    style::print_cmd(
        &format!("{bin} addon sign <dir> --key <pk8> --key-id ID"),
        "sign an addon package",
    );
    style::print_cmd(
        &format!("{bin} addon verify <dir|zip> --trusted-keys F"),
        "verify a signature against trusted keys",
    );
}

pub fn addon_usage_line(bin: &str) -> String {
    format!(
        "usage:\n  {bin} addon scaffold <id> [--kind K] [--engine E] [--name N] [--dir D]\n  {bin} addon wasm-scaffold <id> --kind K [--lang rust|c|tinygo] [--name N] [--dir D] [--sdk PATH]\n  {bin} addon hash <dir>\n  {bin} addon validate <dir|file.zip>\n  {bin} addon pack <dir> [-o out.zip]\n  {bin} addon keygen <private.pk8> --key-id ID --public-out trusted-keys.json\n  {bin} addon sign <dir> --key <private.pk8> --key-id ID\n  {bin} addon verify <dir|file.zip> --trusted-keys trusted-keys.json [--require-signed]"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_renders_both_scopes() {
        print("pelty", "0.1.0", HelpScope::All);
        print("pelty-cli", "0.1.0", HelpScope::AddonOnly);
        assert!(addon_usage_line("pelty").contains("addon pack"));
        assert!(addon_usage_line("pelty-server").contains("wasm-scaffold"));
        assert!(addon_usage_line("pelty").contains("--public-out"));
    }

    #[test]
    fn addon_usage_lists_all_subcommands() {
        let u = addon_usage_line("pelty");
        for cmd in [
            "scaffold",
            "wasm-scaffold",
            "hash",
            "validate",
            "pack",
            "keygen",
            "sign",
            "verify",
        ] {
            assert!(u.contains(cmd), "missing {cmd} in {u}");
        }
    }

    #[test]
    fn scopes_differ() {
        assert_ne!(HelpScope::All, HelpScope::AddonOnly);
    }

    #[test]
    fn backup_and_extensions_usage_are_unambiguous() {
        // Assert the real help source (print_all / print_addon_cmds), not a
        // parallel list of strings that could drift from what users see.
        let src = include_str!("help.rs");
        let production = src.split("#[cfg(test)]").next().unwrap();
        assert!(production.contains("backup delete <uuid>"));
        assert!(production.contains("backup list"));
        assert!(production.contains("backup create"));
        assert!(
            !production.contains("backup list|create|delete"),
            "ambiguous combined backup usage must not return"
        );
        assert!(production.contains("extensions list"));
        assert!(production.contains("extensions enable|disable <id>"));
        assert!(
            production.contains("--public-out F")
                || production.contains("--public-out trusted-keys.json")
        );
    }
}
