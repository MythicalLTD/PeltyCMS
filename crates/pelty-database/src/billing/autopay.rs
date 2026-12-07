//! Saved payment methods and auto-charge of due invoices. Attempts are unique
//! per (invoice, attempt index), so a run is idempotent and two workers can
//! never charge the same attempt twice.
//!
//! Settings mirror WHMCS Automation → Payment Capture: process days before
//! due, attempt-only-once, weekly retries, and the CC expiry notice day.
use crate::{db_err, settings};
use pelty_core::{AppError, AppResult};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;

pub const KEY: &str = "billing.autopay";

/// Serde placeholder when a WHMCS capture field was absent from stored JSON.
fn missing_i32() -> i32 {
    -1
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(default, deny_unknown_fields)]
pub struct AutopaySettings {
    pub enabled: bool,
    /// Offsets from the due date for each attempt (negative = before due).
    /// Derived from the WHMCS capture fields, or kept as a custom schedule
    /// when weekly retries are off and attempt-only-once is false.
    pub retry_days: Vec<i32>,
    /// WHMCS "Process Days Before Due" (0 = charge on the due date).
    #[serde(default = "missing_i32")]
    pub process_days_before_due: i32,
    /// WHMCS "Attempt Only Once".
    #[serde(default)]
    pub attempt_only_once: bool,
    /// WHMCS "Retry Every Week For" (weeks of weekly retries after the first
    /// attempt; 0 = custom / daily-style `retry_days` schedule).
    #[serde(default = "missing_i32")]
    pub retry_every_week_for: i32,
    /// WHMCS "CC Expiry Notices Date": day of month to mail expiry notices
    /// (1..=28). 0 = any scheduler day (current behaviour).
    #[serde(default = "missing_i32")]
    pub cc_expiry_notice_day: i32,
    /// Maximum invoices attempted per daily run (1..=500).
    #[serde(default = "default_max_per_run")]
    pub max_per_run: i32,
    /// Drop `processing` attempts older than this many minutes so a crashed
    /// worker does not block retries indefinitely.
    #[serde(default = "default_processing_timeout")]
    pub processing_timeout_minutes: i32,
}

fn default_max_per_run() -> i32 {
    500
}

fn default_processing_timeout() -> i32 {
    30
}

impl Default for AutopaySettings {
    fn default() -> Self {
        Self {
            enabled: true,
            retry_days: vec![0, 3, 7],
            process_days_before_due: 0,
            attempt_only_once: false,
            retry_every_week_for: 0,
            cc_expiry_notice_day: 0,
            max_per_run: default_max_per_run(),
            processing_timeout_minutes: default_processing_timeout(),
        }
    }
}

impl AutopaySettings {
    /// Whether the configured schedule is the WHMCS weekly capture pattern.
    fn weekly_len(days: &[i32]) -> Option<i32> {
        if days.len() < 2 {
            return None;
        }
        let first = *days.first()?;
        for (i, d) in days.iter().enumerate() {
            let step = i32::try_from(i).ok()?;
            if *d != first + 7 * step {
                return None;
            }
        }
        i32::try_from(days.len() - 1).ok()
    }

    /// Fill WHMCS capture fields from a legacy `retry_days` list (or rebuild).
    pub fn hydrate(mut self) -> Self {
        let missing_days = self.process_days_before_due < 0 && self.retry_every_week_for < 0;
        let missing_cc = self.cc_expiry_notice_day < 0;

        if missing_days {
            let mut days = self.retry_days.clone();
            days.sort_unstable();
            days.dedup();
            let first = days.first().copied().unwrap_or(0);
            self.process_days_before_due = if first < 0 { -first } else { 0 };
            // Only treat as WHMCS "attempt only once" when the sole offset is the
            // first capture day (due − process_days_before_due). A lone custom
            // day like `3` or an invalid `400` stays a custom schedule.
            self.attempt_only_once = days.len() == 1 && days[0] == -self.process_days_before_due;
            self.retry_every_week_for = Self::weekly_len(&days).unwrap_or(0);
            self.retry_days = days;
        } else {
            self.process_days_before_due = self.process_days_before_due.max(0);
            self.retry_every_week_for = self.retry_every_week_for.max(0);
            self.retry_days = self.build_schedule();
        }
        if missing_cc {
            self.cc_expiry_notice_day = 0;
        } else {
            self.cc_expiry_notice_day = self.cc_expiry_notice_day.max(0);
        }
        self
    }

