//! Timed client-area announcement banners (WHMCS-style). Separate from the
//! public news `announcements` table used on `/announcements`.
use crate::db_err;
use pelty_core::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

const TONES: &[&str] = &["info", "success", "warning", "danger"];
const COLS: &str = "id, title, body, tone, link_url, starts_at, ends_at, enabled, dismissible, sort_order, created_at, updated_at";

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ClientAnnouncement {
    pub id: Uuid,
    pub title: String,
    pub body: String,
    pub tone: String,
    pub link_url: String,
    #[serde(with = "time::serde::rfc3339")]
    pub starts_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub ends_at: OffsetDateTime,
    pub enabled: bool,
    pub dismissible: bool,
    pub sort_order: i32,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ClientAnnouncementInput {
    pub title: String,
    pub body: String,
    #[serde(default = "tone_info")]
    pub tone: String,
    #[serde(default)]
    pub link_url: String,
    #[serde(with = "time::serde::rfc3339")]
    pub starts_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub ends_at: OffsetDateTime,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default = "yes")]
    pub dismissible: bool,
    #[serde(default)]
    pub sort_order: i32,
}

fn yes() -> bool {
    true
}
fn tone_info() -> String {
    "info".into()
}

impl ClientAnnouncementInput {
    pub fn check(&self) -> AppResult<()> {
        let title = self.title.trim();
        let body = self.body.trim();
        let tone = self.tone.trim();
        let link = self.link_url.trim();
        if title.is_empty()
            || title.chars().count() > 200
            || body.is_empty()
            || body.chars().count() > 5000
            || !TONES.contains(&tone)
            || link.chars().count() > 500
            || self.ends_at <= self.starts_at
        {
            return Err(AppError::Validation("error.client_announcement_invalid"));
        }
        Ok(())
    }
}

pub async fn list(pool: &PgPool) -> AppResult<Vec<ClientAnnouncement>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS} FROM client_announcements
         ORDER BY sort_order, starts_at DESC, title"
    )))
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

/// Enabled announcements whose window includes now.
pub async fn active(pool: &PgPool) -> AppResult<Vec<ClientAnnouncement>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS} FROM client_announcements
         WHERE enabled AND starts_at <= now() AND ends_at > now()
         ORDER BY sort_order, starts_at DESC, title"
    )))
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

pub async fn create(pool: &PgPool, i: &ClientAnnouncementInput) -> AppResult<ClientAnnouncement> {
    i.check()?;
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "INSERT INTO client_announcements
            (title, body, tone, link_url, starts_at, ends_at, enabled, dismissible, sort_order)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9) RETURNING {COLS}"
    )))
    .bind(i.title.trim())
    .bind(i.body.trim())
    .bind(i.tone.trim())
    .bind(i.link_url.trim())
    .bind(i.starts_at)
    .bind(i.ends_at)
    .bind(i.enabled)
    .bind(i.dismissible)
    .bind(i.sort_order)
    .fetch_one(pool)
    .await
    .map_err(db_err)
}

pub async fn update(
    pool: &PgPool,
    id: Uuid,
    i: &ClientAnnouncementInput,
) -> AppResult<ClientAnnouncement> {
    i.check()?;
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "UPDATE client_announcements SET
            title=$2, body=$3, tone=$4, link_url=$5, starts_at=$6, ends_at=$7,
            enabled=$8, dismissible=$9, sort_order=$10, updated_at=now()
         WHERE id=$1 RETURNING {COLS}"
    )))
    .bind(id)
    .bind(i.title.trim())
    .bind(i.body.trim())
    .bind(i.tone.trim())
    .bind(i.link_url.trim())
    .bind(i.starts_at)
    .bind(i.ends_at)
    .bind(i.enabled)
    .bind(i.dismissible)
    .bind(i.sort_order)
    .fetch_optional(pool)
    .await
    .map_err(db_err)?
    .ok_or(AppError::NotFound)
}

pub async fn delete(pool: &PgPool, id: Uuid) -> AppResult<bool> {
    Ok(
        sqlx::query("DELETE FROM client_announcements WHERE id = $1")
            .bind(id)
            .execute(pool)
            .await
            .map_err(db_err)?
            .rows_affected()
            > 0,
    )
}

/// Whether an announcement is currently visible (pure helper for UI/tests).
pub fn is_active(a: &ClientAnnouncement, now: OffsetDateTime) -> bool {
    a.enabled && a.starts_at <= now && a.ends_at > now
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::Duration;

    fn sample(enabled: bool, start: i64, end: i64) -> ClientAnnouncement {
        let now = OffsetDateTime::now_utc();
        ClientAnnouncement {
            id: Uuid::new_v4(),
            title: "Maint".into(),
            body: "Tonight".into(),
            tone: "warning".into(),
            link_url: String::new(),
            starts_at: now + Duration::hours(start),
            ends_at: now + Duration::hours(end),
            enabled,
            dismissible: true,
            sort_order: 0,
            created_at: now,
            updated_at: now,
        }
    }

    #[test]
    fn active_window() {
        let now = OffsetDateTime::now_utc();
        assert!(is_active(&sample(true, -1, 2), now));
        assert!(!is_active(&sample(true, 1, 3), now));
        assert!(!is_active(&sample(true, -3, -1), now));
        assert!(!is_active(&sample(false, -1, 2), now));
    }

    #[test]
    fn input_rejects_bad_window_and_tone() {
        let now = OffsetDateTime::now_utc();
        let mut i = ClientAnnouncementInput {
            title: "Hi".into(),
            body: "Body".into(),
            tone: "info".into(),
            link_url: String::new(),
            starts_at: now,
            ends_at: now + Duration::hours(1),
            enabled: true,
            dismissible: true,
            sort_order: 0,
        };
        assert!(i.check().is_ok());
        i.ends_at = i.starts_at;
        assert!(i.check().is_err());
        i.ends_at = now + Duration::hours(1);
        i.tone = "purple".into();
        assert!(i.check().is_err());
        i.tone = "info".into();
        i.title = "  ".into();
        assert!(i.check().is_err());
    }
}
