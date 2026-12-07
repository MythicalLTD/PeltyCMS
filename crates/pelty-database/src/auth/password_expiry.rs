//! Password max-age expiry reminder claims and schedule settings.
use crate::db_err;
use pelty_core::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;

pub const SETTING_KEY: &str = "security.password_expiry_reminders";

/// Default advance notices (day-of-expiry is controlled by `remind_at_expiry`).
pub const DEFAULT_REMINDER_DAYS: &[i32] = &[14, 7, 1];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct PasswordExpiryReminderSettings {
    pub enabled: bool,
    /// Days before expiry on which a notice is mailed (1..=60, at most 5).
    pub days_before: Vec<i32>,
    /// Also mail once when the password reaches / passes its max age.
    pub remind_at_expiry: bool,
    /// Staff accounts (any role other than `customer`).
    pub include_staff: bool,
    /// Client login users (customer role only). Soft notice only — the hard
    /// max-age gate on admin routes still applies to staff alone.
    pub include_clients: bool,
}

impl Default for PasswordExpiryReminderSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            days_before: DEFAULT_REMINDER_DAYS.to_vec(),
            remind_at_expiry: true,
            include_staff: true,
            include_clients: true,
        }
    }
}

impl PasswordExpiryReminderSettings {
    pub fn normalized(mut self) -> AppResult<Self> {
        self.days_before.sort_unstable();
        self.days_before.dedup();
        if self.days_before.len() > 5
            || self.days_before.iter().any(|d| !(1..=60).contains(d))
            || (self.enabled && self.days_before.is_empty() && !self.remind_at_expiry)
        {
            return Err(AppError::Validation("error.invalid_reminder_days"));
        }
        Ok(self)
    }

    /// Thresholds used by the daily job (ascending; may include 0).
    pub fn as_thresholds(&self) -> Vec<i64> {
        let mut t: Vec<i64> = self.days_before.iter().map(|d| i64::from(*d)).collect();
        if self.remind_at_expiry {
            t.push(0);
        }
        t.sort_unstable();
        t.dedup();
        t
    }
}

pub async fn settings(pool: &PgPool) -> AppResult<PasswordExpiryReminderSettings> {
    Ok(crate::settings::get(pool, SETTING_KEY)
        .await?
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default())
}

pub async fn set_settings(
    pool: &PgPool,
    s: PasswordExpiryReminderSettings,
) -> AppResult<PasswordExpiryReminderSettings> {
    let s = s.normalized()?;
    crate::settings::set(
        pool,
        SETTING_KEY,
        serde_json::to_value(&s).map_err(AppError::internal)?,
    )
    .await?;
    Ok(s)
}

/// Smallest reminder threshold covering `days_left`. Expired passwords
/// (`days_left < 0`) only match the explicit day-0 threshold.
pub fn threshold(days_left: i64, thresholds: &[i64]) -> Option<i64> {
    if days_left < 0 {
        return thresholds.iter().copied().find(|&t| t == 0);
    }
    thresholds.iter().copied().filter(|t| days_left <= *t).min()
}

#[derive(Debug, Clone)]
pub struct Candidate {
    pub user_id: Uuid,
    pub email: String,
    pub display_name: String,
    pub locale: Option<String>,
    pub password_changed_at: OffsetDateTime,
    pub days_left: i64,
    pub is_staff: bool,
}

