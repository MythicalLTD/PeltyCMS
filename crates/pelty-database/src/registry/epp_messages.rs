//! Stored registrar EPP poll messages (admin poll/ack UI).
use crate::db_err;
use pelty_core::AppResult;
use serde::Serialize;
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct EppStoredMessage {
    pub id: Uuid,
    pub registrar: String,
    pub remote_id: String,
    pub msg: String,
    pub domain: Option<String>,
    pub code: Option<String>,
    pub q_date: Option<String>,
    pub queue_count: Option<i32>,
    pub status: String,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String)]
    pub polled_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>)]
    pub acked_at: Option<OffsetDateTime>,
}

const COLS: &str =
    "id, registrar, remote_id, msg, domain, code, q_date, queue_count, status, polled_at, acked_at";

pub async fn list(
    pool: &PgPool,
    registrar: Option<&str>,
    status: Option<&str>,
    limit: i64,
) -> AppResult<Vec<EppStoredMessage>> {
    let limit = limit.clamp(1, 200);
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS} FROM domain_epp_messages
         WHERE ($1::text IS NULL OR registrar = $1)
           AND ($2::text IS NULL OR status = $2)
         ORDER BY polled_at DESC
         LIMIT $3"
    )))
    .bind(registrar)
    .bind(status)
    .bind(limit)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

pub async fn get(pool: &PgPool, id: Uuid) -> AppResult<Option<EppStoredMessage>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS} FROM domain_epp_messages WHERE id = $1"
    )))
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(db_err)
}

/// Insert or refresh a polled message (idempotent on registrar + remote id).
pub async fn upsert_polled(
    pool: &PgPool,
    registrar: &str,
    remote_id: &str,
    msg: &str,
    domain: Option<&str>,
    code: Option<&str>,
    q_date: Option<&str>,
    queue_count: Option<i32>,
) -> AppResult<EppStoredMessage> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "INSERT INTO domain_epp_messages
            (registrar, remote_id, msg, domain, code, q_date, queue_count, status, polled_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, 'pending', now())
         ON CONFLICT (registrar, remote_id) DO UPDATE SET
            msg = EXCLUDED.msg,
            domain = EXCLUDED.domain,
            code = EXCLUDED.code,
            q_date = EXCLUDED.q_date,
            queue_count = EXCLUDED.queue_count,
            polled_at = CASE
                WHEN domain_epp_messages.status = 'acked' THEN domain_epp_messages.polled_at
                ELSE now()
            END
         RETURNING {COLS}"
    )))
    .bind(registrar)
    .bind(remote_id)
    .bind(msg)
    .bind(domain)
    .bind(code)
    .bind(q_date)
    .bind(queue_count)
    .fetch_one(pool)
    .await
    .map_err(db_err)
}

pub async fn mark_acked(pool: &PgPool, id: Uuid) -> AppResult<Option<EppStoredMessage>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "UPDATE domain_epp_messages
         SET status = 'acked', acked_at = now()
         WHERE id = $1 AND status = 'pending'
         RETURNING {COLS}"
    )))
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(db_err)
}
