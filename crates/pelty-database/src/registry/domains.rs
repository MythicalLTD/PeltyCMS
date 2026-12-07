//! Domains: TLD price list, orders (register/transfer), renewals and
//! expiry reminders. Registrar calls happen in the API worker; this module
//! only holds state. Prices are exact decimals.
use crate::db_err;
use crate::invoices::{self, NewItem};
use pelty_core::{AppError, AppResult};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{FromRow, PgPool};
use time::{Date, Month, OffsetDateTime};
use uuid::Uuid;

#[derive(Debug, Clone, FromRow, Serialize, Deserialize)]
pub struct Tld {
    pub tld: String,
    pub currency: String,
    pub register_price: Decimal,
    pub renew_price: Decimal,
    pub transfer_price: Decimal,
    pub min_years: i32,
    pub max_years: i32,
    pub registrar: String,
    pub active: bool,
    /// Days after expiry the domain can still be renewed (plus `grace_fee`).
    #[serde(default = "d30")]
    pub grace_days: i32,
    #[serde(default)]
    pub grace_fee: Decimal,
    /// Days after the grace period the domain can be restored (plus `redemption_fee`).
    #[serde(default = "d30")]
    pub redemption_days: i32,
    #[serde(default)]
    pub redemption_fee: Decimal,
    /// Yearly ID protection (WHOIS privacy) price; 0 = free.
    #[serde(default)]
    pub id_protection_price: Decimal,
    /// Yearly DNS management price; 0 = free.
    #[serde(default)]
    pub dns_management_price: Decimal,
    #[serde(default = "yes")]
    pub epp_required: bool,
    /// Storefront badge: '' | hot | new | sale.
    #[serde(default)]
    pub tld_group: String,
    #[serde(default)]
    pub sort_order: i32,
    /// When false, premium registry names for this TLD are refused even if
    /// global premium settings are enabled (WHMCS per-extension flag).
    #[serde(default = "yes")]
    pub allow_premium: bool,
}

fn d30() -> i32 {
    30
}
fn yes() -> bool {
    true
}

const TLD_COLS: &str = "tld, currency::text AS currency, register_price, renew_price, transfer_price, min_years, max_years, registrar, active, \
    grace_days, grace_fee, redemption_days, redemption_fee, id_protection_price, dns_management_price, epp_required, tld_group, sort_order, allow_premium";

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct Domain {
    pub id: Uuid,
    pub customer_id: Uuid,
    pub name: String,
    pub tld: String,
    pub kind: String,
    pub status: String,
    pub registrar: String,
    pub years: i32,
    pub registered_on: Option<Date>,
    pub expires_on: Option<Date>,
    pub auto_renew: bool,
    pub nameservers: Vec<String>,
    pub contact: Value,
    pub privacy: bool,
    pub invoice_id: Option<Uuid>,
    pub last_error: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    pub dns_management: bool,
    pub registrar_lock: bool,
    /// DNSSEC enabled at the registrar / DNS host.
    #[serde(default)]
    pub dnssec: bool,
    pub admin_notes: String,
    #[serde(with = "time::serde::rfc3339::option")]
    pub synced_at: Option<OffsetDateTime>,
    /// Registry premium name; renewals bill `premium_renew_price`.
    pub premium: bool,
    pub premium_renew_price: Option<Decimal>,
    /// Per-TLD additional fields (see `domain_pricing::tld_fields`).
    pub extra_fields: Value,
}

const COLS: &str = "id, customer_id, name, tld, kind, status, registrar, years, registered_on, expires_on, auto_renew, \
    nameservers, contact, privacy, invoice_id, last_error, created_at, dns_management, registrar_lock, dnssec, admin_notes, synced_at, \
    premium, premium_renew_price, extra_fields";

pub const STATUSES: &[&str] = &[
    "pending",
    "active",
    "grace",
    "redemption",
    "expired",
    "transferring",
    "transferred_away",
    "cancelled",
    "failed",
    "fraud",
];
/// Statuses in which the owner can still renew (late fees apply after expiry).
pub const RENEWABLE: &[&str] = &["active", "grace", "redemption", "expired"];

/// Validate and split a domain name into (name, tld). The TLD is everything
/// after the first label, so `example.co.uk` → `co.uk`.
pub fn normalize(name: &str) -> AppResult<(String, String)> {
    let n = name.trim().trim_end_matches('.').to_ascii_lowercase();
    let bad = || AppError::Validation("error.invalid_domain");
    if n.len() > 253 || !n.contains('.') {
        return Err(bad());
    }
    for label in n.split('.') {
        if label.is_empty()
            || label.len() > 63
            || label.starts_with('-')
            || label.ends_with('-')
            || !label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        {
            return Err(bad());
        }
    }
    let (_, tld) = n.split_once('.').ok_or_else(bad)?;
    let tld = tld.to_string();
    Ok((n, tld))
}

/// Nameservers: 0 or 2-13 valid host names, deduplicated, order kept.
pub fn normalize_ns(ns: &[String]) -> AppResult<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for s in ns {
        let s = s.trim();
        if s.is_empty() {
            continue;
        }
        let (h, _) = normalize(s).map_err(|_| AppError::Validation("error.invalid_nameserver"))?;
        if !out.contains(&h) {
            out.push(h);
        }
    }
    if out.len() == 1 || out.len() > 13 {
        return Err(AppError::Validation("error.nameserver_count"));
    }
    Ok(out)
}

/// `d` plus `years`, clamping Feb 29 to Feb 28.
pub fn add_years(d: Date, years: i32) -> Date {
    let y = d.year() + years;
    Date::from_calendar_date(y, d.month(), d.day())
        .unwrap_or_else(|_| Date::from_calendar_date(y, Month::February, 28).unwrap_or(d))
}

pub fn price_for(t: &Tld, kind: &str) -> Decimal {
    match kind {
        "transfer" => t.transfer_price,
        "renew" => t.renew_price,
        _ => t.register_price,
    }
}

/// Transfers include one year; registrations and renewals are per year.
pub fn order_total(t: &Tld, kind: &str, years: i32) -> Decimal {
    if kind == "transfer" {
        t.transfer_price
    } else {
        price_for(t, kind) * Decimal::from(years)
    }
}

// ---- TLD pricing ----

pub async fn tlds(pool: &PgPool, active_only: bool, currency: Option<&str>) -> AppResult<Vec<Tld>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {TLD_COLS} FROM tld_pricing WHERE (NOT $1 OR active) AND ($2::text IS NULL OR currency = $2) ORDER BY sort_order, tld, currency"
    )))
    .bind(active_only)
    .bind(currency)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

pub async fn tld(pool: &PgPool, tld: &str, currency: &str) -> AppResult<Option<Tld>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {TLD_COLS} FROM tld_pricing WHERE tld = $1 AND currency = $2"
    )))
    .bind(tld)
    .bind(currency)
    .fetch_optional(pool)
    .await
    .map_err(db_err)
}

pub async fn upsert_tld(pool: &PgPool, t: &Tld) -> AppResult<Tld> {
    let tl = t.tld.trim().trim_start_matches('.').to_ascii_lowercase();
    let fees = [
        t.grace_fee,
        t.redemption_fee,
        t.id_protection_price,
        t.dns_management_price,
    ];
    if t.register_price.is_sign_negative()
        || t.renew_price.is_sign_negative()
        || t.transfer_price.is_sign_negative()
        || t.min_years < 1
        || t.max_years > 10
        || t.min_years > t.max_years
        || fees.iter().any(|f| f.is_sign_negative())
    {
        return Err(AppError::Validation("error.validation"));
    }
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "INSERT INTO tld_pricing (tld, currency, register_price, renew_price, transfer_price, min_years, max_years, registrar, active,
           grace_days, grace_fee, redemption_days, redemption_fee, id_protection_price, dns_management_price, epp_required, tld_group, sort_order, allow_premium)
         VALUES ($1, upper($2), $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19)
         ON CONFLICT (tld, currency) DO UPDATE SET register_price = EXCLUDED.register_price, renew_price = EXCLUDED.renew_price,
           transfer_price = EXCLUDED.transfer_price, min_years = EXCLUDED.min_years, max_years = EXCLUDED.max_years,
           registrar = EXCLUDED.registrar, active = EXCLUDED.active, grace_days = EXCLUDED.grace_days, grace_fee = EXCLUDED.grace_fee,
           redemption_days = EXCLUDED.redemption_days, redemption_fee = EXCLUDED.redemption_fee, id_protection_price = EXCLUDED.id_protection_price,
           dns_management_price = EXCLUDED.dns_management_price, epp_required = EXCLUDED.epp_required, tld_group = EXCLUDED.tld_group,
           sort_order = EXCLUDED.sort_order, allow_premium = EXCLUDED.allow_premium
         RETURNING {TLD_COLS}"
    )))
    .bind(&tl)
    .bind(&t.currency)
    .bind(t.register_price)
    .bind(t.renew_price)
    .bind(t.transfer_price)
    .bind(t.min_years)
    .bind(t.max_years)
    .bind(&t.registrar)
    .bind(t.active)
    .bind(t.grace_days)
    .bind(t.grace_fee)
    .bind(t.redemption_days)
    .bind(t.redemption_fee)
    .bind(t.id_protection_price)
    .bind(t.dns_management_price)
    .bind(t.epp_required)
    .bind(&t.tld_group)
    .bind(t.sort_order)
    .bind(t.allow_premium)
    .fetch_one(pool)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(d) if d.is_check_violation() || d.is_foreign_key_violation() => AppError::Validation("error.validation"),
        _ => db_err(e),
    })
}

