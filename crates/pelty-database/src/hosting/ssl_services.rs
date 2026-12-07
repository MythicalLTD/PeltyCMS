//! SSL reseller product certificates: expiry reminders and auto-renew claims.
//! `valid_until` lives in `services.module_data` (set by create / status / renew).
use crate::db_err;
use pelty_core::AppResult;
use sqlx::PgPool;
use time::Date;
use uuid::Uuid;

/// Active SSL reseller services with a parseable `module_data.valid_until`.
#[derive(Debug, Clone)]
pub struct ExpiringSsl {
    pub service_id: Uuid,
    pub customer_id: Uuid,
    pub product_name: String,
    pub domain: String,
    pub valid_until: Date,
    pub remote_id: Option<String>,
    /// Service is not scheduled for cancellation at/before the cert expiry.
    pub auto_renew_ok: bool,
}

/// Smallest reminder threshold covering `days_left` (same rule as domains).
pub fn threshold(days_left: i64, thresholds: &[i64]) -> Option<i64> {
    if days_left < 0 {
        return None;
    }
    thresholds.iter().copied().filter(|t| days_left <= *t).min()
}

/// Active `ssl_reseller` services whose certificate expires within `within` days.
pub async fn expiring(pool: &PgPool, today: Date, within: i64) -> AppResult<Vec<ExpiringSsl>> {
    let rows: Vec<(Uuid, Uuid, String, Option<String>, Option<String>, Option<Date>, Option<String>)> =
        sqlx::query_as(
            "SELECT s.id, s.customer_id, p.name,
                    NULLIF(trim(COALESCE(s.module_data->>'domain', s.module_data->>'common_name', '')), ''),
                    NULLIF(trim(COALESCE(s.module_data->>'valid_until', '')), ''),
                    s.cancel_at,
                    s.remote_id
             FROM services s
             JOIN products p ON p.id = s.product_id
             WHERE s.status = 'active'
               AND p.module = 'ssl_reseller'
               AND s.module_data ? 'valid_until'
               AND NULLIF(trim(s.module_data->>'valid_until'), '') IS NOT NULL",
        )
        .fetch_all(pool)
        .await
        .map_err(db_err)?;
    let mut out = Vec::new();
    for (service_id, customer_id, product_name, domain, raw, cancel_at, remote_id) in rows {
        let Some(raw) = raw else { continue };
        let Some(valid_until) = parse_valid_until(&raw) else {
            continue;
        };
        if valid_until < today || valid_until > today + time::Duration::days(within) {
            continue;
        }
        let auto_renew_ok = cancel_at.map(|c| c > valid_until).unwrap_or(true);
        out.push(ExpiringSsl {
            service_id,
            customer_id,
            product_name,
            domain: domain.unwrap_or_default(),
            valid_until,
            remote_id,
            auto_renew_ok,
        });
    }
    Ok(out)
}

/// WHMCS-style status for a stored certificate expiry date.
pub fn cert_status(valid_until: Date, today: Date, expiring_within: i64) -> &'static str {
    let left = (valid_until - today).whole_days();
    if left < 0 {
        "expired"
    } else if left <= expiring_within {
        "expiring"
    } else {
        "valid"
    }
}

/// SSL reseller product row for admin/client lists.
#[derive(Debug, Clone, serde::Serialize)]
pub struct SslProduct {
    pub service_id: uuid::Uuid,
    pub customer_id: uuid::Uuid,
    pub customer_email: String,
    pub product_name: String,
    pub domain: String,
    pub valid_until: Date,
    pub status: String,
    pub auto_renew_ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_renew_ok: Option<bool>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub last_renew_error: String,
}

/// Active SSL reseller services with a certificate expiry in the next `within` days (or already expired).
pub async fn list_products(
    pool: &PgPool,
    customer_id: Option<uuid::Uuid>,
    today: Date,
    within: i64,
) -> AppResult<Vec<SslProduct>> {
    let rows: Vec<(
        uuid::Uuid,
        uuid::Uuid,
        String,
        String,
        Option<String>,
        Option<String>,
        Option<Date>,
        Option<bool>,
        String,
    )> = sqlx::query_as(
        "SELECT s.id, s.customer_id, u.email, p.name,
                NULLIF(trim(COALESCE(s.module_data->>'domain', s.module_data->>'common_name', '')), ''),
                NULLIF(trim(COALESCE(s.module_data->>'valid_until', '')), ''),
                s.cancel_at,
                r.ok,
                COALESCE(r.error, '')
         FROM services s
         JOIN products p ON p.id = s.product_id
         JOIN customers c ON c.id = s.customer_id
         JOIN users u ON u.id = c.owner_user_id
         LEFT JOIN ssl_service_renewals r ON r.service_id = s.id
             AND r.for_expiry = NULLIF(trim(s.module_data->>'valid_until'), '')::date
         WHERE s.status = 'active'
           AND p.module = 'ssl_reseller'
           AND s.module_data ? 'valid_until'
           AND NULLIF(trim(s.module_data->>'valid_until'), '') IS NOT NULL
           AND ($1::uuid IS NULL OR s.customer_id = $1)",
    )
    .bind(customer_id)
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    let mut out = Vec::new();
    for (
        service_id,
        customer_id,
        customer_email,
        product_name,
        domain,
        raw,
        cancel_at,
        renew_ok,
        renew_err,
    ) in rows
    {
        let Some(raw) = raw else { continue };
        let Some(valid_until) = parse_valid_until(&raw) else {
            continue;
        };
        if valid_until > today + time::Duration::days(within) {
            continue;
        }
        let auto_renew_ok = cancel_at.map(|c| c > valid_until).unwrap_or(true);
        let status = cert_status(valid_until, today, 30.min(within)).to_string();
        out.push(SslProduct {
            service_id,
            customer_id,
            customer_email,
            product_name,
            domain: domain.unwrap_or_default(),
            valid_until,
            status,
            auto_renew_ok,
            last_renew_ok: renew_ok,
            last_renew_error: renew_err,
        });
    }
    out.sort_by(|a, b| a.valid_until.cmp(&b.valid_until));
    Ok(out)
}

