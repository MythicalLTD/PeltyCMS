//! PeltyCMS unified CLI (`pelty` and `pelty-server` are the same binary).
//!
//! Usage:
//!   pelty [serve] [--console | --no-console] [--no-setup | --yes]
//!                                        run the HTTP server (runs migrations first);
//!                                        the interactive console (`help` lists its
//!                                        commands) runs when stdin is a terminal
//!   pelty setup                          interactive setup wizard (database, web and
//!                                        reverse proxy, company, first admin, SMTP,
//!                                        captcha, advanced); saves .env and eula.txt,
//!                                        applies settings, offers to start the server
//!   pelty setup --yes [--accept-eula] [--local-pg] [--db-url <url>] [--bind <addr>]
//!                [--public-url <url>] [--admin-email <email>] [--admin-password <pw>]
//!                [--admin-name <name>]
//!                                        the same without questions: defaults, flags,
//!                                        then PELTY_ADMIN_EMAIL / PELTY_ADMIN_PASSWORD;
//!                                        `--local-pg` downloads and starts PostgreSQL
//!                                        under data/pg (no Docker)
//!   pelty pg start|stop|status|download  manage the optional local PostgreSQL sidecar
//!   pelty pg wipe [--yes]                empty the local database (drop, recreate, migrate)
//!   pelty migrate                        run migrations and exit
//!   pelty cron run [<task> | --schedule-only]
//!                                        one scheduler pass, then run queued jobs
//!                                        (for system cron with PELTY_SCHEDULER=false)
//!   pelty user create <email> [--role customer|staff|admin] [--name N] [--password P]
//!                                        create a user (TTY prompts for the password)
//!   pelty user list [n]                  newest users (default 25)
//!   pelty user reset-password <email> [--password P]
//!                                        set a new password and sign them out
//!   pelty admin create <email> [--name N]
//!                                        alias for `user create --role admin`
//!   pelty user delete <email> [--yes]   erase (anonymise) a customer account
//!   pelty tui                            full-screen manager: users, addons, backups, audit log
//!   pelty addon scaffold|pack|validate|… addon packaging
//!   pelty import whmcs --file whmcs.sql [--cc-hash <hash>] [--dry-run]
//!                                        import a WHMCS SQL export (mysqldump)
//!   pelty import whmcs --dsn mysql://user:pass@host/db [--dry-run]
//!                                        import a live WHMCS database (feature `whmcs-mysql`)
//!   pelty import blesta|paymenter --file export.json [--dry-run]
//!                                        import a Blesta / Paymenter JSON export
//!   pelty import tebex --secret <key> [--public-token <t>] [--dry-run]
//!                                        migrate a Tebex store (API or --file export.json)
//!   pelty import craftingstore --token <t> [--dry-run]
//!                                        migrate a CraftingStore store (API or --file export.json)
//!   pelty help                           styled command catalogue
//!
//! On every start the current folder is bootstrapped first: a missing `.env`
//! is written with commented defaults and a new encryption key, missing data
//! folders are created. `.env` values apply unless the environment sets them.
//! `serve` then requires `eula=true` in `eula.txt` (written with `eula=false`
//! on first start) or `PELTY_EULA=true`, and exits before touching the
//! database otherwise. In a terminal, while `.env` has `PELTY_SETUP=pending`
//! (fresh install), `serve` runs the setup wizard first and then starts;
//! `--no-setup` skips it and `--yes` runs it without questions. Without a
//! terminal (Docker, systemd, CI) nothing is asked; in a container a hint
//! points at `docker run -it ... pelty-server setup`.
/// `println!` that also goes to `logs/latest.log`.
macro_rules! say {
    ($($t:tt)*) => {
        $crate::logging::say(&format!($($t)*))
    };
}
/// `eprintln!` that also goes to `logs/latest.log`.
macro_rules! say_err {
    ($($t:tt)*) => {
        $crate::logging::say_err(&format!($($t)*))
    };
}

mod bootstrap;
mod cli;
mod console;
mod embedded;
mod eula;
mod local_pg;
mod logging;
mod setup;
mod store_import;
mod templates;
mod tui;
mod update;
mod whmcs_import;