    /// Build attempt offsets from WHMCS capture fields (or keep a custom list).
    pub fn build_schedule(&self) -> Vec<i32> {
        let first = -self.process_days_before_due.max(0);
        if self.attempt_only_once {
            return vec![first];
        }
        let weeks = self.retry_every_week_for.max(0);
        if weeks > 0 {
            return (0..=weeks).map(|w| first + 7 * w).collect();
        }
        let mut days = self.retry_days.clone();
        days.sort_unstable();
        days.dedup();
        if days.is_empty() {
            // WHMCS "Retry Every Week For = 0": daily until paid, capped.
            return (0..=14).map(|d| first + d).collect();
        }
        days
    }

    /// Attempt offsets the worker should honour (after hydrate).
    pub fn schedule(&self) -> Vec<i32> {
        let days = self.build_schedule();
        if days.is_empty() {
            vec![0]
        } else {
            days
        }
    }

    pub fn normalized(mut self) -> Result<Self, &'static str> {
        let legacy = self.process_days_before_due < 0 && self.retry_every_week_for < 0;
        self = self.hydrate();
        if !(0..=30).contains(&self.process_days_before_due)
            || !(0..=12).contains(&self.retry_every_week_for)
            || !(0..=28).contains(&self.cc_expiry_notice_day)
            || !(1..=500).contains(&self.max_per_run)
            || !(5..=240).contains(&self.processing_timeout_minutes)
        {
            return Err("error.invalid_days");
        }
        if !legacy {
            self.retry_days = self.build_schedule();
        }
        if self.retry_days.is_empty()
            || self.retry_days.len() > 31
            || !self.retry_days.iter().all(|d| (-30..=90).contains(d))
        {
            return Err("error.invalid_days");
        }
        Ok(self)
    }
}

pub async fn get_settings(pool: &PgPool) -> AppResult<AutopaySettings> {
    Ok(settings::get(pool, KEY)
        .await?
        .and_then(|v| serde_json::from_value::<AutopaySettings>(v).ok())
        .unwrap_or_default()
        .hydrate())
}

pub async fn put_settings(pool: &PgPool, s: &AutopaySettings) -> AppResult<()> {
    settings::set(
        pool,
        KEY,
        serde_json::to_value(s).map_err(|e| AppError::Internal(e.to_string()))?,
    )
    .await
}

/// Index of the attempt due `today`, given how many were already made.
pub fn due_attempt(due: Date, retry_days: &[i32], made: usize, today: Date) -> Option<usize> {
    let d = *retry_days.get(made)?;
    (today >= due + Duration::days(d.into())).then_some(made)
}

/// Date of the attempt after `attempt`, if any.
pub fn next_retry(due: Date, retry_days: &[i32], attempt: usize) -> Option<Date> {
    retry_days
        .get(attempt + 1)
        .map(|d| due + Duration::days((*d).into()))
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PaymentMethod {
    pub id: Uuid,
    pub customer_id: Uuid,
    pub gateway: String,
    #[serde(skip)]
    pub token: String,
    pub brand: String,
    pub last4: String,
    pub exp_month: i16,
    pub exp_year: i16,
    pub is_default: bool,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String)]
    pub created_at: OffsetDateTime,
}

const PM: &str =
    "id, customer_id, gateway, token, brand, last4, exp_month, exp_year, is_default, created_at";

pub async fn methods(pool: &PgPool, customer: Uuid) -> AppResult<Vec<PaymentMethod>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("SELECT {PM} FROM payment_methods WHERE customer_id = $1 AND deleted_at IS NULL ORDER BY is_default DESC, created_at")))
        .bind(customer)
        .fetch_all(pool)
        .await
        .map_err(db_err)
}

