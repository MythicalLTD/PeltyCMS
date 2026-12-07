//! Admin-configurable security policy (`security.policy`) and client password
//! policy (`security.client_password_policy`). Staff passwords, sessions and
//! login rate use the former; client registration / resets use the latter.
//! Read through a short in-process cache; [`invalidate`] / [`invalidate_client`]
//! after an update.
use pelty_core::{AppError, AppResult};
use pelty_database::Pool as PgPool;
use serde_json::{json, Value};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use uuid::Uuid;

pub const SETTING_KEY: &str = "security.policy";
pub const CLIENT_SETTING_KEY: &str = "security.client_password_policy";

#[derive(Debug, Clone, PartialEq)]
pub struct SecurityPolicy {
    /// Staff password minimum length (8..=128).
    pub password_min_length: usize,
    /// Staff passwords must include an uppercase letter.
    pub require_upper: bool,
    /// Staff passwords must include a lowercase letter.
    pub require_lower: bool,
    /// Staff passwords must include a digit.
    pub require_digit: bool,
    /// Staff passwords must include a non-alphanumeric symbol.
    pub require_symbol: bool,
    pub session_idle_minutes: Option<i64>,
    pub session_absolute_hours: Option<i64>,
    pub login_rate_per_minute: Option<u32>,
    /// Staff must re-enter their password for sensitive changes when the last
    /// full authentication is older than this (step-up / sudo mode).
    pub admin_reauth_minutes: Option<i64>,
    /// Staff passwords expire after this many days (must be changed).
    pub password_max_age_days: Option<i64>,
    /// Audit + notify on staff sign-ins from a new IP address.
    pub login_alerts: bool,
    /// Force login alerts for every client (overrides per-user opt-in).
    pub client_login_alerts: bool,
}

impl Default for SecurityPolicy {
    fn default() -> Self {
        SecurityPolicy {
            password_min_length: 12,
            require_upper: false,
            require_lower: false,
            require_digit: false,
            require_symbol: false,
            session_idle_minutes: None,
            session_absolute_hours: None,
            login_rate_per_minute: None,
            admin_reauth_minutes: None,
            password_max_age_days: None,
            login_alerts: true,
            client_login_alerts: false,
        }
    }
}

impl SecurityPolicy {
    /// Parse + validate (ranges) a JSON document; missing keys keep defaults.
    pub fn from_value(v: &Value) -> AppResult<Self> {
        let d = SecurityPolicy::default();
        let bad = AppError::Validation("error.security_policy");
        let b = |k: &str, def: bool| v[k].as_bool().unwrap_or(def);
        let opt = |k: &str| -> Result<Option<i64>, AppError> {
            match &v[k] {
                Value::Null => Ok(None),
                x => x
                    .as_i64()
                    .map(Some)
                    .ok_or(AppError::Validation("error.security_policy")),
            }
        };
        let min = parse_min_length(v, d.password_min_length)?;
        let idle = opt("session_idle_minutes")?;
        let abs = opt("session_absolute_hours")?;
        let rate = opt("login_rate_per_minute")?;
        let reauth = opt("admin_reauth_minutes")?;
        let max_age = opt("password_max_age_days")?;
        if reauth.is_some_and(|m| !(1..=60 * 24 * 7).contains(&m))
            || max_age.is_some_and(|d| !(1..=3650).contains(&d))
        {
            return Err(AppError::Validation("error.security_policy"));
        }
        if idle.is_some_and(|m| !(5..=60 * 24 * 30).contains(&m))
            || abs.is_some_and(|h| !(1..=24 * 365).contains(&h))
            || rate.is_some_and(|r| !(1..=10_000).contains(&r))
        {
            return Err(bad);
        }
        Ok(SecurityPolicy {
            password_min_length: min,
            require_upper: b("require_upper", d.require_upper),
            require_lower: b("require_lower", d.require_lower),
            require_digit: b("require_digit", d.require_digit),
            require_symbol: b("require_symbol", d.require_symbol),
            session_idle_minutes: idle,
            session_absolute_hours: abs,
            login_rate_per_minute: rate.map(|r| r as u32),
            admin_reauth_minutes: reauth,
            password_max_age_days: max_age,
            login_alerts: b("login_alerts", d.login_alerts),
            client_login_alerts: b("client_login_alerts", d.client_login_alerts),
        })
    }

