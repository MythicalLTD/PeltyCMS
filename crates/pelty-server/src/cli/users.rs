//! `pelty user …` / `pelty admin …` — full account management from the CLI.
use dialoguer::{theme::ColorfulTheme, Password};
use pelty_cli::style;
use pelty_core::config::Config;
use std::io::IsTerminal;
use uuid::Uuid;

pub const ROLES: &[&str] = &["customer", "staff", "admin"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UserCmd {
    Create {
        email: String,
        role: String,
        name: String,
        password: Option<String>,
        /// Legacy `admin create`: read the first stdin line before generating.
        stdin_password: bool,
    },
    List {
        limit: i64,
    },
    Show {
        email: String,
    },
    ResetPassword {
        email: String,
        password: Option<String>,
    },
    SetActive {
        email: String,
        active: bool,
    },
    SetName {
        email: String,
        name: String,
    },
    SetRoles {
        email: String,
        roles: Vec<String>,
    },
    VerifyEmail {
        email: String,
    },
    Unlock {
        email: String,
    },
    Delete {
        email: String,
        yes: bool,
    },
    /// `admin login`: without an email, pick from the active admins.
    Login {
        email: Option<String>,
    },
}

pub fn parse(args: &[&str]) -> Result<UserCmd, String> {
    match args {
        ["admin", "create", email, rest @ ..] => {
            let (name, password) = parse_named_flags(rest, "Administrator")?;
            Ok(UserCmd::Create {
                email: (*email).into(),
                role: "admin".into(),
                name,
                password,
                stdin_password: true,
            })
        }
        ["user", "create", email, rest @ ..] => {
            let mut role = "customer".to_string();
            let mut name = email.split('@').next().unwrap_or("User").to_string();
            let mut password = None;
            let mut i = 0;
            while i < rest.len() {
                match rest[i] {
                    "--role" => {
                        let v = rest.get(i + 1).ok_or("missing value for --role")?;
                        if !ROLES.contains(v) {
                            return Err(format!("role must be one of {}", ROLES.join(", ")));
                        }
                        role = (*v).into();
                        i += 2;
                    }
                    "--name" => {
                        let (n, next) = take_value_words(rest, i + 1, "--name")?;
                        name = n;
                        i = next;
                    }
                    "--password" => {
                        password = Some((*rest.get(i + 1).ok_or("missing value for --password")?).into());
                        i += 2;
                    }
                    other => return Err(format!("unknown user create option {other}")),
                }
            }
            Ok(UserCmd::Create {
                email: (*email).into(),
                role,
                name,
                password,
                stdin_password: false,
            })
        }
        ["user", "list"] => Ok(UserCmd::List { limit: 25 }),
        ["user", "list", n] => {
            let limit: i64 = n.parse().map_err(|_| "user list takes an optional positive count".to_string())?;
            if limit < 1 { return Err("user list count must be >= 1".into()); }
            Ok(UserCmd::List { limit })
        }
        ["user", "show", email] => Ok(UserCmd::Show { email: (*email).into() }),
        ["user", "enable", email] => Ok(UserCmd::SetActive { email: (*email).into(), active: true }),
        ["user", "disable", email] => Ok(UserCmd::SetActive { email: (*email).into(), active: false }),
        ["user", "set-name", email, rest @ ..] => {
            let (name, _) = take_value_words(rest, 0, "set-name")?;
            Ok(UserCmd::SetName { email: (*email).into(), name })
        }
        ["user", "set-roles", email, roles @ ..] if !roles.is_empty() => {
            let roles: Vec<String> = roles.iter().map(|s| (*s).to_string()).collect();
            for r in &roles {
                if !ROLES.contains(&r.as_str()) {
                    return Err(format!("role must be one of {}", ROLES.join(", ")));
                }
            }
            Ok(UserCmd::SetRoles { email: (*email).into(), roles })
        }
        ["user", "verify-email", email] => Ok(UserCmd::VerifyEmail { email: (*email).into() }),
        ["user", "unlock", email] => Ok(UserCmd::Unlock { email: (*email).into() }),
        ["user", "delete", email] => Ok(UserCmd::Delete { email: (*email).into(), yes: false }),
        ["user", "delete", email, "--yes"] | ["user", "delete", "--yes", email] => {
            Ok(UserCmd::Delete { email: (*email).into(), yes: true })
        }
        ["user", "reset-password", email, rest @ ..] | ["admin", "reset-password", email, rest @ ..] => {
            let mut password = None;
            let mut i = 0;
            while i < rest.len() {
                match rest[i] {
                    "--password" => {
                        password = Some((*rest.get(i + 1).ok_or("missing value for --password")?).into());
                        i += 2;
                    }
                    other => return Err(format!("unknown reset-password option {other}")),
                }
            }
            Ok(UserCmd::ResetPassword { email: (*email).into(), password })
        }
        ["admin", "login"] => Ok(UserCmd::Login { email: None }),
        ["admin", "login", email] if !email.starts_with('-') => {
            Ok(UserCmd::Login { email: Some((*email).into()) })
        }
        ["user", ..] => Err("usage: user create|list|show|enable|disable|set-name|set-roles|verify-email|unlock|reset-password|delete …".into()),
        ["admin", ..] => Err("usage: admin create <email> [--name N] [--password P]\n       admin reset-password <email> [--password P]\n       admin login [<email>]".into()),
        _ => Err(String::new()),
    }
}

fn take_value_words(rest: &[&str], start: usize, flag: &str) -> Result<(String, usize), String> {
    let mut parts = Vec::new();
    let mut i = start;
    while i < rest.len() && !rest[i].starts_with("--") {
        parts.push(rest[i]);
        i += 1;
    }
    if parts.is_empty() {
        return Err(format!("missing value for {flag}"));
    }
    Ok((parts.join(" "), i))
}

fn parse_named_flags(
    rest: &[&str],
    default_name: &str,
) -> Result<(String, Option<String>), String> {
    let mut name = default_name.to_string();
    let mut password = None;
    let mut i = 0;
    while i < rest.len() {
        match rest[i] {
            "--name" => {
                let (n, next) = take_value_words(rest, i + 1, "--name")?;
                name = n;
                i = next;
            }
            "--password" => {
                password = Some((*rest.get(i + 1).ok_or("missing value for --password")?).into());
                i += 2;
            }
            other => return Err(format!("unknown option {other}")),
        }
    }
    Ok((name, password))
}

pub fn is_user_invocation(args: &[&str]) -> bool {
    matches!(
        args,
        ["user", ..]
            | ["admin", "create", ..]
            | ["admin", "reset-password", ..]
            | ["admin", "login", ..]
    )
}

pub fn resolve_password(
    provided: Option<String>,
    env_keys: &[&str],
    prompt: &str,
    generate: bool,
    stdin_fallback: bool,
) -> Result<(String, bool), String> {
    if let Some(p) = provided.filter(|p| !p.is_empty()) {
        return Ok((p, false));
    }
    for k in env_keys {
        if let Ok(p) = std::env::var(k) {
            if !p.is_empty() {
                return Ok((p, false));
            }
        }
    }
    if std::io::stdin().is_terminal() && std::io::stdout().is_terminal() {
        let p = Password::with_theme(&ColorfulTheme::default())
            .with_prompt(prompt)
            .with_confirmation("Repeat password", "The two entries differ, try again")
            .interact()
            .map_err(|e| e.to_string())?;
        if p.is_empty() {
            return Err("password must not be empty".into());
        }
        return Ok((p, false));
    }
    // Legacy `admin create` scripts pipe the password on stdin (never a TTY).
    if stdin_fallback && !std::io::stdin().is_terminal() {
        use std::io::BufRead;
        let mut line = String::new();
        std::io::stdin()
            .lock()
            .read_line(&mut line)
            .map_err(|e| e.to_string())?;
        let p = line.trim_end_matches(['\r', '\n']).to_string();
        if !p.is_empty() {
            return Ok((p, false));
        }
    }
    if generate {
        return Ok((crate::console::generate_password(), true));
    }
    Err(
        "password required (pass --password, set PELTY_USER_PASSWORD / PELTY_ADMIN_PASSWORD, or run in a TTY)"
            .into(),
    )
}

async fn find_email(
    pool: &pelty_database::Pool,
    email: &str,
) -> Result<pelty_database::users::User, String> {
    let email = pelty_auth::service::normalize_email(email).map_err(|e| format!("{e}"))?;
    pelty_database::users::find_by_email(pool, &email)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("no user with email {email}"))
}

