//! `pelty status` — one-shot health without starting the HTTP server.
use pelty_cli::style;
use pelty_core::config::Config;

pub fn is_status_invocation(args: &[&str]) -> bool {
    matches!(args, ["status"] | ["doctor"])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_status_aliases() {
        assert!(is_status_invocation(&["status"]));
        assert!(is_status_invocation(&["doctor"]));
        assert!(!is_status_invocation(&["health"]));
        assert!(!is_status_invocation(&["status", "extra"]));
        assert!(!is_status_invocation(&[]));
    }
}

pub async fn exec(cfg: Config) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    style::print_banner("pelty", env!("CARGO_PKG_VERSION"));
    style::label("version", env!("CARGO_PKG_VERSION"));
    style::label("target", crate::update::TARGET);
    style::label("bind", &cfg.bind.to_string());
    style::label("public_url", &cfg.public_url);
    style::label(
        "database",
        if cfg.database_url.is_empty() {
            "(empty)"
        } else {
            "(set)"
        },
    );

    match pelty_database::connect(&cfg.database_url, 2).await {
        Ok(pool) => {
            let total: i64 = sqlx::query_scalar("SELECT count(*) FROM users")
                .fetch_one(&pool)
                .await
                .map_err(|e| format!("users count failed: {e}"))?;
            let addons = pelty_database::addon_registry::list(&pool)
                .await
                .map(|a| a.len())
                .map_err(|e| format!("installed addons list failed: {e}"))?;
            style::success("database reachable");
            style::label("users", &total.to_string());
            style::label("installed_addons", &addons.to_string());
        }
        Err(e) => {
            style::failure(&format!("database unreachable: {e}"));
            return Err(e.into());
        }
    }

    if let Some(redis) = cfg
        .redis_url
        .as_ref()
        .map(|r| r.0.as_str())
        .filter(|u| !u.is_empty())
    {
        let sh = pelty_api::shared::Shared::new(Some(redis.to_string()));
        match sh.ping().await {
            Ok(d) => style::success(&format!("redis ok ({} ms)", d.as_millis())),
            Err(e) => {
                style::failure(&format!("redis: {e}"));
                return Err(format!("redis unreachable: {e}").into());
            }
        }
    } else {
        style::tip("redis not configured");
    }
    Ok(())
}