    pub fn to_value(&self) -> Value {
        json!({
            "password_min_length": self.password_min_length,
            "require_upper": self.require_upper,
            "require_lower": self.require_lower,
            "require_digit": self.require_digit,
            "require_symbol": self.require_symbol,
            "session_idle_minutes": self.session_idle_minutes,
            "session_absolute_hours": self.session_absolute_hours,
            "login_rate_per_minute": self.login_rate_per_minute,
            "admin_reauth_minutes": self.admin_reauth_minutes,
            "password_max_age_days": self.password_max_age_days,
            "login_alerts": self.login_alerts,
            "client_login_alerts": self.client_login_alerts,
        })
    }

    /// Configurable rules on top of the always-on checks in `password::check_policy_min`.
    pub fn check_password(&self, password: &str, email: &str) -> AppResult<()> {
        check_complexity(
            password,
            email,
            self.password_min_length,
            self.require_upper,
            self.require_lower,
            self.require_digit,
            self.require_symbol,
        )
    }
}

/// Client-area password rules (registration, resets, sub-accounts). Independent
/// of the staff [`SecurityPolicy`] so operators can require stronger staff
/// passwords without forcing the same complexity on every customer.
#[derive(Debug, Clone, PartialEq)]
pub struct ClientPasswordPolicy {
    /// Client password minimum length (8..=128).
    pub password_min_length: usize,
    /// Client passwords must include an uppercase letter.
    pub require_upper: bool,
    /// Client passwords must include a lowercase letter.
    pub require_lower: bool,
    /// Client passwords must include a digit.
    pub require_digit: bool,
    /// Client passwords must include a non-alphanumeric symbol.
    pub require_symbol: bool,
}

impl Default for ClientPasswordPolicy {
    fn default() -> Self {
        ClientPasswordPolicy {
            password_min_length: 12,
            require_upper: false,
            require_lower: false,
            require_digit: false,
            require_symbol: false,
        }
    }
}

impl ClientPasswordPolicy {
    /// Parse + validate; missing keys keep defaults.
    pub fn from_value(v: &Value) -> AppResult<Self> {
        let d = ClientPasswordPolicy::default();
        let b = |k: &str, def: bool| v[k].as_bool().unwrap_or(def);
        Ok(ClientPasswordPolicy {
            password_min_length: parse_min_length(v, d.password_min_length)?,
            require_upper: b("require_upper", d.require_upper),
            require_lower: b("require_lower", d.require_lower),
            require_digit: b("require_digit", d.require_digit),
            require_symbol: b("require_symbol", d.require_symbol),
        })
    }

    pub fn to_value(&self) -> Value {
        json!({
            "password_min_length": self.password_min_length,
            "require_upper": self.require_upper,
            "require_lower": self.require_lower,
            "require_digit": self.require_digit,
            "require_symbol": self.require_symbol,
        })
    }

    pub fn check_password(&self, password: &str, email: &str) -> AppResult<()> {
        check_complexity(
            password,
            email,
            self.password_min_length,
            self.require_upper,
            self.require_lower,
            self.require_digit,
            self.require_symbol,
        )
    }
}

fn parse_min_length(v: &Value, default: usize) -> AppResult<usize> {
    let min = match &v["password_min_length"] {
        Value::Null => default,
        x => x
            .as_u64()
            .ok_or(AppError::Validation("error.security_policy"))? as usize,
    };
    if !(8..=128).contains(&min) {
        return Err(AppError::Validation("error.security_policy"));
    }
    Ok(min)
}

fn check_complexity(
    password: &str,
    email: &str,
    min: usize,
    require_upper: bool,
    require_lower: bool,
    require_digit: bool,
    require_symbol: bool,
) -> AppResult<()> {
    crate::password::check_policy_min(password, email, min)?;
    let has = |f: fn(char) -> bool| password.chars().any(f);
    if (require_upper && !has(char::is_uppercase))
        || (require_lower && !has(char::is_lowercase))
        || (require_digit && !has(|c| c.is_ascii_digit()))
        || (require_symbol && !has(|c| !c.is_alphanumeric() && !c.is_whitespace()))
    {
        return Err(AppError::Validation("error.password_complexity"));
    }
    Ok(())
}