pub async fn delete_tld(pool: &PgPool, tld: &str, currency: &str) -> AppResult<()> {
    let r = sqlx::query("DELETE FROM tld_pricing WHERE tld = $1 AND currency = $2")
        .bind(tld)
        .bind(currency)
        .execute(pool)
        .await
        .map_err(db_err)?;
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    Ok(())
}

// ---- Domains ----

pub struct NewOrder<'a> {
    pub customer_id: Uuid,
    pub name: &'a str,
    pub tld: &'a Tld,
    pub kind: &'a str,
    pub years: i32,
    pub nameservers: &'a [String],
    pub contact: &'a Value,
    pub privacy: bool,
    pub dns_management: bool,
    pub auth_code_sealed: Option<Vec<u8>>,
    /// Promo code (coupons with `applies_domains`).
    pub coupon: Option<&'a str>,
    /// Claim the product's free domain via this service or pending order item.
    pub free_service: Option<Uuid>,
    pub free_order_item: Option<Uuid>,
    /// Premium name: `tld` prices already hold the premium sell price; this
    /// is the yearly renewal sell price stored on the domain.
    pub premium_renew: Option<Decimal>,
    /// Validated per-TLD additional fields.
    pub extra_fields: Value,
}

/// Product free-domain rule reached through a service or an order item the
/// customer owns: (rule, eligible TLDs, eligible cycles, item cycle).
async fn free_rule(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    customer: Uuid,
    service: Option<Uuid>,
    item: Option<Uuid>,
) -> AppResult<Option<(String, Vec<String>, Vec<String>, String)>> {
    let row = if let Some(sid) = service {
        sqlx::query_as("SELECT p.free_domain, p.free_domain_tlds, p.free_domain_cycles, s.cycle FROM services s JOIN products p ON p.id = s.product_id
                        WHERE s.id = $1 AND s.customer_id = $2 AND s.status IN ('pending','active')")
            .bind(sid).bind(customer).fetch_optional(&mut **tx).await.map_err(db_err)?
    } else if let Some(iid) = item {
        sqlx::query_as("SELECT p.free_domain, p.free_domain_tlds, p.free_domain_cycles, oi.cycle FROM order_items oi JOIN orders o ON o.id = oi.order_id JOIN products p ON p.id = oi.product_id
                        WHERE oi.id = $1 AND o.customer_id = $2 AND o.status IN ('pending','active','completed')")
            .bind(iid).bind(customer).fetch_optional(&mut **tx).await.map_err(db_err)?
    } else {
        None
    };
    Ok(row)
}

/// Whether a product's free-domain rule covers this TLD and billing cycle.
pub fn free_domain_eligible(
    rule: &str,
    tlds: &[String],
    cycles: &[String],
    tld: &str,
    cycle: &str,
) -> bool {
    rule != "none"
        && (tlds.is_empty() || tlds.iter().any(|t| t.trim_start_matches('.') == tld))
        && (cycles.is_empty() || cycles.iter().any(|c| c == cycle))
}

/// Create a pending domain plus its finalized invoice in one transaction.
pub async fn create_order(
    pool: &PgPool,
    o: NewOrder<'_>,
) -> AppResult<(Domain, invoices::Invoice)> {
    if o.years < o.tld.min_years || o.years > o.tld.max_years {
        return Err(AppError::Validation("error.invalid_years"));
    }
    let years = if o.kind == "transfer" { 1 } else { o.years };
    let mut tx = pool.begin().await.map_err(db_err)?;
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO domains (id, customer_id, name, tld, kind, status, registrar, years, nameservers, contact, privacy, auth_code_sealed, dns_management,
                              premium, premium_renew_price, extra_fields)
         VALUES ($1,$2,$3,$4,$5,'pending',$6,$7,$8,$9,$10,$11,$12,$13,$14,$15)",
    )
    .bind(id)
    .bind(o.customer_id)
    .bind(o.name)
    .bind(&o.tld.tld)
    .bind(o.kind)
    .bind(&o.tld.registrar)
    .bind(years)
    .bind(o.nameservers)
    .bind(o.contact)
    .bind(o.privacy)
    .bind(o.auth_code_sealed)
    .bind(o.dns_management)
    .bind(o.premium_renew.is_some())
    .bind(o.premium_renew)
    .bind(&o.extra_fields)
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;
    let inv = invoices::create_draft(&mut tx, o.customer_id, &o.tld.currency, None).await?;
    let premium = o.premium_renew.is_some();
    let (desc, qty, unit) = if o.kind == "transfer" {
        (
            format!("Domain transfer: {} (+1 year)", o.name),
            Decimal::ONE,
            o.tld.transfer_price,
        )
    } else if let Some(renew) = o.premium_renew {
        // WHMCS: year 1 at premium register, remaining years at premium renew.
        (
            format!("Premium domain registration: {} ({} yr)", o.name, years),
            Decimal::ONE,
            crate::domain_pricing::premium_registration_total(o.tld.register_price, renew, years),
        )
    } else {
        (
            format!("Domain registration: {} ({} yr)", o.name, years),
            Decimal::from(years),
            o.tld.register_price,
        )
    };
    let mut items = vec![NewItem {
        description: desc,
        quantity: qty,
        unit_price: unit,
        tax_rate: Decimal::ZERO,
        service_id: None,
        period: None,
        auto_tax: true,
    }];
    if o.privacy && !o.tld.id_protection_price.is_zero() {
        items.push(NewItem {
            description: format!("ID protection: {}", o.name),
            quantity: Decimal::from(years),
            unit_price: o.tld.id_protection_price,
            tax_rate: Decimal::ZERO,
            service_id: None,
            period: None,
            auto_tax: true,
        });
    }
    if o.dns_management && !o.tld.dns_management_price.is_zero() {
        items.push(NewItem {
            description: format!("DNS management: {}", o.name),
            quantity: Decimal::from(years),
            unit_price: o.tld.dns_management_price,
            tax_rate: Decimal::ZERO,
            service_id: None,
            period: None,
            auto_tax: true,
        });
    }
    let first_year = if o.kind == "transfer" {
        o.tld.transfer_price
    } else {
        o.tld.register_price
    };
    let registration_total = unit * qty;
    let mut free = false;
    if o.free_service.is_some() || o.free_order_item.is_some() {
        // WHMCS: premium names cannot be claimed as a product free domain.
        if premium {
            return Err(AppError::Validation("error.domain_premium_not_free"));
        }
        let (rule, tlds, cycles, cyc) =
            free_rule(&mut tx, o.customer_id, o.free_service, o.free_order_item)
                .await?
                .ok_or(AppError::Validation("error.free_domain_not_eligible"))?;
        if !free_domain_eligible(&rule, &tlds, &cycles, &o.tld.tld, &cyc) {
            return Err(AppError::Validation("error.free_domain_not_eligible"));
        }
        let used: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM domains WHERE (free_with_service = $1 OR free_with_order_item = $2) AND status NOT IN ('cancelled','failed'))")
            .bind(o.free_service).bind(o.free_order_item).fetch_one(&mut *tx).await.map_err(db_err)?;
        if used {
            return Err(AppError::Conflict("error.free_domain_used"));
        }
        sqlx::query(
            "UPDATE domains SET free_with_service = $2, free_with_order_item = $3 WHERE id = $1",
        )
        .bind(id)
        .bind(o.free_service)
        .bind(o.free_order_item)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
        if first_year > Decimal::ZERO {
            items.push(NewItem {
                description: format!("Free domain (1 yr): {}", o.name),
                quantity: Decimal::ONE,
                unit_price: -first_year,
                tax_rate: Decimal::ZERO,
                service_id: None,
                period: None,
                auto_tax: true,
            });
        }
        free = true;
    }
    if let Some(code) = o.coupon.map(str::trim).filter(|c| !c.is_empty()) {
        let c =
            crate::coupons::lock_for_order(&mut tx, code, o.customer_id, &o.tld.currency).await?;
        if !c.applies_to_tld(&o.tld.tld) {
            return Err(AppError::Validation("error.coupon_not_applicable"));
        }
        let exp = invoices::exponent(&mut tx, &o.tld.currency).await?;
        let base = registration_total - if free { first_year } else { Decimal::ZERO };
        let d = crate::coupons::line_discount(&c.kind, c.value, base, exp);
        if d <= Decimal::ZERO {
            return Err(AppError::Validation("error.coupon_not_applicable"));
        }
        items.push(NewItem {
            description: format!("Promo {}", c.code),
            quantity: Decimal::ONE,
            unit_price: -d,
            tax_rate: Decimal::ZERO,
            service_id: None,
            period: None,
            auto_tax: true,
        });
        crate::coupons::redeem_domain(&mut tx, &c, o.customer_id, id, d).await?;
    }
    invoices::add_items(&mut tx, inv, &o.tld.currency, &items).await?;
    let invoice = invoices::finalize(&mut tx, inv, 7).await?;
    sqlx::query("UPDATE domains SET invoice_id = $2 WHERE id = $1")
        .bind(id)
        .bind(inv)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;
    let d = get(pool, id).await?.ok_or(AppError::NotFound)?;
    Ok((d, invoice))
}