use pelty_api::AppState;
use pelty_core::config::Config;
use pelty_core::i18n::I18n;
use std::net::SocketAddr;
use std::process::ExitCode;
use std::sync::Arc;
pub fn run_cli() -> ExitCode {
    let bin = pelty_cli::bin_name();
    let mut console_flag = None;
    let mut skip_setup = false;
    let mut yes = false;
    let mut raw: Vec<String> = std::env::args().skip(1).collect();
    // Addon tooling and help never touch .env / the database.
    if let Some(code) = cli::maybe_help(&bin, &raw) {
        return code;
    }
    if let Some(code) = cli::maybe_addon(&bin, &raw) {
        return code;
    }
    // Setup flags (`--db-url`, …) only for setup / serve — do not strip
    // option-like values from other commands (e.g. `settings set … --db-url`).
    let setup_or_serve = matches!(
        first_cli_command(&raw),
        None | Some("serve") | Some("setup")
    );
    let headless = if setup_or_serve {
        match setup::Headless::take_flags(&mut raw) {
            Ok(h) => h,
            Err(e) => {
                say_err!("{e}");
                return ExitCode::FAILURE;
            }
        }
    } else {
        setup::Headless::default()
    };
    let args: Vec<String> = raw
        .into_iter()
        .filter(|a| match a.as_str() {
            "--console" => {
                console_flag = Some(true);
                false
            }
            "--no-console" => {
                console_flag = Some(false);
                false
            }
            "--no-setup" => {
                skip_setup = true;
                false
            }
            // Only setup / serve read it here; `update --yes`, `pg wipe --yes`
            // and `user delete --yes` parse it themselves.
            "--yes" | "-y" if setup_or_serve => {
                yes = true;
                false
            }
            _ => true,
        })
        .collect();
    if matches!(args.as_slice(), [v] if v == "--version" || v == "-V" || v == "version") {
        cli::print_version(&bin);
        return ExitCode::SUCCESS;
    }
    let root = match std::env::current_dir() {
        Ok(d) => d,
        Err(e) => {
            say_err!("cannot read the current folder: {e}");
            return ExitCode::FAILURE;
        }
    };
    // Long-running commands keep logs/latest.log (Minecraft style); one-shot
    // commands (cron, pg, admin, import, ...) leave the folder alone.
    if matches!(
        args.iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .as_slice(),
        [] | ["serve"] | ["setup"]
    ) {
        let file: std::collections::HashMap<String, String> =
            bootstrap::read_env_file(&root).into_iter().collect();
        let get = |k: &str| {
            std::env::var(k)
                .ok()
                .filter(|v| !v.trim().is_empty())
                .or_else(|| file.get(k).cloned())
        };
        match logging::init_file(&logging::FileCfg::from(&root, &get)) {
            Ok(_) => pelty_pg::set_note_hook(logging::say_err),
            Err(e) => eprintln!("[PeltyCMS] warning: no log file ({e})"),
        }
    }
    let (report, _) = bootstrap::run(&root, &|k| std::env::var(k).ok());
    report.print();
    embedded::install();
    // Addon zips to seed: a source checkout's `extensions/addons/dist` (or
    // PELTY_ADDONS_DIST) wins; otherwise the ones compiled in with the opt-in
    // `embed-addons` feature. A default/release binary carries none, so a
    // production install starts without addons (upload them in Admin).
    let dist_set = std::env::var("PELTY_ADDONS_DIST").is_ok_and(|v| !v.trim().is_empty())
        || bootstrap::read_env_file(&root)
            .iter()
            .any(|(k, v)| k == "PELTY_ADDONS_DIST" && !v.trim().is_empty());
    if !dist_set && !root.join("extensions/addons/dist").is_dir() {
        match embedded::unpack_addons(&root) {
            // Still single-threaded here.
            Ok(Some(d)) => std::env::set_var("PELTY_ADDONS_DIST", d),
            Ok(None) => {}
            Err(e) => say!("[PeltyCMS] warning: could not unpack the bundled addons: {e}"),
        }
    }
    let argv: Vec<&str> = args.iter().map(String::as_str).collect();
    let serves = matches!(argv.as_slice(), [] | ["serve"]);
    let setup_cmd = argv.as_slice() == ["setup"];
    let interactive = {
        use std::io::IsTerminal;
        std::io::stdin().is_terminal() && std::io::stdout().is_terminal()
    };
    let mut plan = None;
    let pending = setup::pending(&root);
    if yes && (setup_cmd || (serves && pending)) {
        match run_headless(&root, &headless) {
            Ok(p) => plan = Some(p),
            Err(code) => return code,
        }
    } else if serves && pending && !skip_setup && in_container() {
        // A container never opens the wizard by itself; it is one command away.
        say!("[PeltyCMS] Not configured yet: run `docker run -it ... pelty-server setup` (or `docker compose run --rm app pelty-server setup`), or set the PELTY_* variables.");
    } else if setup_cmd || (serves && !skip_setup && interactive && pending) {
        if !interactive {
            say_err!(
                "pelty-server setup needs an interactive terminal (edit .env and eula.txt instead)"
            );
            return ExitCode::FAILURE;
        }
        match run_wizard(&root) {
            Ok(mut p) => {
                p.ask_start = setup_cmd;
                plan = Some(p)
            }
            Err(code) => return code,
        }
    }
    if serves
        && interactive
        && !yes
        && !skip_setup
        && bootstrap::read_env_file(&root)
            .iter()
            .all(|(k, _)| k != setup::MARKER)
        && root.join(bootstrap::ENV_FILE).exists()
    {
        say!("[PeltyCMS] Tip: `pelty-server setup` walks through the database, web, proxy, admin and email settings.");
    }
    // Still single-threaded: export `.env` values the environment does not set
    // (an empty variable, e.g. `FOO=` from docker compose, counts as unset).
    for (k, v) in bootstrap::read_env_file(&root) {
        if std::env::var(&k)
            .map(|v| v.trim().is_empty())
            .unwrap_or(true)
        {
            std::env::set_var(k, v);
        }
    }
    if serves {
        // `PELTY_EULA=true` accepts the EULA without editing eula.txt
        // (containers, CI); `serve` refuses to start until it is accepted.
        if let eula::Gate::Refused { created } =
            // `PELTY_EULA=true` accepts the EULA without editing eula.txt (containers and CI).
            eula::check(&root, std::env::var("PELTY_EULA").ok().as_deref())
        {
            say!("{}", eula::refusal_message(&root));
            if created {
                say!(
                    "First start: also review {} (DATABASE_URL, PELTY_BIND, PELTY_PUBLIC_URL).",
                    root.join(bootstrap::ENV_FILE).display()
                );
            }
            return ExitCode::FAILURE;
        }
    }
    // Start the managed PostgreSQL while still single-threaded: when its port
    // has to move, DATABASE_URL is updated for this run (and saved to .env).
    // Management commands (backup, user, …) need the relocated URL before
    // Config::from_env so pool + pg_dump see the same host/port.
    if (serves
        || setup_cmd
        || argv.as_slice() == ["migrate"]
        || argv.first() == Some(&"pg") && argv.get(1) == Some(&"wipe")
        || cli::is_manage_invocation(&argv))
        && local_pg::enabled()
    {
        match local_pg::ensure_for_serve(&root) {
            Ok(Some(url)) => std::env::set_var("DATABASE_URL", url),
            Ok(None) => {}
            Err(e) => {
                tracing_free_fatal(&format!("local PostgreSQL: {e}"));
                return ExitCode::FAILURE;
            }
        }
    }
    let rt = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            say_err!("cannot start the async runtime: {e}");
            return ExitCode::FAILURE;
        }
    };
    rt.block_on(run(args, console_flag, plan))
}