/// Parse reseller `valid_until` (`YYYY-MM-DD` or RFC3339 date prefix).
pub fn parse_valid_until(raw: &str) -> Option<Date> {
    let s = raw.trim();
    let ymd = s.get(..10)?;
    let fmt = time::format_description::parse_borrowed::<2>("[year]-[month]-[day]").ok()?;
    Date::parse(ymd, &fmt).ok()
}

/// Claim a reminder slot; true the first time only for this expiry + threshold.
pub async fn claim_reminder(
    pool: &PgPool,
    service_id: Uuid,
    for_expiry: Date,
    days_before: i64,
) -> AppResult<bool> {
    let r = sqlx::query(
        "INSERT INTO ssl_service_reminders (service_id, for_expiry, days_before)
         VALUES ($1, $2, $3) ON CONFLICT DO NOTHING",
    )
    .bind(service_id)
    .bind(for_expiry)
    .bind(days_before as i32)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(r.rows_affected() == 1)
}

/// Claim an auto-renew attempt for this certificate term; true when first claimed.
pub async fn claim_renewal(pool: &PgPool, service_id: Uuid, for_expiry: Date) -> AppResult<bool> {
    let r = sqlx::query(
        "INSERT INTO ssl_service_renewals (service_id, for_expiry)
         VALUES ($1, $2) ON CONFLICT DO NOTHING",
    )
    .bind(service_id)
    .bind(for_expiry)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(r.rows_affected() == 1)
}

/// Record renew outcome (keeps the claim row; updates ok/error).
pub async fn finish_renewal(
    pool: &PgPool,
    service_id: Uuid,
    for_expiry: Date,
    ok: bool,
    error: &str,
) -> AppResult<()> {
    sqlx::query(
        "UPDATE ssl_service_renewals SET ok = $3, error = $4, renewed_at = now()
         WHERE service_id = $1 AND for_expiry = $2",
    )
    .bind(service_id)
    .bind(for_expiry)
    .bind(ok)
    .bind(error.chars().take(500).collect::<String>())
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(())
}

/// SSL reseller services on a paid invoice (for renew-on-payment).
pub async fn on_invoice(pool: &PgPool, invoice_id: Uuid) -> AppResult<Vec<Uuid>> {
    sqlx::query_scalar(
        "SELECT DISTINCT s.id
         FROM invoice_items ii
         JOIN services s ON s.id = ii.service_id
         JOIN products p ON p.id = s.product_id
         WHERE ii.invoice_id = $1
           AND p.module = 'ssl_reseller'
           AND s.status IN ('active', 'suspended')
           AND s.remote_id IS NOT NULL",
    )
    .bind(invoice_id)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    #[test]
    fn parses_dates_and_thresholds() {
        assert_eq!(parse_valid_until("2028-01-15"), Some(date!(2028 - 01 - 15)));
        assert_eq!(
            parse_valid_until("2028-01-15T00:00:00Z"),
            Some(date!(2028 - 01 - 15))
        );
        assert_eq!(parse_valid_until("nope"), None);
        assert_eq!(threshold(5, &[30, 14, 7, 1]), Some(7));
        assert_eq!(threshold(0, &[30, 14, 7, 1]), Some(1));
        assert_eq!(threshold(40, &[30, 14, 7, 1]), None);
        assert_eq!(threshold(-1, &[30, 14, 7, 1]), None);
        let today = date!(2026 - 06 - 01);
        assert_eq!(cert_status(date!(2026 - 05 - 01), today, 30), "expired");
        assert_eq!(cert_status(date!(2026 - 06 - 10), today, 30), "expiring");
        assert_eq!(cert_status(date!(2026 - 08 - 01), today, 30), "valid");
    }
}