pub async fn get(pool: &PgPool, id: Uuid) -> AppResult<Option<Domain>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS} FROM domains WHERE id = $1"
    )))
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(db_err)
}

pub async fn get_owned(pool: &PgPool, id: Uuid, customer_id: Uuid) -> AppResult<Domain> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS} FROM domains WHERE id = $1 AND customer_id = $2"
    )))
    .bind(id)
    .bind(customer_id)
    .fetch_optional(pool)
    .await
    .map_err(db_err)?
    .ok_or(AppError::NotFound)
}

/// True when a live record already holds the name.
pub async fn name_taken(pool: &PgPool, name: &str) -> AppResult<bool> {
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM domains WHERE lower(name) = lower($1) AND status NOT IN ('cancelled','failed')")
        .bind(name)
        .fetch_one(pool)
        .await
        .map_err(db_err)?;
    Ok(n > 0)
}

pub async fn list(
    pool: &PgPool,
    customer: Option<Uuid>,
    status: Option<&str>,
    q: Option<&str>,
    limit: i64,
    offset: i64,
) -> AppResult<(Vec<Domain>, i64)> {
    let q = q.map(|s| format!("%{}%", s.trim().to_lowercase()));
    let filter = "($1::uuid IS NULL OR customer_id = $1) AND ($2::text IS NULL OR status = $2) AND ($3::text IS NULL OR lower(name) LIKE $3)";
    let rows = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS} FROM domains WHERE {filter} ORDER BY created_at DESC LIMIT $4 OFFSET $5"
    )))
    .bind(customer)
    .bind(status)
    .bind(&q)
    .bind(limit)
    .bind(offset)
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    let total = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT count(*) FROM domains WHERE {filter}"
    )))
    .bind(customer)
    .bind(status)
    .bind(&q)
    .fetch_one(pool)
    .await
    .map_err(db_err)?;
    Ok((rows, total))
}

pub async fn set_nameservers(pool: &PgPool, id: Uuid, ns: &[String]) -> AppResult<()> {
    sqlx::query("UPDATE domains SET nameservers = $2, updated_at = now() WHERE id = $1")
        .bind(id)
        .bind(ns)
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(())
}

pub async fn set_contact(pool: &PgPool, id: Uuid, contact: &Value, privacy: bool) -> AppResult<()> {
    sqlx::query("UPDATE domains SET contact = $2, privacy = $3, updated_at = now() WHERE id = $1")
        .bind(id)
        .bind(contact)
        .bind(privacy)
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(())
}

pub async fn set_auto_renew(pool: &PgPool, id: Uuid, on: bool) -> AppResult<()> {
    sqlx::query("UPDATE domains SET auto_renew = $2, updated_at = now() WHERE id = $1")
        .bind(id)
        .bind(on)
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(())
}

pub async fn admin_update(
    pool: &PgPool,
    id: Uuid,
    status: Option<&str>,
    expires_on: Option<Date>,
    auto_renew: Option<bool>,
) -> AppResult<Domain> {
    if status.is_some_and(|s| !STATUSES.contains(&s)) {
        return Err(AppError::Validation("error.validation"));
    }
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "UPDATE domains SET status = COALESCE($2, status), expires_on = COALESCE($3, expires_on), auto_renew = COALESCE($4, auto_renew),
           updated_at = now() WHERE id = $1 RETURNING {COLS}"
    )))
    .bind(id)
    .bind(status)
    .bind(expires_on)
    .bind(auto_renew)
    .fetch_optional(pool)
    .await
    .map_err(db_err)?
    .ok_or(AppError::NotFound)
}

/// Pending orders whose invoice is paid, with the sealed EPP code.
pub async fn paid_pending(pool: &PgPool) -> AppResult<Vec<(Domain, Option<Vec<u8>>)>> {
    let ds: Vec<Domain> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {} FROM domains d JOIN invoices i ON i.id = d.invoice_id WHERE d.status = 'pending' AND i.status = 'paid' ORDER BY d.created_at LIMIT 100",
        COLS.split(", ").map(|c| format!("d.{}", c.trim())).collect::<Vec<_>>().join(", ")
    )))
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    let mut out = Vec::with_capacity(ds.len());
    for d in ds {
        let a: Option<Vec<u8>> =
            sqlx::query_scalar("SELECT auth_code_sealed FROM domains WHERE id = $1")
                .bind(d.id)
                .fetch_one(pool)
                .await
                .map_err(db_err)?;
        out.push((d, a));
    }
    Ok(out)
}

pub async fn mark_active(
    pool: &PgPool,
    id: Uuid,
    registered_on: Date,
    expires_on: Date,
) -> AppResult<()> {
    sqlx::query(
        "UPDATE domains SET status = 'active', registered_on = $2, expires_on = $3, last_error = NULL, auth_code_sealed = NULL, updated_at = now() WHERE id = $1",
    )
    .bind(id)
    .bind(registered_on)
    .bind(expires_on)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(())
}

/// Record a registrar failure; `fatal` moves the order to `failed`.
pub async fn mark_error(pool: &PgPool, id: Uuid, err: &str, fatal: bool) -> AppResult<()> {
    sqlx::query("UPDATE domains SET last_error = left($2, 500), status = CASE WHEN $3 THEN 'failed' ELSE status END, updated_at = now() WHERE id = $1")
        .bind(id)
        .bind(err)
        .bind(fatal)
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(())
}

/// Create a renewal invoice for the domain's current term (idempotent per
/// term: returns `None` if one already exists).
pub async fn create_renewal(
    pool: &PgPool,
    d: &Domain,
    t: &Tld,
    years: i32,
) -> AppResult<Option<invoices::Invoice>> {
    let exp = d
        .expires_on
        .ok_or(AppError::Validation("error.domain_not_active"))?;
    if years < 1 || years > t.max_years {
        return Err(AppError::Validation("error.invalid_years"));
    }
    let mut tx = pool.begin().await.map_err(db_err)?;
    let rid: Option<Uuid> = sqlx::query_scalar("INSERT INTO domain_renewals (domain_id, years, for_expiry) VALUES ($1,$2,$3) ON CONFLICT DO NOTHING RETURNING id")
        .bind(d.id)
        .bind(years)
        .bind(exp)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db_err)?;
    let Some(rid) = rid else {
        return Ok(None);
    };
    let inv = invoices::create_draft(&mut tx, d.customer_id, &t.currency, None).await?;
    let end = add_years(exp, years);
    let renew_price = d.premium_renew_price.unwrap_or(t.renew_price);
    let mut items = vec![NewItem {
        description: format!("Domain renewal: {} ({} yr, until {end})", d.name, years),
        quantity: Decimal::from(years),
        unit_price: renew_price,
        tax_rate: Decimal::ZERO,
        service_id: None,
        period: None,
        auto_tax: true,
    }];
    if d.privacy && !t.id_protection_price.is_zero() {
        items.push(NewItem {
            description: format!("ID protection: {}", d.name),
            quantity: Decimal::from(years),
            unit_price: t.id_protection_price,
            tax_rate: Decimal::ZERO,
            service_id: None,
            period: None,
            auto_tax: true,
        });
    }
    if d.dns_management && !t.dns_management_price.is_zero() {
        items.push(NewItem {
            description: format!("DNS management: {}", d.name),
            quantity: Decimal::from(years),
            unit_price: t.dns_management_price,
            tax_rate: Decimal::ZERO,
            service_id: None,
            period: None,
            auto_tax: true,
        });
    }
    // Free domain renewing with its hosting (rule `on_renewal`, service still active).
    let free_renew: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM domains dm JOIN services s ON s.id = dm.free_with_service OR (dm.free_with_service IS NULL AND s.order_item_id = dm.free_with_order_item)
         JOIN products p ON p.id = s.product_id WHERE dm.id = $1 AND s.status = 'active' AND p.free_domain = 'on_renewal'
           AND (cardinality(p.free_domain_tlds) = 0 OR dm.tld = ANY(p.free_domain_tlds)))",
    )
    .bind(d.id)
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;
    if free_renew && renew_price > Decimal::ZERO {
        items.push(NewItem {
            description: format!("Free domain renewal (1 yr): {}", d.name),
            quantity: Decimal::ONE,
            unit_price: -renew_price,
            tax_rate: Decimal::ZERO,
            service_id: None,
            period: None,
            auto_tax: true,
        });
    }
    let fee = late_fee(&d.status, t);
    if !fee.is_zero() {
        let label = if d.status == "redemption" {
            "Redemption (restore) fee"
        } else {
            "Late renewal (grace) fee"
        };
        items.push(NewItem {
            description: format!("{label}: {}", d.name),
            quantity: Decimal::ONE,
            unit_price: fee,
            tax_rate: Decimal::ZERO,
            service_id: None,
            period: None,
            auto_tax: true,
        });
        sqlx::query("UPDATE domain_renewals SET late_fee = $2 WHERE id = $1")
            .bind(rid)
            .bind(fee)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
    }
    invoices::add_items(&mut tx, inv, &t.currency, &items).await?;
    let invoice = invoices::finalize(&mut tx, inv, 7).await?;
    sqlx::query("UPDATE domain_renewals SET invoice_id = $2 WHERE id = $1")
        .bind(rid)
        .bind(inv)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;
    Ok(Some(invoice))
}