/// A fatal error before tracing is set up (console + `logs/latest.log`).
fn tracing_free_fatal(msg: &str) {
    say_err!("error: {msg}");
}

/// Run the interactive wizard, save `.env` / `eula.txt`, and return the
/// database work for after the migrations.
fn run_wizard(root: &std::path::Path) -> Result<setup::Plan, ExitCode> {
    let file: std::collections::HashMap<String, String> =
        bootstrap::read_env_file(root).into_iter().collect();
    let cur = |k: &str| {
        std::env::var(k)
            .ok()
            .filter(|v| !v.trim().is_empty())
            .or_else(|| file.get(k).cloned())
    };
    let eula_ok = eula::env_accepts(cur("PELTY_EULA").as_deref())
        || std::fs::read_to_string(root.join(eula::FILE))
            .map(|t| eula::accepted_in(&t))
            .unwrap_or(false);
    let answers = {
        let mut svc = match setup::term::Live::new() {
            Ok(s) => s,
            Err(e) => {
                say_err!("cannot start the setup checks: {e}");
                return Err(ExitCode::FAILURE);
            }
        };
        let locales = cur("PELTY_LOCALES_DIR").unwrap_or_else(|| "locales".into());
        let dist =
            root.join(cur("PELTY_ADDONS_DIST").unwrap_or_else(|| "extensions/addons/dist".into()));
        let mut ctx = setup::Ctx {
            cur: &cur,
            eula_accepted: eula_ok,
            languages: setup::languages(&root.join(locales)),
            currencies: vec![],
            captcha: setup::captcha_providers(&dist),
            gateways: setup::gateway_choices(&dist),
        };
        setup::wizard(&mut setup::term::Term::default(), &mut svc, &mut ctx)
        // `svc` (and its runtime threads) ends here, before set_var below.
    };
    let a = match answers {
        Ok(a) => a,
        Err(setup::Error::Declined) => {
            say!("{}", eula::refusal_message(root));
            return Err(ExitCode::FAILURE);
        }
        Err(setup::Error::Cancelled) => {
            say!("Setup cancelled; nothing was saved.");
            return Err(ExitCode::FAILURE);
        }
        Err(setup::Error::Io(e)) => {
            say_err!("setup aborted: {e}; nothing was saved.");
            return Err(ExitCode::FAILURE);
        }
    };
    save_answers(root, a)
}

