//! Database reads and writes behind `pelty tui`. User changes go through the
//! same functions as `pelty user …` (see `cli::users`).
use crate::cli::users;
use pelty_core::i18n::I18n;
use pelty_core::AppError;
use pelty_database::Pool;
use time::OffsetDateTime;
use uuid::Uuid;

/// Upper bound for one users page; the title shows "N of total" when cut.
pub const USER_LIMIT: i64 = 500;
pub const AUDIT_LIMIT: i64 = 300;

#[derive(Debug, Clone)]
pub struct UserRow {
    pub id: Uuid,
    pub email: String,
    pub name: String,
    pub active: bool,
    pub verified: bool,
    pub locked: bool,
    pub roles: Vec<String>,
    pub created: OffsetDateTime,
}

impl UserRow {
    /// Erasure rewrites the email to this domain (see `gdpr::erase`).
    pub fn erased(&self) -> bool {
        self.email.ends_with("@erased.invalid")
    }

    pub fn status(&self) -> &'static str {
        if self.erased() {
            "deleted"
        } else if !self.active {
            "disabled"
        } else if self.locked {
            "locked"
        } else {
            "active"
        }
    }
}

type Row = (
    Uuid,
    String,
    String,
    bool,
    bool,
    bool,
    Vec<String>,
    OffsetDateTime,
);

/// Newest users first, filtered by email or name when `query` is non-empty.
pub async fn users(pool: &Pool, query: &str) -> Result<(Vec<UserRow>, i64), String> {
    let pattern = format!(
        "%{}%",
        query
            .trim()
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_")
    );
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT u.id, u.email::text, u.display_name, u.is_active,
                u.email_verified_at IS NOT NULL, coalesce(u.locked_until > now(), false),
                coalesce(array_agg(r.name::text ORDER BY r.name) FILTER (WHERE r.name IS NOT NULL), '{}'),
                u.created_at
         FROM users u
         LEFT JOIN user_roles ur ON ur.user_id = u.id
         LEFT JOIN roles r ON r.id = ur.role_id
         WHERE u.email::text ILIKE $1 OR u.display_name ILIKE $1
         GROUP BY u.id
         ORDER BY u.created_at DESC
         LIMIT $2",
    )
    .bind(&pattern)
    .bind(USER_LIMIT)
    .fetch_all(pool)
    .await
    .map_err(|e| e.to_string())?;
    let total: i64 = sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(pool)
        .await
        .map_err(|e| e.to_string())?;
    let rows = rows
        .into_iter()
        .map(
            |(id, email, name, active, verified, locked, roles, created)| UserRow {
                id,
                email,
                name,
                active,
                verified,
                locked,
                roles,
                created,
            },
        )
        .collect();
    Ok((rows, total))
}

/// Turns `AppError` codes (`error.last_admin`) into the English UI message.
pub struct Errors<'a>(pub &'a I18n);

impl Errors<'_> {
    pub fn text(&self, e: &AppError) -> String {
        let code = e.code();
        let msg = self.0.t("en", code);
        if msg == code {
            e.to_string()
        } else {
            msg.to_string()
        }
    }
}

async fn user(pool: &Pool, id: Uuid) -> Result<pelty_database::users::User, String> {
    pelty_database::users::find(pool, id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "this user no longer exists".to_string())
}

pub async fn create_user(
    pool: &Pool,
    err: &Errors<'_>,
    email: &str,
    role: &str,
    name: &str,
    password: &str,
) -> Result<String, String> {
    let u = users::create_account(pool, email, role, name, password)
        .await
        .map_err(|e| err.text(&e))?;
    Ok(u.email)
}

pub async fn rename(pool: &Pool, id: Uuid, name: &str) -> Result<(), String> {
    pelty_database::users::set_display_name(pool, id, name)
        .await
        .map_err(|e| e.to_string())
}

pub async fn set_roles(
    pool: &Pool,
    err: &Errors<'_>,
    id: Uuid,
    roles: &[String],
) -> Result<(), String> {
    pelty_database::staff::set_user_roles(pool, Uuid::nil(), id, roles)
        .await
        .map_err(|e| err.text(&e))
}

