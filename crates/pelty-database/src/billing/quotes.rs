//! Quotes / proposals: draft → sent → accepted (becomes a finalized invoice)
//! or declined. Line math reuses the invoice rounding rules.
use crate::db_err;
use crate::invoices::{self, NewItem};
use pelty_billing::math::{self, LineInput};
use pelty_core::{AppError, AppResult};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

#[derive(Debug, Clone, FromRow, Serialize, utoipa::ToSchema)]
pub struct Quote {
    pub id: Uuid,
    pub number: String,
    pub customer_id: Uuid,
    pub customer_email: String,
    pub currency: String,
    pub subject: String,
    pub notes: String,
    pub status: String,
    #[schema(value_type = String)]
    pub valid_until: Date,
    pub invoice_id: Option<Uuid>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String)]
    pub created_at: OffsetDateTime,
    #[serde(default)]
    #[sqlx(skip)]
    #[schema(value_type = String)]
    pub subtotal: Decimal,
    #[serde(default)]
    #[sqlx(skip)]
    #[schema(value_type = String)]
    pub tax_total: Decimal,
    #[serde(default)]
    #[sqlx(skip)]
    #[schema(value_type = String)]
    pub total: Decimal,
    #[serde(default)]
    #[sqlx(skip)]
    pub items: Vec<QuoteItem>,
}

#[derive(Debug, Clone, FromRow, Serialize, Deserialize, utoipa::ToSchema)]
pub struct QuoteItem {
    pub description: String,
    #[schema(value_type = String)]
    pub quantity: Decimal,
    #[schema(value_type = String)]
    pub unit_price: Decimal,
    #[serde(default)]
    #[schema(value_type = String)]
    pub tax_rate: Decimal,
    #[serde(default, skip_deserializing)]
    #[sqlx(default)]
    #[schema(value_type = String)]
    pub amount: Decimal,
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct QuoteInput {
    pub customer_id: Uuid,
    pub currency: String,
    pub subject: String,
    #[serde(default)]
    pub notes: String,
    #[schema(value_type = String)]
    pub valid_until: Date,
    pub items: Vec<QuoteItem>,
}

const COLS: &str = "q.id, q.number, q.customer_id, c.email::text AS customer_email, q.currency::text AS currency, q.subject, q.notes,
    q.status, q.valid_until, q.invoice_id, q.created_at";

async fn exponent(pool: &PgPool, currency: &str) -> AppResult<u32> {
    let e: Option<i16> =
        sqlx::query_scalar("SELECT exponent FROM currencies WHERE code = $1 AND enabled")
            .bind(currency)
            .fetch_optional(pool)
            .await
            .map_err(db_err)?;
    e.map(|e| e.max(0) as u32)
        .ok_or(AppError::Validation("error.invalid_currency"))
}

async fn hydrate(pool: &PgPool, mut q: Quote) -> AppResult<Quote> {
    let exp = exponent(pool, &q.currency).await?;
    let mut items: Vec<QuoteItem> = sqlx::query_as(
        "SELECT description, quantity, unit_price, tax_rate FROM quote_items WHERE quote_id = $1 ORDER BY sort_order",
    )
    .bind(q.id)
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    let (mut sub, mut tax) = (Decimal::ZERO, Decimal::ZERO);
    for it in &mut items {
        let l = math::line(
            &LineInput {
                quantity: it.quantity,
                unit_price: it.unit_price,
                tax_rate: it.tax_rate,
            },
            exp,
        )
        .map_err(|_| AppError::Validation("error.invalid_amount"))?;
        it.amount = l.amount;
        sub += l.amount;
        tax += l.tax_amount;
    }
    q.subtotal = sub;
    q.tax_total = tax;
    q.total = sub + tax;
    q.items = items;
    Ok(q)
}

pub async fn get(pool: &PgPool, id: Uuid, customer: Option<Uuid>) -> AppResult<Option<Quote>> {
    let q: Option<Quote> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS} FROM quotes q JOIN customers c ON c.id = q.customer_id
          WHERE q.id = $1 AND ($2::uuid IS NULL OR (q.customer_id = $2 AND q.status <> 'draft'))"
    )))
    .bind(id)
    .bind(customer)
    .fetch_optional(pool)
    .await
    .map_err(db_err)?;
    match q {
        Some(q) => Ok(Some(hydrate(pool, q).await?)),
        None => Ok(None),
    }
}