/// Active auto-renew domains expiring within `days` without a renewal for
/// the current term.
pub async fn due_auto_renew(pool: &PgPool, today: Date, days: i64) -> AppResult<Vec<Domain>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS} FROM domains d WHERE status = 'active' AND auto_renew AND expires_on <= $1::date + $2::int
           AND NOT EXISTS (SELECT 1 FROM domain_renewals r WHERE r.domain_id = d.id AND r.for_expiry = d.expires_on) LIMIT 500"
    )))
    .bind(today)
    .bind(days as i32)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct PaidRenewal {
    pub id: Uuid,
    pub domain_id: Uuid,
    pub years: i32,
    pub for_expiry: Date,
}

pub async fn paid_renewals(pool: &PgPool) -> AppResult<Vec<PaidRenewal>> {
    sqlx::query_as(
        "SELECT r.id, r.domain_id, r.years, r.for_expiry FROM domain_renewals r JOIN invoices i ON i.id = r.invoice_id
         WHERE r.applied_at IS NULL AND i.status = 'paid' ORDER BY r.created_at LIMIT 100",
    )
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

pub async fn apply_renewal(pool: &PgPool, r: &PaidRenewal, new_expiry: Date) -> AppResult<()> {
    let mut tx = pool.begin().await.map_err(db_err)?;
    sqlx::query("UPDATE domain_renewals SET applied_at = now() WHERE id = $1")
        .bind(r.id)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    sqlx::query("UPDATE domains SET expires_on = $2, status = 'active', last_error = NULL, updated_at = now() WHERE id = $1")
        .bind(r.domain_id)
        .bind(new_expiry)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;
    Ok(())
}

type RenewalRow = (Uuid, i32, Date, Option<Uuid>, Option<OffsetDateTime>);

#[allow(clippy::type_complexity)]
pub async fn renewals(pool: &PgPool, domain_id: Uuid) -> AppResult<Vec<Value>> {
    let rows: Vec<RenewalRow> =
        sqlx::query_as("SELECT id, years, for_expiry, invoice_id, applied_at FROM domain_renewals WHERE domain_id = $1 ORDER BY created_at DESC")
            .bind(domain_id)
            .fetch_all(pool)
            .await
            .map_err(db_err)?;
    Ok(rows
        .into_iter()
        .map(|(id, years, for_expiry, invoice_id, applied)| serde_json::json!({"id": id, "years": years, "for_expiry": for_expiry, "invoice_id": invoice_id, "applied": applied.is_some()}))
        .collect())
}

/// Fee added to a renewal raised while the domain is past expiry.
pub fn late_fee(status: &str, t: &Tld) -> Decimal {
    match status {
        "grace" => t.grace_fee,
        "redemption" => t.redemption_fee,
        _ => Decimal::ZERO,
    }
}

/// Expected renewal subtotal for `years` (base renew + enabled paid add-ons +
/// grace/redemption fee). Matches [`create_renewal`] line items except free-domain
/// credits (those need a live service check).
pub fn renew_total(d: &Domain, t: &Tld, years: i32) -> Decimal {
    let y = Decimal::from(years.max(1));
    let renew_price = d.premium_renew_price.unwrap_or(t.renew_price);
    let mut total = renew_price * y;
    if d.privacy && !t.id_protection_price.is_zero() {
        total += t.id_protection_price * y;
    }
    if d.dns_management && !t.dns_management_price.is_zero() {
        total += t.dns_management_price * y;
    }
    total + late_fee(&d.status, t)
}

/// Lifecycle state for a domain `days_past` days after its expiry date:
/// active → grace → redemption → expired (WHMCS-style).
pub fn lapse_status(days_past: i64, grace_days: i32, redemption_days: i32) -> &'static str {
    if days_past <= 0 {
        "active"
    } else if days_past <= grace_days as i64 {
        "grace"
    } else if days_past <= (grace_days + redemption_days) as i64 {
        "redemption"
    } else {
        "expired"
    }
}

/// Move lapsed domains through grace → redemption → expired using the TLD's
/// periods (defaults 30/30 when the TLD is no longer priced). Returns how
/// many rows changed status.
pub async fn expire_overdue(pool: &PgPool, today: Date) -> AppResult<u64> {
    let r = sqlx::query(
        "WITH p AS (
           SELECT d.id, ($1::date - d.expires_on) AS past,
                  COALESCE((SELECT grace_days FROM tld_pricing t WHERE t.tld = d.tld ORDER BY currency LIMIT 1), 30) AS g,
                  COALESCE((SELECT redemption_days FROM tld_pricing t WHERE t.tld = d.tld ORDER BY currency LIMIT 1), 30) AS r
           FROM domains d WHERE d.status IN ('active','grace','redemption') AND d.expires_on < $1)
         UPDATE domains d SET status = CASE WHEN p.past <= p.g THEN 'grace' WHEN p.past <= p.g + p.r THEN 'redemption' ELSE 'expired' END,
                updated_at = now()
         FROM p WHERE p.id = d.id
           AND d.status IS DISTINCT FROM (CASE WHEN p.past <= p.g THEN 'grace' WHEN p.past <= p.g + p.r THEN 'redemption' ELSE 'expired' END)",
    )
    .bind(today)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(r.rows_affected())
}

// ---- DNS records ----

pub const DNS_TYPES: &[&str] = &[
    "A", "AAAA", "CNAME", "MX", "TXT", "SRV", "CAA", "NS", "URL", "FRAME",
];

#[derive(Debug, Clone, FromRow, Serialize, Deserialize, PartialEq)]
pub struct DnsRecord {
    #[serde(default = "Uuid::nil")]
    pub id: Uuid,
    pub rtype: String,
    pub host: String,
    pub value: String,
    #[serde(default = "ttl_default")]
    pub ttl: i32,
    #[serde(default)]
    pub priority: Option<i32>,
}
fn ttl_default() -> i32 {
    3600
}