/// Disabling also signs the user out everywhere, like `user disable`.
pub async fn set_active(pool: &Pool, id: Uuid, active: bool) -> Result<(), String> {
    pelty_database::users::set_active(pool, id, active)
        .await
        .map_err(|e| e.to_string())?;
    if !active {
        pelty_database::sessions::revoke_all(pool, id)
            .await
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub async fn verify(pool: &Pool, id: Uuid) -> Result<(), String> {
    pelty_database::users::mark_verified(pool, id)
        .await
        .map_err(|e| e.to_string())
}

pub async fn unlock(pool: &Pool, id: Uuid) -> Result<(), String> {
    pelty_database::users::login_succeeded(pool, id)
        .await
        .map_err(|e| e.to_string())
}

/// Returns the number of sessions signed out.
pub async fn set_password(pool: &Pool, id: Uuid, password: &str) -> Result<u64, String> {
    let u = user(pool, id).await?;
    users::set_password(pool, &u, password).await
}

/// `Some(reason)` when the account cannot be deleted right now.
pub async fn erase_blocker(
    pool: &Pool,
    err: &Errors<'_>,
    id: Uuid,
) -> Result<Option<String>, String> {
    let u = user(pool, id).await?;
    let code = users::erase_blocker(pool, &u)
        .await
        .map_err(|e| err.text(&e))?;
    Ok(code.map(|c| err.0.t("en", c).to_string()))
}

pub async fn erase(pool: &Pool, err: &Errors<'_>, id: Uuid) -> Result<(), String> {
    let u = user(pool, id).await?;
    users::erase_account(pool, &u)
        .await
        .map_err(|e| err.text(&e))
}

pub async fn addons(
    pool: &Pool,
) -> Result<Vec<pelty_database::addon_registry::InstalledAddon>, String> {
    pelty_database::addon_registry::list(pool)
        .await
        .map_err(|e| e.to_string())
}

pub async fn set_addon(pool: &Pool, id: &str, enabled: bool) -> Result<(), String> {
    if pelty_database::addon_registry::set_enabled(pool, id, enabled)
        .await
        .map_err(|e| e.to_string())?
    {
        Ok(())
    } else {
        Err(format!("addon {id} is no longer installed"))
    }
}

pub async fn backups(pool: &Pool) -> Result<Vec<pelty_database::admin_ops::Backup>, String> {
    pelty_database::admin_ops::backups(pool)
        .await
        .map_err(|e| e.to_string())
}

/// Returns the archive path.
pub async fn create_backup(pool: &Pool, database_url: &str) -> Result<String, String> {
    pelty_api::backup::backup_now(pool, database_url)
        .await
        .map(|p| p.display().to_string())
        .map_err(|e| e.to_string())
}

/// Same order as `backup delete`: archive first, so a filesystem failure
/// leaves the record and the delete can be retried.
pub async fn delete_backup(pool: &Pool, id: Uuid) -> Result<String, String> {
    let b = pelty_database::admin_ops::backup(pool, id)
        .await
        .map_err(|e| e.to_string())?;
    if let Some(p) = pelty_api::backup::path_for(&b.file_name) {
        match std::fs::remove_file(&p) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("could not remove {}: {e}", p.display())),
        }
    }
    pelty_database::admin_ops::delete_backup(pool, id)
        .await
        .map_err(|e| e.to_string())
}

pub async fn audit(pool: &Pool) -> Result<(Vec<pelty_database::audit::AuditEntry>, i64), String> {
    pelty_database::audit::list(pool, AUDIT_LIMIT, 0)
        .await
        .map_err(|e| e.to_string())
}

pub async fn settings(pool: &Pool) -> Result<Vec<(String, serde_json::Value)>, String> {
    pelty_database::settings::list_keys(pool, None)
        .await
        .map_err(|e| e.to_string())
}

/// One editable leaf of a setting: its JSON pointer inside the value.
#[derive(Debug, Clone, PartialEq)]
pub struct SettingField {
    /// `""` is the whole value; otherwise `/a/b` (RFC 6901).
    pub pointer: String,
    pub value: serde_json::Value,
}