pub async fn list(
    pool: &PgPool,
    customer: Option<Uuid>,
    limit: i64,
    offset: i64,
) -> AppResult<(Vec<Quote>, i64)> {
    let filter = "($1::uuid IS NULL OR (q.customer_id = $1 AND q.status <> 'draft'))";
    let rows: Vec<Quote> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS} FROM quotes q JOIN customers c ON c.id = q.customer_id WHERE {filter}
          ORDER BY q.created_at DESC LIMIT $2 OFFSET $3"
    )))
    .bind(customer)
    .bind(limit)
    .bind(offset)
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT count(*) FROM quotes q WHERE {filter}"
    )))
    .bind(customer)
    .fetch_one(pool)
    .await
    .map_err(db_err)?;
    let mut out = Vec::with_capacity(rows.len());
    for q in rows {
        out.push(hydrate(pool, q).await?);
    }
    Ok((out, total))
}

fn validate(b: &QuoteInput, exp: u32) -> AppResult<()> {
    if b.subject.trim().is_empty() || b.subject.len() > 200 || b.notes.len() > 10_000 {
        return Err(AppError::Validation("error.validation"));
    }
    if b.items.is_empty() || b.items.len() > 100 {
        return Err(AppError::Validation("error.quote.items"));
    }
    for it in &b.items {
        if it.description.trim().is_empty() || it.description.len() > 500 {
            return Err(AppError::Validation("error.validation"));
        }
        if it.unit_price.normalize().scale() > exp.max(4) {
            return Err(AppError::Validation("error.invalid_amount"));
        }
        math::line(
            &LineInput {
                quantity: it.quantity,
                unit_price: it.unit_price,
                tax_rate: it.tax_rate,
            },
            exp,
        )
        .map_err(|_| AppError::Validation("error.invalid_amount"))?;
    }
    Ok(())
}

/// Create (id = None) or replace a draft quote.
pub async fn save(pool: &PgPool, id: Option<Uuid>, b: &QuoteInput) -> AppResult<Uuid> {
    let currency = b.currency.to_uppercase();
    let exp = exponent(pool, &currency).await?;
    validate(b, exp)?;
    let mut tx = pool.begin().await.map_err(db_err)?;
    let id = match id {
        None => {
            let id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO quotes (id, number, customer_id, currency, subject, notes, valid_until)
                 VALUES ($1, 'Q-' || lpad(nextval('quote_number_seq')::text, 6, '0'), $2, $3, $4, $5, $6)",
            )
            .bind(id)
            .bind(b.customer_id)
            .bind(&currency)
            .bind(b.subject.trim())
            .bind(&b.notes)
            .bind(b.valid_until)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
            id
        }
        Some(id) => {
            let r = sqlx::query(
                "UPDATE quotes SET customer_id = $2, currency = $3, subject = $4, notes = $5, valid_until = $6
                  WHERE id = $1 AND status = 'draft'",
            )
            .bind(id)
            .bind(b.customer_id)
            .bind(&currency)
            .bind(b.subject.trim())
            .bind(&b.notes)
            .bind(b.valid_until)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
            if r.rows_affected() == 0 {
                return Err(AppError::Conflict("error.quote.not_draft"));
            }
            sqlx::query("DELETE FROM quote_items WHERE quote_id = $1")
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(db_err)?;
            id
        }
    };
    for (i, it) in b.items.iter().enumerate() {
        sqlx::query(
            "INSERT INTO quote_items (id, quote_id, description, quantity, unit_price, tax_rate, sort_order) VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(Uuid::new_v4())
        .bind(id)
        .bind(it.description.trim())
        .bind(it.quantity)
        .bind(it.unit_price)
        .bind(it.tax_rate)
        .bind(i as i32)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    }
    tx.commit().await.map_err(db_err)?;
    Ok(id)
}

pub async fn send(pool: &PgPool, id: Uuid) -> AppResult<()> {
    let r = sqlx::query(
        "UPDATE quotes SET status = 'sent', sent_at = now() WHERE id = $1 AND status = 'draft'",
    )
    .bind(id)
    .execute(pool)
    .await
    .map_err(db_err)?;
    if r.rows_affected() == 0 {
        return Err(AppError::Conflict("error.quote.not_draft"));
    }
    Ok(())
}

pub async fn delete(pool: &PgPool, id: Uuid) -> AppResult<()> {
    let r = sqlx::query("DELETE FROM quotes WHERE id = $1 AND status = 'draft'")
        .bind(id)
        .execute(pool)
        .await
        .map_err(db_err)?;
    if r.rows_affected() == 0 {
        return Err(AppError::Conflict("error.quote.not_draft"));
    }
    Ok(())
}

