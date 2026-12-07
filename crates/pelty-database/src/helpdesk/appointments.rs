//! Staff appointments: scheduled support callbacks (date, client, optional ticket, notes).
use crate::db_err;
use pelty_core::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

fn v() -> AppError {
    AppError::Validation("error.validation")
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Appointment {
    pub id: Uuid,
    #[schema(value_type = String)]
    pub scheduled_on: Date,
    pub customer_id: Uuid,
    pub customer_email: Option<String>,
    pub ticket_id: Option<Uuid>,
    pub ticket_number: Option<i64>,
    pub notes: String,
    pub created_by: Option<Uuid>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AppointmentInput {
    /// YYYY-MM-DD
    #[schema(value_type = String)]
    pub scheduled_on: Date,
    pub customer_id: Uuid,
    #[serde(default)]
    pub ticket_id: Option<Uuid>,
    #[serde(default)]
    pub notes: String,
}

fn check(input: &AppointmentInput) -> AppResult<()> {
    if input.notes.chars().count() > 5000 {
        return Err(v());
    }
    Ok(())
}

async fn ensure_customer(pool: &PgPool, id: Uuid) -> AppResult<()> {
    let ok: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM customers WHERE id = $1)")
        .bind(id)
        .fetch_one(pool)
        .await
        .map_err(db_err)?;
    if !ok {
        return Err(AppError::NotFound);
    }
    Ok(())
}

async fn ensure_ticket(pool: &PgPool, ticket: Option<Uuid>, customer: Uuid) -> AppResult<()> {
    let Some(ticket) = ticket else {
        return Ok(());
    };
    let ok: Option<bool> = sqlx::query_scalar("SELECT customer_id = $2 FROM tickets WHERE id = $1")
        .bind(ticket)
        .bind(customer)
        .fetch_optional(pool)
        .await
        .map_err(db_err)?;
    match ok {
        Some(true) => Ok(()),
        Some(false) => Err(v()),
        None => Err(AppError::NotFound),
    }
}

/// Optional `from`/`to` (inclusive YYYY-MM-DD) filter; omit both for upcoming + recent.
pub async fn list(
    pool: &PgPool,
    from: Option<Date>,
    to: Option<Date>,
) -> AppResult<Vec<Appointment>> {
    sqlx::query_as(
        "SELECT a.id, a.scheduled_on, a.customer_id, c.email::text AS customer_email,
                a.ticket_id, t.number AS ticket_number, a.notes, a.created_by, a.created_at, a.updated_at
         FROM staff_appointments a
         JOIN customers c ON c.id = a.customer_id
         LEFT JOIN tickets t ON t.id = a.ticket_id
         WHERE ($1::date IS NULL OR a.scheduled_on >= $1)
           AND ($2::date IS NULL OR a.scheduled_on <= $2)
         ORDER BY a.scheduled_on, a.created_at, a.id
         LIMIT 500",
    )
    .bind(from)
    .bind(to)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

pub async fn create(pool: &PgPool, by: Uuid, input: &AppointmentInput) -> AppResult<Uuid> {
    check(input)?;
    ensure_customer(pool, input.customer_id).await?;
    ensure_ticket(pool, input.ticket_id, input.customer_id).await?;
    sqlx::query_scalar(
        "INSERT INTO staff_appointments (scheduled_on, customer_id, ticket_id, notes, created_by)
         VALUES ($1,$2,$3,$4,$5) RETURNING id",
    )
    .bind(input.scheduled_on)
    .bind(input.customer_id)
    .bind(input.ticket_id)
    .bind(input.notes.trim())
    .bind(by)
    .fetch_one(pool)
    .await
    .map_err(db_err)
}

pub async fn update(pool: &PgPool, id: Uuid, input: &AppointmentInput) -> AppResult<()> {
    check(input)?;
    ensure_customer(pool, input.customer_id).await?;
    ensure_ticket(pool, input.ticket_id, input.customer_id).await?;
    let r = sqlx::query(
        "UPDATE staff_appointments
         SET scheduled_on=$2, customer_id=$3, ticket_id=$4, notes=$5, updated_at=now()
         WHERE id=$1",
    )
    .bind(id)
    .bind(input.scheduled_on)
    .bind(input.customer_id)
    .bind(input.ticket_id)
    .bind(input.notes.trim())
    .execute(pool)
    .await
    .map_err(db_err)?;
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    Ok(())
}

pub async fn delete(pool: &PgPool, id: Uuid) -> AppResult<()> {
    let r = sqlx::query("DELETE FROM staff_appointments WHERE id=$1")
        .bind(id)
        .execute(pool)
        .await
        .map_err(db_err)?;
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    Ok(())
}