impl SettingField {
    /// `a.b`, or `(value)` for a setting that is not an object.
    pub fn label(&self) -> String {
        if self.pointer.is_empty() {
            return "(value)".into();
        }
        self.pointer[1..]
            .split('/')
            .map(|p| p.replace("~1", "/").replace("~0", "~"))
            .collect::<Vec<_>>()
            .join(".")
    }

    /// Credentials are stored sealed with the server's encryption key, so
    /// they are never shown here and only the admin panel may change them.
    pub fn secret(&self) -> bool {
        let last = self
            .pointer
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        [
            "password",
            "secret",
            "token",
            "private",
            "_enc",
            "api_key",
            "apikey",
            "credential",
        ]
        .iter()
        .any(|w| last.contains(w))
    }
}

/// Leaves of `v` in key order; arrays stay one field (edited as JSON).
pub fn setting_fields(v: &serde_json::Value) -> Vec<SettingField> {
    fn walk(v: &serde_json::Value, at: String, out: &mut Vec<SettingField>) {
        match v {
            serde_json::Value::Object(m) if !m.is_empty() => {
                for (k, child) in m {
                    let seg = k.replace('~', "~0").replace('/', "~1");
                    walk(child, format!("{at}/{seg}"), out);
                }
            }
            _ => out.push(SettingField {
                pointer: at,
                value: v.clone(),
            }),
        }
    }
    let mut out = Vec::new();
    walk(v, String::new(), &mut out);
    out
}

/// Write one leaf. Reads the stored value fresh so a change made elsewhere
/// since the screen loaded is not overwritten, and refuses secret fields.
pub async fn set_setting_field(
    pool: &Pool,
    key: &str,
    pointer: &str,
    value: serde_json::Value,
) -> Result<(), String> {
    let field = SettingField {
        pointer: pointer.into(),
        value: serde_json::Value::Null,
    };
    if field.secret() {
        return Err("secret fields can only be changed in the admin panel".into());
    }
    let mut current = pelty_database::settings::get(pool, key)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("setting {key} no longer exists"))?;
    let slot = current
        .pointer_mut(pointer)
        .ok_or_else(|| format!("{} is no longer part of {key}", field.label()))?;
    *slot = value;
    pelty_database::settings::set(pool, key, current)
        .await
        .map_err(|e| e.to_string())?;
    pelty_database::audit::record(
        pool,
        None,
        "settings.updated",
        Some(key),
        None,
        serde_json::json!({ "field": field.label(), "via": "cli" }),
    )
    .await
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(email: &str, active: bool, locked: bool) -> UserRow {
        UserRow {
            id: Uuid::nil(),
            email: email.into(),
            name: String::new(),
            active,
            verified: false,
            locked,
            roles: vec![],
            created: OffsetDateTime::UNIX_EPOCH,
        }
    }

    #[test]
    fn setting_fields_flatten_and_hide_secrets() {
        let v = serde_json::json!({
            "general": {"company_name": "Pelty", "a/b": 1},
            "smtp": {"password_enc": "x", "port": 587},
            "tags": ["a"],
            "empty": {}
        });
        let f = setting_fields(&v);
        let labels: Vec<String> = f.iter().map(SettingField::label).collect();
        assert_eq!(
            labels,
            [
                "empty",
                "general.a/b",
                "general.company_name",
                "smtp.password_enc",
                "smtp.port",
                "tags"
            ]
        );
        assert_eq!(v.pointer(&f[1].pointer), Some(&serde_json::json!(1)));
        assert!(f[3].secret() && !f[4].secret());
        let top = setting_fields(&serde_json::json!(true));
        assert_eq!(
            (top[0].label().as_str(), top[0].pointer.as_str()),
            ("(value)", "")
        );
    }

    #[test]
    fn status_order() {
        assert_eq!(row("a@b.co", true, false).status(), "active");
        assert_eq!(row("a@b.co", true, true).status(), "locked");
        assert_eq!(row("a@b.co", false, true).status(), "disabled");
        assert_eq!(
            row("erased-1@erased.invalid", false, false).status(),
            "deleted"
        );
    }
}