static CACHE: Mutex<Option<(Instant, SecurityPolicy)>> = Mutex::new(None);
static CLIENT_CACHE: Mutex<Option<(Instant, ClientPasswordPolicy)>> = Mutex::new(None);

pub fn invalidate() {
    if let Ok(mut c) = CACHE.lock() {
        *c = None;
    }
}

pub fn invalidate_client() {
    if let Ok(mut c) = CLIENT_CACHE.lock() {
        *c = None;
    }
}

/// Current staff/session policy (cached 15 s). Invalid stored JSON falls back to defaults.
pub async fn load(pool: &PgPool) -> AppResult<SecurityPolicy> {
    if let Ok(c) = CACHE.lock() {
        if let Some((t, p)) = c.as_ref() {
            if t.elapsed() < Duration::from_secs(15) {
                return Ok(p.clone());
            }
        }
    }
    let v = pelty_database::settings::get(pool, SETTING_KEY).await?;
    let p = v
        .and_then(|v| SecurityPolicy::from_value(&v).ok())
        .unwrap_or_default();
    if let Ok(mut c) = CACHE.lock() {
        *c = Some((Instant::now(), p.clone()));
    }
    Ok(p)
}

/// Current client password policy (cached 15 s).
pub async fn load_client(pool: &PgPool) -> AppResult<ClientPasswordPolicy> {
    if let Ok(c) = CLIENT_CACHE.lock() {
        if let Some((t, p)) = c.as_ref() {
            if t.elapsed() < Duration::from_secs(15) {
                return Ok(p.clone());
            }
        }
    }
    let v = pelty_database::settings::get(pool, CLIENT_SETTING_KEY).await?;
    let p = v
        .and_then(|v| ClientPasswordPolicy::from_value(&v).ok())
        .unwrap_or_default();
    if let Ok(mut c) = CLIENT_CACHE.lock() {
        *c = Some((Instant::now(), p.clone()));
    }
    Ok(p)
}

/// Apply staff policy when `for_client` is false, otherwise the client policy.
pub async fn check_password(
    pool: &PgPool,
    password: &str,
    email: &str,
    for_client: bool,
) -> AppResult<()> {
    if for_client {
        load_client(pool).await?.check_password(password, email)
    } else {
        load(pool).await?.check_password(password, email)
    }
}