/// Validate one record (type, host label, value shape, TTL, MX/SRV priority).
pub fn validate_dns(r: &DnsRecord) -> AppResult<DnsRecord> {
    let bad = || AppError::Validation("error.invalid_dns_record");
    let rtype = r.rtype.trim().to_ascii_uppercase();
    if !DNS_TYPES.contains(&rtype.as_str()) {
        return Err(bad());
    }
    let host = r.host.trim().trim_end_matches('.').to_ascii_lowercase();
    let host = if host.is_empty() {
        "@".to_string()
    } else {
        host
    };
    let host_ok = host == "@"
        || host.split('.').all(|l| {
            !l.is_empty()
                && l.len() <= 63
                && (l == "*"
                    || l.bytes()
                        .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_'))
        });
    if !host_ok || host.len() > 253 {
        return Err(bad());
    }
    let value = r.value.trim().to_string();
    if value.is_empty() || value.len() > 2048 || value.chars().any(|c| c.is_control()) {
        return Err(bad());
    }
    let ok = match rtype.as_str() {
        "A" => value.parse::<std::net::Ipv4Addr>().is_ok(),
        "AAAA" => value.parse::<std::net::Ipv6Addr>().is_ok(),
        "CNAME" | "NS" | "MX" => value.contains('.') && !value.contains(' '),
        "URL" | "FRAME" => value.starts_with("https://") || value.starts_with("http://"),
        _ => true,
    };
    if !ok || !(60..=604_800).contains(&r.ttl) {
        return Err(bad());
    }
    let needs_prio = matches!(rtype.as_str(), "MX" | "SRV");
    let priority = if needs_prio {
        Some(r.priority.unwrap_or(10))
    } else {
        None
    };
    if priority.is_some_and(|p| !(0..=65_535).contains(&p)) {
        return Err(bad());
    }
    Ok(DnsRecord {
        id: r.id,
        rtype,
        host,
        value,
        ttl: r.ttl,
        priority,
    })
}

pub async fn dns_records(pool: &PgPool, domain_id: Uuid) -> AppResult<Vec<DnsRecord>> {
    sqlx::query_as("SELECT id, rtype, host, value, ttl, priority FROM domain_dns_records WHERE domain_id = $1 ORDER BY rtype, host, created_at")
        .bind(domain_id)
        .fetch_all(pool)
        .await
        .map_err(db_err)
}

/// Replace the whole zone atomically (max 200 records).
pub async fn replace_dns(
    pool: &PgPool,
    domain_id: Uuid,
    records: &[DnsRecord],
) -> AppResult<Vec<DnsRecord>> {
    if records.len() > 200 {
        return Err(AppError::Validation("error.too_many_records"));
    }
    let clean: Vec<DnsRecord> = records.iter().map(validate_dns).collect::<AppResult<_>>()?;
    let mut tx = pool.begin().await.map_err(db_err)?;
    sqlx::query("DELETE FROM domain_dns_records WHERE domain_id = $1")
        .bind(domain_id)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    for r in &clean {
        sqlx::query("INSERT INTO domain_dns_records (domain_id, rtype, host, value, ttl, priority) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(domain_id)
            .bind(&r.rtype)
            .bind(&r.host)
            .bind(&r.value)
            .bind(r.ttl)
            .bind(r.priority)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
    }
    tx.commit().await.map_err(db_err)?;
    dns_records(pool, domain_id).await
}

pub async fn set_flags(
    pool: &PgPool,
    id: Uuid,
    dns_management: Option<bool>,
    registrar_lock: Option<bool>,
    privacy: Option<bool>,
) -> AppResult<()> {
    sqlx::query(
        "UPDATE domains SET dns_management = COALESCE($2, dns_management), registrar_lock = COALESCE($3, registrar_lock),
           privacy = COALESCE($4, privacy), updated_at = now() WHERE id = $1",
    )
    .bind(id)
    .bind(dns_management)
    .bind(registrar_lock)
    .bind(privacy)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(())
}

pub async fn set_dnssec(pool: &PgPool, id: Uuid, enabled: bool) -> AppResult<()> {
    sqlx::query("UPDATE domains SET dnssec = $2, updated_at = now() WHERE id = $1")
        .bind(id)
        .bind(enabled)
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(())
}

// ---- DNSSEC DS records ----

/// Common DNSSEC algorithms offered in the DS editor (IANA registry).
pub const DS_ALGORITHMS: &[(u8, &str)] = &[
    (8, "RSA/SHA-256"),
    (13, "ECDSA P-256 SHA-256"),
    (14, "ECDSA P-384 SHA-384"),
    (15, "Ed25519"),
    (16, "Ed448"),
];

/// Common DS digest types (IANA registry).
pub const DS_DIGEST_TYPES: &[(u8, &str)] = &[(1, "SHA-1"), (2, "SHA-256"), (4, "SHA-384")];

#[derive(Debug, Clone, FromRow, Serialize, Deserialize, PartialEq)]
pub struct DsRecord {
    #[serde(default = "Uuid::nil")]
    pub id: Uuid,
    pub key_tag: i32,
    pub algorithm: i32,
    pub digest_type: i32,
    pub digest: String,
}

/// Validate one DS record (key tag, algorithm, digest type, hex digest).
pub fn validate_ds(r: &DsRecord) -> AppResult<DsRecord> {
    let bad = || AppError::Validation("error.invalid_ds_record");
    if !(0..=65_535).contains(&r.key_tag) {
        return Err(bad());
    }
    if !(1..=255).contains(&r.algorithm) || !(1..=255).contains(&r.digest_type) {
        return Err(bad());
    }
    let digest = r.digest.trim().to_ascii_uppercase().replace(' ', "");
    if digest.len() < 8 || digest.len() > 256 || !digest.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(bad());
    }
    // Digest length hints for common types (SHA-1 / SHA-256 / SHA-384 hex).
    let len_ok = match r.digest_type {
        1 => digest.len() == 40,
        2 => digest.len() == 64,
        4 => digest.len() == 96,
        _ => true,
    };
    if !len_ok {
        return Err(bad());
    }
    Ok(DsRecord {
        id: r.id,
        key_tag: r.key_tag,
        algorithm: r.algorithm,
        digest_type: r.digest_type,
        digest,
    })
}

pub async fn ds_records(pool: &PgPool, domain_id: Uuid) -> AppResult<Vec<DsRecord>> {
    sqlx::query_as(
        "SELECT id, key_tag, algorithm, digest_type, digest FROM domain_ds_records \
         WHERE domain_id = $1 ORDER BY key_tag, algorithm, digest_type, created_at",
    )
    .bind(domain_id)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

/// Replace all DS records atomically (max 20).
pub async fn replace_ds(
    pool: &PgPool,
    domain_id: Uuid,
    records: &[DsRecord],
) -> AppResult<Vec<DsRecord>> {
    if records.len() > 20 {
        return Err(AppError::Validation("error.too_many_records"));
    }
    let clean: Vec<DsRecord> = records.iter().map(validate_ds).collect::<AppResult<_>>()?;
    let mut seen = std::collections::BTreeSet::new();
    for r in &clean {
        if !seen.insert((r.key_tag, r.algorithm, r.digest_type, r.digest.clone())) {
            return Err(AppError::Validation("error.invalid_ds_record"));
        }
    }
    let mut tx = pool.begin().await.map_err(db_err)?;
    sqlx::query("DELETE FROM domain_ds_records WHERE domain_id = $1")
        .bind(domain_id)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    for r in &clean {
        sqlx::query(
            "INSERT INTO domain_ds_records (domain_id, key_tag, algorithm, digest_type, digest) \
             VALUES ($1,$2,$3,$4,$5)",
        )
        .bind(domain_id)
        .bind(r.key_tag)
        .bind(r.algorithm)
        .bind(r.digest_type)
        .bind(&r.digest)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    }
    tx.commit().await.map_err(db_err)?;
    ds_records(pool, domain_id).await
}

pub async fn set_admin_notes(pool: &PgPool, id: Uuid, notes: &str) -> AppResult<()> {
    sqlx::query(
        "UPDATE domains SET admin_notes = left($2, 5000), updated_at = now() WHERE id = $1",
    )
    .bind(id)
    .bind(notes)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(())
}

/// Record a registrar sync result.
pub async fn mark_synced(
    pool: &PgPool,
    id: Uuid,
    expires_on: Date,
    status: Option<&str>,
    err: Option<&str>,
) -> AppResult<()> {
    sqlx::query(
        "UPDATE domains SET expires_on = $2, status = COALESCE($3, status), last_error = $4, synced_at = now(), updated_at = now() WHERE id = $1",
    )
    .bind(id)
    .bind(expires_on)
    .bind(status)
    .bind(err)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(())
}

/// Live domains least recently synced (for the daily registrar sync).
///
/// `stale_hours` is how old a successful sync may be before the domain is
/// picked again (WHMCS-style domain sync cadence).
pub async fn sync_batch(pool: &PgPool, limit: i64, stale_hours: i64) -> AppResult<Vec<Domain>> {
    let hours = stale_hours.clamp(1, 168) as i32;
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS} FROM domains WHERE status IN ('active','grace','redemption','transferring')
           AND (synced_at IS NULL OR synced_at < now() - make_interval(hours => $2))
         ORDER BY synced_at NULLS FIRST LIMIT $1"
    )))
    .bind(limit)
    .bind(hours)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

