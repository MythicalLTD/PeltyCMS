//! `pelty settings …` — read/write `system_settings`.
use pelty_cli::style;
use pelty_core::config::Config;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsCmd {
    List { prefix: Option<String> },
    Get { key: String },
    Set { key: String, value: String },
}

pub fn is_settings_invocation(args: &[&str]) -> bool {
    matches!(args, ["settings", ..] | ["setting", ..])
}

pub fn parse(args: &[&str]) -> Result<SettingsCmd, String> {
    match args {
        ["settings", "list"] | ["setting", "list"] => Ok(SettingsCmd::List { prefix: None }),
        ["settings", "list", prefix] | ["setting", "list", prefix] => Ok(SettingsCmd::List {
            prefix: Some((*prefix).into()),
        }),
        ["settings", "get", key] | ["setting", "get", key] => Ok(SettingsCmd::Get {
            key: (*key).into(),
        }),
        ["settings", "set", key, value @ ..] | ["setting", "set", key, value @ ..]
            if !value.is_empty() =>
        {
            Ok(SettingsCmd::Set {
                key: (*key).into(),
                value: value.join(" "),
            })
        }
        ["settings", ..] | ["setting", ..] => Err(
            "usage: settings list [prefix]\n       settings get <key>\n       settings set <key> <json-or-text>"
                .into(),
        ),
        _ => Err(String::new()),
    }
}

fn parse_value(raw: &str) -> serde_json::Value {
    serde_json::from_str(raw).unwrap_or_else(|_| serde_json::Value::String(raw.to_string()))
}

pub async fn exec(
    mut cfg: Config,
    cmd: SettingsCmd,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let pool = crate::setup_db(&mut cfg).await?;
    match cmd {
        SettingsCmd::List { prefix } => {
            let rows = pelty_database::settings::list_keys(&pool, prefix.as_deref()).await?;
            style::print_section(&format!("Settings ({} keys)", rows.len()));
            for (k, v) in rows {
                let shown = v.to_string();
                let shown = if shown.chars().count() > 80 {
                    let cut: String = shown.chars().take(77).collect();
                    format!("{cut}…")
                } else {
                    shown
                };
                println!("  {}  {}", style::cmd().apply_to(format!("{k:<40}")), shown);
            }
        }
        SettingsCmd::Get { key } => match pelty_database::settings::get(&pool, &key).await? {
            Some(v) => {
                style::success(&format!("settings.{key}"));
                println!("{}", serde_json::to_string_pretty(&v)?);
            }
            None => return Err(format!("setting not found: {key}").into()),
        },
        SettingsCmd::Set { key, value } => {
            let v = parse_value(&value);
            pelty_database::settings::set(&pool, &key, v.clone()).await?;
            style::success(&format!("set {key}"));
            println!("{}", serde_json::to_string_pretty(&v)?);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses() {
        assert_eq!(
            parse(&["settings", "list"]).unwrap(),
            SettingsCmd::List { prefix: None }
        );
        assert_eq!(
            parse(&["settings", "list", "mail."]).unwrap(),
            SettingsCmd::List {
                prefix: Some("mail.".into())
            }
        );
        assert_eq!(
            parse(&["setting", "get", "theme.active"]).unwrap(),
            SettingsCmd::Get {
                key: "theme.active".into()
            }
        );
        assert_eq!(
            parse(&["settings", "set", "theme.active", "\"dark\""]).unwrap(),
            SettingsCmd::Set {
                key: "theme.active".into(),
                value: "\"dark\"".into()
            }
        );
        assert_eq!(
            parse(&["settings", "set", "site.name", "Pelty", "CMS"]).unwrap(),
            SettingsCmd::Set {
                key: "site.name".into(),
                value: "Pelty CMS".into()
            }
        );
        assert!(parse(&["settings", "set", "k"]).is_err());
        assert!(parse(&["settings", "wat"]).is_err());
        assert!(is_settings_invocation(&["setting", "list"]));
        assert!(!is_settings_invocation(&["set", "x"]));
    }

    #[test]
    fn parse_value_json_or_string() {
        assert!(parse_value("true").as_bool().unwrap());
        assert_eq!(parse_value("42").as_i64(), Some(42));
        assert!(parse_value("null").is_null());
        assert_eq!(parse_value(r#"{"a":1}"#), serde_json::json!({"a": 1}));
        assert_eq!(parse_value("hello"), serde_json::json!("hello"));
        assert_eq!(parse_value(""), serde_json::json!(""));
    }

    #[test]
    fn rejects_incomplete_and_detects_invocation() {
        assert!(parse(&["settings"])
            .unwrap_err()
            .contains("usage: settings"));
        assert!(parse(&["settings", "get"]).is_err());
        assert!(parse(&["setting", "set", "k"]).is_err());
        assert!(is_settings_invocation(&["settings"]));
        assert!(is_settings_invocation(&["setting", "get", "x"]));
        assert!(!is_settings_invocation(&["serve"]));
        assert!(!is_settings_invocation(&[]));
    }
}