/// `--yes`: defaults plus flags / environment, no questions.
fn run_headless(root: &std::path::Path, h: &setup::Headless) -> Result<setup::Plan, ExitCode> {
    let file: std::collections::HashMap<String, String> =
        bootstrap::read_env_file(root).into_iter().collect();
    let cur = |k: &str| {
        std::env::var(k)
            .ok()
            .filter(|v| !v.trim().is_empty())
            .or_else(|| file.get(k).cloned())
    };
    // Prefer a nonempty process env, then `.env` via `cur`, then eula.txt /
    // `--accept-eula` (checked inside `headless`).
    let eula_ok = eula::env_accepts(cur("PELTY_EULA").as_deref())
        || std::fs::read_to_string(root.join(eula::FILE))
            .map(|t| eula::accepted_in(&t))
            .unwrap_or(false);
    let res = match setup::term::Live::new() {
        Ok(mut svc) => setup::headless(&mut svc, &cur, eula_ok, h),
        Err(e) => Err(format!("cannot start the setup checks: {e}")),
    };
    match res {
        Ok(a) => save_answers(root, a),
        Err(e) => {
            say_err!("setup --yes: {e}");
            Err(ExitCode::FAILURE)
        }
    }
}

/// True inside a container (`/.dockerenv` or `PELTY_DOCKER=1`).
fn in_container() -> bool {
    // `PELTY_DOCKER=1` (or `true`) marks a container when `/.dockerenv` is absent.
    let marked = std::env::var("PELTY_DOCKER").is_ok_and(|v| v == "1" || v == "true");
    std::path::Path::new("/.dockerenv").exists() || marked
}

fn save_answers(root: &std::path::Path, a: setup::Answers) -> Result<setup::Plan, ExitCode> {
    if let Err(e) = setup::write_env(root, &a.env).and_then(|_| setup::accept_eula(root)) {
        say_err!("cannot save the configuration: {e}");
        return Err(ExitCode::FAILURE);
    }
    say!(
        "[PeltyCMS] saved {} and {}",
        root.join(bootstrap::ENV_FILE).display(),
        root.join(eula::FILE).display()
    );
    // The answers apply to this run even where the environment says otherwise.
    for (k, v) in &a.env {
        if std::env::var(k).is_ok_and(|old| !old.trim().is_empty() && old != *v) {
            say!("[PeltyCMS] note: {k} is also set in the environment, which overrides .env on later starts");
        }
        std::env::set_var(k, v);
    }
    Ok(a.plan)
}

async fn run(args: Vec<String>, console_flag: Option<bool>, plan: Option<setup::Plan>) -> ExitCode {
    let pipe_mode =
        args.first().is_some_and(|a| a == "mail") && args.get(1).is_some_and(|a| a == "pipe");
    let failure = if pipe_mode {
        ExitCode::from(75)
    } else {
        ExitCode::FAILURE
    };
    let mut cfg = match Config::from_env() {
        Ok(c) => c,
        Err(e) => {
            say_err!("configuration error: {e}");
            return failure;
        }
    };
    logging::init(cfg.log_json);
    let res = match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        [] | ["serve"] => serve(cfg, console_flag, plan).await,
        ["setup"] => match finish_setup(&mut cfg, plan).await {
            Ok(true) => serve(cfg, console_flag, None).await,
            other => other.map(|_| ()),
        },
        ["pg", "wipe", rest @ ..] => pg_wipe(&mut cfg, rest).await,
        ["pg", rest @ ..] => {
            let root = std::env::current_dir().unwrap_or_default();
            local_pg::cmd(&root, rest).map_err(|e| e.into())
        }
        ["migrate"] => setup_db(&mut cfg).await.map(|_| ()),
        args if cli::is_manage_invocation(args) => cli::dispatch_manage(cfg, args).await,
        ["cron", "run", rest @ ..] => cron_run(cfg, rest).await,
        ["mail", "pipe", "--department", department] => pipe_email(cfg, department).await,
        ["update", rest @ ..] => update_cmd(&cfg, rest).await,
        ["template", rest @ ..] => template_cmd(cfg, rest).await,
        ["import", "whmcs", rest @ ..] => import_whmcs(&mut cfg, rest).await,
        ["import", src @ ("blesta" | "paymenter"), rest @ ..] => {
            import_json(&mut cfg, src, rest).await
        }
        ["import", src @ ("tebex" | "craftingstore"), rest @ ..] => {
            import_store(&mut cfg, src, rest).await
        }
        _ => {
            let bin = pelty_cli::bin_name();
            cli::print_help(&bin);
            Err(format!("unknown command — see `{bin} help`").into())
        }
    };
    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            tracing::error!(error = %e, "fatal");
            say_err!("error: {e}");
            failure
        }
    }
}

