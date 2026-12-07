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

/// Receipt fields for `invoice_payment_confirmation` (WHMCS payment confirmation merge fields).
///
/// Returns `(customer, number, total, amount_paid, amount_due, invoice_date, date_paid,
/// payment_method, transaction_id)` with money columns as `"amount currency"`.
/// `amount_paid` / payment method / transaction id come from the latest applied payment when
/// present; otherwise they fall back to the invoice totals / empty strings.
pub async fn invoice_receipt(
    pool: &PgPool,
    id: Uuid,
) -> AppResult<
    Option<(
        Uuid,
        Option<String>,
        String,
        String,
        String,
        Option<String>,
        Option<String>,
        String,
        String,
    )>,
> {
    sqlx::query_as(
        "SELECT i.customer_id, i.number,
                i.total::text || ' ' || i.currency,
                COALESCE(p.amount::text || ' ' || p.currency, i.amount_paid::text || ' ' || i.currency),
                GREATEST(i.total - i.amount_paid, 0)::text || ' ' || i.currency,
                to_char(i.issued_at, 'YYYY-MM-DD'),
                to_char(COALESCE(i.paid_at, p.applied_at), 'YYYY-MM-DD'),
                COALESCE(p.gateway, ''),
                COALESCE(p.provider_ref, '')
         FROM invoices i
         LEFT JOIN LATERAL (
             SELECT gateway, provider_ref, amount, currency, applied_at
             FROM payments
             WHERE invoice_id = i.id
               AND status IN ('succeeded', 'refunded')
               AND applied_at IS NOT NULL
             ORDER BY applied_at DESC, created_at DESC
             LIMIT 1
         ) p ON true
         WHERE i.id = $1 AND i.kind = 'invoice'",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(db_err)
}

/// (customer, number, subject)
pub async fn ticket(pool: &PgPool, id: Uuid) -> AppResult<Option<(Uuid, i64, String)>> {
    sqlx::query_as("SELECT customer_id, number, subject FROM tickets WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await
        .map_err(db_err)
}

/// (customer, quote number, currency, optional invoice id). Totals live on
/// line items / the issued invoice, not on the quote row.
pub async fn quote(
    pool: &PgPool,
    id: Uuid,
) -> AppResult<Option<(Uuid, String, String, Option<Uuid>)>> {
    sqlx::query_as(
        "SELECT customer_id, number, currency::text, invoice_id FROM quotes WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(db_err)
}

/// (customer, product name, remote id, cancel/next due date)
pub async fn service(
    pool: &PgPool,
    id: Uuid,
) -> AppResult<Option<(Uuid, String, Option<String>, Option<String>)>> {
    sqlx::query_as("SELECT s.customer_id, p.name, s.remote_id, to_char(COALESCE(s.cancel_at, s.next_due_date), 'YYYY-MM-DD') FROM services s JOIN products p ON p.id = s.product_id WHERE s.id = $1")
        .bind(id).fetch_optional(pool).await.map_err(db_err)
}
/// Mark a closed, unrated ticket as feedback-requested; returns true if this call won the race.
pub async fn claim_feedback_request(pool: &PgPool, ticket: Uuid) -> AppResult<bool> {
    let r = sqlx::query(
        "UPDATE tickets SET feedback_requested_at = now()
         WHERE id = $1 AND status = 'closed' AND rating IS NULL AND merged_into IS NULL
           AND feedback_requested_at IS NULL",
    .bind(ticket)
    .execute(pool)
    .map_err(db_err)?;
    Ok(r.rows_affected() == 1)
