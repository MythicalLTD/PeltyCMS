//! Overdue invoice automation: reminders, late fees as debit notes
//! (WHMCS Late Fees parity), optional recurring percentage interest on an
//! interval, suspension of linked services, and unsuspension once paid.
//! Every action is recorded in `overdue_actions` (unique per invoice +
//! action), so a run is idempotent and safe to repeat.
use crate::{
    db_err,
    invoices::{self, NewItem},
    settings,
};
use pelty_billing::math;
use pelty_core::{AppError, AppResult};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use time::Date;
use uuid::Uuid;

pub const KEY: &str = "billing.overdue";
/// Services suspended by this automation carry this reason.
pub const REASON: &str = "overdue";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(default, deny_unknown_fields)]
pub struct OverdueSettings {
    pub enabled: bool,
    /// Days after the due date on which a reminder is sent.
    pub reminder_days: Vec<i32>,
    /// Days overdue before the late fee is charged (0 = never).
    pub late_fee_days: i32,
    #[schema(value_type = String)]
    pub late_fee_fixed: Decimal,
    /// Percent of the open balance.
    #[schema(value_type = String)]
    pub late_fee_percent: Decimal,
    /// Floor for the computed late fee (WHMCS "Late Fee Minimum"; 0 = none).
    #[schema(value_type = String)]
    pub late_fee_minimum: Decimal,
    /// Re-apply percentage interest every N days after the first late fee
    /// while the invoice stays unpaid (0 = once only, WHMCS default).
    pub late_fee_interval_days: i32,
    /// Days overdue before linked services are suspended (0 = never).
    pub suspend_days: i32,
    /// Days overdue before services suspended by this automation are
    /// terminated (0 = never; WHMCS "Termination Days").
    pub terminate_days: i32,
    /// Days overdue before an unpaid invoice that received no money is voided
    /// (0 = never; WHMCS "Invoice Auto Cancellation").
    pub cancel_unpaid_days: i32,
}

impl Default for OverdueSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            reminder_days: vec![1, 7, 14],
            late_fee_days: 0,
            late_fee_fixed: Decimal::ZERO,
            late_fee_percent: Decimal::ZERO,
            late_fee_minimum: Decimal::ZERO,
            late_fee_interval_days: 0,
            suspend_days: 14,
            terminate_days: 0,
            cancel_unpaid_days: 0,
        }
    }
}

impl OverdueSettings {
    pub fn normalized(mut self) -> Result<Self, &'static str> {
        self.reminder_days.sort_unstable();
        self.reminder_days.dedup();
        let day = |d: i32| (1..=365).contains(&d);
        if self.reminder_days.len() > 10 || !self.reminder_days.iter().all(|d| day(*d)) {
            return Err("error.invalid_days");
        }
        if [
            self.late_fee_days,
            self.late_fee_interval_days,
            self.suspend_days,
            self.terminate_days,
            self.cancel_unpaid_days,
        ]
        .iter()
        .any(|d| !(0..=730).contains(d))
            || (self.terminate_days > 0
                && self.suspend_days > 0
                && self.terminate_days <= self.suspend_days)
        {
            return Err("error.invalid_days");
        }
        if self.late_fee_fixed < Decimal::ZERO
            || self.late_fee_fixed > Decimal::from(1_000_000)
            || self.late_fee_percent < Decimal::ZERO
            || self.late_fee_percent > Decimal::from(100)
            || self.late_fee_minimum < Decimal::ZERO
            || self.late_fee_minimum > Decimal::from(1_000_000)
        {
            return Err("error.invalid_amount");
        }
        Ok(self)
    }
}

pub async fn get_settings(pool: &PgPool) -> AppResult<OverdueSettings> {
    Ok(settings::get(pool, KEY)
        .await?
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default())
}

pub async fn put_settings(pool: &PgPool, s: &OverdueSettings) -> AppResult<()> {
    settings::set(
        pool,
        KEY,
        serde_json::to_value(s).map_err(|e| AppError::Internal(e.to_string()))?,
    )
    .await
}