pub struct NewMethod<'a> {
    pub gateway: &'a str,
    pub token: &'a str,
    pub brand: &'a str,
    pub last4: &'a str,
    pub exp_month: i16,
    pub exp_year: i16,
}

/// Store a method; the first one becomes the default.
pub async fn add_method(
    pool: &PgPool,
    customer: Uuid,
    m: &NewMethod<'_>,
) -> AppResult<PaymentMethod> {
    let mut tx = pool.begin().await.map_err(db_err)?;
    sqlx::query("SELECT id FROM customers WHERE id = $1 FOR UPDATE")
        .bind(customer)
        .fetch_one(&mut *tx)
        .await
        .map_err(db_err)?;
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM payment_methods WHERE customer_id = $1 AND deleted_at IS NULL",
    )
    .bind(customer)
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;
    if n >= 10 {
        return Err(AppError::Conflict("error.too_many_payment_methods"));
    }
    let r: PaymentMethod = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "INSERT INTO payment_methods (id, customer_id, gateway, token, brand, last4, exp_month, exp_year, is_default)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9) RETURNING {PM}"
    )))
    .bind(Uuid::new_v4())
    .bind(customer)
    .bind(m.gateway)
    .bind(m.token)
    .bind(m.brand)
    .bind(m.last4)
    .bind(m.exp_month)
    .bind(m.exp_year)
    .bind(n == 0)
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;
    Ok(r)
}

pub async fn set_default(pool: &PgPool, customer: Uuid, id: Uuid) -> AppResult<()> {
    let mut tx = pool.begin().await.map_err(db_err)?;
    sqlx::query("SELECT id FROM customers WHERE id = $1 FOR UPDATE")
        .bind(customer)
        .fetch_one(&mut *tx)
        .await
        .map_err(db_err)?;
    let ok: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM payment_methods WHERE id = $1 AND customer_id = $2 AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(customer)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db_err)?;
    ok.ok_or(AppError::NotFound)?;
    sqlx::query(
        "UPDATE payment_methods SET is_default = false WHERE customer_id = $1 AND is_default",
    )
    .bind(customer)
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;
    sqlx::query("UPDATE payment_methods SET is_default = true WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    tx.commit().await.map_err(db_err)
}

/// Soft-delete; promotes the oldest remaining method to default.
pub async fn remove(pool: &PgPool, customer: Uuid, id: Uuid) -> AppResult<()> {
    let mut tx = pool.begin().await.map_err(db_err)?;
    sqlx::query("SELECT id FROM customers WHERE id = $1 FOR UPDATE")
        .bind(customer)
        .fetch_one(&mut *tx)
        .await
        .map_err(db_err)?;
    let n = sqlx::query("UPDATE payment_methods SET deleted_at = now(), is_default = false WHERE id = $1 AND customer_id = $2 AND deleted_at IS NULL")
        .bind(id)
        .bind(customer)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?
        .rows_affected();
    if n == 0 {
        return Err(AppError::NotFound);
    }
    sqlx::query(
        "UPDATE payment_methods SET is_default = true WHERE id = (SELECT id FROM payment_methods WHERE customer_id = $1 AND deleted_at IS NULL ORDER BY created_at LIMIT 1)
         AND NOT EXISTS (SELECT 1 FROM payment_methods WHERE customer_id = $1 AND deleted_at IS NULL AND is_default)",
    )
    .bind(customer)
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;
    tx.commit().await.map_err(db_err)
}

pub async fn auto_pay(pool: &PgPool, customer: Uuid) -> AppResult<bool> {
    sqlx::query_scalar("SELECT auto_pay FROM customers WHERE id = $1")
        .bind(customer)
        .fetch_optional(pool)
        .await
        .map_err(db_err)?
        .ok_or(AppError::NotFound)
}