/// Customer decision. Accept creates a finalized invoice inside the same
/// transaction; the quote row lock makes double-accept impossible.
pub async fn decide(
    pool: &PgPool,
    id: Uuid,
    customer: Uuid,
    accept: bool,
) -> AppResult<Option<Uuid>> {
    let mut tx = pool.begin().await.map_err(db_err)?;
    let row: Option<(String, String, Date)> = sqlx::query_as(
        "SELECT status, currency::text, valid_until FROM quotes WHERE id = $1 AND customer_id = $2 FOR UPDATE",
    )
    .bind(id)
    .bind(customer)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db_err)?;
    let (status, currency, valid_until) = row.ok_or(AppError::NotFound)?;
    if status != "sent" {
        return Err(if status == "draft" {
            AppError::NotFound
        } else {
            AppError::Conflict("error.quote.decided")
        });
    }
    if !accept {
        sqlx::query("UPDATE quotes SET status = 'declined', decided_at = now() WHERE id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
        tx.commit().await.map_err(db_err)?;
        return Ok(None);
    }
    if valid_until < OffsetDateTime::now_utc().date() {
        return Err(AppError::Conflict("error.quote.expired"));
    }
    let items: Vec<QuoteItem> = sqlx::query_as(
        "SELECT description, quantity, unit_price, tax_rate FROM quote_items WHERE quote_id = $1 ORDER BY sort_order",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await
    .map_err(db_err)?;
    let inv = invoices::create_draft(&mut tx, customer, &currency, None).await?;
    let lines: Vec<NewItem> = items
        .into_iter()
        .map(|i| NewItem {
            description: i.description,
            quantity: i.quantity,
            unit_price: i.unit_price,
            tax_rate: i.tax_rate,
            service_id: None,
            period: None,
            auto_tax: false,
        })
        .collect();
    invoices::add_items(&mut tx, inv, &currency, &lines).await?;
    invoices::finalize(&mut tx, inv, 7).await?;
    sqlx::query(
        "UPDATE quotes SET status = 'accepted', decided_at = now(), invoice_id = $2 WHERE id = $1",
    )
    .bind(id)
    .bind(inv)
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;
    Ok(Some(inv))
}

pub const EXPIRY_KEY: &str = "billing.quote_expiry_reminders";

/// Serde placeholder when a notice field was absent from stored/legacy JSON.
fn missing_notice() -> i32 {
    -1
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ExpiryReminderSettings {
    pub enabled: bool,
    /// Derived list of days-before-expiry thresholds (from first/second/third, or legacy PUT).
    pub days_before: Vec<i32>,
    /// WHMCS-style first notice: days before `valid_until` (0 = off).
    #[serde(default = "missing_notice")]
    pub first_notice_days: i32,
    /// Second notice: days before expiry (0 = off).
    #[serde(default = "missing_notice")]
    pub second_notice_days: i32,
    /// Third notice: days before expiry (0 = off).
    #[serde(default = "missing_notice")]
    pub third_notice_days: i32,
}

impl Default for ExpiryReminderSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            days_before: vec![1, 3, 7],
            first_notice_days: 7,
            second_notice_days: 3,
            third_notice_days: 1,
        }
    }
}

impl ExpiryReminderSettings {
    /// Fill first/second/third from a legacy `days_before` list (or rebuild the list).
    pub fn hydrate(mut self) -> Self {
        let missing = |d: i32| d < 0;
        if missing(self.first_notice_days)
            && missing(self.second_notice_days)
            && missing(self.third_notice_days)
        {
            let mut days = self.days_before.clone();
            days.sort_unstable_by(|a, b| b.cmp(a));
            days.dedup();
            self.first_notice_days = days.first().copied().unwrap_or(0);
            self.second_notice_days = days.get(1).copied().unwrap_or(0);
            self.third_notice_days = days.get(2).copied().unwrap_or(0);
        } else {
            self.first_notice_days = self.first_notice_days.max(0);
            self.second_notice_days = self.second_notice_days.max(0);
            self.third_notice_days = self.third_notice_days.max(0);
            // Later steps that repeat an earlier day are turned off.
            let mut seen = std::collections::HashSet::new();
            for d in [
                &mut self.first_notice_days,
                &mut self.second_notice_days,
                &mut self.third_notice_days,
            ] {
                if *d > 0 && !seen.insert(*d) {
                    *d = 0;
                }
            }
        }
        let mut days: Vec<i32> = [
            self.first_notice_days,
            self.second_notice_days,
            self.third_notice_days,
        ]
        .into_iter()
        .filter(|&d| d > 0)
        .collect();
        days.sort_unstable();
        days.dedup();
        self.days_before = days;
        self
    }

