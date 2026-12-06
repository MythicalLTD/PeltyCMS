//! `pelty audit …` — inspect the audit log.
use pelty_cli::style;
use pelty_core::config::Config;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuditCmd {
    List { limit: i64 },
}

pub fn is_audit_invocation(args: &[&str]) -> bool {
    matches!(args, ["audit", ..])
}

pub fn parse(args: &[&str]) -> Result<AuditCmd, String> {
    match args {
        ["audit", "list"] | ["audit"] => Ok(AuditCmd::List { limit: 25 }),
        ["audit", "list", n] => {
            let limit: i64 = n
                .parse()
                .map_err(|_| "audit list takes an optional positive count".to_string())?;
            if limit < 1 {
                return Err("audit list count must be >= 1".into());
            }
            Ok(AuditCmd::List { limit })
        }
        ["audit", ..] => Err("usage: audit list [n]".into()),
        _ => Err(String::new()),
    }
}

pub async fn exec(
    mut cfg: Config,
    cmd: AuditCmd,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let pool = crate::setup_db(&mut cfg).await?;
    match cmd {
        AuditCmd::List { limit } => {
            let (rows, total) = pelty_database::audit::list(&pool, limit, 0).await?;
            style::print_section(&format!("Audit (showing {} of {total})", rows.len()));
            for e in rows {
                let when = e
                    .created_at
                    .format(&time::format_description::well_known::Rfc3339)
                    .unwrap_or_default();
                let actor = e.actor_email.as_deref().unwrap_or("system");
                println!(
                    "  {}  {:<28}  {:<36}  {}",
                    style::muted().apply_to(&when),
                    actor,
                    e.action,
                    e.target.as_deref().unwrap_or("-")
                );
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses() {
        assert_eq!(parse(&["audit"]).unwrap(), AuditCmd::List { limit: 25 });
        assert_eq!(
            parse(&["audit", "list"]).unwrap(),
            AuditCmd::List { limit: 25 }
        );
        assert_eq!(
            parse(&["audit", "list", "10"]).unwrap(),
            AuditCmd::List { limit: 10 }
        );
        assert!(parse(&["audit", "list", "0"]).is_err());
        assert!(parse(&["audit", "list", "x"]).is_err());
        assert!(parse(&["audit", "wat"]).is_err());
        assert!(is_audit_invocation(&["audit", "list"]));
        assert!(!is_audit_invocation(&["log"]));
    }
}
