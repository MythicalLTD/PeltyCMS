//! `import tebex` / `import craftingstore` for the CLI and the console:
//! migrate a game store from a live API pull or a JSON export (a saved pull
//! or a hand-made file), with `--dry-run` to preview every write.

use pelty_import::store_fetch::{self, Endpoints, TebexAuth};
use sqlx::PgPool;

#[derive(Debug, Default, PartialEq)]
pub struct Opts {
    /// `tebex` | `craftingstore`
    pub source: String,
    pub file: Option<String>,
    /// Tebex Plugin API secret key.
    pub secret: Option<String>,
    /// Tebex Headless API public webstore token.
    pub public_token: Option<String>,
    /// CraftingStore API token.
    pub token: Option<String>,
    pub no_payments: bool,
    /// Write the API pull to this file (re-import later with `--file`).
    pub save: Option<String>,
    pub dry_run: bool,
}

pub const USAGE: &str = "import tebex (--file export.json | --secret <key> [--public-token <token>] | --public-token <token>) [--no-payments] [--save pull.json] [--dry-run]\n       import craftingstore (--file export.json | --token <token>) [--no-payments] [--save pull.json] [--dry-run]";

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|s| !s.trim().is_empty())
}

pub fn parse_args(source: &str, args: &[&str]) -> Result<Opts, String> {
    if !pelty_import::store::SOURCES.contains(&source) {
        return Err(format!("unknown store {source}; usage: {USAGE}"));
    }
    let mut o = Opts {
        source: source.to_string(),
        ..Default::default()
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut val = || {
            it.next()
                .map(|s| s.to_string())
                .ok_or(format!("{a} needs a value; usage: {USAGE}"))
        };
        match (*a, source) {
            ("--dry-run", _) => o.dry_run = true,
            ("--no-payments", _) => o.no_payments = true,
            ("--file", _) => o.file = Some(val()?),
            ("--save", _) => o.save = Some(val()?),
            ("--secret", "tebex") => o.secret = Some(val()?),
            ("--public-token", "tebex") => o.public_token = Some(val()?),
            ("--token", "craftingstore") => o.token = Some(val()?),
            (other, _) => {
                return Err(format!(
                    "unknown {source} import option {other}; usage: {USAGE}"
                ))
            }
        }
    }
    if o.file.is_none() {
        // Keys from the environment stay out of the process list.
        if source == "tebex" {
            // TEBEX_SECRET: Tebex Plugin API secret key for `import tebex` (instead of --secret).
            o.secret = o.secret.or_else(|| env("TEBEX_SECRET"));
            // TEBEX_PUBLIC_TOKEN: Tebex Headless API public webstore token for `import tebex` (instead of --public-token).
            o.public_token = o.public_token.or_else(|| env("TEBEX_PUBLIC_TOKEN"));
        } else {
            // CRAFTINGSTORE_TOKEN: CraftingStore API token for `import craftingstore` (instead of --token).
            o.token = o.token.or_else(|| env("CRAFTINGSTORE_TOKEN"));
        }
    }
    let live = o.secret.is_some() || o.public_token.is_some() || o.token.is_some();
    match (&o.file, live) {
        (Some(_), true) => Err("use either --file or an API key, not both".into()),
        (None, false) => Err(format!(
            "missing --file or an API key (or TEBEX_SECRET / TEBEX_PUBLIC_TOKEN / CRAFTINGSTORE_TOKEN); usage: {USAGE}"
        )),
        (Some(_), false) if o.save.is_some() => Err("--save only applies to an API pull".into()),
        _ => Ok(o),
    }
}

/// Pull or read, convert, import; returns the rendered report.
pub async fn run(pool: &PgPool, o: &Opts) -> Result<String, String> {
    let export = if let Some(f) = &o.file {
        let json = std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))?;
        pelty_import::store::parse(&o.source, &json).map_err(|e| format!("{f}: {e}"))?
    } else {
        let ep = Endpoints::default();
        let doc = if o.source == "tebex" {
            let auth = TebexAuth {
                secret: o.secret.clone(),
                public_token: o.public_token.clone(),
            };
            store_fetch::fetch_tebex(&auth, !o.no_payments, &ep).await
        } else {
            store_fetch::fetch_craftingstore(
                o.token.as_deref().unwrap_or_default(),
                !o.no_payments,
                &ep,
            )
            .await
        }
        .map_err(|e| e.to_string())?;
        if let Some(path) = &o.save {
            let body = serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?;
            std::fs::write(path, body).map_err(|e| format!("{path}: {e}"))?;
        }
        pelty_import::store::from_value(&o.source, &doc)?
    };
    let export = if o.no_payments {
        export.without_payments()
    } else {
        export
    };
    let f = export.found();
    let mut out = format!(
        "found: {} categories, {} packages ({} commands), {} coupons, {} gift cards, {} payments from {} customers\n",
        f.categories, f.packages, f.commands, f.coupons, f.gift_cards, f.payments, f.customers
    );
    let report = pelty_import::store::run(pool, &export, o.dry_run)
        .await
        .map_err(|e| e.to_string())?;
    out += &report.render();
    if let Some(p) = &o.save {
        out += &format!("API pull saved to {p}\n");
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn args() {
        let o = parse_args("tebex", &["--file", "a.json", "--dry-run", "--no-payments"]).unwrap();
        assert_eq!(
            o,
            Opts {
                source: "tebex".into(),
                file: Some("a.json".into()),
                no_payments: true,
                dry_run: true,
                ..Default::default()
            }
        );
        let o = parse_args("craftingstore", &["--token", "t", "--save", "p.json"]).unwrap();
        assert_eq!(o.token.as_deref(), Some("t"));
        assert!(
            parse_args("tebex", &["--token", "t"]).is_err(),
            "token is CraftingStore's"
        );
        assert!(parse_args("tebex", &["--file", "a", "--secret", "s"]).is_err());
        assert!(parse_args("craftingstore", &["--file"]).is_err());
        assert!(parse_args("craftingstore", &["--file", "a", "--save", "b"]).is_err());
        assert!(parse_args("shopify", &["--file", "a"]).is_err());
    }
}