    /// WHMCS notice levels that are enabled: `(notice 1..=3, days before expiry)`.
    pub fn notices(&self) -> Vec<(u8, i32)> {
        [
            (1, self.first_notice_days),
            (2, self.second_notice_days),
            (3, self.third_notice_days),
        ]
        .into_iter()
        .filter(|(_, d)| *d > 0)
        .collect()
    }

    pub fn normalized(self) -> AppResult<Self> {
        let s = self.hydrate();
        if s.days_before.len() > 3
            || s.days_before.iter().any(|d| !(1..=60).contains(d))
            || [
                s.first_notice_days,
                s.second_notice_days,
                s.third_notice_days,
            ]
            .into_iter()
            .any(|d| d < 0 || d > 60)
            || (s.enabled && s.days_before.is_empty())
        {
            return Err(AppError::Validation("error.invalid_reminder_days"));
        }
        Ok(s)
    }
}

pub async fn expiry_settings(pool: &PgPool) -> AppResult<ExpiryReminderSettings> {
    Ok(crate::settings::get(pool, EXPIRY_KEY)
        .await?
        .and_then(|v| serde_json::from_value::<ExpiryReminderSettings>(v).ok())
        .unwrap_or_default()
        .hydrate())
}

pub async fn set_expiry_settings(
    pool: &PgPool,
    s: ExpiryReminderSettings,
) -> AppResult<ExpiryReminderSettings> {
    let s = s.normalized()?;
    crate::settings::set(
        pool,
        EXPIRY_KEY,
        serde_json::to_value(&s).map_err(AppError::internal)?,
    )
    .await?;
    Ok(s)
}