type BoxErr = Box<dyn std::error::Error + Send + Sync>;

/// `pelty-server template ...`: ready-made store (see `templates.rs`).
async fn template_cmd(mut cfg: Config, rest: &[&str]) -> Result<(), BoxErr> {
    if rest.first() == Some(&"list") {
        return templates::cmd(cfg, None, rest).await;
    }
    let pool = setup_db(&mut cfg).await?;
    templates::cmd(cfg, Some(pool), rest).await
}

/// `pelty-server update ...`: the database is only needed for the saved feed
/// URL and the pre-update backup, so a check works without one.
async fn update_cmd(cfg: &Config, rest: &[&str]) -> Result<(), BoxErr> {
    let o = update::parse_args(rest)?;
    let pool = pelty_database::connect(&cfg.database_url, 2).await.ok();
    if pool.is_none() && !o.check {
        println!("[update] warning: database not reachable");
    }
    update::run(pool.as_ref(), &cfg.database_url, &o, &mut |m| {
        println!("[update] {m}")
    })
    .await?;
    Ok(())
}

/// Local MTA delivery: one bounded RFC 5322 message on stdin. Nonzero exit
/// means the MTA should defer delivery; committed Message-IDs are idempotent.
async fn pipe_email(cfg: Config, department: &str) -> Result<(), BoxErr> {
    use tokio::io::AsyncReadExt;
    let id = department.parse().map_err(|_| "invalid department UUID")?;
    let pool = pelty_database::connect(&cfg.database_url, 2).await?;
    let d = pelty_database::support_ext::department(&pool, id)
        .await?
        .ok_or("department not found")?;
    if d.email.is_empty()
        || !pelty_database::tickets::departments(&pool, true)
            .await?
            .iter()
            .any(|dep| dep.id == id)
    {
        return Err("department must be active and have an email address".into());
    }
    let mut raw = Vec::new();
    match tokio::time::timeout(
        std::time::Duration::from_secs(30),
        tokio::io::stdin()
            .take(pelty_api::mailbox::MAX_MESSAGE as u64 + 1)
            .read_to_end(&mut raw),
    )
    .await
    {
        Ok(Ok(_)) => {}
        Ok(Err(e)) => return Err(e.into()),
        Err(_) => {
            // A still-open stdin can keep Tokio's blocking read alive after the
            // timeout; exit immediately so the MTA gets EX_TEMPFAIL (75).
            eprintln!("mail pipe: timed out reading stdin");
            std::process::exit(75);
        }
    }
    if raw.len() > pelty_api::mailbox::MAX_MESSAGE {
        return Err("message too large".into());
    }
    let text = std::str::from_utf8(&raw)?;
    let i18n = I18n::load(&cfg.locales_dir, &cfg.default_locale)?;
    let state = AppState::new(pool, cfg, i18n);
    let stats = pelty_api::pipe::process_messages_in_department(
        &state,
        vec![pelty_api::mailbox::parse_message(text, &d.email)],
        id,
    )
    .await?;
    eprintln!(
        "opened={} replied={} rejected={} duplicate={} spam={}",
        stats.opened, stats.replied, stats.rejected, stats.duplicate, stats.spam
    );
    Ok(())
}

