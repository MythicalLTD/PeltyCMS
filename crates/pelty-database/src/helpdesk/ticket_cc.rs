//! Ticket CC recipients: free-form emails that get reply notifications.
use crate::db_err;
use crate::field_kit::email_ok;
use pelty_core::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

/// Cap matching typical WHMCS-style CC lists.
pub const MAX_CCS: usize = 20;

fn v() -> AppError {
    AppError::Validation("error.validation")
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct CcRecipient {
    pub email: String,
    pub added_by: Option<Uuid>,
    #[serde(with = "time::serde::rfc3339")]
    pub added_at: OffsetDateTime,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CcBody {
    pub emails: Vec<String>,
}

async fn ensure_ticket(pool: &PgPool, id: Uuid) -> AppResult<()> {
    let ok: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM tickets WHERE id = $1)")
        .bind(id)
        .fetch_one(pool)
        .await
        .map_err(db_err)?;
    if !ok {
        return Err(AppError::NotFound);
    }
    Ok(())
}

fn normalize(emails: &[String]) -> AppResult<Vec<String>> {
    if emails.len() > MAX_CCS {
        return Err(v());
    }
    let mut out = Vec::with_capacity(emails.len());
    let mut seen = std::collections::HashSet::new();
    for raw in emails {
        let e = raw.trim().to_lowercase();
        if e.is_empty() {
            continue;
        }
        if !email_ok(&e) {
            return Err(AppError::Validation("error.invalid_email"));
        }
        if seen.insert(e.clone()) {
            out.push(e);
        }
    }
    if out.len() > MAX_CCS {
        return Err(v());
    }
    Ok(out)
}

/// List CC emails for a ticket (sorted).
pub async fn list(pool: &PgPool, ticket: Uuid) -> AppResult<Vec<CcRecipient>> {
    ensure_ticket(pool, ticket).await?;
    sqlx::query_as(
        "SELECT email::text AS email, added_by, added_at
         FROM ticket_cc_recipients
         WHERE ticket_id = $1
         ORDER BY added_at, email",
    )
    .bind(ticket)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

/// Email addresses only (for notify paths).
pub async fn emails(pool: &PgPool, ticket: Uuid) -> AppResult<Vec<String>> {
    sqlx::query_scalar(
        "SELECT email::text FROM ticket_cc_recipients WHERE ticket_id = $1 ORDER BY added_at, email",
    )
    .bind(ticket)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

/// Replace the CC list. Invalid emails are rejected; duplicates collapsed.
pub async fn set(
    pool: &PgPool,
    ticket: Uuid,
    emails: &[String],
    added_by: Option<Uuid>,
) -> AppResult<Vec<CcRecipient>> {
    ensure_ticket(pool, ticket).await?;
    let clean = normalize(emails)?;
    let mut tx = pool.begin().await.map_err(db_err)?;
    sqlx::query("DELETE FROM ticket_cc_recipients WHERE ticket_id = $1")
        .bind(ticket)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    for e in &clean {
        sqlx::query(
            "INSERT INTO ticket_cc_recipients (ticket_id, email, added_by)
             VALUES ($1, $2, $3)
             ON CONFLICT DO NOTHING",
        )
        .bind(ticket)
        .bind(e)
        .bind(added_by)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    }
    tx.commit().await.map_err(db_err)?;
    list(pool, ticket).await
}

/// Add one CC (idempotent). Returns the full list.
pub async fn add(
    pool: &PgPool,
    ticket: Uuid,
    email: &str,
    added_by: Option<Uuid>,
) -> AppResult<Vec<CcRecipient>> {
    ensure_ticket(pool, ticket).await?;
    let e = email.trim().to_lowercase();
    if !email_ok(&e) {
        return Err(AppError::Validation("error.invalid_email"));
    }
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*)::bigint FROM ticket_cc_recipients WHERE ticket_id = $1",
    )
    .bind(ticket)
    .fetch_one(pool)
    .await
    .map_err(db_err)?;
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM ticket_cc_recipients WHERE ticket_id = $1 AND email = $2)",
    )
    .bind(ticket)
    .bind(&e)
    .fetch_one(pool)
    .await
    .map_err(db_err)?;
    if !exists && n as usize >= MAX_CCS {
        return Err(v());
    }
    sqlx::query(
        "INSERT INTO ticket_cc_recipients (ticket_id, email, added_by)
         VALUES ($1, $2, $3)
         ON CONFLICT DO NOTHING",
    )
    .bind(ticket)
    .bind(&e)
    .bind(added_by)
    .execute(pool)
    .await
    .map_err(db_err)?;
    list(pool, ticket).await
}

/// Remove one CC email. Missing is ok (idempotent).
pub async fn remove(pool: &PgPool, ticket: Uuid, email: &str) -> AppResult<Vec<CcRecipient>> {
    ensure_ticket(pool, ticket).await?;
    let e = email.trim().to_lowercase();
    sqlx::query("DELETE FROM ticket_cc_recipients WHERE ticket_id = $1 AND email = $2")
        .bind(ticket)
        .bind(&e)
        .execute(pool)
        .await
        .map_err(db_err)?;
    list(pool, ticket).await
}