#[derive(Debug, Clone, sqlx::FromRow, Serialize, utoipa::ToSchema)]
pub struct ExpiringSoon {
    pub quote_id: Uuid,
    pub customer_id: Uuid,
    pub number: String,
    pub subject: String,
    pub currency: String,
    #[schema(value_type = String)]
    pub valid_until: Date,
    pub days_left: i32,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct ExpiryReminderPreviewItem {
    pub quote_id: Uuid,
    pub customer_id: Uuid,
    pub customer_email: String,
    pub number: String,
    pub subject: String,
    pub currency: String,
    #[schema(value_type = String)]
    pub valid_until: Date,
    pub days_left: i32,
    pub notice: u8,
    pub threshold_days: i32,
    #[schema(value_type = String)]
    pub run_date: Date,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct ExpiryReminderPreview {
    pub enabled: bool,
    #[schema(value_type = String)]
    pub as_of: Date,
    pub horizon_days: i32,
    pub days_before: Vec<i32>,
    pub items: Vec<ExpiryReminderPreviewItem>,
}

/// Dry-run: sent quotes that would receive an expiry reminder on each day in
/// `[today, today + horizon_days)`. Simulates claim marks so a threshold
/// appears only on the first day it would fire.
pub async fn preview_expiry_reminders(
    pool: &PgPool,
    today: Date,
    horizon_days: i32,
) -> AppResult<ExpiryReminderPreview> {
    let cfg = expiry_settings(pool).await?;
    let horizon = horizon_days.clamp(1, 90);
    let mut out = ExpiryReminderPreview {
        enabled: cfg.enabled,
        as_of: today,
        horizon_days: horizon,
        days_before: cfg.days_before.clone(),
        items: Vec::new(),
    };
    if !cfg.enabled || cfg.days_before.is_empty() {
        return Ok(out);
    }
    let max = *cfg.days_before.iter().max().unwrap_or(&0);
    let end = today + time::Duration::days(i64::from(horizon + max));
    type PreviewRow = (Uuid, Uuid, String, String, String, String, Date);
    let rows: Vec<PreviewRow> = sqlx::query_as(
        "SELECT q.id, q.customer_id, c.email::text, q.number, q.subject, q.currency::text, q.valid_until \
         FROM quotes q JOIN customers c ON c.id = q.customer_id \
         WHERE q.status = 'sent' AND q.valid_until BETWEEN $1 + 1 AND $2 \
         ORDER BY q.valid_until, q.id LIMIT 5000",
    )
    .bind(today)
    .bind(end)
    .fetch_all(pool)
    .await
    .map_err(db_err)?;

    let mut claimed: std::collections::HashSet<(Uuid, i32)> = std::collections::HashSet::new();
    for offset in 0..horizon {
        let run_date = today + time::Duration::days(i64::from(offset));
        for (id, customer_id, email, number, subject, currency, valid_until) in &rows {
            if *valid_until <= run_date {
                continue;
            }
            let days_left = (*valid_until - run_date).whole_days() as i32;
            for (notice, threshold) in cfg.notices() {
                if days_left > threshold {
                    continue;
                }
                if !claimed.insert((*id, threshold)) {
                    continue;
                }
                out.items.push(ExpiryReminderPreviewItem {
                    quote_id: *id,
                    customer_id: *customer_id,
                    customer_email: email.clone(),
                    number: number.clone(),
                    subject: subject.clone(),
                    currency: currency.clone(),
                    valid_until: *valid_until,
                    days_left,
                    notice,
                    threshold_days: threshold,
                    run_date,
                });
            }
        }
    }
    Ok(out)
}

/// Sent quotes whose `valid_until` falls within a configured threshold and
/// whose reminder for that threshold was not sent yet. Marks them (once per
/// quote per run, at each newly crossed threshold) and returns what to mail.
pub async fn run_expiry_reminders(pool: &PgPool, today: Date) -> AppResult<Vec<ExpiringSoon>> {
    let cfg = expiry_settings(pool).await?;
    if !cfg.enabled || cfg.days_before.is_empty() {
        return Ok(vec![]);
    }
    let max = *cfg.days_before.iter().max().unwrap_or(&0);
    let rows: Vec<ExpiringSoon> = sqlx::query_as(
        "SELECT q.id AS quote_id, q.customer_id, q.number, q.subject, q.currency::text AS currency, \
         q.valid_until, (q.valid_until - $1)::int AS days_left \
         FROM quotes q WHERE q.status = 'sent' \
         AND q.valid_until BETWEEN $1 + 1 AND $1 + $2 ORDER BY q.valid_until LIMIT 2000",
    )
    .bind(today)
    .bind(max)
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    let mut out = vec![];
    for r in rows {
        let mut newly = false;
        for d in cfg.days_before.iter().filter(|d| r.days_left <= **d) {
            let n = sqlx::query(
                "INSERT INTO quote_expiry_reminders (quote_id, days) VALUES ($1,$2) ON CONFLICT DO NOTHING",
            )
            .bind(r.quote_id)
            .bind(d)
            .execute(pool)
            .await
            .map_err(db_err)?
            .rows_affected();
            newly |= n > 0;
        }
        if newly {
            out.push(r);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod expiry_reminder_tests {
    use super::*;

    #[test]
    fn expiry_settings_hydrate_and_normalize() {
        let s = ExpiryReminderSettings {
            enabled: true,
            days_before: vec![],
            first_notice_days: 7,
            second_notice_days: 3,
            third_notice_days: 7,
        }
        .normalized()
        .unwrap();
        assert_eq!(s.days_before, vec![3, 7]);
        assert_eq!(s.notices(), vec![(1, 7), (2, 3)]);

        let legacy = ExpiryReminderSettings {
            enabled: true,
            days_before: vec![3, 7, 3],
            first_notice_days: -1,
            second_notice_days: -1,
            third_notice_days: -1,
        }
        .normalized()
        .unwrap();
        assert_eq!(legacy.first_notice_days, 7);
        assert_eq!(legacy.second_notice_days, 3);
        assert_eq!(legacy.days_before, vec![3, 7]);

        assert!(ExpiryReminderSettings {
            enabled: true,
            days_before: vec![],
            first_notice_days: 0,
            second_notice_days: 0,
            third_notice_days: 0,
        }
        .normalized()
        .is_err());
        assert!(ExpiryReminderSettings {
            enabled: false,
            days_before: vec![],
            first_notice_days: 0,
            second_notice_days: 0,
            third_notice_days: 0,
        }
        .normalized()
        .is_ok());
        assert!(ExpiryReminderSettings {
            enabled: true,
            days_before: vec![],
            first_notice_days: 61,
            second_notice_days: 0,
            third_notice_days: 0,
        }
        .normalized()
        .is_err());
    }
}