/// `pelty pg wipe [--yes]`: empty the local DATABASE_URL database (drop,
/// recreate, migrate) without psql or Docker.
async fn pg_wipe(cfg: &mut Config, rest: &[&str]) -> Result<(), BoxErr> {
    use std::io::IsTerminal;
    let yes = match rest {
        [] => false,
        ["--yes"] => true,
        _ => return Err("usage: pelty pg wipe [--yes]".into()),
    };
    let db = local_pg::wipe_target(&cfg.database_url)?;
    if !yes {
        if !(std::io::stdin().is_terminal() && std::io::stdout().is_terminal()) {
            return Err("pass --yes to wipe without a terminal".into());
        }
        pelty_cli::style::tip(&format!(
            "every table in `{}` on {}:{} is deleted: users, orders, invoices, settings, everything",
            db.name, db.host, db.port
        ));
        let typed: String =
            dialoguer::Input::with_theme(&dialoguer::theme::ColorfulTheme::default())
                .with_prompt(format!("Type {} to wipe it", db.name))
                .allow_empty(true)
                .interact_text()?;
        if typed.trim() != db.name {
            return Err("name did not match; nothing was wiped".into());
        }
    }
    local_pg::wipe(&db).await?;
    setup_db(cfg).await?;
    pelty_cli::style::success(&format!(
        "{} wiped and migrated; create an admin with `pelty admin create <email>` or run `pelty setup`",
        db.name
    ));
    Ok(())
}

pub(crate) async fn setup_db(cfg: &mut Config) -> Result<pelty_database::Pool, BoxErr> {
    if local_pg::enabled() {
        let root = std::env::current_dir().unwrap_or_default();
        // A no-op when main() already started it; otherwise apply a relocated URL
        // into cfg so callers (cron, backup, AppState) use the same host/port.
        if let Some(url) = local_pg::ensure_for_serve(&root)? {
            std::env::set_var("DATABASE_URL", &url);
            cfg.database_url = url;
        }
    }
    let pool = pelty_database::connect(&cfg.database_url, cfg.db_max_connections).await?;
    pelty_database::migrate(&pool).await?;
    tracing::info!("database connected, migrations applied");
    Ok(pool)
}

/// First positional CLI command, skipping known flags (and their values).
/// Used so `--yes --bind 127.0.0.1:8080` still counts as implicit serve.
fn first_cli_command(raw: &[String]) -> Option<&str> {
    let mut it = raw.iter().map(String::as_str);
    while let Some(a) = it.next() {
        match a {
            "--accept-eula" | "--local-pg" | "--console" | "--no-console" | "--no-setup"
            | "--yes" | "-y" => continue,
            a if a.starts_with("--db-url=")
                || a.starts_with("--bind=")
                || a.starts_with("--public-url=")
                || a.starts_with("--admin-email=")
                || a.starts_with("--admin-password=")
                || a.starts_with("--admin-name=") =>
            {
                continue;
            }
            "--db-url" | "--bind" | "--public-url" | "--admin-email" | "--admin-password"
            | "--admin-name" => {
                let _ = it.next();
                continue;
            }
            a if a.starts_with('-') => continue,
            cmd => return Some(cmd),
        }
    }
    None
}

/// The addon part of the wizard's plan (needs an initialised app state):
/// captcha provider and payment gateways.
async fn apply_addons(state: &AppState, plan: &setup::Plan) {
    if let Some(c) = &plan.captcha {
        match pelty_api::captcha::configure_from_setup(
            state,
            &c.provider,
            &c.site_key,
            &c.secret_key,
        )
        .await
        {
            Ok(()) => say!(
                "[PeltyCMS] setup: captcha enabled ({}) for guests on {}",
                c.label,
                pelty_api::captcha::SETUP_FORMS.join(", ")
            ),
            Err(e) => say!(
                "[PeltyCMS] setup warning: captcha not enabled: {e} (Admin > Security > Captcha)"
            ),
        }
    }
    for g in &plan.gateways {
        let sg = pelty_api::routes::gateways::SetupGateway {
            addon: g.addon.clone(),
            secret_refs: g
                .secret_refs
                .iter()
                .map(|(k, v)| (k.clone(), serde_json::Value::String(v.clone())))
                .collect(),
            test_mode: g.test_mode,
        };
        match pelty_api::routes::gateways::configure_from_setup(state, &sg).await {
            Ok(m) => say!("[PeltyCMS] setup: gateway {m}"),
            Err(e) => say!(
                "[PeltyCMS] setup warning: gateway {} not enabled: {e} (Admin > Gateways)",
                g.label
            ),
        }
    }
}