/// Registrar-sync coverage for live domains: never synced, due again, or fresh.
pub async fn sync_status_counts(pool: &PgPool, stale_hours: i64) -> AppResult<(i64, i64, i64)> {
    let hours = stale_hours.clamp(1, 168) as i32;
    sqlx::query_as(
        "SELECT
            count(*) FILTER (WHERE synced_at IS NULL),
            count(*) FILTER (WHERE synced_at IS NOT NULL AND synced_at < now() - make_interval(hours => $1)),
            count(*) FILTER (WHERE synced_at IS NOT NULL AND synced_at >= now() - make_interval(hours => $1))
         FROM domains WHERE status IN ('active','grace','redemption','transferring')",
    )
    .bind(hours)
    .fetch_one(pool)
    .await
    .map_err(db_err)
}

/// Bulk TLD price adjustment by `percent` (e.g. 10 = +10%), rounded to 2 dp.
/// Only the given TLDs (all when empty) and currency (all when None).
pub async fn bulk_adjust_prices(
    pool: &PgPool,
    tlds: &[String],
    currency: Option<&str>,
    percent: Decimal,
) -> AppResult<u64> {
    if percent <= Decimal::from(-100) || percent > Decimal::from(1000) {
        return Err(AppError::Validation("error.validation"));
    }
    let f = Decimal::ONE + percent / Decimal::from(100);
    let r = sqlx::query(
        "UPDATE tld_pricing SET register_price = round(register_price * $1, 2), renew_price = round(renew_price * $1, 2),
           transfer_price = round(transfer_price * $1, 2)
         WHERE (cardinality($2::text[]) = 0 OR tld = ANY($2)) AND ($3::text IS NULL OR currency = upper($3))",
    )
    .bind(f)
    .bind(tlds)
    .bind(currency)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(r.rows_affected())
}

/// Copy every TLD price from `from` currency into `to` at `rate`, keeping
/// existing rows for `to` unless `overwrite`.
pub async fn copy_currency(
    pool: &PgPool,
    from: &str,
    to: &str,
    rate: Decimal,
    overwrite: bool,
) -> AppResult<u64> {
    if rate <= Decimal::ZERO {
        return Err(AppError::Validation("error.validation"));
    }
    let r = sqlx::query(
        "INSERT INTO tld_pricing (tld, currency, register_price, renew_price, transfer_price, min_years, max_years, registrar, active,
           grace_days, grace_fee, redemption_days, redemption_fee, id_protection_price, dns_management_price, epp_required, tld_group, sort_order, allow_premium)
         SELECT tld, upper($2), round(register_price*$3,2), round(renew_price*$3,2), round(transfer_price*$3,2), min_years, max_years, registrar, active,
           grace_days, round(grace_fee*$3,2), redemption_days, round(redemption_fee*$3,2), round(id_protection_price*$3,2), round(dns_management_price*$3,2),
           epp_required, tld_group, sort_order, allow_premium
         FROM tld_pricing WHERE currency = upper($1)
         ON CONFLICT (tld, currency) DO UPDATE SET register_price = EXCLUDED.register_price, renew_price = EXCLUDED.renew_price,
           transfer_price = EXCLUDED.transfer_price, grace_fee = EXCLUDED.grace_fee, redemption_fee = EXCLUDED.redemption_fee,
           id_protection_price = EXCLUDED.id_protection_price, dns_management_price = EXCLUDED.dns_management_price,
           allow_premium = EXCLUDED.allow_premium
         WHERE $4",
    )
    .bind(from)
    .bind(to)
    .bind(rate)
    .bind(overwrite)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(r.rows_affected())
}

/// One TLD price-list key (`tld` + `currency`) for bulk field edits.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct TldKey {
    pub tld: String,
    pub currency: String,
}

/// Optional field patch applied to every matching TLD price row (WHMCS
/// "with selected…" on Domain Pricing). At least one field must be set.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct TldBulkPatch {
    pub active: Option<bool>,
    pub allow_premium: Option<bool>,
    pub epp_required: Option<bool>,
    pub registrar: Option<String>,
    pub tld_group: Option<String>,
    pub grace_days: Option<i32>,
    pub redemption_days: Option<i32>,
}

impl TldBulkPatch {
    pub fn validate(&self) -> AppResult<()> {
        let any = self.active.is_some()
            || self.allow_premium.is_some()
            || self.epp_required.is_some()
            || self.registrar.is_some()
            || self.tld_group.is_some()
            || self.grace_days.is_some()
            || self.redemption_days.is_some();
        if !any {
            return Err(AppError::Validation("error.validation"));
        }
        if let Some(g) = self.tld_group.as_deref() {
            if !matches!(g, "" | "hot" | "new" | "sale") {
                return Err(AppError::Validation("error.validation"));
            }
        }
        if let Some(d) = self.grace_days {
            if !(0..=90).contains(&d) {
                return Err(AppError::Validation("error.validation"));
            }
        }
        if let Some(d) = self.redemption_days {
            if !(0..=90).contains(&d) {
                return Err(AppError::Validation("error.validation"));
            }
        }
        if let Some(r) = self.registrar.as_deref() {
            let ok = !r.is_empty()
                && r.len() <= 64
                && r.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
            if !ok {
                return Err(AppError::Validation("error.validation"));
            }
        }
        Ok(())
    }
}

/// Per-key outcome of [`bulk_edit_tlds`].
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TldBulkResult {
    pub tld: String,
    pub currency: String,
    pub ok: bool,
}

/// Apply [`TldBulkPatch`] to every `(tld, currency)` in `keys`. Missing rows
/// are reported as `ok: false`; returns `(updated_count, per_key)`.
pub async fn bulk_edit_tlds(
    pool: &PgPool,
    keys: &[TldKey],
    patch: &TldBulkPatch,
) -> AppResult<(u64, Vec<TldBulkResult>)> {
    patch.validate()?;
    if keys.is_empty() || keys.len() > 500 {
        return Err(AppError::Validation("error.validation"));
    }
    let mut n = 0u64;
    let mut results = Vec::with_capacity(keys.len());
    let mut tx = pool.begin().await.map_err(db_err)?;
    for k in keys {
        let tld = k.tld.trim().trim_start_matches('.').to_ascii_lowercase();
        let cur = k.currency.trim().to_ascii_uppercase();
        if tld.is_empty() || cur.len() != 3 {
            return Err(AppError::Validation("error.validation"));
        }
        let r = sqlx::query(
            "UPDATE tld_pricing SET
               active = COALESCE($3, active),
               allow_premium = COALESCE($4, allow_premium),
               epp_required = COALESCE($5, epp_required),
               registrar = COALESCE($6, registrar),
               tld_group = COALESCE($7, tld_group),
               grace_days = COALESCE($8, grace_days),
               redemption_days = COALESCE($9, redemption_days)
             WHERE tld = $1 AND currency = $2",
        )
        .bind(&tld)
        .bind(&cur)
        .bind(patch.active)
        .bind(patch.allow_premium)
        .bind(patch.epp_required)
        .bind(patch.registrar.as_deref())
        .bind(patch.tld_group.as_deref())
        .bind(patch.grace_days)
        .bind(patch.redemption_days)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
        let ok = r.rows_affected() > 0;
        if ok {
            n += 1;
        }
        results.push(TldBulkResult {
            tld,
            currency: cur,
            ok,
        });
    }
    tx.commit().await.map_err(db_err)?;
    Ok((n, results))
}

/// Smallest reminder threshold covering `days_left` (thresholds ascending
/// or not; `None` if outside all of them or already expired).
pub fn threshold(days_left: i64, thresholds: &[i64]) -> Option<i64> {
    if days_left < 0 {
        return None;
    }
    thresholds.iter().copied().filter(|t| days_left <= *t).min()
}

/// Claim a reminder slot; true the first time only.
pub async fn claim_reminder(pool: &PgPool, d: &Domain, days_before: i64) -> AppResult<bool> {
    let Some(exp) = d.expires_on else {
        return Ok(false);
    };
    let r = sqlx::query("INSERT INTO domain_reminders (domain_id, for_expiry, days_before) VALUES ($1,$2,$3) ON CONFLICT DO NOTHING")
        .bind(d.id)
        .bind(exp)
        .bind(days_before as i32)
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(r.rows_affected() == 1)
}