/// `pelty_auth` / `AppError` failures as `message (code)`.
fn app_err(e: pelty_core::AppError) -> String {
    format!("{e} ({})", e.code())
}

/// Register an account with one role; shared by `user create` and the TUI.
pub async fn create_account(
    pool: &pelty_database::Pool,
    email: &str,
    role: &str,
    name: &str,
    password: &str,
) -> Result<pelty_database::users::User, pelty_core::AppError> {
    let auth = pelty_auth::AuthService {
        pool: pool.clone(),
        idle: time::Duration::minutes(1),
        absolute: time::Duration::minutes(1),
    };
    auth.register(
        pelty_auth::RegisterInput {
            email,
            password,
            display_name: name,
        },
        role,
        None,
    )
    .await
}

/// Set a new password (policy checked), sign the user out everywhere and
/// revoke their API keys. Returns how many sessions were signed out.
pub async fn set_password(
    pool: &pelty_database::Pool,
    u: &pelty_database::users::User,
    password: &str,
) -> Result<u64, String> {
    pelty_auth::policy::load(pool)
        .await
        .map_err(app_err)?
        .check_password(password, &u.email)
        .map_err(app_err)?;
    let hash = pelty_auth::password::hash(password).map_err(|e| e.to_string())?;
    let db = |e: sqlx::Error| e.to_string();
    // Password update, session/API-key revokes, and audit stay atomic so a
    // failed audit cannot hide a committed password change from the operator.
    let mut tx = pool.begin().await.map_err(db)?;
    sqlx::query("UPDATE users SET password_hash = $2, password_changed_at = now() WHERE id = $1")
        .bind(u.id)
        .bind(&hash)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    let revoked = sqlx::query(
        "UPDATE sessions SET revoked_at = now() WHERE user_id = $1 AND revoked_at IS NULL",
    )
    .bind(u.id)
    .execute(&mut *tx)
    .await
    .map_err(db)?
    .rows_affected();
    sqlx::query("UPDATE api_keys SET revoked_at = now() WHERE user_id = $1 AND revoked_at IS NULL")
        .bind(u.id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    sqlx::query(
        "INSERT INTO audit_logs (actor_id, action, target, ip, metadata) VALUES ($1,$2,$3,$4,$5)",
    )
    .bind(None::<Uuid>)
    .bind("auth.password_reset")
    .bind(Some(u.id.to_string()))
    .bind(None::<String>)
    .bind(serde_json::json!({ "sessions_revoked": revoked, "via": "cli" }))
    .execute(&mut *tx)
    .await
    .map_err(db)?;
    tx.commit().await.map_err(db)?;
    Ok(revoked)
}

/// Why `u` cannot be erased right now, as an i18n error code.
pub async fn erase_blocker(
    pool: &pelty_database::Pool,
    u: &pelty_database::users::User,
) -> Result<Option<&'static str>, pelty_core::AppError> {
    pelty_database::gdpr::blocker(pool, u.id).await
}

