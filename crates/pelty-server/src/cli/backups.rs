//! `pelty backup …` — list / create / delete site backups.
use pelty_cli::style;
use pelty_core::config::Config;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackupCmd {
    List,
    Create,
    Delete { id: Uuid },
}

pub fn is_backup_invocation(args: &[&str]) -> bool {
    matches!(args, ["backup", ..] | ["backups", ..])
}

pub fn parse(args: &[&str]) -> Result<BackupCmd, String> {
    match args {
        ["backup", "list"] | ["backups", "list"] | ["backup"] | ["backups"] => Ok(BackupCmd::List),
        ["backup", "create"] | ["backups", "create"] | ["backup", "now"] => Ok(BackupCmd::Create),
        ["backup", "delete", id] | ["backups", "delete", id] => {
            let id = id
                .parse()
                .map_err(|_| "backup delete needs a UUID".to_string())?;
            Ok(BackupCmd::Delete { id })
        }
        ["backup", ..] | ["backups", ..] => Err("usage: backup list|create|delete <uuid>".into()),
        _ => Err(String::new()),
    }
}

pub async fn exec(
    cfg: Config,
    cmd: BackupCmd,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let pool = crate::setup_db(&cfg).await?;
    match cmd {
        BackupCmd::List => {
            let rows = pelty_database::admin_ops::backups(&pool).await?;
            style::print_section(&format!("Backups ({})", rows.len()));
            println!(
                "  {:<36} {:<28} {:>10} {:<8} {}",
                style::muted().apply_to("id"),
                style::muted().apply_to("file"),
                style::muted().apply_to("bytes"),
                style::muted().apply_to("status"),
                style::muted().apply_to("created")
            );
            for b in rows {
                let created = b
                    .created_at
                    .format(&time::format_description::well_known::Rfc3339)
                    .unwrap_or_default();
                let size = b
                    .size_bytes
                    .map(|n| n.to_string())
                    .unwrap_or_else(|| "-".into());
                println!(
                    "  {:<36} {:<28} {:>10} {:<8} {created}",
                    b.id, b.file_name, size, b.status
                );
                if let Some(e) = b.error.as_deref().filter(|e| !e.is_empty()) {
                    style::tip(&format!("error: {e}"));
                }
            }
        }
        BackupCmd::Create => {
            style::tip("creating full site backup (pg_dump + files)…");
            // Prefer DATABASE_URL after setup_db / local_pg relocation.
            let database_url =
                std::env::var("DATABASE_URL").unwrap_or_else(|_| cfg.database_url.clone());
            let path = pelty_api::backup::backup_now(&pool, &database_url).await?;
            style::success(&format!("backup written to {}", path.display()));
        }
        BackupCmd::Delete { id } => {
            // Remove the archive first so a filesystem failure leaves the DB
            // record intact and the delete stays retryable.
            let b = pelty_database::admin_ops::backup(&pool, id).await?;
            if let Some(p) = pelty_api::backup::path_for(&b.file_name) {
                match std::fs::remove_file(&p) {
                    Ok(()) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => return Err(e.into()),
                }
            }
            let name = pelty_database::admin_ops::delete_backup(&pool, id).await?;
            style::success(&format!("deleted backup {id} ({name})"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses() {
        assert_eq!(parse(&["backup"]).unwrap(), BackupCmd::List);
        assert_eq!(parse(&["backup", "list"]).unwrap(), BackupCmd::List);
        assert_eq!(parse(&["backups", "list"]).unwrap(), BackupCmd::List);
        assert_eq!(parse(&["backup", "create"]).unwrap(), BackupCmd::Create);
        assert_eq!(parse(&["backup", "now"]).unwrap(), BackupCmd::Create);
        assert_eq!(parse(&["backups", "create"]).unwrap(), BackupCmd::Create);
        let id = Uuid::nil();
        assert_eq!(
            parse(&["backup", "delete", &id.to_string()]).unwrap(),
            BackupCmd::Delete { id }
        );
        assert_eq!(
            parse(&["backups", "delete", &id.to_string()]).unwrap(),
            BackupCmd::Delete { id }
        );
        assert!(parse(&["backup", "delete", "nope"]).is_err());
        assert!(parse(&["backup", "list", &id.to_string()]).is_err());
        assert!(parse(&["backup", "create", &id.to_string()]).is_err());
        assert!(parse(&["backup", "wat"]).is_err());
        assert!(is_backup_invocation(&["backups"]));
        assert!(!is_backup_invocation(&["restore"]));
        assert!(!is_backup_invocation(&[]));
    }
}