/// Enabling requires a saved default method.
pub async fn set_auto_pay(pool: &PgPool, customer: Uuid, on: bool) -> AppResult<()> {
    let n = sqlx::query(
        "UPDATE customers SET auto_pay = $2 WHERE id = $1
           AND (NOT $2 OR EXISTS (SELECT 1 FROM payment_methods WHERE customer_id = $1 AND is_default AND deleted_at IS NULL))",
    )
    .bind(customer)
    .bind(on)
    .execute(pool)
    .await
    .map_err(db_err)?
    .rows_affected();
    if n == 0 {
        return Err(AppError::Conflict("error.no_payment_method"));
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Attempt {
    pub id: Uuid,
    pub invoice_id: Uuid,
    pub customer_id: Uuid,
    pub payment_method_id: Option<Uuid>,
    pub payment_id: Option<Uuid>,
    pub attempt: i32,
    pub status: String,
    pub error: Option<String>,
    #[schema(value_type = Option<String>)]
    pub next_retry: Option<Date>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String)]
    pub created_at: OffsetDateTime,
}

const AT: &str = "id, invoice_id, customer_id, payment_method_id, payment_id, attempt, status, error, next_retry, created_at";

pub async fn attempts(pool: &PgPool, customer: Uuid, limit: i64) -> AppResult<Vec<Attempt>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("SELECT {AT} FROM autopay_attempts WHERE customer_id = $1 ORDER BY created_at DESC, attempt DESC LIMIT $2")))
        .bind(customer)
        .bind(limit)
        .fetch_all(pool)
        .await
        .map_err(db_err)
}

/// A claimed charge the caller must now perform.
#[derive(Debug, Clone)]
pub struct Claim {
    pub attempt_id: Uuid,
    pub attempt: usize,
    pub invoice_id: Uuid,
    pub customer_id: Uuid,
    pub number: String,
    pub balance: Decimal,
    pub currency: String,
    pub due: Date,
    pub method: PaymentMethod,
    pub next_retry: Option<Date>,
}

type DueRow = (Uuid, Uuid, String, Decimal, String, Date, i64);

/// Claim every attempt due on `today` (idempotent).
pub async fn claim_due(pool: &PgPool, cfg: &AutopaySettings, today: Date) -> AppResult<Vec<Claim>> {
    if !cfg.enabled {
        return Ok(vec![]);
    }
    let schedule = cfg.schedule();
    let first = schedule.first().copied().unwrap_or(0);
    // Include invoices whose first capture day has arrived (may be before due).
    let due_ceiling = today - Duration::days(first.into());
    let limit = i64::from(cfg.max_per_run.max(1));
    let rows: Vec<DueRow> = sqlx::query_as(
        "SELECT i.id, i.customer_id, COALESCE(i.number, 'PF-' || upper(left(i.id::text, 8))), i.total - i.amount_paid, i.currency::text, i.due_at::date,
                (SELECT count(*) FROM autopay_attempts a WHERE a.invoice_id = i.id)
         FROM invoices i JOIN customers c ON c.id = i.customer_id
         WHERE c.auto_pay AND i.kind IN ('invoice', 'debit_note') AND i.status = 'unpaid' AND i.finalized_at IS NOT NULL
           AND i.due_at IS NOT NULL AND i.due_at::date <= $1 AND i.total > i.amount_paid
           AND NOT EXISTS (SELECT 1 FROM autopay_attempts a WHERE a.invoice_id = i.id AND a.status IN ('processing','pending','succeeded'))
           AND EXISTS (
                SELECT 1 FROM payment_methods pm
                WHERE pm.customer_id = c.id AND pm.deleted_at IS NULL
                  AND (pm.exp_year > EXTRACT(YEAR FROM CURRENT_DATE)::int
                       OR (pm.exp_year = EXTRACT(YEAR FROM CURRENT_DATE)::int
                           AND pm.exp_month >= EXTRACT(MONTH FROM CURRENT_DATE)::int))
           )
         ORDER BY i.due_at, i.id LIMIT $2",
    )
    .bind(due_ceiling)
    .bind(limit)
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    let mut out = vec![];
    for (invoice_id, customer_id, number, balance, currency, due, made) in rows {
        let made = usize::try_from(made).unwrap_or(usize::MAX);
        let Some(attempt) = due_attempt(due, &schedule, made, today) else {
            continue;
        };
        let Some(method) = sqlx::query_as::<_, PaymentMethod>(sqlx::AssertSqlSafe(format!(
            "SELECT {PM} FROM payment_methods WHERE customer_id = $1 AND deleted_at IS NULL
             AND (exp_year > EXTRACT(YEAR FROM CURRENT_DATE)::int
                  OR (exp_year = EXTRACT(YEAR FROM CURRENT_DATE)::int
                      AND exp_month >= EXTRACT(MONTH FROM CURRENT_DATE)::int))
             ORDER BY is_default DESC, created_at LIMIT 1"
        )))
        .bind(customer_id)
        .fetch_optional(pool)
        .await
        .map_err(db_err)?
        else {
            continue;
        };
        let next = next_retry(due, &schedule, attempt);
        let id: Option<Uuid> = sqlx::query_scalar(
            "INSERT INTO autopay_attempts (id, invoice_id, customer_id, payment_method_id, attempt, status, next_retry)
             VALUES ($1,$2,$3,$4,$5,'processing',$6) ON CONFLICT (invoice_id, attempt) DO NOTHING RETURNING id",
        )
        .bind(Uuid::new_v4())
        .bind(invoice_id)
        .bind(customer_id)
        .bind(method.id)
        .bind(i32::try_from(attempt).unwrap_or(i32::MAX))
        .bind(next)
        .fetch_optional(pool)
        .await
        .map_err(db_err)?;
        if let Some(attempt_id) = id {
            out.push(Claim {
                attempt_id,
                attempt,
                invoice_id,
                customer_id,
                number,
                balance,
                currency,
                due,
                method,
                next_retry: next,
            });
        }
    }
    Ok(out)
}

