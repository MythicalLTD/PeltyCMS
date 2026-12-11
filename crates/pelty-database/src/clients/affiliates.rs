//! Affiliates: referral codes, signup attribution, commissions (accrued by a
//! DB trigger when a referred customer's invoice is paid) and payouts.
use crate::db_err;
use pelty_core::{AppError, AppResult};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, FromRow, Serialize, utoipa::ToSchema)]
pub struct Affiliate {
    pub id: Uuid,
    pub user_id: Uuid,
    pub email: String,
    pub code: String,
    #[schema(value_type = String)]
    pub commission_percent: Decimal,
    pub status: String,
    pub referrals: i64,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String)]
    pub created_at: OffsetDateTime,
}

const COLS: &str = "a.id, a.user_id, u.email::text AS email, a.code, a.commission_percent, a.status,
    (SELECT count(*) FROM affiliate_referrals r WHERE r.affiliate_id = a.id) AS referrals, a.created_at";

#[derive(Debug, Clone, FromRow, Serialize, utoipa::ToSchema)]
pub struct Commission {
    pub id: Uuid,
    pub invoice_id: Uuid,
    pub invoice_number: Option<String>,
    pub currency: String,
    #[schema(value_type = String)]
    pub amount: Decimal,
    pub status: String,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String)]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, FromRow, Serialize, utoipa::ToSchema)]
pub struct Payout {
    pub id: Uuid,
    pub affiliate_id: Uuid,
    pub email: String,
    pub currency: String,
    #[schema(value_type = String)]
    pub amount: Decimal,
    pub status: String,
    pub note: String,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String)]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, FromRow, Serialize, utoipa::ToSchema)]
pub struct Balance {
    pub currency: String,
    #[schema(value_type = String)]
    pub earned: Decimal,
    #[schema(value_type = String)]
    pub withdrawn: Decimal,
    #[schema(value_type = String)]
    pub available: Decimal,
    /// Earned but still inside the hold period (module `affiliate_rules`).
    #[schema(value_type = String)]
    pub pending: Decimal,
}

/// Module that adds program rules on top of the base affiliate program.
pub const RULES_MODULE: &str = "affiliate_rules";

/// Program rules (module `affiliate_rules`). With the module off every
/// commission is withdrawable at once, there is no minimum and no click log.
#[derive(Debug, Clone, PartialEq, Serialize, utoipa::ToSchema)]
pub struct Rules {
    pub enabled: bool,
    /// Days a commission stays pending before it can be withdrawn (refund window).
    pub hold_days: i32,
    /// Smallest payout an affiliate can request (per currency, 0 = none).
    #[schema(value_type = String)]
    pub min_payout: Decimal,
    /// Count unique link clicks (per visitor and day) for the dashboard.
    pub track_clicks: bool,
}

impl Rules {
    pub fn off() -> Self {
        Rules {
            enabled: false,
            hold_days: 0,
            min_payout: Decimal::ZERO,
            track_clicks: false,
        }
    }

    /// Tolerant read of the module settings: bad values fall back to defaults.
    pub fn parse(v: &serde_json::Value) -> Self {
        let hold_days = v
            .get("hold_days")
            .and_then(|x| x.as_i64().or_else(|| x.as_str()?.trim().parse().ok()))
            .filter(|n| (0..=365).contains(n))
            .unwrap_or(30) as i32;
        let min_payout = v
            .get("min_payout")
            .and_then(|x| match x {
                serde_json::Value::String(s) => s.trim().parse::<Decimal>().ok(),
                serde_json::Value::Number(n) => n.to_string().parse::<Decimal>().ok(),
                _ => None,
            })
            .filter(|d| *d >= Decimal::ZERO && *d <= Decimal::from(1_000_000))
            .unwrap_or(Decimal::ZERO);
        let track_clicks = v
            .get("track_clicks")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(true);
        Rules {
            enabled: true,
            hold_days,
            min_payout,
            track_clicks,
        }
    }
}