/// Returns true when the user wants the server started right away.
async fn finish_setup(cfg: &mut Config, plan: Option<setup::Plan>) -> Result<bool, BoxErr> {
    let pool = setup_db(cfg).await?;
    let ask = plan.as_ref().is_some_and(|p| p.ask_start);
    let mut login_token = None;
    if let Some(p) = &plan {
        login_token = setup::apply(&pool, p).await;
        if p.captcha.is_some() || !p.gateways.is_empty() {
            // Addons need the app state (addon catalog, gateway registry); build one briefly.
            let i18n = I18n::load(&cfg.locales_dir, &cfg.default_locale)?;
            let state = AppState::new(pool.clone(), cfg.clone(), i18n);
            state.init().await.map_err(|e| e.to_string())?;
            apply_addons(&state, p).await;
        }
    }
    pool.close().await;
    let root = std::env::current_dir().unwrap_or_default();
    println!(
        "{}",
        setup::next_steps(
            &cfg.public_url,
            plan.as_ref()
                .and_then(|p| p.admin.as_ref())
                .map(|a| a.email.as_str()),
            login_token.as_deref(),
            &root
        )
    );
    if !ask {
        return Ok(false);
    }
    // Only offer to start when nothing else listens on the port.
    if std::net::TcpListener::bind(cfg.bind).is_err() {
        say!(
            "{} is in use (a server already running?); start PeltyCMS later with `pelty-server`.",
            cfg.bind
        );
        return Ok(false);
    }
    let start = tokio::task::block_in_place(|| setup::ask_start(&mut setup::term::Term::default()))
        .unwrap_or(false);
    Ok(start)
}

async fn serve(
    mut cfg: Config,
    console_flag: Option<bool>,
    plan: Option<setup::Plan>,
) -> Result<(), BoxErr> {
    use std::io::IsTerminal;
    let started = std::time::Instant::now();
    let stdin_tty = std::io::stdin().is_terminal();
    let console_on = console_flag.unwrap_or(stdin_tty);
    let pool = setup_db(&mut cfg).await?;
    if let Some(p) = &plan {
        let login_token = setup::apply(&pool, p).await;
        let root = std::env::current_dir().unwrap_or_default();
        println!(
            "{}",
            setup::next_steps(
                &cfg.public_url,
                p.admin.as_ref().map(|a| a.email.as_str()),
                login_token.as_deref(),
                &root
            )
        );
    }
    let i18n = I18n::load(&cfg.locales_dir, &cfg.default_locale)?;
    tracing::info!(languages = ?i18n.languages(), "locales loaded");
    let bind = cfg.bind;
    let state = AppState::new(pool.clone(), cfg, i18n);
    if let Err(e) = pelty_api::translations::reload(&state).await {
        tracing::warn!(error = %e, "translation overrides not loaded");
    }
    state.init().await.map_err(|e| e.to_string())?;
    if let Some(p) = &plan {
        apply_addons(&state, p).await;
    }
    let worker = Arc::new(pelty_api::worker::spawn(state.clone()));
    pelty_api::cluster::spawn(state.clone());
    let app = pelty_api::router(state.clone());
    let listener = tokio::net::TcpListener::bind(bind).await?;
    tracing::info!(%bind, "PeltyCMS listening");
    let stop = Arc::new(tokio::sync::Notify::new());
    #[cfg(unix)]
    let saved_term = stdin_tty
        .then(|| nix::sys::termios::tcgetattr(std::io::stdin()).ok())
        .flatten();
    if console_on {
        let ctx = console::Ctx {
            state,
            started,
            worker: worker.clone(),
            stop: stop.clone(),
        };
        console::start(Arc::new(ctx), stdin_tty);
    }
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown(stop))
    .await?;
    logging::set_printer(None);
    // Stopped by a signal while the console prompt had the terminal in raw mode.
    #[cfg(unix)]
    if let Some(t) = saved_term {
        let _ =
            nix::sys::termios::tcsetattr(std::io::stdin(), nix::sys::termios::SetArg::TCSANOW, &t);
    }
    worker.abort();
    pool.close().await;
    tracing::info!("shut down cleanly");
    Ok(())
}

async fn shutdown(stop: Arc<tokio::sync::Notify>) {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        if let Ok(mut s) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            s.recv().await;
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! { _ = ctrl_c => {}, _ = term => {}, _ = stop.notified() => {} }
}