pub async fn finish(
    pool: &PgPool,
    attempt_id: Uuid,
    status: &str,
    payment_id: Option<Uuid>,
    error: Option<&str>,
) -> AppResult<()> {
    sqlx::query("UPDATE autopay_attempts SET status = $2, payment_id = COALESCE($3, payment_id), error = $4, updated_at = now() WHERE id = $1")
        .bind(attempt_id)
        .bind(status)
        .bind(payment_id)
        .bind(error)
        .execute(pool)
        .await
        .map_err(db_err)?;
    if status != "processing" {
        sqlx::query(
            "UPDATE invoices SET last_capture_attempt_at = now()
             WHERE id = (SELECT invoice_id FROM autopay_attempts WHERE id = $1)",
        )
        .bind(attempt_id)
        .execute(pool)
        .await
        .map_err(db_err)?;
    }
    Ok(())
}

/// Remove stale `processing` rows (and fail any linked pending payments) so the
/// next run can claim the same attempt slot after a worker crash.
pub async fn reclaim_stuck(pool: &PgPool, timeout_mins: i32) -> AppResult<u64> {
    let mins = timeout_mins.max(5);
    let stuck: Vec<(Uuid, Option<Uuid>)> = sqlx::query_as(
        "SELECT id, payment_id FROM autopay_attempts
         WHERE status = 'processing' AND updated_at < now() - make_interval(mins => $1)",
    )
    .bind(mins)
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    if stuck.is_empty() {
        return Ok(0);
    }
    let mut tx = pool.begin().await.map_err(db_err)?;
    let mut n = 0u64;
    for (attempt_id, payment_id) in stuck {
        if let Some(pid) = payment_id {
            sqlx::query(
                "UPDATE payments SET status = 'failed', updated_at = now() WHERE id = $1 AND applied_at IS NULL",
            )
            .bind(pid)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
        }
        let r = sqlx::query("DELETE FROM autopay_attempts WHERE id = $1")
            .bind(attempt_id)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
        n += r.rows_affected();
    }
    tx.commit().await.map_err(db_err)?;
    Ok(n)
}

