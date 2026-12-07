//! Dashboard aggregates: each figure is one indexed aggregate query, never a
//! per-row loop.
use crate::db_err;
use pelty_core::AppResult;
use rust_decimal::Decimal;
use serde::Serialize;
use sqlx::{FromRow, PgPool};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, FromRow, utoipa::ToSchema)]
pub struct CurrencyTotal {
    pub currency: String,
    #[schema(value_type = String)]
    pub amount: Decimal,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, FromRow, utoipa::ToSchema)]
pub struct UpcomingService {
    pub id: Uuid,
    pub product_name: String,
    #[schema(value_type = String)]
    pub next_due_date: Date,
    pub currency: String,
    #[schema(value_type = String)]
    pub recurring_amount: Decimal,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct ClientDashboard {
    pub active_services: i64,
    pub unpaid_invoices: i64,
    pub overdue_invoices: i64,
    /// Open (non-closed) support tickets for this customer.
    pub open_tickets: i64,
    /// Active domains expiring within the next 60 days (WHMCS-style panel).
    pub domains_expiring: i64,
    /// Balance due per currency (total - paid of unpaid invoices).
    pub due: Vec<CurrencyTotal>,
    pub upcoming: Vec<UpcomingService>,
    /// This customer's succeeded payments, last 6 months, oldest first.
    pub spend_series: Vec<MonthRevenue>,
}

pub async fn client(pool: &PgPool, customer_id: Uuid) -> AppResult<ClientDashboard> {
    let (active, unpaid, overdue, open_tickets, domains_expiring): (i64, i64, i64, i64, i64) =
        sqlx::query_as(
            "SELECT (SELECT count(*) FROM services WHERE customer_id = $1 AND status = 'active'),
                (SELECT count(*) FROM invoices WHERE customer_id = $1 AND status = 'unpaid'),
                (SELECT count(*) FROM invoices WHERE customer_id = $1 AND status = 'unpaid' AND due_at < now()),
                (SELECT count(*) FROM tickets WHERE customer_id = $1 AND status <> 'closed'),
                (SELECT count(*) FROM domains WHERE customer_id = $1 AND status = 'active'
                   AND expires_on IS NOT NULL AND expires_on >= CURRENT_DATE
                   AND expires_on <= CURRENT_DATE + 60)",
        )
        .bind(customer_id)
        .fetch_one(pool)
        .await
        .map_err(db_err)?;
    let due = sqlx::query_as(
        "SELECT currency, sum(total - amount_paid) AS amount, count(*) AS count FROM invoices
         WHERE customer_id = $1 AND status = 'unpaid' GROUP BY currency ORDER BY currency",
    )
    .bind(customer_id)
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    let upcoming = sqlx::query_as(
        "SELECT s.id, p.name AS product_name, s.next_due_date, s.currency, s.recurring_amount
         FROM services s JOIN products p ON p.id = s.product_id
         WHERE s.customer_id = $1 AND s.status IN ('active','suspended') AND s.next_due_date IS NOT NULL
         ORDER BY s.next_due_date LIMIT 5",
    )
    .bind(customer_id)
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    let month_start = OffsetDateTime::now_utc()
        .replace_day(1)
        .expect("day 1")
        .replace_time(time::Time::MIDNIGHT);
    let spend_series = sqlx::query_as(
        "SELECT to_char(date_trunc('month', p.applied_at AT TIME ZONE 'UTC'), 'YYYY-MM') AS month, p.currency, sum(p.amount) AS amount
         FROM payments p JOIN invoices i ON i.id = p.invoice_id
         WHERE i.customer_id = $1 AND p.status = 'succeeded' AND p.applied_at >= $2 - interval '5 months'
         GROUP BY 1, 2 ORDER BY 1, 2",
    )
    .bind(customer_id)
    .bind(month_start)
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    Ok(ClientDashboard {
        active_services: active,
        unpaid_invoices: unpaid,
        overdue_invoices: overdue,
        open_tickets,
        domains_expiring,
        due,
        upcoming,
        spend_series,
    })
}

/// Days ahead for the "expiring domains" WHMCS-style home widget.
pub const EXPIRING_DOMAIN_DAYS: i32 = 30;

#[derive(Debug, Clone, Serialize, FromRow, utoipa::ToSchema)]
pub struct DashboardOrder {
    pub id: Uuid,
    pub number: i64,
    pub status: String,
    pub currency: String,
    #[schema(value_type = String)]
    pub total: Decimal,
}

#[derive(Debug, Clone, Serialize, FromRow, utoipa::ToSchema)]
pub struct DashboardInvoice {
    pub id: Uuid,
    pub number: Option<String>,
    pub currency: String,
    #[schema(value_type = String)]
    pub total: Decimal,
    #[schema(value_type = String)]
    pub amount_paid: Decimal,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String)]
    pub due_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, FromRow, utoipa::ToSchema)]