/// `pelty-server cron run [<task> | --schedule-only]`: one scheduler pass (due billing,
/// overdue, reminders, renewals, escalations, ...; deduplicated, so overlapping
/// with a running server is harmless), then run queued jobs until none are left
/// or 10 minutes passed. For system cron when `PELTY_SCHEDULER=false`.
async fn cron_run(mut cfg: Config, rest: &[&str]) -> Result<(), BoxErr> {
    let (only, task) = match rest {
        [] => (false, None),
        ["--schedule-only"] => (true, None),
        [t] if !t.starts_with('-') => (false, Some(t.to_string())),
        _ => return Err("usage: pelty-server cron run [<task> | --schedule-only]".into()),
    };
    let pool = setup_db(&mut cfg).await?;
    let i18n = I18n::load(&cfg.locales_dir, &cfg.default_locale)?;
    let n = cfg.worker_concurrency;
    let state = AppState::new(pool, cfg, i18n);
    state.init().await.map_err(|e| e.to_string())?;
    match &task {
        // One task now (`cron list` in the console shows the names); other
        // queued jobs run too, so its follow-up work is not left waiting.
        Some(t) => match pelty_api::routes::automation::run_task(&state, t).await {
            Ok(id) => println!(
                "[PeltyCMS] cron: queued {t}{}",
                id.map(|i| format!(" (job {i})"))
                    .unwrap_or_else(|| " (already queued this minute)".into())
            ),
            Err(pelty_core::AppError::NotFound) => {
                return Err(format!(
                    "no task {t:?}; built-in: {}",
                    pelty_api::routes::automation::TASKS
                        .iter()
                        .map(|t| t.0)
                        .collect::<Vec<_>>()
                        .join(", ")
                )
                .into())
            }
            Err(e) => return Err(e.to_string().into()),
        },
        None => {
            pelty_api::worker::schedule_tick(&state).await;
            println!("[PeltyCMS] cron: scheduled due tasks");
        }
    }
    if only {
        return Ok(());
    }
    let worker = format!("cron-{}", std::process::id());
    let started = std::time::Instant::now();
    let mut total = 0;
    while started.elapsed() < std::time::Duration::from_secs(600) {
        let ran = pelty_api::worker::run_once(&state, &worker, n)
            .await
            .map_err(|e| e.to_string())?;
        if ran == 0 {
            break;
        }
        total += ran;
    }
    println!("[PeltyCMS] cron: ran {total} job(s)");
    Ok(())
}

/// Register a user with the `admin` role (console `admin create`).
pub(crate) async fn create_admin(
    auth: &pelty_auth::AuthService,
    email: &str,
    password: &str,
    name: &str,
) -> Result<pelty_database::users::User, String> {
    auth.register(
        pelty_auth::RegisterInput {
            email,
            password,
            display_name: name,
        },
        "admin",
        None,
    )
    .await
    .map_err(|e| format!("could not create admin: {} ({})", e, e.code()))
}

async fn import_whmcs(cfg: &mut Config, args: &[&str]) -> Result<(), BoxErr> {
    let o = whmcs_import::parse_args(args)?;
    let pool = setup_db(cfg).await?;
    print!("{}", whmcs_import::run(&pool, cfg, &o).await?);
    Ok(())
}

/// Tebex / CraftingStore: live API pull or JSON export.
async fn import_store(cfg: &mut Config, source: &str, args: &[&str]) -> Result<(), BoxErr> {
    let o = store_import::parse_args(source, args)?;
    let pool = setup_db(cfg).await?;
    print!("{}", store_import::run(&pool, &o).await?);
    Ok(())
}

/// Blesta / Paymenter: JSON export (table name -> rows), see `make docs`.
async fn import_json(cfg: &mut Config, source: &str, args: &[&str]) -> Result<(), BoxErr> {
    let mut file = None;
    let mut dry_run = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match *a {
            "--dry-run" => dry_run = true,
            "--file" => file = it.next().map(|s| s.to_string()),
            other => return Err(format!("unknown import option {other}").into()),
        }
    }
    let file = file.ok_or("missing --file export.json")?;
    let json = std::fs::read_to_string(&file)?;
    let (data, warnings) = match source {
        "blesta" => pelty_import::blesta::convert(&pelty_import::blesta::parse(&json)?),
        _ => pelty_import::paymenter::convert(&pelty_import::paymenter::parse(&json)?),
    };
    let pool = setup_db(cfg).await?;
    let mut report = pelty_import::run_source(&pool, &data, dry_run, source).await?;
    let mut all = warnings;
    all.append(&mut report.warnings);
    report.warnings = all;
    print!("{}", report.render());
    Ok(())
}

#[cfg(test)]
mod first_cli_command_tests {
    use super::first_cli_command;

    fn s(args: &[&str]) -> Vec<String> {
        args.iter().map(|a| (*a).to_string()).collect()
    }

    #[test]
    fn skips_setup_flags_and_values_for_implicit_serve() {
        assert_eq!(
            first_cli_command(&s(&["--yes", "--accept-eula", "--bind", "127.0.0.1:8080"])),
            None
        );
        assert_eq!(
            first_cli_command(&s(&["--db-url=postgres://x", "setup"])),
            Some("setup")
        );
    }

    #[test]
    fn keeps_management_command_and_option_like_values() {
        assert_eq!(
            first_cli_command(&s(&[
                "settings",
                "set",
                "example.banner",
                "Use",
                "--db-url",
                "staging"
            ])),
            Some("settings")
        );
    }
}