pub async fn expiring(pool: &PgPool, today: Date, within: i64) -> AppResult<Vec<Domain>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("SELECT {COLS} FROM domains WHERE status = 'active' AND expires_on >= $1 AND expires_on <= $1::date + $2::int")))
        .bind(today)
        .bind(within as i32)
        .fetch_all(pool)
        .await
        .map_err(db_err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;
    #[test]
    fn bulk_patch_validation() {
        assert!(TldBulkPatch::default().validate().is_err());
        assert!(TldBulkPatch {
            active: Some(true),
            ..Default::default()
        }
        .validate()
        .is_ok());
        assert!(TldBulkPatch {
            tld_group: Some("weird".into()),
            ..Default::default()
        }
        .validate()
        .is_err());
        assert!(TldBulkPatch {
            grace_days: Some(91),
            ..Default::default()
        }
        .validate()
        .is_err());
        assert!(TldBulkPatch {
            allow_premium: Some(false),
            tld_group: Some("hot".into()),
            grace_days: Some(30),
            ..Default::default()
        }
        .validate()
        .is_ok());
    }
    #[test]
    fn names() {
        assert_eq!(
            normalize(" Example.CO.uk. ").unwrap(),
            ("example.co.uk".into(), "co.uk".into())
        );
        assert!(normalize("nodot").is_err());
        assert!(normalize("-bad.com").is_err());
        assert!(normalize("a..com").is_err());
        assert!(normalize("sp ace.com").is_err());
        assert!(normalize_ns(&["ns1.x.io".into()]).is_err());
        assert_eq!(
            normalize_ns(&["NS1.x.io".into(), "ns1.x.io".into(), "ns2.x.io".into()])
                .unwrap()
                .len(),
            2
        );
        assert!(normalize_ns(&[]).unwrap().is_empty());
    }
    #[test]
    fn lapse_and_dns() {
        assert_eq!(lapse_status(0, 30, 30), "active");
        assert_eq!(lapse_status(1, 30, 30), "grace");
        assert_eq!(lapse_status(31, 30, 30), "redemption");
        assert_eq!(lapse_status(61, 30, 30), "expired");
        assert_eq!(lapse_status(5, 0, 30), "redemption");
        let r = |t: &str, h: &str, v: &str| DnsRecord {
            id: Uuid::nil(),
            rtype: t.into(),
            host: h.into(),
            value: v.into(),
            ttl: 3600,
            priority: None,
        };
        assert_eq!(validate_dns(&r("a", "", "1.2.3.4")).unwrap().host, "@");
        assert!(validate_dns(&r("A", "www", "1.2.3")).is_err());
        assert!(validate_dns(&r("AAAA", "v6", "2001:db8::1")).is_ok());
        assert_eq!(
            validate_dns(&r("CNAME", "www", "cdn.example.com."))
                .unwrap()
                .rtype,
            "CNAME"
        );
        assert!(validate_dns(&r("CNAME", "www", "nospace")).is_err());
        assert_eq!(
            validate_dns(&r("MX", "@", "mx.example.com"))
                .unwrap()
                .priority,
            Some(10)
        );
        assert!(validate_dns(&r("TXT", "_dmarc", "v=DMARC1; p=none")).is_ok());
        assert!(validate_dns(&r("URL", "go", "javascript:alert(1)")).is_err());
        assert!(validate_dns(&r("BOGUS", "@", "x")).is_err());
        assert!(validate_dns(&r("A", "bad host", "1.1.1.1")).is_err());
        assert!(validate_dns(&r("TXT", "@", "a\nb")).is_err());
        let ds = |tag, alg, dt, dig: &str| DsRecord {
            id: Uuid::nil(),
            key_tag: tag,
            algorithm: alg,
            digest_type: dt,
            digest: dig.into(),
        };
        assert_eq!(
            validate_ds(&ds(
                2371,
                13,
                2,
                "1a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d5e6f708192a3b4c5d6e7f809"
            ))
            .unwrap()
            .digest
            .len(),
            64
        );
        assert!(validate_ds(&ds(2371, 13, 2, "not-hex")).is_err());
        assert!(validate_ds(&ds(2371, 13, 2, "abcd")).is_err());
        assert!(validate_ds(&ds(-1, 13, 2, &"aa".repeat(32))).is_err());
    }
    #[test]
    fn dates_and_thresholds() {
        assert_eq!(add_years(date!(2024 - 02 - 29), 1), date!(2025 - 02 - 28));
        assert_eq!(add_years(date!(2026 - 10 - 29), 2), date!(2028 - 10 - 29));
        assert_eq!(threshold(5, &[30, 7, 1]), Some(7));
        assert_eq!(threshold(0, &[30, 7, 1]), Some(1));
        assert_eq!(threshold(40, &[30, 7, 1]), None);
        assert_eq!(threshold(-1, &[30, 7, 1]), None);
    }
    #[test]
    fn renew_total_includes_privacy_and_late_fee() {
        let t = Tld {
            tld: "com".into(),
            currency: "EUR".into(),
            register_price: Decimal::new(10, 0),
            renew_price: Decimal::new(12, 0),
            transfer_price: Decimal::new(10, 0),
            min_years: 1,
            max_years: 10,
            registrar: "mock".into(),
            active: true,
            grace_days: 30,
            grace_fee: Decimal::new(5, 0),
            redemption_days: 30,
            redemption_fee: Decimal::new(80, 0),
            id_protection_price: Decimal::new(250, 2),
            dns_management_price: Decimal::new(1, 0),
            epp_required: true,
            tld_group: String::new(),
            sort_order: 0,
        };
        let mut d = Domain {
            id: Uuid::nil(),
            customer_id: Uuid::nil(),
            name: "example.com".into(),
            tld: "com".into(),
            kind: "register".into(),
            status: "active".into(),
            registrar: "mock".into(),
            years: 1,
            registered_on: None,
            expires_on: None,
            auto_renew: true,
            nameservers: vec![],
            contact: Value::Null,
            privacy: true,
            invoice_id: None,
            last_error: None,
            created_at: OffsetDateTime::UNIX_EPOCH,
            dns_management: false,
            registrar_lock: true,
            admin_notes: String::new(),
            synced_at: None,
            premium: false,
            premium_renew_price: None,
            extra_fields: Value::Null,
        };
        // 12 renew + 2.50 privacy.
        assert_eq!(renew_total(&d, &t, 1), Decimal::new(1450, 2));
        d.dns_management = true;
        assert_eq!(renew_total(&d, &t, 2), Decimal::new(3100, 2)); // 2×(12+2.50+1)
        d.status = "grace".into();
        assert_eq!(renew_total(&d, &t, 1), Decimal::new(2050, 2)); // +5 grace
        d.privacy = false;
        d.dns_management = false;
        d.premium = true;
        d.premium_renew_price = Some(Decimal::new(99, 0));
        d.status = "active".into();
        assert_eq!(renew_total(&d, &t, 1), Decimal::new(99, 0));
    }
}
    grace_days, grace_fee, redemption_days, redemption_fee, id_protection_price, dns_management_price, epp_required, tld_group, sort_order";
    /// Last day of the post-expiry grace window (WHMCS-style); set while lapsed.
    pub grace_period_ends: Option<Date>,
    /// Last day of the redemption window; set while lapsed.
    pub redemption_period_ends: Option<Date>,
const COLS: &str = "id, customer_id, name, tld, kind, status, registrar, years, registered_on, expires_on, \
    grace_period_ends, redemption_period_ends, auto_renew, \
    nameservers, contact, privacy, invoice_id, last_error, created_at, dns_management, registrar_lock, admin_notes, synced_at, \
           grace_days, grace_fee, redemption_days, redemption_fee, id_protection_price, dns_management_price, epp_required, tld_group, sort_order)
         VALUES ($1, upper($2), $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18)
           sort_order = EXCLUDED.sort_order
    // Keep grace/redemption end dates in sync with status + expiry (clear when active).
        "UPDATE domains d SET status = COALESCE($2, d.status), expires_on = COALESCE($3, d.expires_on), auto_renew = COALESCE($4, d.auto_renew),
           grace_period_ends = CASE
             WHEN COALESCE($2, d.status) IN ('grace','redemption','expired') AND COALESCE($3, d.expires_on) IS NOT NULL THEN
               COALESCE($3, d.expires_on) + COALESCE((SELECT grace_days FROM tld_pricing t WHERE t.tld = d.tld ORDER BY currency LIMIT 1), 30)
             ELSE NULL END,
           redemption_period_ends = CASE
             WHEN COALESCE($2, d.status) IN ('grace','redemption','expired') AND COALESCE($3, d.expires_on) IS NOT NULL THEN
               COALESCE($3, d.expires_on)
                 + COALESCE((SELECT grace_days FROM tld_pricing t WHERE t.tld = d.tld ORDER BY currency LIMIT 1), 30)
                 + COALESCE((SELECT redemption_days FROM tld_pricing t WHERE t.tld = d.tld ORDER BY currency LIMIT 1), 30)
             ELSE NULL END,
           updated_at = now() WHERE d.id = $1 RETURNING {COLS}"
        "UPDATE domains SET status = 'active', registered_on = $2, expires_on = $3,
           grace_period_ends = NULL, redemption_period_ends = NULL,
           last_error = NULL, auth_code_sealed = NULL, updated_at = now() WHERE id = $1",
        "UPDATE domains SET expires_on = $2, status = 'active',
           grace_period_ends = NULL, redemption_period_ends = NULL,
           last_error = NULL, updated_at = now() WHERE id = $1",
    .bind(r.domain_id)
    .bind(new_expiry)
