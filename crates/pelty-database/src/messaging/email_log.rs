//! Sent-mail log (WHMCS "Email Message Log" / client "Email History").
use crate::db_err;
use pelty_core::AppResult;
use serde::Serialize;
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct EmailLogEntry {
    pub id: Uuid,
    pub user_id: Option<Uuid>,
    pub recipient: String,
    pub template: String,
    pub locale: String,
    pub subject: String,
    pub status: String,
    pub error: Option<String>,
    pub mailer: String,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct EmailLogDetail {
    #[serde(flatten)]
    #[sqlx(flatten)]
    pub entry: EmailLogEntry,
    pub body_text: String,
}

pub struct NewEntry<'a> {
    pub recipient: &'a str,
    pub template: &'a str,
    pub locale: &'a str,
    pub subject: &'a str,
    pub body_text: &'a str,
    pub status: &'a str,
    pub error: Option<&'a str>,
    pub mailer: &'a str,
}

/// Admin / client list filters. Blank fields are ignored.
#[derive(Debug, Default, Clone)]
pub struct EmailLogFilter {
    pub user_id: Option<Uuid>,
    /// Free-text over recipient or subject (legacy `q=`).
    pub q: Option<String>,
    /// Recipient ("To") substring.
    pub to: Option<String>,
    /// Subject substring.
    pub subject: Option<String>,
    /// Exact status (`sent` / `failed`).
    pub status: Option<String>,
    /// `created_at >= from`.
    pub from: Option<OffsetDateTime>,
    /// `created_at < until`.
    pub until: Option<OffsetDateTime>,
}

/// Record one delivery attempt; the user is matched by e-mail address.
pub async fn record(pool: &PgPool, e: &NewEntry<'_>) -> AppResult<Uuid> {
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO email_log (user_id, recipient, template, locale, subject, body_text, status, error, mailer)
         VALUES ((SELECT id FROM users WHERE lower(email) = lower($1) LIMIT 1), $1, $2, $3, $4, $5, $6, $7, $8)
         RETURNING id",
    )
    .bind(e.recipient)
    .bind(e.template)
    .bind(e.locale)
    .bind(e.subject)
    .bind(e.body_text)
    .bind(e.status)
    .bind(e.error.map(|x| x.chars().take(1000).collect::<String>()))
    .bind(e.mailer)
    .fetch_one(pool)
    .await
    .map_err(db_err)?;
    Ok(id)
}

const COLS: &str =
    "id, user_id, recipient, template, locale, subject, status, error, mailer, created_at";

fn like_escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

fn like_pat(s: Option<&str>) -> Option<String> {
    s.map(|v| format!("%{}%", like_escape(v)))
}

const WHERE: &str = "($1::uuid IS NULL OR user_id = $1) \
     AND ($2::text IS NULL OR recipient ILIKE $2 OR subject ILIKE $2) \
     AND ($3::text IS NULL OR recipient ILIKE $3) \
     AND ($4::text IS NULL OR subject ILIKE $4) \
     AND ($5::text IS NULL OR status = $5) \
     AND ($6::timestamptz IS NULL OR created_at >= $6) \
     AND ($7::timestamptz IS NULL OR created_at < $7)";

type Binds = (
    Option<Uuid>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<OffsetDateTime>,
    Option<OffsetDateTime>,
);

fn binds(f: &EmailLogFilter) -> Binds {
    (
        f.user_id,
        like_pat(f.q.as_deref()),
        like_pat(f.to.as_deref()),
        like_pat(f.subject.as_deref()),
        f.status.clone(),
        f.from,
        f.until,
    )
}

macro_rules! bind_all {
    ($q:expr, $b:expr) => {
        $q.bind($b.0)
            .bind($b.1.as_deref())
            .bind($b.2.as_deref())
            .bind($b.3.as_deref())
            .bind($b.4.as_deref())
            .bind($b.5)
            .bind($b.6)
    };
}

/// Newest first; optional user + WHMCS-style filters (to / subject / status / date).
pub async fn list(
    pool: &PgPool,
    f: &EmailLogFilter,
    limit: i64,
    offset: i64,
) -> AppResult<(Vec<EmailLogEntry>, i64)> {
    let b = binds(f);
    let rows = bind_all!(
        sqlx::query_as::<_, EmailLogEntry>(sqlx::AssertSqlSafe(format!(
            "SELECT {COLS} FROM email_log WHERE {WHERE} ORDER BY created_at DESC, id LIMIT $8 OFFSET $9"
        ))),
        b
    )
    .bind(limit.clamp(1, 200))
    .bind(offset.max(0))
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    let total: i64 = bind_all!(
        sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM email_log WHERE {WHERE}"
        ))),
        b
    )
    .fetch_one(pool)
    .await
    .map_err(db_err)?;
    Ok((rows, total))
}

pub async fn get(pool: &PgPool, id: Uuid) -> AppResult<Option<EmailLogDetail>> {
    sqlx::query_as::<_, EmailLogDetail>(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS}, body_text FROM email_log WHERE id = $1"
    )))
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(db_err)
}

/// Remove entries older than `days` (retention).
pub async fn prune(pool: &PgPool, days: i32) -> AppResult<u64> {
    Ok(
        sqlx::query("DELETE FROM email_log WHERE created_at < now() - make_interval(days => $1)")
            .bind(days)
            .execute(pool)
            .await
            .map_err(db_err)?
            .rows_affected(),
    )
}