/// Active users whose password age falls within the reminder window for
/// `max_age_days`. `include_staff` / `include_clients` filter by role.
pub async fn candidates(
    pool: &PgPool,
    today: Date,
    max_age_days: i64,
    max_days_before: i64,
    include_staff: bool,
    include_clients: bool,
) -> AppResult<Vec<Candidate>> {
    if max_age_days < 1 || (!include_staff && !include_clients) {
        return Ok(vec![]);
    }
    // Password changed on/before (today - (max_age - max_days_before)).
    let horizon = max_age_days.saturating_sub(max_days_before.max(0));
    let cutoff = today - Duration::days(horizon);
    let rows: Vec<(Uuid, String, String, Option<String>, OffsetDateTime, bool)> = sqlx::query_as(
        "SELECT u.id, u.email::text, u.display_name, u.locale, u.password_changed_at,
                EXISTS (
                    SELECT 1 FROM user_roles ur
                    JOIN roles r ON r.id = ur.role_id
                    WHERE ur.user_id = u.id AND r.name <> 'customer'
                ) AS is_staff
         FROM users u
         WHERE u.is_active
           AND (u.password_changed_at AT TIME ZONE 'UTC')::date <= $1
           AND (
                ($2 AND EXISTS (
                    SELECT 1 FROM user_roles ur
                    JOIN roles r ON r.id = ur.role_id
                    WHERE ur.user_id = u.id AND r.name <> 'customer'
                ))
             OR ($3 AND NOT EXISTS (
                    SELECT 1 FROM user_roles ur
                    JOIN roles r ON r.id = ur.role_id
                    WHERE ur.user_id = u.id AND r.name <> 'customer'
                ))
           )",
    )
    .bind(cutoff)
    .bind(include_staff)
    .bind(include_clients)
    .fetch_all(pool)
    .await
    .map_err(db_err)?;

    Ok(rows
        .into_iter()
        .map(
            |(user_id, email, display_name, locale, password_changed_at, is_staff)| {
                let age = (today - password_changed_at.date()).whole_days();
                Candidate {
                    user_id,
                    email,
                    display_name,
                    locale,
                    password_changed_at,
                    days_left: max_age_days - age,
                    is_staff,
                }
            },
        )
        .collect())
}

/// Claim a reminder slot; true the first time only for this password cycle.
pub async fn claim(
    pool: &PgPool,
    user_id: Uuid,
    for_changed_at: OffsetDateTime,
    days_before: i64,
) -> AppResult<bool> {
    let r = sqlx::query(
        "INSERT INTO password_expiry_reminders (user_id, for_changed_at, days_before)
         VALUES ($1, $2, $3) ON CONFLICT DO NOTHING",
    )
    .bind(user_id)
    .bind(for_changed_at)
    .bind(days_before as i32)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(r.rows_affected() == 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_normalize() {
        let s = PasswordExpiryReminderSettings {
            enabled: true,
            days_before: vec![7, 14, 7, 1],
            remind_at_expiry: true,
            include_staff: true,
            include_clients: false,
        }
        .normalized()
        .unwrap();
        assert_eq!(s.days_before, vec![1, 7, 14]);
        assert_eq!(s.as_thresholds(), vec![0, 1, 7, 14]);
        assert!(PasswordExpiryReminderSettings {
            enabled: true,
            days_before: vec![],
            remind_at_expiry: false,
            ..Default::default()
        }
        .normalized()
        .is_err());
        assert!(PasswordExpiryReminderSettings {
            enabled: true,
            days_before: vec![],
            remind_at_expiry: true,
            ..Default::default()
        }
        .normalized()
        .is_ok());
        assert!(PasswordExpiryReminderSettings {
            enabled: false,
            days_before: vec![],
            remind_at_expiry: false,
            ..Default::default()
        }
        .normalized()
        .is_ok());
        assert!(PasswordExpiryReminderSettings {
            enabled: true,
            days_before: vec![0],
            ..Default::default()
        }
        .normalized()
        .is_err());
    }

    #[test]
    fn threshold_rules() {
        let t = [14, 7, 1, 0];
        assert_eq!(threshold(10, &t), Some(14));
        assert_eq!(threshold(5, &t), Some(7));
        assert_eq!(threshold(0, &t), Some(0));
        assert_eq!(threshold(-3, &t), Some(0));
        assert_eq!(threshold(40, &t), None);
        assert_eq!(threshold(-1, &[14, 7, 1]), None);
    }
}
