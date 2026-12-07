//! Email subscribers for the public network status page.
use crate::db_err;
use pelty_core::{AppError, AppResult};
use serde::Serialize;
use sqlx::{FromRow, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct Subscriber {
    pub id: Uuid,
    pub email: String,
    pub locale: String,
    pub confirm_token: Uuid,
    pub unsub_token: Uuid,
    pub confirmed_at: Option<OffsetDateTime>,
    pub created_at: OffsetDateTime,
}

fn valid_email(e: &str) -> bool {
    let e = e.trim();
    e.len() <= 254
        && e.split_once('@').is_some_and(|(l, d)| {
            !l.is_empty() && d.contains('.') && !d.starts_with('.') && !e.contains(' ')
        })
}

fn valid_locale(l: &str) -> bool {
    let l = l.trim();
    (2..=16).contains(&l.len())
        && l.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Upsert a pending subscriber and rotate the confirm token. Returns the row
/// used for the confirmation mail (always pending until confirmed).
pub async fn request(pool: &PgPool, email: &str, locale: &str) -> AppResult<Subscriber> {
    let email = email.trim().to_lowercase();
    let locale = locale.trim();
    if !valid_email(&email) || !valid_locale(locale) {
        return Err(AppError::Validation("error.validation"));
    }
    // Already confirmed: keep subscription, refresh locale, return existing tokens
    // so we don't spam a second confirm mail (caller checks confirmed_at).
    if let Some(existing) = by_email(pool, &email).await? {
        if existing.confirmed_at.is_some() {
            sqlx::query("UPDATE network_status_subscribers SET locale = $2 WHERE id = $1")
                .bind(existing.id)
                .bind(locale)
                .execute(pool)
                .await
                .map_err(db_err)?;
            return by_email(pool, &email)
                .await?
                .ok_or(AppError::Internal("subscriber vanished".into()));
        }
    }
    sqlx::query_as(
        "INSERT INTO network_status_subscribers (email, locale, confirm_token, unsub_token, confirmed_at)
         VALUES ($1, $2, gen_random_uuid(), gen_random_uuid(), NULL)
         ON CONFLICT (email) DO UPDATE SET
           locale = EXCLUDED.locale,
           confirm_token = gen_random_uuid(),
           confirmed_at = NULL,
           created_at = now()
         RETURNING id, email::text AS email, locale, confirm_token, unsub_token, confirmed_at, created_at",
    )
    .bind(&email)
    .bind(locale)
    .fetch_one(pool)
    .await
    .map_err(db_err)
}

pub async fn by_email(pool: &PgPool, email: &str) -> AppResult<Option<Subscriber>> {
    sqlx::query_as(
        "SELECT id, email::text AS email, locale, confirm_token, unsub_token, confirmed_at, created_at
           FROM network_status_subscribers WHERE email = $1",
    )
    .bind(email.trim().to_lowercase())
    .fetch_optional(pool)
    .await
    .map_err(db_err)
}

pub async fn by_confirm_token(pool: &PgPool, token: Uuid) -> AppResult<Option<Subscriber>> {
    sqlx::query_as(
        "SELECT id, email::text AS email, locale, confirm_token, unsub_token, confirmed_at, created_at
           FROM network_status_subscribers WHERE confirm_token = $1",
    )
    .bind(token)
    .fetch_optional(pool)
    .await
    .map_err(db_err)
}

pub async fn confirm(pool: &PgPool, token: Uuid) -> AppResult<Subscriber> {
    let row: Option<Subscriber> = sqlx::query_as(
        "UPDATE network_status_subscribers
            SET confirmed_at = COALESCE(confirmed_at, now())
          WHERE confirm_token = $1
          RETURNING id, email::text AS email, locale, confirm_token, unsub_token, confirmed_at, created_at",
    )
    .bind(token)
    .fetch_optional(pool)
    .await
    .map_err(db_err)?;
    row.ok_or(AppError::NotFound)
}

pub async fn lookup_unsub(pool: &PgPool, token: Uuid) -> AppResult<Option<String>> {
    sqlx::query_scalar("SELECT email::text FROM network_status_subscribers WHERE unsub_token = $1")
        .bind(token)
        .fetch_optional(pool)
        .await
        .map_err(db_err)
}

pub async fn unsubscribe(pool: &PgPool, token: Uuid) -> AppResult<String> {
    let email: Option<String> = sqlx::query_scalar(
        "DELETE FROM network_status_subscribers WHERE unsub_token = $1 RETURNING email::text",
    )
    .bind(token)
    .fetch_optional(pool)
    .await
    .map_err(db_err)?;
    email.ok_or(AppError::NotFound)
}

/// Confirmed subscribers for outbound incident mail.
pub async fn confirmed(pool: &PgPool) -> AppResult<Vec<Subscriber>> {
    sqlx::query_as(
        "SELECT id, email::text AS email, locale, confirm_token, unsub_token, confirmed_at, created_at
           FROM network_status_subscribers
          WHERE confirmed_at IS NOT NULL
          ORDER BY email",
    )
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

/// Staff: how many confirmed subscribers are on the list.
pub async fn confirmed_count(pool: &PgPool) -> AppResult<i64> {
    sqlx::query_scalar(
        "SELECT count(*)::bigint FROM network_status_subscribers WHERE confirmed_at IS NOT NULL",
    )
    .fetch_one(pool)
    .await
    .map_err(db_err)
}

/// Staff-facing row without confirm/unsub tokens.
#[derive(Debug, Clone, Serialize, FromRow)]
pub struct AdminSubscriber {
    pub id: Uuid,
    pub email: String,
    pub locale: String,
    pub confirmed_at: Option<OffsetDateTime>,
    pub created_at: OffsetDateTime,
}

/// Staff: pending + confirmed subscribers (newest first), capped for the UI.
pub async fn admin_list(pool: &PgPool, limit: i64) -> AppResult<Vec<AdminSubscriber>> {
    let limit = limit.clamp(1, 500);
    sqlx::query_as(
        "SELECT id, email::text AS email, locale, confirmed_at, created_at
           FROM network_status_subscribers
          ORDER BY confirmed_at IS NULL DESC, created_at DESC
          LIMIT $1",
    )
    .bind(limit)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

/// Staff: remove a subscriber by id (pending or confirmed).
pub async fn admin_remove(pool: &PgPool, id: Uuid) -> AppResult<()> {
    let n = sqlx::query("DELETE FROM network_status_subscribers WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await
        .map_err(db_err)?
        .rows_affected();
    if n == 0 {
        return Err(AppError::NotFound);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn email_and_locale_rules() {
        assert!(valid_email("a@b.co"));
        assert!(valid_email("A.B+tag@Example.COM"));
        assert!(!valid_email("nope"));
        assert!(!valid_email("a@b"));
        assert!(!valid_email("a @b.co"));
        assert!(!valid_email(&format!("{}@x.co", "a".repeat(250))));
        assert!(valid_locale("en"));
        assert!(valid_locale("ro-RO"));
        assert!(!valid_locale(""));
        assert!(!valid_locale("bad locale"));
        assert!(!valid_locale(&"x".repeat(20)));
    }
}