/// Delete an account the way the admin panel does: GDPR erasure. The user
/// and customer record are anonymised, credentials and sessions removed;
/// invoices, payments and orders stay for bookkeeping. Refused for staff and
/// admin accounts and while services are live or invoices unpaid.
pub async fn erase_account(
    pool: &pelty_database::Pool,
    u: &pelty_database::users::User,
) -> Result<(), pelty_core::AppError> {
    use pelty_database::gdpr;
    if let Some(code) = gdpr::blocker(pool, u.id).await? {
        return Err(pelty_core::AppError::Conflict(code));
    }
    let request = match gdpr::latest_for(pool, u.id).await? {
        Some(r) if r.status == "pending" => r,
        _ => gdpr::create(pool, u.id, &u.email, "deleted from the pelty CLI").await?,
    };
    gdpr::erase_system(pool, request.id).await?;
    pelty_database::audit::record(
        pool,
        None,
        "gdpr.erased",
        Some(&request.id.to_string()),
        None,
        serde_json::json!({ "user": u.id, "via": "cli" }),
    )
    .await
}

pub async fn exec(
    mut cfg: Config,
    cmd: UserCmd,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let pool = crate::setup_db(&mut cfg).await?;
    match cmd {
        UserCmd::Create {
            email,
            role,
            name,
            password,
            stdin_password,
        } => {
            // Password for non-interactive `user` / `admin create` when `--password`
            // is omitted (CI / scripts). Admin create prefers PELTY_ADMIN_PASSWORD;
            // other roles prefer PELTY_USER_PASSWORD; each falls back to the other.
            // Legacy `admin create` also reads a piped stdin password before generating.
            let env_keys: &[&str] = if role == "admin" {
                // PELTY_ADMIN_PASSWORD: password for admin create / reset when no --password.
                &["PELTY_ADMIN_PASSWORD", "PELTY_USER_PASSWORD"]
            } else {
                // PELTY_USER_PASSWORD: password for user create / reset when no --password.
                &["PELTY_USER_PASSWORD", "PELTY_ADMIN_PASSWORD"]
            };
            let (password, generated) = resolve_password(
                password,
                env_keys,
                &format!("Password for {email}"),
                true,
                stdin_password,
            )?;
            let user = create_account(&pool, &email, &role, &name, &password)
                .await
                .map_err(|e| format!("could not create user: {}", app_err(e)))?;
            style::success(&format!(
                "user created: {} ({}) role={role}",
                user.email, user.id
            ));
            style::label("email", &user.email);
            style::label("id", &user.id.to_string());
            style::label("role", &role);
            style::label("name", &name);
            if generated {
                style::label("password", &password);
                style::tip("password shown once; change it after signing in");
            }
        }
        UserCmd::List { limit } => {
            let (users, total) = pelty_database::users::list(&pool, limit, 0).await?;
            style::print_section(&format!("Users (showing {} of {total})", users.len()));
            println!(
                "  {:<36} {:<32} {:<16} {:<7} {}",
                style::muted().apply_to("id"),
                style::muted().apply_to("email"),
                style::muted().apply_to("roles"),
                style::muted().apply_to("active"),
                style::muted().apply_to("created")
            );
            for u in &users {
                let roles = pelty_database::users::roles(&pool, u.id).await?.join(",");
                let created = u
                    .created_at
                    .format(&time::format_description::well_known::Rfc3339)
                    .unwrap_or_default();
                println!(
                    "  {:<36} {:<32} {:<16} {:<7} {created}",
                    u.id, u.email, roles, u.is_active
                );
            }
        }
        UserCmd::Show { email } => {
            let u = find_email(&pool, &email).await?;
            let roles = pelty_database::users::roles(&pool, u.id).await?;
            let perms = pelty_database::users::permissions(&pool, u.id).await?;
            style::success(&format!("user {}", u.email));
            style::label("id", &u.id.to_string());
            style::label("name", &u.display_name);
            style::label("active", &u.is_active.to_string());
            style::label("roles", &roles.join(", "));
            style::label("permissions", &perms.join(", "));
            style::label(
                "verified",
                &u.email_verified_at
                    .map(|t| {
                        t.format(&time::format_description::well_known::Rfc3339)
                            .unwrap_or_default()
                    })
                    .unwrap_or_else(|| "no".into()),
            );
        }
        UserCmd::SetActive { email, active } => {
            let u = find_email(&pool, &email).await?;
            pelty_database::users::set_active(&pool, u.id, active).await?;
            if !active {
                let _ = pelty_database::sessions::revoke_all(&pool, u.id).await?;
            }
            style::success(&format!(
                "{} {}",
                u.email,
                if active {
                    "enabled"
                } else {
                    "disabled (sessions revoked)"
                }
            ));
        }
        UserCmd::SetName { email, name } => {
            let u = find_email(&pool, &email).await?;
            pelty_database::users::set_display_name(&pool, u.id, &name).await?;
            style::success(&format!("{} display name set to {name}", u.email));
        }
        UserCmd::SetRoles { email, roles } => {
            let u = find_email(&pool, &email).await?;
            pelty_database::staff::set_user_roles(&pool, Uuid::nil(), u.id, &roles).await?;
            style::success(&format!("{} roles → {}", u.email, roles.join(", ")));
        }
        UserCmd::VerifyEmail { email } => {
            let u = find_email(&pool, &email).await?;
            pelty_database::users::mark_verified(&pool, u.id).await?;
            style::success(&format!("{} marked email-verified", u.email));
        }
        UserCmd::Unlock { email } => {
            let u = find_email(&pool, &email).await?;
            pelty_database::users::login_succeeded(&pool, u.id).await?;
            style::success(&format!("{} unlocked (failure counter cleared)", u.email));
        }
        UserCmd::ResetPassword { email, password } => {
            // Same env keys as create (see PELTY_USER_PASSWORD / PELTY_ADMIN_PASSWORD above).
            let (password, generated) = resolve_password(
                password,
                &["PELTY_USER_PASSWORD", "PELTY_ADMIN_PASSWORD"],
                &format!("New password for {email}"),
                true,
                false,
            )?;
            let u = find_email(&pool, &email).await?;
            let revoked = set_password(&pool, &u, &password).await?;
            style::success(&format!(
                "password of {} changed; {revoked} session(s) signed out",
                u.email
            ));
            if generated {
                style::label("password", &password);
                style::tip("password shown once");
            }
        }
        UserCmd::Delete { email, yes } => {
            let u = find_email(&pool, &email).await?;
            if let Some(code) = erase_blocker(&pool, &u).await? {
                return Err(format!("{} cannot be deleted: {code}", u.email).into());
            }
            if !yes {
                if !(std::io::stdin().is_terminal() && std::io::stdout().is_terminal()) {
                    return Err("pass --yes to delete without a terminal".into());
                }
                style::tip(
                    "the account and customer details are anonymised; invoices, payments and orders are kept",
                );
                let typed: String = dialoguer::Input::with_theme(&ColorfulTheme::default())
                    .with_prompt(format!("Type {} to delete it", u.email))
                    .allow_empty(true)
                    .interact_text()
                    .map_err(|e| e.to_string())?;
                if typed.trim() != u.email {
                    return Err("email did not match; nothing deleted".into());
                }
            }
            erase_account(&pool, &u).await.map_err(app_err)?;
            style::success(&format!("{} deleted (anonymised)", u.email));
        }
        UserCmd::Login { email } => {
            super::login::run(&pool, &cfg.public_url, email.as_deref()).await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_create_and_manage() {
        assert!(
            matches!(parse(&["user", "create", "a@b.co"]).unwrap(), UserCmd::Create { role, .. } if role == "customer")
        );
        assert_eq!(
            parse(&["user", "enable", "a@b.co"]).unwrap(),
            UserCmd::SetActive {
                email: "a@b.co".into(),
                active: true
            }
        );
        assert_eq!(
            parse(&["user", "disable", "a@b.co"]).unwrap(),
            UserCmd::SetActive {
                email: "a@b.co".into(),
                active: false
            }
        );
        assert_eq!(
            parse(&["user", "set-roles", "a@b.co", "staff", "admin"]).unwrap(),
            UserCmd::SetRoles {
                email: "a@b.co".into(),
                roles: vec!["staff".into(), "admin".into()]
            }
        );
        assert!(parse(&["user", "set-roles", "a@b.co", "root"]).is_err());
        assert_eq!(
            parse(&["user", "delete", "a@b.co"]).unwrap(),
            UserCmd::Delete {
                email: "a@b.co".into(),
                yes: false
            }
        );
        assert_eq!(
            parse(&["user", "delete", "a@b.co", "--yes"]).unwrap(),
            UserCmd::Delete {
                email: "a@b.co".into(),
                yes: true
            }
        );
        assert!(parse(&["user", "delete"]).is_err());
    }

    #[test]
    fn parses_create_flags() {
        let c = parse(&[
            "user",
            "create",
            "a@b.co",
            "--role",
            "staff",
            "--name",
            "Ada",
            "Lovelace",
            "--password",
            "unit-test-only",
        ])
        .unwrap();
        assert_eq!(
            c,
            UserCmd::Create {
                email: "a@b.co".into(),
                role: "staff".into(),
                name: "Ada Lovelace".into(),
                password: Some("unit-test-only".into()),
                stdin_password: false,
            }
        );
        assert!(parse(&["user", "create", "a@b.co", "--role", "root"]).is_err());
        assert!(parse(&["user", "create", "a@b.co", "--password"]).is_err());
        assert!(parse(&["user", "create", "a@b.co", "--bogus"]).is_err());
    }

    #[test]
    fn parses_list_show_and_misc() {
        assert_eq!(
            parse(&["user", "list"]).unwrap(),
            UserCmd::List { limit: 25 }
        );
        assert_eq!(
            parse(&["user", "list", "5"]).unwrap(),
            UserCmd::List { limit: 5 }
        );
        assert!(parse(&["user", "list", "0"]).is_err());
        assert!(parse(&["user", "list", "nope"]).is_err());
        assert_eq!(
            parse(&["user", "show", "a@b.co"]).unwrap(),
            UserCmd::Show {
                email: "a@b.co".into()
            }
        );
        assert_eq!(
            parse(&["user", "set-name", "a@b.co", "New", "Name"]).unwrap(),
            UserCmd::SetName {
                email: "a@b.co".into(),
                name: "New Name".into()
            }
        );
        assert!(parse(&["user", "set-name", "a@b.co"]).is_err());
        assert_eq!(
            parse(&["user", "verify-email", "a@b.co"]).unwrap(),
            UserCmd::VerifyEmail {
                email: "a@b.co".into()
            }
        );
        assert_eq!(
            parse(&["user", "unlock", "a@b.co"]).unwrap(),
            UserCmd::Unlock {
                email: "a@b.co".into()
            }
        );
        assert_eq!(
            parse(&["user", "reset-password", "a@b.co", "--password", "x"]).unwrap(),
            UserCmd::ResetPassword {
                email: "a@b.co".into(),
                password: Some("x".into())
            }
        );
        assert!(parse(&["user"]).is_err());
        assert!(parse(&["user", "wat"]).is_err());
    }

    #[test]
    fn admin_aliases() {
        let c = parse(&["admin", "create", "a@b.co", "--name", "Ops"]).unwrap();
        assert!(matches!(
            c,
            UserCmd::Create {
                role,
                name,
                stdin_password: true,
                ..
            } if role == "admin" && name == "Ops"
        ));
        assert_eq!(
            parse(&["admin", "reset-password", "a@b.co"]).unwrap(),
            UserCmd::ResetPassword {
                email: "a@b.co".into(),
                password: None
            }
        );
        assert!(parse(&["admin"]).is_err());
        assert!(is_user_invocation(&["admin", "create", "a@b.co"]));
        assert!(!is_user_invocation(&["admin", "list"]));
    }

    #[test]
    fn parses_admin_login() {
        assert_eq!(
            parse(&["admin", "login"]).unwrap(),
            UserCmd::Login { email: None }
        );
        assert_eq!(
            parse(&["admin", "login", "a@b.co"]).unwrap(),
            UserCmd::Login {
                email: Some("a@b.co".into())
            }
        );
        assert!(parse(&["admin", "login", "--bogus"]).is_err());
        assert!(parse(&["admin", "login", "a@b.co", "extra"]).is_err());
        assert!(is_user_invocation(&["admin", "login"]));
    }

    #[test]
    fn resolve_password_uses_provided() {
        let (p, gen) = resolve_password(Some("abc".into()), &[], "q", false, false).unwrap();
        assert_eq!(p, "abc");
        assert!(!gen);
        // Empty `Some("")` is ignored (same as None); do not call without env/generate
        // here — a TTY would block on an interactive prompt.
    }

    #[test]
    fn resolve_password_reads_env() {
        let key = "PELTY_TEST_CLI_USER_PASSWORD_UNIT";
        // Ensure a clean slate even if a prior failed test left the var set.
        std::env::remove_var(key);
        std::env::set_var(key, "from-env");
        let got = resolve_password(None, &[key], "q", false, false);
        std::env::remove_var(key);
        let (p, gen) = got.unwrap();
        assert_eq!(p, "from-env");
        assert!(!gen);
        // Provided password wins over env.
        std::env::set_var(key, "from-env");
        let (p, gen) =
            resolve_password(Some("explicit".into()), &[key], "q", false, false).unwrap();
        std::env::remove_var(key);
        assert_eq!(p, "explicit");
        assert!(!gen);
    }

    #[test]
    fn resolve_password_rejects_empty_without_generate() {
        // Interactive Password::interact runs when a TTY is attached.
        if std::io::stdin().is_terminal() && std::io::stdout().is_terminal() {
            return;
        }
        let err = resolve_password(
            Some(String::new()),
            &["PELTY_MISSING_ENV_KEY_XYZ"],
            "q",
            false,
            false,
        )
        .unwrap_err();
        assert!(err.contains("password required"));
    }

    #[test]
    fn resolve_password_can_generate() {
        // Run the assertion in a child with nonterminal stdin so a local TTY
        // cannot turn this into an interactive Password::interact prompt.
        if std::env::var_os("PELTY_TEST_RESOLVE_PW_CHILD").is_some() {
            let (p, gen) =
                resolve_password(None, &["PELTY_MISSING_ENV_KEY_XYZ"], "q", true, false).unwrap();
            assert!(gen);
            assert!(p.len() >= 12);
            return;
        }
        let exe = std::env::current_exe().expect("current_exe");
        let status = std::process::Command::new(&exe)
            .args([
                "cli::users::tests::resolve_password_can_generate",
                "--exact",
                "--nocapture",
            ])
            .env("PELTY_TEST_RESOLVE_PW_CHILD", "1")
            .env_remove("PELTY_MISSING_ENV_KEY_XYZ")
            .stdin(std::process::Stdio::null())
            .status()
            .expect("spawn resolve_password child");
        assert!(
            status.success(),
            "noninteractive generate child failed: {status}"
        );
    }

    #[test]
    fn create_defaults_display_name_from_email_local_part() {
        let c = parse(&["user", "create", "ops@example.com"]).unwrap();
        assert!(matches!(
            c,
            UserCmd::Create { name, role, password: None, stdin_password: false, .. }
                if name == "ops" && role == "customer"
        ));
    }

    #[test]
    fn admin_create_accepts_password_flag() {
        assert_eq!(
            parse(&["admin", "create", "a@b.co", "--password", "unit-test-only"]).unwrap(),
            UserCmd::Create {
                email: "a@b.co".into(),
                role: "admin".into(),
                name: "Administrator".into(),
                password: Some("unit-test-only".into()),
                stdin_password: true,
            }
        );
        assert!(parse(&["admin", "create", "a@b.co", "--password"]).is_err());
        assert!(parse(&["admin", "create", "a@b.co", "--bogus"]).is_err());
    }

    #[test]
    fn reset_password_rejects_unknown_options() {
        assert!(parse(&["user", "reset-password", "a@b.co", "--force"]).is_err());
        assert!(parse(&["admin", "reset-password", "a@b.co", "--password"]).is_err());
    }

    #[test]
    fn is_user_invocation_covers_user_family() {
        assert!(is_user_invocation(&["user", "list"]));
        assert!(is_user_invocation(&["user"]));
        assert!(is_user_invocation(&["admin", "reset-password", "a@b.co"]));
        assert!(!is_user_invocation(&["admin", "migrate"]));
        assert!(!is_user_invocation(&["admin", "list"]));
        assert!(!is_user_invocation(&["settings", "list"]));
        assert!(!is_user_invocation(&["serve"]));
        assert!(!is_user_invocation(&[]));
    }

    #[test]
    fn reset_password_without_flag_leaves_password_none() {
        assert_eq!(
            parse(&["user", "reset-password", "a@b.co"]).unwrap(),
            UserCmd::ResetPassword {
                email: "a@b.co".into(),
                password: None
            }
        );
    }

    #[test]
    fn roles_constant_is_stable() {
        assert_eq!(ROLES, &["customer", "staff", "admin"]);
    }
}
