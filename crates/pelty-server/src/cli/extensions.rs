//! `pelty extensions …` — installed addon packages (registry rows).
use pelty_cli::style;
use pelty_core::config::Config;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExtCmd {
    List,
    Enable { id: String },
    Disable { id: String },
}

pub fn is_extensions_invocation(args: &[&str]) -> bool {
    matches!(
        args,
        ["extensions", ..] | ["ext", ..] | ["installed-addons", ..]
    )
}

pub fn parse(args: &[&str]) -> Result<ExtCmd, String> {
    match args {
        ["extensions", "list"]
        | ["ext", "list"]
        | ["installed-addons", "list"]
        | ["extensions"]
        | ["ext"] => Ok(ExtCmd::List),
        ["extensions", "enable", id] | ["ext", "enable", id] => {
            Ok(ExtCmd::Enable { id: (*id).into() })
        }
        ["extensions", "disable", id] | ["ext", "disable", id] => {
            Ok(ExtCmd::Disable { id: (*id).into() })
        }
        ["extensions", ..] | ["ext", ..] | ["installed-addons", ..] => {
            Err("usage: extensions list|enable <id>|disable <id>".into())
        }
        _ => Err(String::new()),
    }
}

pub async fn exec(
    mut cfg: Config,
    cmd: ExtCmd,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let pool = crate::setup_db(&mut cfg).await?;
    match cmd {
        ExtCmd::List => {
            let rows = pelty_database::addon_registry::list(&pool).await?;
            style::print_section(&format!("Installed addons ({})", rows.len()));
            println!(
                "  {:<28} {:<12} {:<10} {:<8} {}",
                style::muted().apply_to("id"),
                style::muted().apply_to("kind"),
                style::muted().apply_to("engine"),
                style::muted().apply_to("enabled"),
                style::muted().apply_to("version")
            );
            for a in rows {
                println!(
                    "  {:<28} {:<12} {:<10} {:<8} {}",
                    a.id, a.kind, a.engine, a.enabled, a.version
                );
            }
            style::tip("Packaging: `pelty addon pack|validate|sign …`. Live console: `addons install` while serving.");
        }
        ExtCmd::Enable { id } => {
            if !pelty_database::addon_registry::set_enabled(&pool, &id, true).await? {
                return Err(format!("installed addon not found: {id}").into());
            }
            style::success(&format!("enabled {id} (restart / reload may be required)"));
        }
        ExtCmd::Disable { id } => {
            if !pelty_database::addon_registry::set_enabled(&pool, &id, false).await? {
                return Err(format!("installed addon not found: {id}").into());
            }
            style::success(&format!("disabled {id}"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses() {
        assert_eq!(parse(&["extensions"]).unwrap(), ExtCmd::List);
        assert_eq!(parse(&["ext"]).unwrap(), ExtCmd::List);
        assert_eq!(parse(&["extensions", "list"]).unwrap(), ExtCmd::List);
        assert_eq!(parse(&["installed-addons", "list"]).unwrap(), ExtCmd::List);
        assert_eq!(
            parse(&["ext", "enable", "stripe"]).unwrap(),
            ExtCmd::Enable {
                id: "stripe".into()
            }
        );
        assert_eq!(
            parse(&["extensions", "disable", "paypal"]).unwrap(),
            ExtCmd::Disable {
                id: "paypal".into()
            }
        );
        assert!(parse(&["extensions", "enable"]).is_err());
        assert!(parse(&["extensions", "list", "stripe"]).is_err());
        assert!(parse(&["installed-addons", "wat"]).is_err());
        assert!(is_extensions_invocation(&["installed-addons", "list"]));
        assert!(is_extensions_invocation(&["ext", "disable", "x"]));
        assert!(!is_extensions_invocation(&["addon", "pack"]));
        assert!(!is_extensions_invocation(&[]));
    }
}