pub async fn rules(pool: &PgPool) -> AppResult<Rules> {
    if !crate::feature_modules::is_enabled(pool, RULES_MODULE).await? {
        return Ok(Rules::off());
    }
    Ok(Rules::parse(
        &crate::feature_modules::settings(pool, RULES_MODULE).await?,
    ))
}

/// Log a link click: one per visitor (hashed IP) and affiliate per day.
pub async fn record_click(pool: &PgPool, code: &str, ip_hash: &str) -> AppResult<()> {
    if !valid_code(code) {
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO affiliate_clicks (affiliate_id, ip_hash)
         SELECT a.id, $2 FROM affiliates a
          WHERE a.code = $1 AND a.status = 'active'
            AND NOT EXISTS (SELECT 1 FROM affiliate_clicks c
                             WHERE c.affiliate_id = a.id AND c.ip_hash = $2
                               AND c.created_at > now() - interval '1 day')",
    )
    .bind(code)
    .bind(ip_hash)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(())
}

pub async fn clicks(pool: &PgPool, affiliate_id: Uuid) -> AppResult<i64> {
    sqlx::query_scalar("SELECT count(*) FROM affiliate_clicks WHERE affiliate_id = $1")
        .bind(affiliate_id)
        .fetch_one(pool)
        .await
        .map_err(db_err)
}

pub async fn for_user(pool: &PgPool, user_id: Uuid) -> AppResult<Option<Affiliate>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS} FROM affiliates a JOIN users u ON u.id = a.user_id WHERE a.user_id = $1"
    )))
    .bind(user_id)
    .fetch_optional(pool)
    .await
    .map_err(db_err)
}

/// Join the program (idempotent).
pub async fn enroll(pool: &PgPool, user_id: Uuid) -> AppResult<Affiliate> {
    let code = Uuid::new_v4().simple().to_string()[..10].to_string();
    sqlx::query("INSERT INTO affiliates (id, user_id, code) VALUES ($1,$2,$3) ON CONFLICT (user_id) DO NOTHING")
        .bind(Uuid::new_v4())
        .bind(user_id)
        .bind(code)
        .execute(pool)
        .await
        .map_err(db_err)?;
    for_user(pool, user_id).await?.ok_or(AppError::NotFound)
}

/// Is `code` a valid, active referral code?
pub async fn code_exists(pool: &PgPool, code: &str) -> AppResult<bool> {
    if !valid_code(code) {
        return Ok(false);
    }
    let n: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM affiliates WHERE code = $1 AND status = 'active'")
            .bind(code)
            .fetch_optional(pool)
            .await
            .map_err(db_err)?;
    Ok(n.is_some())
}