pub struct DashboardTicket {
    pub id: Uuid,
    pub number: i64,
    pub subject: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, FromRow, utoipa::ToSchema)]
pub struct DashboardDomain {
    pub id: Uuid,
    pub name: String,
    #[schema(value_type = String)]
    pub expires_on: Date,
    pub customer_id: Uuid,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct AdminDashboard {
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String)]
    pub month_start: OffsetDateTime,
    /// Applied payments since the start of the current month (UTC), per currency.
    pub revenue_month: Vec<CurrencyTotal>,
    pub unpaid: Vec<CurrencyTotal>,
    pub overdue: Vec<CurrencyTotal>,
    pub active_services: i64,
    pub pending_orders: i64,
    pub failed_jobs: i64,
    /// Orders created since 00:00 UTC today.
    pub orders_today: i64,
    /// Tickets that are not closed.
    pub open_tickets: i64,
    /// Active domains expiring within [`EXPIRING_DOMAIN_DAYS`] days (inclusive).
    pub expiring_domains: i64,
    /// Newest orders from today (for the home list widget).
    pub orders_today_items: Vec<DashboardOrder>,
    /// Soonest overdue unpaid invoices (for the home list widget).
    pub overdue_invoice_items: Vec<DashboardInvoice>,
    /// Most recently active open tickets (for the home list widget).
    pub open_ticket_items: Vec<DashboardTicket>,
    /// Soonest expiring domains (for the home list widget).
    pub expiring_domain_items: Vec<DashboardDomain>,
    /// Succeeded payments for the last 6 calendar months (UTC), oldest first.
    pub revenue_series: Vec<MonthRevenue>,
}

#[derive(Debug, Clone, Serialize, FromRow, utoipa::ToSchema)]
pub struct MonthRevenue {
    /// `YYYY-MM`
    pub month: String,
    pub currency: String,
    #[schema(value_type = String)]
    pub amount: Decimal,
}

