//! `pelty admin login`: one-time browser sign-in for an administrator.
use dialoguer::{theme::ColorfulTheme, Select};
use pelty_cli::style;
use pelty_database::{user_tokens, users::User, Pool};
use std::io::IsTerminal;
use std::process::{Command, Stdio};

const TTL_MINUTES: i64 = 5;

type BoxErr = Box<dyn std::error::Error + Send + Sync>;

pub async fn run(pool: &Pool, public_url: &str, email: Option<&str>) -> Result<(), BoxErr> {
    let interactive = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
    let admins = pelty_database::users::active_admins(pool).await?;
    let Some(user) = choose(admins, email, interactive)? else {
        style::tip("cancelled; no link created");
        return Ok(());
    };
    let url = create_link(pool, public_url, &user).await?;
    if interactive && has_local_browser() && open_browser(&url) {
        style::success(&format!("opening your browser as {}", user.email));
    } else {
        style::success(&format!("sign-in link for {}", user.email));
    }
    println!("  {url}");
    style::tip(&format!(
        "works once, expires in {TTL_MINUTES} minutes; the server must be running. Two-factor is still asked for if it is on."
    ));
    Ok(())
}

/// `None` means the picker was cancelled.
fn choose(
    mut admins: Vec<User>,
    email: Option<&str>,
    interactive: bool,
) -> Result<Option<User>, String> {
    if let Some(email) = email {
        let email = pelty_auth::service::normalize_email(email).map_err(|e| e.to_string())?;
        return admins
            .into_iter()
            .find(|u| u.email.eq_ignore_ascii_case(&email))
            .map(Some)
            .ok_or_else(|| format!("no active admin with email {email}"));
    }
    match admins.len() {
        0 => Err("no active admin account; create one with `admin create <email>`".into()),
        1 => Ok(admins.pop()),
        _ if !interactive => Err("several admins exist; pass an email: admin login <email>".into()),
        _ => {
            let labels: Vec<String> = admins
                .iter()
                .map(|u| format!("{} <{}>", u.display_name, u.email))
                .collect();
            let picked = Select::with_theme(&ColorfulTheme::default())
                .with_prompt("Sign in as")
                .items(&labels)
                .default(0)
                .interact_opt()
                .map_err(|e| e.to_string())?;
            Ok(picked.map(|i| admins.swap_remove(i)))
        }
    }
}

async fn create_link(pool: &Pool, public_url: &str, user: &User) -> Result<String, BoxErr> {
    let token = pelty_auth::token::generate();
    // Audit first: a link must never exist without a record of it.
    pelty_database::audit::record(
        pool,
        None,
        "auth.login_link_created",
        Some(&user.id.to_string()),
        None,
        serde_json::json!({ "via": "cli" }),
    )
    .await?;
    user_tokens::issue(
        pool,
        user.id,
        user_tokens::SETUP_LOGIN,
        &pelty_auth::token::hash(&token),
        time::Duration::minutes(TTL_MINUTES),
    )
    .await?;
    Ok(crate::setup::setup_login_url(public_url, &token))
}

/// A browser opened over SSH would appear on the remote machine, if at all.
fn has_local_browser() -> bool {
    let set = |k: &str| std::env::var_os(k).is_some_and(|v| !v.is_empty());
    if set("SSH_CONNECTION") || set("SSH_TTY") {
        return false;
    }
    cfg!(any(target_os = "macos", windows)) || set("DISPLAY") || set("WAYLAND_DISPLAY")
}

fn open_browser(url: &str) -> bool {
    let mut cmd = if cfg!(target_os = "macos") {
        Command::new("open")
    } else if cfg!(windows) {
        let mut c = Command::new("rundll32");
        c.arg("url.dll,FileProtocolHandler");
        c
    } else {
        Command::new("xdg-open")
    };
    cmd.arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn admin(email: &str) -> User {
        User {
            id: uuid::Uuid::new_v4(),
            email: email.into(),
            password_hash: String::new(),
            display_name: "Ops".into(),
            locale: None,
            is_active: true,
            email_verified_at: None,
            created_at: time::OffsetDateTime::UNIX_EPOCH,
            avatar_version: None,
        }
    }

    #[test]
    fn single_admin_needs_no_choice() {
        let got = choose(vec![admin("a@b.co")], None, false).unwrap().unwrap();
        assert_eq!(got.email, "a@b.co");
    }

    #[test]
    fn email_selects_only_a_listed_admin() {
        let list = || vec![admin("a@b.co"), admin("c@d.co")];
        let got = choose(list(), Some("C@D.co"), false).unwrap().unwrap();
        assert_eq!(got.email, "c@d.co");
        assert!(choose(list(), Some("customer@d.co"), false).is_err());
    }

    #[test]
    fn no_admin_or_ambiguous_without_terminal_fails() {
        assert!(choose(vec![], None, true).is_err());
        let err = choose(vec![admin("a@b.co"), admin("c@d.co")], None, false).unwrap_err();
        assert!(err.contains("admin login <email>"));
    }
}