pub fn valid_code(code: &str) -> bool {
    (6..=32).contains(&code.len())
        && code
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

/// Attribute a new user to the affiliate owning `code`. First touch wins;
/// self-referrals and unknown codes are ignored.
pub async fn attribute(pool: &PgPool, user_id: Uuid, code: &str) -> AppResult<bool> {
    if !valid_code(code) {
        return Ok(false);
    }
    let r = sqlx::query(
        "INSERT INTO affiliate_referrals (user_id, affiliate_id)
         SELECT $1, id FROM affiliates WHERE code = $2 AND status = 'active' AND user_id <> $1
         ON CONFLICT (user_id) DO NOTHING",
    )
    .bind(user_id)
    .bind(code)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(r.rows_affected() == 1)
}

/// Per-currency balance. Commissions younger than `hold_days` count as
/// pending (earned, not yet withdrawable).
pub async fn balances(
    pool: &PgPool,
    affiliate_id: Uuid,
    hold_days: i32,
) -> AppResult<Vec<Balance>> {
    sqlx::query_as(
        "WITH e AS (SELECT currency,
                           sum(amount) s,
                           sum(amount) FILTER (WHERE created_at > now() - make_interval(days => $2)) p
                      FROM affiliate_commissions WHERE affiliate_id = $1 AND status = 'available' GROUP BY currency),
              w AS (SELECT currency, sum(amount) s FROM affiliate_payouts WHERE affiliate_id = $1 AND status <> 'rejected' GROUP BY currency)
         SELECT COALESCE(e.currency, w.currency)::text AS currency, COALESCE(e.s, 0) AS earned, COALESCE(w.s, 0) AS withdrawn,
                GREATEST(COALESCE(e.s, 0) - COALESCE(e.p, 0) - COALESCE(w.s, 0), 0) AS available,
                COALESCE(e.p, 0) AS pending
           FROM e FULL JOIN w ON w.currency = e.currency ORDER BY 1",
    )
    .bind(affiliate_id)
    .bind(hold_days.max(0))
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

pub async fn commissions(pool: &PgPool, affiliate_id: Uuid) -> AppResult<Vec<Commission>> {
    sqlx::query_as(
        "SELECT c.id, c.invoice_id, i.number AS invoice_number, c.currency::text AS currency, c.amount, c.status, c.created_at
           FROM affiliate_commissions c JOIN invoices i ON i.id = c.invoice_id
          WHERE c.affiliate_id = $1 ORDER BY c.created_at DESC LIMIT 200",
    )
    .bind(affiliate_id)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

const PCOLS: &str = "p.id, p.affiliate_id, u.email::text AS email, p.currency::text AS currency, p.amount, p.status, p.note, p.created_at";

pub async fn payouts(pool: &PgPool, affiliate_id: Option<Uuid>) -> AppResult<Vec<Payout>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {PCOLS} FROM affiliate_payouts p JOIN affiliates a ON a.id = p.affiliate_id JOIN users u ON u.id = a.user_id
          WHERE ($1::uuid IS NULL OR p.affiliate_id = $1) ORDER BY p.created_at DESC LIMIT 200"
    )))
    .bind(affiliate_id)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

/// Request a payout. The affiliate row is locked so two concurrent requests
/// cannot both spend the same balance.
pub async fn request_payout(
    pool: &PgPool,
    affiliate_id: Uuid,
    currency: &str,
    amount: Decimal,
    rules: &Rules,
) -> AppResult<Uuid> {
    if amount <= Decimal::ZERO {
        return Err(AppError::Validation("error.invalid_amount"));
    }
    if amount < rules.min_payout {
        return Err(AppError::Validation("error.affiliate.below_minimum"));
    }
    let mut tx = pool.begin().await.map_err(db_err)?;
    let st: Option<String> =
        sqlx::query_scalar("SELECT status FROM affiliates WHERE id = $1 FOR UPDATE")
            .bind(affiliate_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db_err)?;
    if st.as_deref() != Some("active") {
        return Err(AppError::Forbidden);
    }
    let exp: Option<i16> = sqlx::query_scalar("SELECT exponent FROM currencies WHERE code = $1")
        .bind(currency)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db_err)?;
    let exp = exp.ok_or(AppError::Validation("error.invalid_currency"))?;
    if amount.normalize().scale() > exp.max(0) as u32 {
        return Err(AppError::Validation("error.invalid_amount"));
    }
    let avail: Decimal = sqlx::query_scalar(
        "SELECT COALESCE((SELECT sum(amount) FROM affiliate_commissions WHERE affiliate_id = $1 AND currency = $2 AND status = 'available'
                                AND created_at <= now() - make_interval(days => $3)), 0)
              - COALESCE((SELECT sum(amount) FROM affiliate_payouts WHERE affiliate_id = $1 AND currency = $2 AND status <> 'rejected'), 0)",
    )
    .bind(affiliate_id)
    .bind(currency)
    .bind(rules.hold_days.max(0))
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;
    if amount > avail {
        return Err(AppError::Validation("error.affiliate.insufficient_balance"));
    }
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO affiliate_payouts (id, affiliate_id, currency, amount) VALUES ($1,$2,$3,$4)",
    )
    .bind(id)
    .bind(affiliate_id)
    .bind(currency)
    .bind(amount)
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;
    Ok(id)
}

