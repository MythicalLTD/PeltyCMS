//! Delivered SMS log (billing alerts); staff can list per customer by phone.
use crate::db_err;
use pelty_core::AppResult;
use serde::Serialize;
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct SmsLogEntry {
    pub id: Uuid,
    pub user_id: Option<Uuid>,
    pub recipient: String,
    pub template: String,
    pub locale: String,
    pub body_text: String,
    pub status: String,
    pub error: Option<String>,
    pub provider: String,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: time::OffsetDateTime,
}

pub struct NewEntry<'a> {
    pub recipient: &'a str,
    pub template: &'a str,
    pub locale: &'a str,
    pub body_text: &'a str,
    pub status: &'a str,
    pub error: Option<&'a str>,
    pub provider: &'a str,
}

/// Record one delivery attempt; owner user is matched by customer phone when possible.
pub async fn record(pool: &PgPool, e: &NewEntry<'_>) -> AppResult<Uuid> {
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO sms_log (user_id, recipient, template, locale, body_text, status, error, provider)
         VALUES (
           (SELECT u.id FROM customers c JOIN users u ON u.id = c.owner_user_id
            WHERE trim(c.phone) = trim($1) LIMIT 1),
           $1, $2, $3, $4, $5, $6, $7
         )
         RETURNING id",
    )
    .bind(e.recipient)
    .bind(e.template)
    .bind(e.locale)
    .bind(e.body_text)
    .bind(e.status)
    .bind(e.error.map(|x| x.chars().take(1000).collect::<String>()))
    .bind(e.provider)
    .fetch_one(pool)
    .await
    .map_err(db_err)?;
    Ok(id)
}

const COLS: &str =
    "id, user_id, recipient, template, locale, body_text, status, error, provider, created_at";

/// Newest first; optional user filter and search on recipient/body.
pub async fn list(
    pool: &PgPool,
    user_id: Option<Uuid>,
    q: Option<&str>,
    limit: i64,
    offset: i64,
) -> AppResult<(Vec<SmsLogEntry>, i64)> {
    let q = q.map(|s| {
        format!(
            "%{}%",
            s.replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_")
        )
    });
    let filter = "($1::uuid IS NULL OR user_id = $1) AND ($2::text IS NULL OR recipient ILIKE $2 OR body_text ILIKE $2)";
    let rows = sqlx::query_as::<_, SmsLogEntry>(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS} FROM sms_log WHERE {filter} ORDER BY created_at DESC, id LIMIT $3 OFFSET $4"
    )))
    .bind(user_id)
    .bind(q.as_deref())
    .bind(limit.clamp(1, 200))
    .bind(offset.max(0))
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT count(*) FROM sms_log WHERE {filter}"
    )))
    .bind(user_id)
    .bind(q.as_deref())
    .fetch_one(pool)
    .await
    .map_err(db_err)?;
    Ok((rows, total))
}

pub async fn get(pool: &PgPool, id: Uuid) -> AppResult<Option<SmsLogEntry>> {
    sqlx::query_as::<_, SmsLogEntry>(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS} FROM sms_log WHERE id = $1"
    )))
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(db_err)
}