/// Pick client vs staff policy from the account's roles (any non-`customer`
/// role → staff).
pub async fn check_password_for_user(
    pool: &PgPool,
    user_id: Uuid,
    password: &str,
    email: &str,
) -> AppResult<()> {
    let roles = pelty_database::users::roles(pool, user_id).await?;
    let for_client = !roles.iter().any(|r| r != "customer");
    check_password(pool, password, email, for_client).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parse_and_check() {
        assert_eq!(
            SecurityPolicy::from_value(&json!({})).unwrap(),
            SecurityPolicy::default()
        );
        assert!(SecurityPolicy::from_value(&json!({"password_min_length": 4})).is_err());
        assert!(SecurityPolicy::from_value(&json!({"session_idle_minutes": 1})).is_err());
        let p = SecurityPolicy::from_value(
            &json!({"password_min_length": 10, "require_digit": true, "require_symbol": true}),
        )
        .unwrap();
        assert!(p.check_password("Zebra-Quartz-Pine", "a@b.c").is_err()); // no digit
        assert!(p.check_password("Zebra-Quartz-9", "a@b.c").is_ok());
        assert!(p.check_password("Zebra9Quar", "a@b.c").is_err()); // no symbol
        let a = SecurityPolicy::from_value(&json!({"admin_reauth_minutes": 15, "password_max_age_days": 90, "login_alerts": false, "client_login_alerts": true})).unwrap();
        assert_eq!(
            (
                a.admin_reauth_minutes,
                a.password_max_age_days,
                a.login_alerts,
                a.client_login_alerts
            ),
            (Some(15), Some(90), false, true)
        );
        assert_eq!(SecurityPolicy::from_value(&a.to_value()).unwrap(), a);
        assert!(SecurityPolicy::from_value(&json!({"admin_reauth_minutes": 0})).is_err());
        assert!(SecurityPolicy::from_value(&json!({"password_max_age_days": 99999})).is_err());
        let short = SecurityPolicy::from_value(&json!({"password_min_length": 8})).unwrap();
        assert!(short.check_password("Qz7!kLpw", "a@b.c").is_ok());
        assert!(SecurityPolicy::default()
            .check_password("Qz7!kLpw", "a@b.c")
            .is_err());
    }

    #[test]
    fn client_policy_independent() {
        assert_eq!(
            ClientPasswordPolicy::from_value(&json!({})).unwrap(),
            ClientPasswordPolicy::default()
        );
        assert!(ClientPasswordPolicy::from_value(&json!({"password_min_length": 4})).is_err());
        let p = ClientPasswordPolicy::from_value(
            &json!({"password_min_length": 10, "require_upper": true, "require_digit": true}),
        )
        .unwrap();
        assert!(p.check_password("zebra-quartz9", "a@b.c").is_err()); // no upper
        assert!(p.check_password("Zebra-quartz9", "a@b.c").is_ok());
        assert_eq!(ClientPasswordPolicy::from_value(&p.to_value()).unwrap(), p);
    }
}
//! Admin-configurable security policy (`security.policy` system setting):
//! password rules, session lifetimes and the login rate limit. Read through a
//! short in-process cache; [`invalidate`] after an update.
//!
//! Public client password hints (registration / reset forms) use
//! [`PasswordRequirements`] via [`load_password_requirements`], which prefers a
//! future `security.client_password_policy` setting when present so this stays
//! compatible with a separate client policy without depending on it.
/// Optional client-only password rules (used when present; see [`load_password_requirements`]).
pub const CLIENT_PASSWORD_SETTING_KEY: &str = "security.client_password_policy";
        let min = match &v["password_min_length"] {
            Value::Null => d.password_min_length,
            x => x
                .as_u64()
                .ok_or(AppError::Validation("error.security_policy"))? as usize,
        if !(8..=128).contains(&min) {
        crate::password::check_policy_min(password, email, self.password_min_length)?;
        let has = |f: fn(char) -> bool| password.chars().any(f);
        if (self.require_upper && !has(char::is_uppercase))
            || (self.require_lower && !has(char::is_lowercase))
            || (self.require_digit && !has(|c| c.is_ascii_digit()))
            || (self.require_symbol && !has(|c| !c.is_alphanumeric() && !c.is_whitespace()))
            return Err(AppError::Validation("error.password_complexity"));
        Ok(())
    /// Password fields exposed to unauthenticated clients (strength meter / hints).
    pub fn password_requirements(&self) -> PasswordRequirements {
        PasswordRequirements {
            password_min_length: self.password_min_length,
            require_upper: self.require_upper,
            require_lower: self.require_lower,
            require_digit: self.require_digit,
            require_symbol: self.require_symbol,
/// Public password rules for client forms (no session / rate / staff-only fields).
pub struct PasswordRequirements {
impl Default for PasswordRequirements {
        SecurityPolicy::default().password_requirements()
impl PasswordRequirements {
    /// Parse password-rule keys only; missing keys keep defaults. Invalid min length errors.
        let d = PasswordRequirements::default();
        let min = match &v["password_min_length"] {
            Value::Null => d.password_min_length,
            x => x
                .as_u64()
                .ok_or(AppError::Validation("error.security_policy"))? as usize,
        if !(8..=128).contains(&min) {
        Ok(PasswordRequirements {
/// Current policy (cached 15 s). Invalid stored JSON falls back to defaults.
/// Password rules for public forms. Prefers `security.client_password_policy`
/// when that setting exists and parses; otherwise the staff policy password fields.
pub async fn load_password_requirements(pool: &PgPool) -> AppResult<PasswordRequirements> {
    if let Some(v) = pelty_database::settings::get(pool, CLIENT_PASSWORD_SETTING_KEY).await? {
        if let Ok(r) = PasswordRequirements::from_value(&v) {
            return Ok(r);
    Ok(load(pool).await?.password_requirements())
        let req = PasswordRequirements::from_value(&json!({
            "password_min_length": 14,
            "require_upper": true,
            "require_symbol": true
        }))
        assert_eq!(req.password_min_length, 14);
        assert!(req.require_upper && req.require_symbol && !req.require_digit);
            PasswordRequirements::from_value(&req.to_value()).unwrap(),
            req
        assert!(PasswordRequirements::from_value(&json!({"password_min_length": 3})).is_err());
            SecurityPolicy::default().password_requirements(),
            PasswordRequirements::default()