/// Admin: settle (`paid`) or reject a requested payout.
pub async fn process_payout(pool: &PgPool, id: Uuid, status: &str, note: &str) -> AppResult<()> {
    if !matches!(status, "paid" | "rejected") || note.len() > 1000 {
        return Err(AppError::Validation("error.validation"));
    }
    let r = sqlx::query(
        "UPDATE affiliate_payouts SET status = $2, note = $3, processed_at = now() WHERE id = $1 AND status = 'requested'",
    )
    .bind(id)
    .bind(status)
    .bind(note)
    .execute(pool)
    .await
    .map_err(db_err)?;
    if r.rows_affected() == 0 {
        return Err(AppError::Conflict("error.affiliate.payout_processed"));
    }
    Ok(())
}

/// (email, locale) of active users that hold `perm` through a role.
pub async fn user_email(pool: &PgPool, user_id: Uuid) -> AppResult<String> {
    sqlx::query_scalar("SELECT email::text FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_one(pool)
        .await
        .map_err(db_err)
}

pub async fn staff_recipients(
    pool: &PgPool,
    perm: &str,
) -> AppResult<Vec<(String, Option<String>)>> {
    sqlx::query_as(
        "SELECT DISTINCT u.email::text, u.locale FROM users u
           JOIN user_roles ur ON ur.user_id = u.id
           JOIN role_permissions rp ON rp.role_id = ur.role_id
           JOIN permissions p ON p.id = rp.permission_id
          WHERE p.name = $1 AND u.is_active",
    )
    .bind(perm)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

pub async fn list(pool: &PgPool, limit: i64, offset: i64) -> AppResult<(Vec<Affiliate>, i64)> {
    let items = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS} FROM affiliates a JOIN users u ON u.id = a.user_id ORDER BY a.created_at DESC LIMIT $1 OFFSET $2"
    )))
    .bind(limit)
    .bind(offset)
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    let total: i64 = sqlx::query_scalar("SELECT count(*) FROM affiliates")
        .fetch_one(pool)
        .await
        .map_err(db_err)?;
    Ok((items, total))
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AffiliateUpdate {
    #[schema(value_type = String)]
    pub commission_percent: Decimal,
    pub status: String,
}

pub async fn update(pool: &PgPool, id: Uuid, b: &AffiliateUpdate) -> AppResult<()> {
    if b.commission_percent < Decimal::ZERO
        || b.commission_percent > Decimal::ONE_HUNDRED
        || !matches!(b.status.as_str(), "active" | "suspended")
    {
        return Err(AppError::Validation("error.validation"));
    }
    let r = sqlx::query("UPDATE affiliates SET commission_percent = $2, status = $3 WHERE id = $1")
        .bind(id)
        .bind(b.commission_percent)
        .bind(&b.status)
        .execute(pool)
        .await
        .map_err(db_err)?;
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn codes() {
        assert!(super::valid_code("abc123def0"));
        assert!(!super::valid_code("ABC123"));
        assert!(!super::valid_code("abc"));
        assert!(!super::valid_code("abc-123-x"));
    }
}

#[cfg(test)]
mod rules_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn rules_parse_is_tolerant() {
        let r = Rules::parse(&json!({}));
        assert!(r.enabled && r.track_clicks);
        assert_eq!(r.hold_days, 30);
        assert_eq!(r.min_payout, Decimal::ZERO);
        let r =
            Rules::parse(&json!({"hold_days": "14", "min_payout": "25.50", "track_clicks": false}));
        assert_eq!(r.hold_days, 14);
        assert_eq!(r.min_payout, "25.50".parse::<Decimal>().unwrap());
        assert!(!r.track_clicks);
        let r = Rules::parse(&json!({"hold_days": 9999, "min_payout": -5}));
        assert_eq!(r.hold_days, 30);
        assert_eq!(r.min_payout, Decimal::ZERO);
        assert_eq!(Rules::off().hold_days, 0);
    }
}