pub async fn fail_payment(pool: &PgPool, payment_id: Uuid) -> AppResult<()> {
    sqlx::query("UPDATE payments SET status = 'failed', updated_at = now() WHERE id = $1 AND applied_at IS NULL")
        .bind(payment_id)
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    #[test]
    fn schedule() {
        let r = [0, 3, 7];
        let due = date!(2026 - 10 - 01);
        assert_eq!(due_attempt(due, &r, 0, date!(2026 - 09 - 30)), None);
        assert_eq!(due_attempt(due, &r, 0, due), Some(0));
        assert_eq!(due_attempt(due, &r, 1, date!(2026 - 10 - 03)), None);
        assert_eq!(due_attempt(due, &r, 1, date!(2026 - 10 - 04)), Some(1));
        assert_eq!(due_attempt(due, &r, 3, date!(2026 - 12 - 01)), None);
        assert_eq!(next_retry(due, &r, 0), Some(date!(2026 - 10 - 04)));
        assert_eq!(next_retry(due, &r, 2), None);
        let before = [-2, 5, 12];
        assert_eq!(due_attempt(due, &before, 0, date!(2026 - 09 - 29)), Some(0));
        assert_eq!(due_attempt(due, &before, 0, date!(2026 - 09 - 28)), None);
        assert!(
            AutopaySettings {
                enabled: true,
                retry_days: vec![],
                process_days_before_due: 0,
                attempt_only_once: false,
                retry_every_week_for: 0,
                cc_expiry_notice_day: 0,
            }
            .normalized()
            .unwrap()
            .retry_days
            .len()
                > 1
        );
        assert_eq!(
            AutopaySettings {
                enabled: true,
                retry_days: vec![5, 0, 5],
                process_days_before_due: 0,
                attempt_only_once: false,
                retry_every_week_for: 0,
                cc_expiry_notice_day: 0,
            }
            .normalized()
            .unwrap()
            .retry_days,
            vec![0, 5]
        );
    }

    #[test]
    fn legacy_json_hydrates_capture_fields() {
        let s = serde_json::from_value::<AutopaySettings>(serde_json::json!({
            "enabled": true,
            "retry_days": [0, 3, 7]
        }))
        .unwrap()
        .hydrate();
        assert_eq!(
            (
                s.process_days_before_due,
                s.attempt_only_once,
                s.retry_every_week_for,
                s.cc_expiry_notice_day,
                s.retry_days
            ),
            (0, false, 0, 0, vec![0, 3, 7])
        );
        let weekly = serde_json::from_value::<AutopaySettings>(serde_json::json!({
            "enabled": true,
            "retry_days": [-1, 6, 13]
        }))
        .unwrap()
        .hydrate();
        assert_eq!(
            (
                weekly.process_days_before_due,
                weekly.attempt_only_once,
                weekly.retry_every_week_for,
                weekly.retry_days
            ),
            (1, false, 2, vec![-1, 6, 13])
        );
    }

    #[test]
    fn whmcs_capture_rebuilds_schedule() {
        let once = AutopaySettings {
            process_days_before_due: 2,
            attempt_only_once: true,
            retry_every_week_for: 5,
            retry_days: vec![],
            ..Default::default()
        }
        .normalized()
        .unwrap();
        assert_eq!(once.retry_days, vec![-2]);
        let weekly = AutopaySettings {
            process_days_before_due: 1,
            attempt_only_once: false,
            retry_every_week_for: 2,
            retry_days: vec![],
            ..Default::default()
        }
        .normalized()
        .unwrap();
        assert_eq!(weekly.retry_days, vec![-1, 6, 13]);
        assert!(AutopaySettings {
            process_days_before_due: 40,
            ..Default::default()
        }
        .normalized()
        .is_err());
        assert!(AutopaySettings {
            cc_expiry_notice_day: 31,
            ..Default::default()
        }
        .normalized()
        .is_err());
        assert!(AutopaySettings {
            max_per_run: 0,
            ..Default::default()
        }
        .normalized()
        .is_err());
    }
}