/// Last inclusive calendar day of the grace and redemption windows after
/// `expires_on` (WHMCS-style: grace ends at expiry + grace_days).
pub fn period_ends(expires_on: Date, grace_days: i32, redemption_days: i32) -> (Date, Date) {
    let g = time::Duration::days(grace_days.max(0) as i64);
    let r = time::Duration::days(redemption_days.max(0) as i64);
    let grace_end = expires_on + g;
    (grace_end, grace_end + r)
/// periods (defaults 30/30 when the TLD is no longer priced). Also stamps
/// `grace_period_ends` / `redemption_period_ends`. Returns how many rows
/// changed status or period dates.
           SELECT d.id, ($1::date - d.expires_on) AS past, d.expires_on,
                grace_period_ends = p.expires_on + p.g,
                redemption_period_ends = p.expires_on + p.g + p.r,
           AND (d.status IS DISTINCT FROM (CASE WHEN p.past <= p.g THEN 'grace' WHEN p.past <= p.g + p.r THEN 'redemption' ELSE 'expired' END)
                OR d.grace_period_ends IS DISTINCT FROM (p.expires_on + p.g)
                OR d.redemption_period_ends IS DISTINCT FROM (p.expires_on + p.g + p.r))",
    // Active (or unspecified keeping active) clears lapse windows; other
    // statuses recompute ends from the synced expiry + TLD days.
        "UPDATE domains d SET expires_on = $2, status = COALESCE($3, d.status), last_error = $4, synced_at = now(), updated_at = now(),
           grace_period_ends = CASE
             WHEN COALESCE($3, d.status) IN ('grace','redemption','expired') THEN
               $2 + COALESCE((SELECT grace_days FROM tld_pricing t WHERE t.tld = d.tld ORDER BY currency LIMIT 1), 30)
             ELSE NULL END,
           redemption_period_ends = CASE
             WHEN COALESCE($3, d.status) IN ('grace','redemption','expired') THEN
               $2 + COALESCE((SELECT grace_days FROM tld_pricing t WHERE t.tld = d.tld ORDER BY currency LIMIT 1), 30)
                 + COALESCE((SELECT redemption_days FROM tld_pricing t WHERE t.tld = d.tld ORDER BY currency LIMIT 1), 30)
             ELSE NULL END
         WHERE d.id = $1",
           grace_days, grace_fee, redemption_days, redemption_fee, id_protection_price, dns_management_price, epp_required, tld_group, sort_order)
           epp_required, tld_group, sort_order
           id_protection_price = EXCLUDED.id_protection_price, dns_management_price = EXCLUDED.dns_management_price
        let exp = date!(2026 - 01 - 01);
            period_ends(exp, 10, 20),
            (date!(2026 - 01 - 11), date!(2026 - 01 - 31))
            period_ends(exp, 0, 30),
            (date!(2026 - 01 - 01), date!(2026 - 01 - 31))
    /// Inbound transfer poll: `pending` | `completed` | `failed` (null when N/A).
    pub transfer_status: Option<String>,
    pub transfer_status_detail: Option<String>,
    #[serde(with = "time::serde::rfc3339::option", default)]
    pub transfer_status_checked_at: Option<OffsetDateTime>,
    premium, premium_renew_price, extra_fields, transfer_status, transfer_status_detail, transfer_status_checked_at";
        "UPDATE domains SET status = 'active', registered_on = $2, expires_on = $3, last_error = NULL, auth_code_sealed = NULL, \
         transfer_status = COALESCE(transfer_status, 'completed'), transfer_status_checked_at = COALESCE(transfer_status_checked_at, now()), \
         updated_at = now() WHERE id = $1",
/// Mark an inbound transfer as accepted by the registrar and awaiting completion.
pub async fn mark_transferring(pool: &PgPool, id: Uuid, expires_on: Date) -> AppResult<()> {
        "UPDATE domains SET status = 'transferring', expires_on = $2, last_error = NULL, auth_code_sealed = NULL, \
         transfer_status = 'pending', transfer_status_detail = NULL, transfer_status_checked_at = now(), updated_at = now() WHERE id = $1",
/// Persist the latest registrar transfer poll (and optional domain status).
pub async fn set_transfer_status(
    status: &str,
    detail: Option<&str>,
    domain_status: Option<&str>,
        "UPDATE domains SET transfer_status = $2, transfer_status_detail = left($3, 500), transfer_status_checked_at = now(), \
         status = COALESCE($4, status), last_error = CASE WHEN $2 = 'failed' THEN left(COALESCE($3, last_error), 500) ELSE last_error END, \
         updated_at = now() WHERE id = $1",
    .bind(detail)
    .bind(domain_status)
/// Domains stuck in `transferring`, oldest poll first.
pub async fn transferring_batch(pool: &PgPool, limit: i64) -> AppResult<Vec<Domain>> {
        "SELECT {COLS} FROM domains WHERE status = 'transferring' \
         ORDER BY transfer_status_checked_at NULLS FIRST, created_at LIMIT $1"
        "UPDATE domains SET last_error = left($2, 500), status = CASE WHEN $3 THEN 'failed' ELSE status END, \
         transfer_status = CASE WHEN $3 AND kind = 'transfer' THEN 'failed' ELSE transfer_status END, \
         transfer_status_detail = CASE WHEN $3 AND kind = 'transfer' THEN left($2, 500) ELSE transfer_status_detail END, \
         transfer_status_checked_at = CASE WHEN $3 AND kind = 'transfer' THEN now() ELSE transfer_status_checked_at END, \
         updated_at = now() WHERE id = $1",
    .bind(fatal)
pub async fn sync_batch(pool: &PgPool, limit: i64) -> AppResult<Vec<Domain>> {
           AND (synced_at IS NULL OR synced_at < now() - interval '20 hours') ORDER BY synced_at NULLS FIRST LIMIT $1"
pub const RENEWAL_REMINDER_KEY: &str = "domains.renewal_reminders";
/// WHMCS-style default: notices at 30, 14 and 7 days before expiry.
pub const DEFAULT_REMINDER_DAYS: &[i32] = &[30, 14, 7];
pub struct RenewalReminderSettings {
    pub enabled: bool,
    /// Days before expiry on which a renewal notice is mailed (1..=60).
    pub days_before: Vec<i32>,
impl Default for RenewalReminderSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            days_before: DEFAULT_REMINDER_DAYS.to_vec(),
impl RenewalReminderSettings {
    pub fn normalized(mut self) -> AppResult<Self> {
        self.days_before.sort_unstable();
        self.days_before.dedup();
        if self.days_before.len() > 5
            || self.days_before.iter().any(|d| !(1..=60).contains(d))
            || (self.enabled && self.days_before.is_empty())
            return Err(AppError::Validation("error.invalid_reminder_days"));
        Ok(self)
    pub fn as_thresholds(&self) -> Vec<i64> {
        self.days_before.iter().map(|d| i64::from(*d)).collect()
pub async fn renewal_reminder_settings(pool: &PgPool) -> AppResult<RenewalReminderSettings> {
    Ok(crate::settings::get(pool, RENEWAL_REMINDER_KEY)
        .await?
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default())
pub async fn set_renewal_reminder_settings(
    s: RenewalReminderSettings,
) -> AppResult<RenewalReminderSettings> {
    let s = s.normalized()?;
    crate::settings::set(
        pool,
        RENEWAL_REMINDER_KEY,
        serde_json::to_value(&s).map_err(AppError::internal)?,
    .await?;
    Ok(s)
        assert_eq!(threshold(5, &[30, 14, 7]), Some(7));
        assert_eq!(threshold(10, &[30, 14, 7]), Some(14));
        assert_eq!(threshold(0, &[30, 14, 7]), Some(7));
        assert_eq!(threshold(40, &[30, 14, 7]), None);
        assert_eq!(threshold(-1, &[30, 14, 7]), None);
    fn renewal_reminder_settings_normalize() {
        let s = RenewalReminderSettings {
            enabled: true,
            days_before: vec![14, 30, 14, 7],
        .normalized()
        .unwrap();
        assert_eq!(s.days_before, vec![7, 14, 30]);
        assert!(RenewalReminderSettings {
            enabled: true,
            days_before: vec![]
        .normalized()
        assert!(RenewalReminderSettings {
            enabled: false,
            days_before: vec![0]
        .normalized()
        assert!(RenewalReminderSettings {
            enabled: false,
            days_before: vec![]
        .normalized()
        assert!(RenewalReminderSettings {
            enabled: true,
            days_before: vec![61]
        .normalized()
        let base = first_year * qty - if free { first_year } else { Decimal::ZERO };