#[derive(Debug, Clone, Serialize)]
pub struct Reminder {
    pub invoice_id: Uuid,
    pub customer_id: Uuid,
    pub number: String,
    pub balance: Decimal,
    pub currency: String,
    pub due_date: Date,
    pub days_overdue: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct LateFee {
    pub invoice_id: Uuid,
    pub fee_invoice_id: Uuid,
    pub customer_id: Uuid,
    pub amount: Decimal,
    /// True when this charge is recurring percentage interest, not the first fee.
    pub interest: bool,
    pub days_overdue: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct Suspended {
    pub service_id: Uuid,
    pub invoice_id: Uuid,
    pub customer_id: Uuid,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Report {
    pub reminders: Vec<Reminder>,
    pub late_fees: Vec<LateFee>,
    pub suspended: Vec<Suspended>,
    pub terminated: Vec<Suspended>,
    pub voided: Vec<Uuid>,
}

/// Late fee for an open balance, rounded to the currency exponent.
/// Applies the WHMCS Late Fee Minimum floor after fixed + percent.
pub fn late_fee(s: &OverdueSettings, balance: Decimal, exponent: u32) -> Decimal {
    floor_fee(
        s.late_fee_fixed + balance * s.late_fee_percent / Decimal::from(100),
        s.late_fee_minimum,
        exponent,
    )
}

/// Recurring interest: percent of the open balance only (no fixed amount),
/// still respecting the late-fee minimum floor.
pub fn late_fee_interest(s: &OverdueSettings, balance: Decimal, exponent: u32) -> Decimal {
    floor_fee(
        balance * s.late_fee_percent / Decimal::from(100),
        s.late_fee_minimum,
        exponent,
    )
}

fn floor_fee(raw: Decimal, minimum: Decimal, exponent: u32) -> Decimal {
    let floored = if minimum > Decimal::ZERO {
        raw.max(minimum)
    } else {
        raw
    };
    math::round(floored, exponent)
}

/// Days-overdue thresholds at which a late fee (or recurring interest) is due.
/// First threshold is `late_fee_days`; further ones step by `late_fee_interval_days`.
pub fn late_fee_thresholds(s: &OverdueSettings, days_overdue: i64) -> Vec<i32> {
    if s.late_fee_days <= 0 || days_overdue < i64::from(s.late_fee_days) {
        return Vec::new();
    }
    let mut out = vec![s.late_fee_days];
    if s.late_fee_interval_days > 0 {
        let mut t = s.late_fee_days.saturating_add(s.late_fee_interval_days);
        while i64::from(t) <= days_overdue && out.len() < 24 {
            out.push(t);
            t = t.saturating_add(s.late_fee_interval_days);
        }
    }
    out
}

/// Action key for a late-fee threshold (`late_fee` for the first; `late_fee:N` after).
pub fn late_fee_action(first_days: i32, threshold: i32) -> String {
    if threshold == first_days {
        "late_fee".into()
    } else {
        format!("late_fee:{threshold}")
    }
}

type Row = (Uuid, Uuid, String, String, Decimal, Decimal, String, Date);

/// Run all overdue actions due on `today`.
pub async fn run_overdue(pool: &PgPool, today: Date) -> AppResult<Report> {
    let cfg = get_settings(pool).await?;
    let mut report = Report::default();
    if !cfg.enabled {
        return Ok(report);
    }
    // Late-fee debit notes (ref_id) are not themselves charged fees or reminded.
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT i.id, i.customer_id, i.kind, COALESCE(i.number, 'PF-' || upper(left(i.id::text, 8))), i.total, i.amount_paid, i.currency::text, i.due_at::date
         FROM invoices i
         WHERE i.kind IN ('invoice', 'debit_note') AND i.status = 'unpaid' AND i.finalized_at IS NOT NULL
           AND i.due_at IS NOT NULL AND i.due_at::date < $1 AND i.total > i.amount_paid
           AND NOT EXISTS (SELECT 1 FROM overdue_actions a WHERE a.ref_id = i.id)
         ORDER BY i.due_at, i.id",
    )
    .bind(today)
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    for (id, customer_id, kind, number, total, paid, currency, due) in rows {
        let days = (today - due).whole_days();
        let balance = total - paid;

        // Reminders: record every crossed threshold, mail once per run.
        let mut newly = false;
        for d in cfg.reminder_days.iter().filter(|d| i64::from(**d) <= days) {
            newly |= mark(pool, id, &format!("reminder:{d}"), None).await?;
        }
        if newly {
            report.reminders.push(Reminder {
                invoice_id: id,
                customer_id,
                number: number.clone(),
                balance,
                currency: currency.clone(),
                due_date: due,
                days_overdue: days,
            });
        }

        // WHMCS late fees apply to invoices; not to debit notes. With
        // `late_fee_interval_days` > 0, percentage interest re-applies each interval.
        if kind == "invoice"
            && cfg.late_fee_days > 0
            && days >= i64::from(cfg.late_fee_days)
            && !late_fee_exempt(pool, customer_id).await?
        {
            for threshold in late_fee_thresholds(&cfg, days) {
                let action = late_fee_action(cfg.late_fee_days, threshold);
                let interest = threshold != cfg.late_fee_days;
                if let Some(f) = charge_late_fee(
                    pool,
                    &cfg,
                    id,
                    customer_id,
                    &number,
                    balance,
                    &currency,
                    &action,
                    interest,
                    threshold,
                )
                .await?
                {
                    report.late_fees.push(f);
                }
            }
        }

        if cfg.suspend_days > 0
            && days >= i64::from(cfg.suspend_days)
            && mark(pool, id, "suspend", None).await?
        {
            let ids: Vec<Uuid> = sqlx::query_scalar(
                "UPDATE services SET status = 'suspended', suspend_reason = $2, updated_at = now()
                 WHERE status = 'active' AND id IN (SELECT service_id FROM invoice_items WHERE invoice_id = $1 AND service_id IS NOT NULL)
                 RETURNING id",
            )
            .bind(id)
            .bind(REASON)
            .fetch_all(pool)
            .await
            .map_err(db_err)?;
            report
                .suspended
                .extend(ids.into_iter().map(|service_id| Suspended {
                    service_id,
                    invoice_id: id,
                    customer_id,
                }));
        }

        // Only services this automation suspended are terminated; a manual
        // suspension (other reason) is left to staff, as in WHMCS.
        if cfg.terminate_days > 0
            && days >= i64::from(cfg.terminate_days)
            && mark(pool, id, "terminate", None).await?
        {
            let ids: Vec<Uuid> = sqlx::query_scalar(
                "UPDATE services SET status = 'terminated', updated_at = now()
                 WHERE status = 'suspended' AND suspend_reason = $2
                   AND id IN (SELECT service_id FROM invoice_items WHERE invoice_id = $1 AND service_id IS NOT NULL)
                 RETURNING id",
            )
            .bind(id)
            .bind(REASON)
            .fetch_all(pool)
            .await
            .map_err(db_err)?;
            report
                .terminated
                .extend(ids.into_iter().map(|service_id| Suspended {
                    service_id,
                    invoice_id: id,
                    customer_id,
                }));
        }

        if cfg.cancel_unpaid_days > 0
            && days >= i64::from(cfg.cancel_unpaid_days)
            && paid == Decimal::ZERO
            && mark(pool, id, "auto_void", None).await?
        {
            let n = sqlx::query("UPDATE invoices SET status = 'void' WHERE id = $1 AND status = 'unpaid' AND amount_paid = 0")
                .bind(id)
                .execute(pool)
                .await
                .map_err(db_err)?
                .rows_affected();
            if n == 1 {
                report.voided.push(id);
            }
        }
    }
    Ok(report)
}

/// Record an action; false if it was already recorded.
/// Client groups can waive late fees for their members.
async fn late_fee_exempt(pool: &PgPool, customer_id: Uuid) -> AppResult<bool> {
    sqlx::query_scalar(
        "SELECT COALESCE(g.late_fee_exempt, false) FROM customers c LEFT JOIN client_groups g ON g.id = c.client_group_id WHERE c.id = $1",
    )
    .bind(customer_id)
    .fetch_optional(pool)
    .await
    .map(|v| v.unwrap_or(false))
    .map_err(db_err)
}

async fn mark(
    pool: &PgPool,
    invoice_id: Uuid,
    action: &str,
    ref_id: Option<Uuid>,
) -> AppResult<bool> {
    let r = sqlx::query("INSERT INTO overdue_actions (invoice_id, action, ref_id) VALUES ($1,$2,$3) ON CONFLICT DO NOTHING")
        .bind(invoice_id)
        .bind(action)
        .bind(ref_id)
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(r.rows_affected() == 1)
}

#[allow(clippy::too_many_arguments)]
async fn charge_late_fee(
    pool: &PgPool,
    cfg: &OverdueSettings,
    invoice_id: Uuid,
    customer_id: Uuid,
    number: &str,
    balance: Decimal,
    currency: &str,
    action: &str,
    interest: bool,
    threshold_days: i32,
) -> AppResult<Option<LateFee>> {
    let mut tx = pool.begin().await.map_err(db_err)?;
    let claimed = sqlx::query(
        "INSERT INTO overdue_actions (invoice_id, action) VALUES ($1, $2) ON CONFLICT DO NOTHING",
    )
    .bind(invoice_id)
    .bind(action)
    .execute(&mut *tx)
    .await
    .map_err(db_err)?
    .rows_affected()
        == 1;
    if !claimed {
        return Ok(None);
    }
    let exp = invoices::exponent(&mut tx, currency).await?;
    let amount = if interest {
        late_fee_interest(cfg, balance, exp)
    } else {
        late_fee(cfg, balance, exp)
    };
    if amount <= Decimal::ZERO {
        // Recorded (so it is not retried daily) but nothing to charge.
        tx.commit().await.map_err(db_err)?;
        return Ok(None);
    }
    // WHMCS: late fees are issued as a debit note against the overdue invoice.
    let fee = Uuid::new_v4();
    let reason = if interest {
        format!("Late fee interest for invoice {number} ({threshold_days} days overdue)")
    } else {
        format!("Late fee for invoice {number}")
    };
    sqlx::query(
        "INSERT INTO invoices (id, kind, credit_for, customer_id, currency, note_reason)
         VALUES ($1, 'debit_note', $2, $3, $4, $5)",
    )
    .bind(fee)
    .bind(invoice_id)
    .bind(customer_id)
    .bind(currency)
    .bind(&reason)
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;
    let line = NewItem {
        description: reason.clone(),
        quantity: Decimal::ONE,
        unit_price: amount,
        tax_rate: Decimal::ZERO,
        service_id: None,
        period: None,
        auto_tax: false,
    };
    invoices::add_items(&mut tx, fee, currency, &[line]).await?;
    invoices::finalize(&mut tx, fee, 7).await?;
    sqlx::query("UPDATE overdue_actions SET ref_id = $3 WHERE invoice_id = $1 AND action = $2")
        .bind(invoice_id)
        .bind(action)
        .bind(fee)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;
    Ok(Some(LateFee {
        invoice_id,
        fee_invoice_id: fee,
        customer_id,
        amount,
        interest,
        days_overdue: threshold_days,
    }))
}

/// Latest debit note (or legacy fee invoice) charged for an overdue invoice.
pub async fn late_fee_document(
    pool: &PgPool,
    invoice_id: Uuid,
) -> AppResult<Option<invoices::Invoice>> {
    let fee_id: Option<Uuid> = sqlx::query_scalar(
        "SELECT ref_id FROM overdue_actions
         WHERE invoice_id = $1 AND (action = 'late_fee' OR action LIKE 'late_fee:%')
           AND ref_id IS NOT NULL
         ORDER BY created_at DESC
         LIMIT 1",
    )
    .bind(invoice_id)
    .fetch_optional(pool)
    .await
    .map_err(db_err)?;
    match fee_id {
        Some(id) => invoices::get(pool, id).await,
        None => Ok(None),
    }
}

/// Original invoice a late-fee document was raised against, if this id is one.
pub async fn late_fee_source(
    pool: &PgPool,
    fee_invoice_id: Uuid,
) -> AppResult<Option<invoices::Invoice>> {
    let src: Option<Uuid> = sqlx::query_scalar(
        "SELECT invoice_id FROM overdue_actions
         WHERE ref_id = $1 AND (action = 'late_fee' OR action LIKE 'late_fee:%')",
    )
    .bind(fee_invoice_id)
    .fetch_optional(pool)
    .await
    .map_err(db_err)?;
    match src {
        Some(id) => invoices::get(pool, id).await,
        None => Ok(None),
    }
}

/// After `invoice_id` is paid: reactivate services this automation suspended
/// for it, unless another suspended-for invoice of theirs is still unpaid.
pub async fn after_payment(pool: &PgPool, invoice_id: Uuid) -> AppResult<Vec<Uuid>> {
    sqlx::query_scalar(
        "UPDATE services s SET status = 'active', suspend_reason = '', updated_at = now()
         WHERE s.status = 'suspended' AND s.suspend_reason = $2
           AND s.id IN (SELECT service_id FROM invoice_items WHERE invoice_id = $1 AND service_id IS NOT NULL)
           AND NOT EXISTS (
               SELECT 1 FROM invoice_items ii
               JOIN invoices i ON i.id = ii.invoice_id AND i.status = 'unpaid'
               JOIN overdue_actions a ON a.invoice_id = i.id AND a.action = 'suspend'
               WHERE ii.service_id = s.id)
         RETURNING s.id",
    )
    .bind(invoice_id)
    .bind(REASON)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

/// (email, display name, preferred locale) for mailing a customer.
pub async fn recipient(
    pool: &PgPool,
    customer_id: Uuid,
) -> AppResult<Option<(String, String, Option<String>)>> {
    sqlx::query_as(
        "SELECT c.email::text, COALESCE(NULLIF(trim(c.first_name || ' ' || c.last_name), ''), c.email::text), u.locale
         FROM customers c LEFT JOIN users u ON u.id = c.owner_user_id WHERE c.id = $1",
    )
    .bind(customer_id)
    .fetch_optional(pool)
    .await
    .map_err(db_err)
}

/// (phone, display name, preferred locale) when the customer has a phone number.
pub async fn sms_recipient(
    pool: &PgPool,
    customer_id: Uuid,
) -> AppResult<Option<(String, String, Option<String>)>> {
    let row: Option<(String, String, Option<String>)> = sqlx::query_as(
        "SELECT trim(c.phone), COALESCE(NULLIF(trim(c.first_name || ' ' || c.last_name), ''), c.email::text), u.locale
         FROM customers c LEFT JOIN users u ON u.id = c.owner_user_id
         WHERE c.id = $1 AND length(trim(c.phone)) >= 6",
    )
    .bind(customer_id)
    .fetch_optional(pool)
    .await
    .map_err(db_err)?;
    Ok(row)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    #[test]
    fn fee_is_fixed_plus_percent_rounded() {
        let s = OverdueSettings {
            late_fee_fixed: Decimal::from(5),
            late_fee_percent: Decimal::from_str("2.5").unwrap(),
            ..Default::default()
        };
        assert_eq!(
            late_fee(&s, Decimal::from_str("123.45").unwrap(), 2),
            Decimal::from_str("8.09").unwrap()
        );
        assert_eq!(
            late_fee(&s, Decimal::from_str("10").unwrap(), 0),
            Decimal::from(5)
        );
    }

    #[test]
    fn fee_respects_minimum_floor() {
        let s = OverdueSettings {
            late_fee_fixed: Decimal::from_str("0.50").unwrap(),
            late_fee_percent: Decimal::ZERO,
            late_fee_minimum: Decimal::from(1),
            ..Default::default()
        };
        assert_eq!(
            late_fee(&s, Decimal::from(100), 2),
            Decimal::from_str("1.00").unwrap()
        );
        let above = OverdueSettings {
            late_fee_fixed: Decimal::from(5),
            late_fee_minimum: Decimal::from(1),
            ..Default::default()
        };
        assert_eq!(late_fee(&above, Decimal::from(100), 2), Decimal::from(5));
    }

    #[test]
    fn settings_validation() {
        let ok = OverdueSettings {
            reminder_days: vec![7, 1, 7],
            ..Default::default()
        }
        .normalized()
        .unwrap();
        assert_eq!(ok.reminder_days, vec![1, 7]);
        assert!(OverdueSettings {
            reminder_days: vec![0],
            ..Default::default()
        }
        .normalized()
        .is_err());
        assert!(OverdueSettings {
            late_fee_percent: Decimal::from(101),
            ..Default::default()
        }
        .normalized()
        .is_err());
        assert!(OverdueSettings {
            late_fee_fixed: Decimal::from(-1),
            ..Default::default()
        }
        .normalized()
        .is_err());
        assert!(OverdueSettings {
            late_fee_minimum: Decimal::from(-1),
            ..Default::default()
        }
        .normalized()
        .is_err());
        assert!(OverdueSettings {
            late_fee_interval_days: 800,
            ..Default::default()
        }
        .normalized()
        .is_err());
        assert!(OverdueSettings {
            suspend_days: 800,
            ..Default::default()
        }
        .normalized()
        .is_err());
    }

    #[test]
    fn interest_is_percent_only_with_minimum() {
        let s = OverdueSettings {
            late_fee_fixed: Decimal::from(5),
            late_fee_percent: Decimal::from(10),
            late_fee_minimum: Decimal::from_str("0.50").unwrap(),
            ..Default::default()
        };
        assert_eq!(
            late_fee_interest(&s, Decimal::from(100), 2),
            Decimal::from_str("10.00").unwrap()
        );
        assert_eq!(
            late_fee_interest(&s, Decimal::from(1), 2),
            Decimal::from_str("0.50").unwrap()
        );
        // First charge still includes the fixed amount.
        assert_eq!(
            late_fee(&s, Decimal::from(100), 2),
            Decimal::from_str("15.00").unwrap()
        );
    }

    #[test]
    fn thresholds_once_or_on_interval() {
        let once = OverdueSettings {
            late_fee_days: 3,
            late_fee_interval_days: 0,
            ..Default::default()
        };
        assert_eq!(late_fee_thresholds(&once, 2), Vec::<i32>::new());
        assert_eq!(late_fee_thresholds(&once, 3), vec![3]);
        assert_eq!(late_fee_thresholds(&once, 90), vec![3]);

        let every = OverdueSettings {
            late_fee_days: 3,
            late_fee_interval_days: 30,
            ..Default::default()
        };
        assert_eq!(late_fee_thresholds(&every, 3), vec![3]);
        assert_eq!(late_fee_thresholds(&every, 32), vec![3]);
        assert_eq!(late_fee_thresholds(&every, 33), vec![3, 33]);
        assert_eq!(late_fee_thresholds(&every, 63), vec![3, 33, 63]);
        assert_eq!(late_fee_action(3, 3), "late_fee");
        assert_eq!(late_fee_action(3, 33), "late_fee:33");
    }
}
//! Overdue invoice automation: reminders, a late fee as a separate invoice,
//! suspension of linked services, and unsuspension once paid. Every action
//! is recorded in `overdue_actions` (unique per invoice + action), so a run
//! is idempotent and safe to repeat.
/// Serde placeholder when a notice field was absent from stored/legacy JSON.
fn missing_notice() -> i32 {
    -1
    /// Derived list of overdue notice days (from first/second/third, or legacy PUT).
    /// WHMCS "First Overdue Reminder": days after due (0 = off).
    #[serde(default = "missing_notice")]
    pub first_overdue_days: i32,
    /// WHMCS "Second Overdue Reminder": days after due (0 = off).
    #[serde(default = "missing_notice")]
    pub second_overdue_days: i32,
    /// WHMCS "Third Overdue Reminder": days after due (0 = off).
    #[serde(default = "missing_notice")]
    pub third_overdue_days: i32,
            first_overdue_days: 1,
            second_overdue_days: 7,
            third_overdue_days: 14,
    /// Fill first/second/third from a legacy `reminder_days` list (or rebuild the list).
    pub fn hydrate(mut self) -> Self {
        let missing = |d: i32| d < 0;
        if missing(self.first_overdue_days)
            && missing(self.second_overdue_days)
            && missing(self.third_overdue_days)
            let mut days = self.reminder_days.clone();
            days.sort_unstable();
            days.dedup();
            self.first_overdue_days = days.first().copied().unwrap_or(0);
            self.second_overdue_days = days.get(1).copied().unwrap_or(0);
            self.third_overdue_days = days.get(2).copied().unwrap_or(0);
        } else {
            self.first_overdue_days = self.first_overdue_days.max(0);
            self.second_overdue_days = self.second_overdue_days.max(0);
            self.third_overdue_days = self.third_overdue_days.max(0);
        self.reminder_days = [
            self.first_overdue_days,
            self.second_overdue_days,
            self.third_overdue_days,
        .into_iter()
        .filter(|&d| d > 0)
        .collect();
        self
    /// WHMCS notice levels that are enabled: `(notice 1..=3, days after due)`.
    pub fn notices(&self) -> Vec<(u8, i32)> {
        [
            (1, self.first_overdue_days),
            (2, self.second_overdue_days),
            (3, self.third_overdue_days),
        .into_iter()
        .filter(|(_, d)| *d > 0)
        .collect()
    /// Mail template for a WHMCS overdue notice level.
    pub fn notice_template(notice: u8) -> &'static str {
        match notice {
            2 => "invoice_second_overdue",
            3 => "invoice_third_overdue",
            _ => "invoice_reminder",
        self = self.hydrate();
        let day = |d: i32| (0..=365).contains(&d);
        if ![
            self.first_overdue_days,
            self.second_overdue_days,
            self.third_overdue_days,
        .all(|d| day(*d))
        let active: Vec<i32> = self.notices().into_iter().map(|(_, d)| d).collect();
        let mut uniq = active.clone();
        uniq.sort_unstable();
        uniq.dedup();
        if uniq.len() != active.len() {
        if self.reminder_days.len() > 3 || !self.reminder_days.iter().all(|d| (1..=365).contains(d))
        .and_then(|v| serde_json::from_value::<OverdueSettings>(v).ok())
        .unwrap_or_default()
        .hydrate())
    /// WHMCS notice level (1 / 2 / 3).
    pub notice: u8,
    /// Configured days-after-due for this notice.
    pub threshold_days: i32,
    math::round(
        s.late_fee_fixed + balance * s.late_fee_percent / Decimal::from(100),
        exponent,
type Row = (Uuid, Uuid, String, Decimal, Decimal, String, Date);
    // Late-fee invoices are not themselves charged fees or reminded twice over.
        "SELECT i.id, i.customer_id, COALESCE(i.number, 'PF-' || upper(left(i.id::text, 8))), i.total, i.amount_paid, i.currency::text, i.due_at::date
    for (id, customer_id, number, total, paid, currency, due) in rows {
        // Reminders: one mail per newly crossed WHMCS notice (1st / 2nd / 3rd).
        for (notice, threshold) in cfg.notices() {
            if i64::from(threshold) > days {
                continue;
            if mark(pool, id, &format!("reminder:{threshold}"), None).await? {
                report.reminders.push(Reminder {
                    number: number.clone(),
                    balance,
                    currency: currency.clone(),
                    due_date: due,
                    days_overdue: days,
                    notice,
                    threshold_days: threshold,
                });
        if cfg.late_fee_days > 0
    let fee = invoices::create_draft(&mut tx, customer_id, currency, None).await?;
        description: format!("Late fee for invoice {number}"),
    fn legacy_json_hydrates_notice_days() {
        let s = serde_json::from_value::<OverdueSettings>(serde_json::json!({
            "enabled": true,
            "reminder_days": [7, 1],
            "late_fee_days": 0,
            "late_fee_fixed": "0",
            "late_fee_percent": "0",
            "suspend_days": 14,
            "terminate_days": 0,
            "cancel_unpaid_days": 0
        }))
        .unwrap()
        .hydrate();
            (
                s.first_overdue_days,
                s.second_overdue_days,
                s.third_overdue_days,
                s.reminder_days
            ),
            (1, 7, 0, vec![1, 7])
            first_overdue_days: -1,
            second_overdue_days: -1,
            third_overdue_days: -1,
            (
                ok.first_overdue_days,
                ok.second_overdue_days,
                ok.third_overdue_days
            ),
            (1, 7, 0)
        let discrete = OverdueSettings {
            first_overdue_days: 1,
            second_overdue_days: 5,
            third_overdue_days: 14,
            reminder_days: vec![],
        assert_eq!(discrete.reminder_days, vec![1, 5, 14]);
        assert_eq!(discrete.notices(), vec![(1, 1), (2, 5), (3, 14)]);
        assert_eq!(OverdueSettings::notice_template(1), "invoice_reminder");
            OverdueSettings::notice_template(2),
            "invoice_second_overdue"
        assert_eq!(OverdueSettings::notice_template(3), "invoice_third_overdue");
            first_overdue_days: 400,
            second_overdue_days: 0,
            third_overdue_days: 0,
            reminder_days: vec![],
            first_overdue_days: 3,
            second_overdue_days: 3,
            third_overdue_days: 0,
            reminder_days: vec![],
        // All notices off is valid (WHMCS 0 = disable).
            first_overdue_days: 0,
            second_overdue_days: 0,
            third_overdue_days: 0,
            reminder_days: vec![],
        .is_ok());
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct ReminderPreviewItem {
    pub customer_email: String,
    pub run_date: Date,
    /// Days-after-due threshold that would newly fire on `run_date`.
    /// True when the customer opted out of overdue reminder emails.
    pub skipped_opt_out: bool,
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct ReminderPreview {
    pub as_of: Date,
    pub horizon_days: i32,
    pub items: Vec<ReminderPreviewItem>,
/// Dry-run: invoices that would receive a reminder on each day in
/// `[today, today + horizon_days)`. Simulates marks so a threshold appears
/// only on the first day it would fire. Opted-out clients are listed with
/// `skipped_opt_out` instead of being omitted.
pub async fn preview_reminders(
    today: Date,
    horizon_days: i32,
) -> AppResult<ReminderPreview> {
    let horizon = horizon_days.clamp(1, 90);
    let mut out = ReminderPreview {
        enabled: cfg.enabled,
        as_of: today,
        horizon_days: horizon,
        reminder_days: cfg.reminder_days.clone(),
        items: Vec::new(),
    if !cfg.enabled || cfg.reminder_days.is_empty() {
        return Ok(out);
    let end = today + time::Duration::days(i64::from(horizon));
    type PreviewRow = (
        Uuid,
        Uuid,
        String,
        String,
        Decimal,
        Decimal,
        String,
        Date,
        bool,
    );
    let rows: Vec<PreviewRow> = sqlx::query_as(
        "SELECT i.id, i.customer_id, c.email::text, COALESCE(i.number, 'PF-' || upper(left(i.id::text, 8))),
                i.total, i.amount_paid, i.currency::text, i.due_at::date, c.overdue_reminders_opt_out
         JOIN customers c ON c.id = i.customer_id
    .bind(end)
    // Existing reminder marks from the DB, then simulated marks as we walk days.
    let mut marked: std::collections::HashSet<(Uuid, i32)> = sqlx::query_as::<_, (Uuid, String)>(
        "SELECT invoice_id, action FROM overdue_actions WHERE action LIKE 'reminder:%'",
    .into_iter()
    .filter_map(|(id, action)| {
        action
            .strip_prefix("reminder:")?
            .parse::<i32>()
            .ok()
            .map(|d| (id, d))
    })
    .collect();
    for offset in 0..horizon {
        let run_date = today + time::Duration::days(i64::from(offset));
        for (id, customer_id, email, number, total, paid, currency, due, opt_out) in &rows {
            if *due >= run_date {
            let days = (run_date - *due).whole_days();
            let balance = *total - *paid;
            for &threshold in &cfg.reminder_days {
                if i64::from(threshold) > days {
                    continue;
                let key = (*id, threshold);
                if !marked.insert(key) {
                    continue;
                out.items.push(ReminderPreviewItem {
                    invoice_id: *id,
                    customer_id: *customer_id,
                    customer_email: email.clone(),
                    due_date: *due,
                    run_date,
                    skipped_opt_out: *opt_out,
    Ok(out)
    let rows: Vec<(Uuid, Uuid, String, Decimal, Decimal, String, Date, bool)> = sqlx::query_as(
        "SELECT i.id, i.customer_id, COALESCE(i.number, 'PF-' || upper(left(i.id::text, 8))), i.total, i.amount_paid, i.currency::text, i.due_at::date,
                c.overdue_reminders_opt_out
         JOIN customers c ON c.id = i.customer_id
    for (id, customer_id, number, total, paid, currency, due, opt_out) in rows {
        // Opted-out clients skip both mark and mail so re-enabling can catch up.
        if !opt_out {
            let mut newly = false;
            for d in cfg.reminder_days.iter().filter(|d| i64::from(**d) <= days) {
                newly |= mark(pool, id, &format!("reminder:{d}"), None).await?;
            if newly {
            if let Some(f) =
                charge_late_fee(pool, &cfg, id, customer_id, &number, balance, &currency).await?
            {
                report.late_fees.push(f);
    let claimed = sqlx::query("INSERT INTO overdue_actions (invoice_id, action) VALUES ($1, 'late_fee') ON CONFLICT DO NOTHING")
        .map_err(db_err)?
        .rows_affected()
    let amount = late_fee(cfg, balance, exp);
        "UPDATE overdue_actions SET ref_id = $2 WHERE invoice_id = $1 AND action = 'late_fee'",
    let notices = cfg.notices();
    if !cfg.enabled || notices.is_empty() {
            for (notice, threshold) in &notices {
                if i64::from(*threshold) > days {
                let key = (*id, *threshold);
                    threshold_days: *threshold,
                    notice: *notice,
            for (notice, threshold) in cfg.notices() {
                if mark(pool, id, &format!("reminder:{threshold}"), None).await? {
                    report.reminders.push(Reminder {
                        invoice_id: id,
                        customer_id,
                        number: number.clone(),
                        balance,
                        currency: currency.clone(),
                        due_date: due,
                        days_overdue: days,
                        notice,
                        threshold_days: threshold,
                    });
