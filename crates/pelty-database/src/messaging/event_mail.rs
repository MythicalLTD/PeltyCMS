//! Lookups behind event-driven customer emails (`pelty_api::event_mail`).
use crate::db_err;
use pelty_core::AppResult;
use sqlx::PgPool;
use uuid::Uuid;

pub async fn user(
    pool: &PgPool,
    id: Uuid,
) -> AppResult<Option<(String, Option<String>, Option<String>)>> {
    sqlx::query_as("SELECT email::text, display_name, locale FROM users WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await
        .map_err(db_err)
}

/// (customer, number, "total currency", customer label)
pub async fn order(pool: &PgPool, id: Uuid) -> AppResult<Option<(Uuid, i64, String, String)>> {
    sqlx::query_as(
        "SELECT o.customer_id, o.number, o.total::text || ' ' || o.currency,
                COALESCE(NULLIF(TRIM(CONCAT(c.first_name, ' ', c.last_name)), ''), NULLIF(c.organization, ''), c.email::text)
         FROM orders o JOIN customers c ON c.id = o.customer_id WHERE o.id = $1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(db_err)
}

/// (customer, number, "total currency", status, due date) for real invoices only.
pub async fn invoice(
    pool: &PgPool,
    id: Uuid,
) -> AppResult<Option<(Uuid, Option<String>, String, String, Option<String>)>> {
    sqlx::query_as("SELECT customer_id, number, total::text || ' ' || currency, status, to_char(due_at, 'YYYY-MM-DD') FROM invoices WHERE id = $1 AND kind = 'invoice'")
        .bind(id).fetch_optional(pool).await.map_err(db_err)
}

/// (customer, number, subject)
pub async fn ticket(pool: &PgPool, id: Uuid) -> AppResult<Option<(Uuid, i64, String)>> {
    sqlx::query_as("SELECT customer_id, number, subject FROM tickets WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await
        .map_err(db_err)
}

/// Mark a closed, unrated ticket as feedback-requested; returns true if this call won the race.
pub async fn claim_feedback_request(pool: &PgPool, ticket: Uuid) -> AppResult<bool> {
    let r = sqlx::query(
        "UPDATE tickets SET feedback_requested_at = now()
         WHERE id = $1 AND status = 'closed' AND rating IS NULL AND merged_into IS NULL
           AND feedback_requested_at IS NULL",
    )
    .bind(ticket)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(r.rows_affected() == 1)
}

/// (customer, product name, remote id, cancel/next due date)
pub async fn service(
    pool: &PgPool,
    id: Uuid,
) -> AppResult<Option<(Uuid, String, Option<String>, Option<String>)>> {
    sqlx::query_as("SELECT s.customer_id, p.name, s.remote_id, to_char(COALESCE(s.cancel_at, s.next_due_date), 'YYYY-MM-DD') FROM services s JOIN products p ON p.id = s.product_id WHERE s.id = $1")
        .bind(id).fetch_optional(pool).await.map_err(db_err)
}
