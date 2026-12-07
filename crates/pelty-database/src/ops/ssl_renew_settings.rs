//! Admin settings for SSL product expiry reminders and vendor auto-renew (`ssl.daily`).
use crate::db_err;
use pelty_core::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;

pub const KEY: &str = "system.ssl_renew";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(default, deny_unknown_fields)]
pub struct SslRenewSettings {
    /// Send `ssl_certificate_expiry` emails at 30/14/7/1 days before `valid_until`.
    pub reminders_enabled: bool,
    /// Call the reseller module `renew` action within [`renew_lead_days`] of expiry.
    pub auto_renew_enabled: bool,
    /// Days before certificate expiry to attempt vendor auto-renew (1–90).
    pub renew_lead_days: i32,
    /// Default window for admin/client SSL product lists (7–365).
    pub expiring_within_days: i32,
}

impl Default for SslRenewSettings {
    fn default() -> Self {
        Self {
            reminders_enabled: true,
            auto_renew_enabled: true,
            renew_lead_days: 14,
            expiring_within_days: 30,
        }
    }
}

impl SslRenewSettings {
    pub fn validate(&self) -> Result<(), AppError> {
        if (1..=90).contains(&self.renew_lead_days)
            && (7..=365).contains(&self.expiring_within_days)
        {
            Ok(())
        } else {
            Err(AppError::Validation("error.validation"))
        }
    }

    pub fn renew_lead_days_i64(&self) -> i64 {
        i64::from(self.renew_lead_days)
    }

    pub fn reminder_horizon_i64(&self) -> i64 {
        30.max(self.renew_lead_days_i64())
    }
}

pub async fn get(pool: &PgPool) -> AppResult<SslRenewSettings> {
    Ok(crate::settings::get(pool, KEY)
        .await?
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default())
}

pub async fn put(pool: &PgPool, s: &SslRenewSettings) -> AppResult<()> {
    s.validate()?;
    crate::settings::set(
        pool,
        KEY,
        serde_json::to_value(s).map_err(|e| AppError::Internal(e.to_string()))?,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_validation() {
        let d = SslRenewSettings::default();
        assert!(d.validate().is_ok());
        assert_eq!(d.reminder_horizon_i64(), 30);
        assert!(
            SslRenewSettings {
                renew_lead_days: 0,
                ..Default::default()
            }
            .validate()
            .is_err()
        );
    }
}