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
//! Staff appointments: scheduled support callbacks (date/time, client,
//! optional ticket, assignee, notes, lifecycle status).
use time::{Date, Duration, OffsetDateTime};
pub const STATUSES: &[&str] = &["scheduled", "completed", "cancelled"];
    pub starts_at: OffsetDateTime,
    pub assigned_to: Option<Uuid>,
    pub assigned_email: Option<String>,
    pub status: String,
    #[serde(with = "time::serde::rfc3339::option")]
    pub completed_at: Option<OffsetDateTime>,
    /// YYYY-MM-DD (derived from `starts_at` when omitted).
    pub scheduled_on: Option<Date>,
    /// RFC 3339 start time; when set, drives `scheduled_on`.
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub starts_at: Option<OffsetDateTime>,
    /// Alternate to `ticket_id`: resolve by ticket number for this client.
    pub assigned_to: Option<Uuid>,
    #[serde(default = "scheduled")]
    pub status: String,
fn scheduled() -> String {
    "scheduled".into()
struct Resolved {
    scheduled_on: Date,
    starts_at: OffsetDateTime,
    ticket_id: Option<Uuid>,
    if input.notes.chars().count() > 5000 || !STATUSES.contains(&input.status.as_str()) {
    if input.starts_at.is_none() && input.scheduled_on.is_none() {
fn resolve_when(input: &AppointmentInput) -> AppResult<(Date, OffsetDateTime)> {
    if let Some(starts) = input.starts_at {
        Ok((starts.date(), starts))
    } else if let Some(day) = input.scheduled_on {
        // Default callback slot when only a calendar day is supplied.
        Ok((day, day.midnight().assume_utc() + Duration::hours(9)))
    } else {
        Err(v())
async fn resolve_ticket(
    ticket_id: Option<Uuid>,
    ticket_number: Option<i64>,
    customer: Uuid,
) -> AppResult<Option<Uuid>> {
    let id = match (ticket_id, ticket_number) {
        (Some(id), _) => id,
        (None, Some(n)) => {
            let found: Option<Uuid> =
                sqlx::query_scalar("SELECT id FROM tickets WHERE number = $1 AND customer_id = $2")
                    .bind(n)
                    .bind(customer)
                    .fetch_optional(pool)
                    .await
                    .map_err(db_err)?;
            found.ok_or(AppError::NotFound)?
        }
        (None, None) => return Ok(None),
        Some(true) => Ok(Some(id)),
async fn check_assignee(pool: &PgPool, id: Option<Uuid>) -> AppResult<()> {
    let Some(id) = id else {
    let staff: bool = sqlx::query_scalar(
        "SELECT EXISTS(
            SELECT 1 FROM user_roles ur
            JOIN role_permissions rp ON rp.role_id = ur.role_id
            JOIN permissions p ON p.id = rp.permission_id
            WHERE ur.user_id = $1 AND p.name = 'admin.access'
         )",
    if !staff {
        return Err(AppError::Validation("error.todo_assignee"));
async fn prepare(pool: &PgPool, input: &AppointmentInput) -> AppResult<Resolved> {
    check_assignee(pool, input.assigned_to).await?;
    let (scheduled_on, starts_at) = resolve_when(input)?;
    let ticket_id = resolve_ticket(
        pool,
        input.ticket_id,
        input.ticket_number,
        input.customer_id,
    .await?;
    Ok(Resolved {
        scheduled_on,
        starts_at,
        ticket_id,
    })
fn completed_at(status: &str) -> Option<OffsetDateTime> {
    if status == "completed" || status == "cancelled" {
        Some(OffsetDateTime::now_utc())
    } else {
        None
/// Optional `from`/`to` (inclusive YYYY-MM-DD), status (`scheduled` default /
/// `open` alias / any status / `all`), and assignee filter.
    status: Option<&str>,
    assigned_to: Option<Uuid>,
    let status_filter = match status {
        None | Some("open") | Some("scheduled") => Some("scheduled"),
        Some("all") => None,
        Some(s) if STATUSES.contains(&s) => Some(s),
        Some(_) => return Err(v()),
        "SELECT a.id, a.scheduled_on, a.starts_at, a.customer_id, c.email::text AS customer_email,
                a.ticket_id, t.number AS ticket_number, a.assigned_to, u.email::text AS assigned_email,
                a.notes, a.status, a.created_by, a.completed_at, a.created_at, a.updated_at
         LEFT JOIN users u ON u.id = a.assigned_to
           AND ($3::text IS NULL OR a.status = $3)
           AND ($4::uuid IS NULL OR a.assigned_to = $4)
         ORDER BY a.starts_at, a.created_at, a.id
    .bind(status_filter)
    .bind(assigned_to)
    let r = prepare(pool, input).await?;
    let done = completed_at(&input.status);
        "INSERT INTO staff_appointments
            (scheduled_on, starts_at, customer_id, ticket_id, assigned_to, notes, status, created_by, completed_at)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9) RETURNING id",
    .bind(r.scheduled_on)
    .bind(r.starts_at)
    .bind(r.ticket_id)
    .bind(input.assigned_to)
    .bind(&input.status)
    .bind(done)
    let r = prepare(pool, input).await?;
    let done = completed_at(&input.status);
    let n = sqlx::query(
         SET scheduled_on=$2, starts_at=$3, customer_id=$4, ticket_id=$5, assigned_to=$6,
             notes=$7, status=$8,
             completed_at = CASE
               WHEN $8 IN ('completed','cancelled') THEN COALESCE(completed_at, $9)
               ELSE NULL
             END,
             updated_at=now()
    .bind(r.scheduled_on)
    .bind(r.starts_at)
    .bind(r.ticket_id)
    .bind(input.assigned_to)
    .bind(&input.status)
    .bind(done)
    if n.rows_affected() == 0 {
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resolve_when_prefers_starts_at() {
        let starts = OffsetDateTime::parse(
            "2030-06-15T14:30:00Z",
            &time::format_description::well_known::Rfc3339,
        )
        .unwrap();
        let input = AppointmentInput {
            scheduled_on: Some(Date::from_calendar_date(2030, time::Month::June, 1).unwrap()),
            starts_at: Some(starts),
            customer_id: Uuid::nil(),
            ticket_id: None,
            ticket_number: None,
            assigned_to: None,
            notes: String::new(),
            status: "scheduled".into(),
        };
        let (day, at) = resolve_when(&input).unwrap();
        assert_eq!(day.to_string(), "2030-06-15");
        assert_eq!(at, starts);
