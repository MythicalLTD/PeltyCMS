//! Optional staff follow-up reminders on tickets (due-at, assignee, notes).
//! Not SLA policy hours — staff schedule these manually per ticket.
use crate::db_err;
use pelty_core::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

fn v() -> AppError {
    AppError::Validation("error.validation")
}

pub const STATUSES: &[&str] = &["pending", "done", "cancelled"];

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Followup {
    pub id: Uuid,
    pub ticket_id: Uuid,
    pub ticket_number: i64,
    pub ticket_subject: String,
    pub customer_id: Option<Uuid>,
    pub customer_email: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub due_at: OffsetDateTime,
    pub assigned_to: Option<Uuid>,
    pub assigned_email: Option<String>,
    pub notes: String,
    pub status: String,
    pub created_by: Option<Uuid>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub completed_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct FollowupInput {
    #[serde(with = "time::serde::rfc3339")]
    pub due_at: OffsetDateTime,
    #[serde(default)]
    pub assigned_to: Option<Uuid>,
    #[serde(default)]
    pub notes: String,
    #[serde(default = "pending")]
    pub status: String,
}

fn pending() -> String {
    "pending".into()
}

fn check(input: &FollowupInput) -> AppResult<()> {
    if input.notes.chars().count() > 5000 || !STATUSES.contains(&input.status.as_str()) {
        return Err(v());
    }
    Ok(())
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

async fn check_assignee(pool: &PgPool, id: Option<Uuid>) -> AppResult<()> {
    let Some(id) = id else {
        return Ok(());
    };
    let staff: bool = sqlx::query_scalar(
        "SELECT EXISTS(
            SELECT 1 FROM user_roles ur
            JOIN role_permissions rp ON rp.role_id = ur.role_id
            JOIN permissions p ON p.id = rp.permission_id
            WHERE ur.user_id = $1 AND p.name = 'admin.access'
         )",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .map_err(db_err)?;
    if !staff {
        return Err(AppError::Validation("error.todo_assignee"));
    }
    Ok(())
}

/// Staff list: pending ("open") by default; optional filters for assignee, due window, overdue.
pub async fn list(
    pool: &PgPool,
    status: Option<&str>,
    assigned_to: Option<Uuid>,
    due_before: Option<OffsetDateTime>,
    due_after: Option<OffsetDateTime>,
    overdue_only: bool,
) -> AppResult<Vec<Followup>> {
    if let Some(s) = status {
        if s != "open" && !STATUSES.contains(&s) {
            return Err(v());
        }
    }
    let now = OffsetDateTime::now_utc();
    sqlx::query_as(
        "SELECT f.id, f.ticket_id, t.number AS ticket_number, t.subject AS ticket_subject,
                t.customer_id, COALESCE(c.email::text, t.guest_email) AS customer_email,
                f.due_at, f.assigned_to, u.email::text AS assigned_email, f.notes, f.status,
                f.created_by, f.completed_at, f.created_at, f.updated_at
         FROM ticket_followups f
         JOIN tickets t ON t.id = f.ticket_id
         LEFT JOIN customers c ON c.id = t.customer_id
         LEFT JOIN users u ON u.id = f.assigned_to
         WHERE ($1::text IS NULL OR ($1 = 'open' AND f.status = 'pending') OR f.status = $1)
           AND ($2::uuid IS NULL OR f.assigned_to = $2)
           AND ($3::timestamptz IS NULL OR f.due_at <= $3)
           AND ($4::timestamptz IS NULL OR f.due_at >= $4)
           AND (NOT $5 OR (f.status = 'pending' AND f.due_at < $6))
         ORDER BY (f.status = 'pending') DESC, f.due_at, f.created_at
         LIMIT 500",
    )
    .bind(status)
    .bind(assigned_to)
    .bind(due_before)
    .bind(due_after)
    .bind(overdue_only)
    .bind(now)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

pub async fn for_ticket(pool: &PgPool, ticket_id: Uuid) -> AppResult<Vec<Followup>> {
    ensure_ticket(pool, ticket_id).await?;
    sqlx::query_as(
        "SELECT f.id, f.ticket_id, t.number AS ticket_number, t.subject AS ticket_subject,
                t.customer_id, COALESCE(c.email::text, t.guest_email) AS customer_email,
                f.due_at, f.assigned_to, u.email::text AS assigned_email, f.notes, f.status,
                f.created_by, f.completed_at, f.created_at, f.updated_at
         FROM ticket_followups f
         JOIN tickets t ON t.id = f.ticket_id
         LEFT JOIN customers c ON c.id = t.customer_id
         LEFT JOIN users u ON u.id = f.assigned_to
         WHERE f.ticket_id = $1
         ORDER BY (f.status = 'pending') DESC, f.due_at, f.created_at
         LIMIT 100",
    )
    .bind(ticket_id)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

pub async fn create(
    pool: &PgPool,
    ticket_id: Uuid,
    by: Uuid,
    input: &FollowupInput,
) -> AppResult<Uuid> {
    check(input)?;
    ensure_ticket(pool, ticket_id).await?;
    check_assignee(pool, input.assigned_to).await?;
    let done_at = if input.status == "pending" {
        None
    } else {
        Some(OffsetDateTime::now_utc())
    };
    sqlx::query_scalar(
        "INSERT INTO ticket_followups
            (ticket_id, due_at, assigned_to, notes, status, created_by, completed_at)
         VALUES ($1,$2,$3,$4,$5,$6,$7) RETURNING id",
    )
    .bind(ticket_id)
    .bind(input.due_at)
    .bind(input.assigned_to)
    .bind(input.notes.trim())
    .bind(&input.status)
    .bind(by)
    .bind(done_at)
    .fetch_one(pool)
    .await
    .map_err(db_err)
}

pub async fn update(pool: &PgPool, id: Uuid, input: &FollowupInput) -> AppResult<()> {
    check(input)?;
    check_assignee(pool, input.assigned_to).await?;
    let r = sqlx::query(
        "UPDATE ticket_followups
         SET due_at=$2, assigned_to=$3, notes=$4, status=$5,
             completed_at = CASE
                 WHEN $5 = 'pending' THEN NULL
                 WHEN completed_at IS NOT NULL AND status = $5 THEN completed_at
                 ELSE now()
             END,
             updated_at=now()
         WHERE id=$1",
    )
    .bind(id)
    .bind(input.due_at)
    .bind(input.assigned_to)
    .bind(input.notes.trim())
    .bind(&input.status)
    .execute(pool)
    .await
    .map_err(db_err)?;
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    Ok(())
}

pub async fn delete(pool: &PgPool, id: Uuid) -> AppResult<()> {
    let r = sqlx::query("DELETE FROM ticket_followups WHERE id=$1")
        .bind(id)
        .execute(pool)
        .await
        .map_err(db_err)?;
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    Ok(())
}