pub async fn admin(pool: &PgPool) -> AppResult<AdminDashboard> {
    let now = OffsetDateTime::now_utc();
    let month_start = now
        .replace_day(1)
        .expect("day 1")
        .replace_time(time::Time::MIDNIGHT);
    let revenue_month = sqlx::query_as(
        "SELECT currency, sum(amount) AS amount, count(*) AS count FROM payments
         WHERE applied_at >= $1 AND status = 'succeeded' GROUP BY currency ORDER BY currency",
    )
    .bind(month_start)
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    let rows: Vec<(bool, String, Decimal, i64)> = sqlx::query_as(
        "SELECT COALESCE(due_at < now(), false) AS overdue, currency, sum(total - amount_paid), count(*) FROM invoices
         WHERE status = 'unpaid' GROUP BY 1, 2 ORDER BY 2",
    )
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    let mut unpaid: Vec<CurrencyTotal> = Vec::new();
    let mut overdue = Vec::new();
    for (od, currency, amount, count) in rows {
        match unpaid.iter_mut().find(|c| c.currency == currency) {
            Some(c) => {
                c.amount += amount;
                c.count += count;
            }
            None => unpaid.push(CurrencyTotal {
                currency: currency.clone(),
                amount,
                count,
            }),
        }
        if od {
            overdue.push(CurrencyTotal {
                currency,
                amount,
                count,
            });
        }
    }
    let day_start = now.replace_time(time::Time::MIDNIGHT);
    let today = now.date();
    let (
        active_services,
        pending_orders,
        failed_jobs,
        orders_today,
        open_tickets,
        expiring_domains,
    ): (i64, i64, i64, i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM services WHERE status = 'active'),
                (SELECT count(*) FROM orders WHERE status = 'pending'),
                (SELECT count(*) FROM jobs WHERE status IN ('failed','dead')),
                (SELECT count(*) FROM orders WHERE created_at >= $1),
                (SELECT count(*) FROM tickets WHERE status <> 'closed'),
                (SELECT count(*) FROM domains WHERE status = 'active' AND expires_on IS NOT NULL
                    AND expires_on >= $2 AND expires_on <= $2::date + $3::int)",
    )
    .bind(day_start)
    .bind(today)
    .bind(EXPIRING_DOMAIN_DAYS)
    .fetch_one(pool)
    .await
    .map_err(db_err)?;
    let orders_today_items = sqlx::query_as(
        "SELECT id, number, status, currency, total FROM orders
         WHERE created_at >= $1 ORDER BY created_at DESC LIMIT 8",
    )
    .bind(day_start)
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    let overdue_invoice_items = sqlx::query_as(
        "SELECT id, number, currency, total, amount_paid, due_at FROM invoices
         WHERE status = 'unpaid' AND due_at < now()
         ORDER BY due_at ASC NULLS LAST LIMIT 8",
    )
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    let open_ticket_items = sqlx::query_as(
        "SELECT id, number, subject, status FROM tickets
         WHERE status <> 'closed' ORDER BY last_reply_at DESC LIMIT 8",
    )
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    let expiring_domain_items = sqlx::query_as(
        "SELECT id, name, expires_on, customer_id FROM domains
         WHERE status = 'active' AND expires_on IS NOT NULL
           AND expires_on >= $1 AND expires_on <= $1::date + $2::int
         ORDER BY expires_on ASC LIMIT 8",
    )
    .bind(today)
    .bind(EXPIRING_DOMAIN_DAYS)
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    let revenue_series = sqlx::query_as(
        "SELECT to_char(date_trunc('month', applied_at AT TIME ZONE 'UTC'), 'YYYY-MM') AS month, currency, sum(amount) AS amount
         FROM payments WHERE status = 'succeeded' AND applied_at >= $1 - interval '5 months'
         GROUP BY 1, 2 ORDER BY 1, 2",
    )
    .bind(month_start)
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    Ok(AdminDashboard {
        month_start,
        revenue_month,
        unpaid,
        overdue,
        active_services,
        pending_orders,
        failed_jobs,
        orders_today,
        open_tickets,
        expiring_domains,
        orders_today_items,
        overdue_invoice_items,
        open_ticket_items,
        expiring_domain_items,
        revenue_series,
    })
}
/// Cap for the WHMCS-style client to-do checklist (per kind and overall).
const CLIENT_TODO_LIMIT: i64 = 10;
pub struct ClientTodo {
    /// `unpaid_invoice` | `pending_domain` | `unverified_email` | `ticket_reply`
    pub kind: String,
    pub id: Option<Uuid>,
    /// Invoice number, domain name, ticket subject, or empty for email verify.
    pub title: String,
    /// Client-area path that resolves the item.
    pub href: String,
    /// Actionable WHMCS-parity checklist (unpaid invoices, pending domains,
    /// unverified email, tickets awaiting the client's reply).
    pub todos: Vec<ClientTodo>,
pub async fn client(pool: &PgPool, customer_id: Uuid, user_id: Uuid) -> AppResult<ClientDashboard> {
    let (active, unpaid, overdue): (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM services WHERE customer_id = $1 AND status = 'active'),
                (SELECT count(*) FROM invoices WHERE customer_id = $1 AND status = 'unpaid' AND due_at < now())",
    let todos = client_todos(pool, customer_id, user_id).await?;
        todos,
/// Compose actionable client-area to-dos from invoices, domains, tickets and
/// the signed-in user's email verification state (no extra persistence).
pub async fn client_todos(
    pool: &PgPool,
    customer_id: Uuid,
    user_id: Uuid,
) -> AppResult<Vec<ClientTodo>> {
    let mut todos = Vec::new();
    let verified: bool =
        sqlx::query_scalar("SELECT email_verified_at IS NOT NULL FROM users WHERE id = $1")
            .bind(user_id)
            .fetch_one(pool)
            .await
            .map_err(db_err)?;
    if !verified {
        todos.push(ClientTodo {
            kind: "unverified_email".into(),
            id: Some(user_id),
            title: String::new(),
            href: "/verify-email".into(),
        });
    let invoices: Vec<(Uuid, Option<String>)> = sqlx::query_as(
        "SELECT id, number FROM invoices
         WHERE customer_id = $1 AND status = 'unpaid'
         ORDER BY due_at NULLS LAST, created_at, id LIMIT $2",
    .bind(CLIENT_TODO_LIMIT)
    for (id, number) in invoices {
        todos.push(ClientTodo {
            kind: "unpaid_invoice".into(),
            id: Some(id),
            title: number.unwrap_or_else(|| id.to_string()),
            href: format!("/invoices/{id}"),
        });
    let domains: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT id, name FROM domains
         WHERE customer_id = $1 AND status IN ('pending','transferring')
         ORDER BY created_at, id LIMIT $2",
    .bind(CLIENT_TODO_LIMIT)
    for (id, name) in domains {
        todos.push(ClientTodo {
            kind: "pending_domain".into(),
            id: Some(id),
            title: name,
            href: format!("/domains/{id}"),
        });
    let tickets: Vec<(Uuid, i64, String)> = sqlx::query_as(
        "SELECT id, number, subject FROM tickets
         WHERE customer_id = $1 AND status = 'answered' AND merged_into IS NULL
         ORDER BY last_reply_at DESC, id LIMIT $2",
    .bind(CLIENT_TODO_LIMIT)
    for (id, number, subject) in tickets {
        todos.push(ClientTodo {
            kind: "ticket_reply".into(),
            id: Some(id),
            title: format!("#{number} {subject}"),
            href: format!("/tickets/{id}"),
        });
    Ok(todos)
    let (active_services, pending_orders, failed_jobs): (i64, i64, i64) = sqlx::query_as(
                (SELECT count(*) FROM jobs WHERE status IN ('failed','dead'))",
const TODO_KINDS: &[&str] = &[
    "unpaid_invoice",
    "pending_domain",
    "unverified_email",
    "ticket_reply",
];
/// the signed-in user's email verification state, excluding persisted dismissals.
    let dismissed: Vec<(String, Uuid)> = sqlx::query_as(
        "SELECT kind, ref_id FROM client_todo_dismissals WHERE user_id = $1",
    .bind(user_id)
    let skip: std::collections::HashSet<(String, Uuid)> = dismissed.into_iter().collect();
    let muted = |kind: &str, id: Uuid| skip.contains(&(kind.to_string(), id));
    if !verified && !muted("unverified_email", user_id) {
        if muted("unpaid_invoice", id) {
            continue;
        if muted("pending_domain", id) {
            continue;
        if muted("ticket_reply", id) {
            continue;
/// Persist a per-user dismissal for one checklist item after verifying ownership.
pub async fn dismiss_client_todo(
    kind: &str,
    ref_id: Uuid,
) -> AppResult<()> {
    if !TODO_KINDS.contains(&kind) {
        return Err(pelty_core::AppError::Validation("error.invalid_todo_kind"));
    let owned: bool = match kind {
        "unverified_email" => Ok(ref_id == user_id),
        "unpaid_invoice" => {
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM invoices WHERE id = $1 AND customer_id = $2)")
                .bind(ref_id)
                .bind(customer_id)
                .fetch_one(pool)
                .await
                .map_err(db_err)
        "pending_domain" => {
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM domains WHERE id = $1 AND customer_id = $2)")
                .bind(ref_id)
                .bind(customer_id)
                .fetch_one(pool)
                .await
                .map_err(db_err)
        "ticket_reply" => {
            sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM tickets WHERE id = $1 AND customer_id = $2 AND merged_into IS NULL)",
            )
            .bind(ref_id)
            .bind(customer_id)
            .map_err(db_err)
        _ => Ok(false),
    }?;
    if !owned {
        return Err(pelty_core::AppError::NotFound);
    sqlx::query(
        "INSERT INTO client_todo_dismissals (user_id, kind, ref_id)
         VALUES ($1, $2, $3)
         ON CONFLICT (user_id, kind, ref_id) DO NOTHING",
    .bind(user_id)
    .bind(kind)
    .bind(ref_id)
    .execute(pool)
    Ok(())
