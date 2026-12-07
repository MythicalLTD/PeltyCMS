//! Gift cards / prepaid credit codes. Codes are shown once at creation and
//! stored as SHA-256; redeeming moves the full balance to account credit.
//! Store products can issue a card on `service.created` (sealed for the buyer).
use crate::{db_err, invoices};
use pelty_core::{AppError, AppResult};
use rand::RngExt;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::{FromRow, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct GiftCard {
    pub id: Uuid,
    pub code_last4: String,
    pub currency: String,
    #[serde(with = "rust_decimal::serde::str")]
    pub amount: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub balance: Decimal,
    pub status: String,
    pub note: String,
    #[serde(with = "time::serde::rfc3339::option")]
    pub expires_at: Option<OffsetDateTime>,
    pub redeemed_by: Option<Uuid>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub redeemed_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    pub product_id: Option<Uuid>,
    pub service_id: Option<Uuid>,
    pub issued_to: Option<Uuid>,
}

const COLS: &str = "id, code_last4, currency::text AS currency, amount, balance, status, note, expires_at, redeemed_by, redeemed_at, created_at, product_id, service_id, issued_to";
const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

/// Product that issues a gift card when its service is created.
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow, utoipa::ToSchema)]
#[schema(as = GiftCardProductSettings)]
pub struct Settings {
    #[serde(default)]
    pub product_id: Uuid,
    pub currency: String,
    #[serde(with = "rust_decimal::serde::str")]
    pub face_value: Decimal,
    /// Days from issue; empty = no expiry.
    pub expiry_days: Option<i32>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            product_id: Uuid::nil(),
            currency: "EUR".into(),
            face_value: Decimal::ZERO,
            expiry_days: None,
        }
    }
}

impl Settings {
    pub fn validate(&self) -> AppResult<()> {
        let currency = self.currency.trim();
        if currency.len() != 3
            || !currency.bytes().all(|b| b.is_ascii_alphabetic())
            || self.face_value <= Decimal::ZERO
            || self.face_value > Decimal::from(1_000_000)
            || self.expiry_days.is_some_and(|d| !(1..=3650).contains(&d))
        {
            return Err(AppError::Validation("error.gift_card_product_invalid"));
        }
        Ok(())
    }
}

const SETTINGS_COLS: &str = "product_id, currency::text AS currency, face_value, expiry_days";

pub async fn settings<'e, E: sqlx::PgExecutor<'e>>(
    ex: E,
    product: Uuid,
) -> AppResult<Option<Settings>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {SETTINGS_COLS} FROM gift_card_products WHERE product_id = $1"
    )))
    .bind(product)
    .fetch_optional(ex)
    .await
    .map_err(db_err)
}

#[derive(Debug, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ProductRow {
    pub product_id: Uuid,
    pub name: String,
    pub currency: String,
    #[serde(with = "rust_decimal::serde::str")]
    pub face_value: Decimal,
    pub expiry_days: Option<i32>,
    pub issued: i64,
}

pub async fn products(pool: &PgPool) -> AppResult<Vec<ProductRow>> {
    sqlx::query_as(
        "SELECT g.product_id, p.name, g.currency::text AS currency, g.face_value, g.expiry_days,
                (SELECT count(*) FROM gift_cards c WHERE c.product_id = g.product_id) AS issued
         FROM gift_card_products g JOIN products p ON p.id = g.product_id ORDER BY p.name",
    )
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

pub async fn save_settings(pool: &PgPool, product: Uuid, s: &Settings) -> AppResult<Settings> {
    s.validate()?;
    let currency = s.currency.trim().to_ascii_uppercase();
    let mut tx = pool.begin().await.map_err(db_err)?;
    let exp = invoices::exponent(&mut tx, &currency).await?;
    if s.face_value.normalize().scale() > exp {
        return Err(AppError::Validation("error.invalid_amount"));
    }
    let row: Settings = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "INSERT INTO gift_card_products (product_id, currency, face_value, expiry_days)
         VALUES ($1,$2,$3,$4)
         ON CONFLICT (product_id) DO UPDATE SET currency = $2, face_value = $3, expiry_days = $4, updated_at = now()
         RETURNING {SETTINGS_COLS}"
    )))
    .bind(product)
    .bind(&currency)
    .bind(s.face_value)
    .bind(s.expiry_days)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(d) if d.is_foreign_key_violation() => AppError::NotFound,
        _ => db_err(e),
    })?;
    tx.commit().await.map_err(db_err)?;
    Ok(row)
}

pub async fn delete_settings(pool: &PgPool, product: Uuid) -> AppResult<()> {
    sqlx::query("DELETE FROM gift_card_products WHERE product_id = $1")
        .bind(product)
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(())
}

/// Card bought from the store, with sealed plaintext for the buyer.
#[derive(Debug, Clone, FromRow)]
pub struct Purchased {
    #[sqlx(flatten)]
    pub card: GiftCard,
    pub product_name: String,
    pub code_sealed: Option<Vec<u8>>,
}

pub async fn for_customer(pool: &PgPool, customer: Uuid) -> AppResult<Vec<Purchased>> {
    sqlx::query_as(
        "SELECT c.id, c.code_last4, c.currency::text AS currency, c.amount, c.balance, c.status,
                c.note, c.expires_at, c.redeemed_by, c.redeemed_at, c.created_at,
                c.product_id, c.service_id, c.issued_to,
                COALESCE(p.name, '') AS product_name, c.code_sealed
         FROM gift_cards c
         LEFT JOIN products p ON p.id = c.product_id
         WHERE c.issued_to = $1
         ORDER BY c.created_at DESC, c.id",
    )
    .bind(customer)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

/// Issue one card for a paid service. Idempotent on `service_id`.
/// `code` is the plaintext shown to the buyer; `code_sealed` is its sealed copy.
pub async fn issue_for_service(
    pool: &PgPool,
    product_id: Uuid,
    service_id: Uuid,
    customer_id: Uuid,
    set: &Settings,
    code: &str,
    code_sealed: &[u8],
) -> AppResult<Option<GiftCard>> {
    let existing: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM gift_cards WHERE service_id = $1")
            .bind(service_id)
            .fetch_optional(pool)
            .await
            .map_err(db_err)?;
    if existing.is_some() {
        return Ok(None);
    }
    let currency = set.currency.trim().to_ascii_uppercase();
    let expires_at = set
        .expiry_days
        .map(|d| OffsetDateTime::now_utc() + time::Duration::days(d.into()));
    let n = normalize(code);
    if n.len() != 16 || code_sealed.is_empty() {
        return Err(AppError::Validation("error.validation"));
    }
    let mut tx = pool.begin().await.map_err(db_err)?;
    let exp = invoices::exponent(&mut tx, &currency).await?;
    if set.face_value <= Decimal::ZERO || set.face_value.normalize().scale() > exp {
        return Err(AppError::Validation("error.invalid_amount"));
    }
    let card: GiftCard = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "INSERT INTO gift_cards
           (id, code_hash, code_last4, currency, amount, balance, note, expires_at,
            product_id, service_id, issued_to, code_sealed)
         VALUES ($1,$2,$3,$4,$5,$5,$6,$7,$8,$9,$10,$11)
         RETURNING {COLS}"
    )))
    .bind(Uuid::new_v4())
    .bind(hash(&n))
    .bind(&n[n.len() - 4..])
    .bind(&currency)
    .bind(set.face_value)
    .bind("")
    .bind(expires_at)
    .bind(product_id)
    .bind(service_id)
    .bind(customer_id)
    .bind(code_sealed)
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;
    Ok(Some(card))
}

/// What refund did to a sold card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefundAction {
    None,
    Voided,
    Clawed,
}

/// Void an unused sold card, or claw back credit if it was already redeemed.
pub async fn refund_for_service(pool: &PgPool, service_id: Uuid) -> AppResult<RefundAction> {
    let mut tx = pool.begin().await.map_err(db_err)?;
    let row: Option<(Uuid, String, Decimal, Decimal, Option<Uuid>, String)> = sqlx::query_as(
        "SELECT id, status, amount, balance, redeemed_by, currency::text
         FROM gift_cards WHERE service_id = $1 FOR UPDATE",
    )
    .bind(service_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db_err)?;
    let Some((id, status, amount, balance, redeemed_by, currency)) = row else {
        return Ok(RefundAction::None);
    };
    if status == "disabled" {
        return Ok(RefundAction::None);
    }
    if status == "active" && balance == amount {
        sqlx::query("UPDATE gift_cards SET status = 'disabled', code_sealed = NULL WHERE id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
        tx.commit().await.map_err(db_err)?;
        return Ok(RefundAction::Voided);
    }
    // Redeemed (or partially spent — redeem is all-or-nothing today): claw back.
    let customer = match redeemed_by {
        Some(c) => c,
        None => {
            sqlx::query(
                "UPDATE gift_cards SET status = 'disabled', code_sealed = NULL WHERE id = $1",
            )
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
            tx.commit().await.map_err(db_err)?;
            return Ok(RefundAction::Voided);
        }
    };
    sqlx::query("SELECT 1 FROM customers WHERE id = $1 FOR UPDATE")
        .bind(customer)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    let credit: Decimal = sqlx::query_scalar(
        "SELECT COALESCE(sum(amount), 0) FROM credit_ledger WHERE customer_id = $1 AND currency = $2",
    )
    .bind(customer)
    .bind(&currency)
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;
    let claw = if credit < amount { credit } else { amount };
    if claw > Decimal::ZERO {
        sqlx::query(
            "INSERT INTO credit_ledger (id, customer_id, currency, amount, kind, note)
             VALUES ($1,$2,$3,$4,'gift_card',$5)",
        )
        .bind(Uuid::new_v4())
        .bind(customer)
        .bind(&currency)
        .bind(-claw)
        .bind(format!("Gift card refund service {service_id}"))
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    }
    sqlx::query("UPDATE gift_cards SET status = 'disabled', code_sealed = NULL WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;
    Ok(if claw > Decimal::ZERO {
        RefundAction::Clawed
    } else {
        RefundAction::Voided
    })
}

/// Uppercase, strip spaces/dashes.
pub fn normalize(code: &str) -> String {
    code.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_uppercase()
}

pub fn hash(code: &str) -> String {
    hex::encode(Sha256::digest(normalize(code).as_bytes()))
}

/// `XXXX-XXXX-XXXX-XXXX` from an unambiguous alphabet (80 bits).
pub fn generate() -> String {
    let mut r = rand::rng();
    (0..4)
        .map(|_| {
            (0..4)
                .map(|_| ALPHABET[r.random_range(0..ALPHABET.len())] as char)
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("-")
}

/// Create `count` cards; returns (card, plaintext code) once.
pub async fn create(
    pool: &PgPool,
    count: u32,
    currency: &str,
    amount: Decimal,
    note: &str,
    expires_at: Option<OffsetDateTime>,
    actor: Option<Uuid>,
) -> AppResult<Vec<(GiftCard, String)>> {
    if count == 0 || count > 500 || note.chars().count() > 500 {
        return Err(AppError::Validation("error.validation"));
    }
    let currency = currency.trim().to_ascii_uppercase();
    let mut tx = pool.begin().await.map_err(db_err)?;
    let exp = invoices::exponent(&mut tx, &currency).await?;
    if amount <= Decimal::ZERO
        || amount.normalize().scale() > exp
        || amount > Decimal::from(1_000_000)
    {
        return Err(AppError::Validation("error.invalid_amount"));
    }
    let mut out = Vec::new();
    for _ in 0..count {
        let code = generate();
        let n = normalize(&code);
        let card: GiftCard = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "INSERT INTO gift_cards (id, code_hash, code_last4, currency, amount, balance, note, expires_at, created_by)
             VALUES ($1,$2,$3,$4,$5,$5,$6,$7,$8) RETURNING {COLS}"
        )))
        .bind(Uuid::new_v4())
        .bind(hash(&n))
        .bind(&n[n.len() - 4..])
        .bind(&currency)
        .bind(amount)
        .bind(note.trim())
        .bind(expires_at)
        .bind(actor)
        .fetch_one(&mut *tx)
        .await
        .map_err(db_err)?;
        out.push((card, code));
    }
    tx.commit().await.map_err(db_err)?;
    Ok(out)
}

pub async fn list(pool: &PgPool, limit: i64) -> AppResult<Vec<GiftCard>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS} FROM gift_cards ORDER BY created_at DESC, id LIMIT $1"
    )))
    .bind(limit.clamp(1, 1000))
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

pub async fn disable(pool: &PgPool, id: Uuid) -> AppResult<()> {
    let r = sqlx::query(
        "UPDATE gift_cards SET status = 'disabled' WHERE id = $1 AND status = 'active'",
    )
    .bind(id)
    .execute(pool)
    .await
    .map_err(db_err)?;
    if r.rows_affected() == 0 {
        return Err(AppError::Conflict("error.gift_card_not_active"));
    }
    Ok(())
}

/// What the holder of a code may see before redeeming it.
#[derive(Debug, Clone, Serialize, PartialEq, utoipa::ToSchema)]
pub struct Balance {
    /// `active`, `redeemed` or `expired`.
    pub status: &'static str,
    pub currency: String,
    #[serde(with = "rust_decimal::serde::str")]
    pub balance: Decimal,
    #[serde(with = "time::serde::rfc3339::option")]
    pub expires_at: Option<OffsetDateTime>,
}

/// Maps a row to the public balance view (no code or internal id is exposed).
pub(crate) fn public_balance(
    st: &str,
    currency: String,
    bal: Decimal,
    expires_at: Option<OffsetDateTime>,
    now: OffsetDateTime,
) -> Balance {
    let expired = expires_at.is_some_and(|e| e <= now);
    let status = if st == "redeemed" || bal <= Decimal::ZERO {
        "redeemed"
    } else if expired {
        "expired"
    } else {
        "active"
    };
    Balance {
        status,
        currency,
        balance: if status == "active" {
            bal
        } else {
            Decimal::ZERO
        },
        expires_at,
    }
}

/// Balance for a code. Unknown and disabled codes are both `None`.
pub async fn balance(pool: &PgPool, code: &str) -> AppResult<Option<Balance>> {
    let n = normalize(code);
    if n.len() != 16 {
        return Ok(None);
    }
    let row: Option<(String, String, Decimal, Option<OffsetDateTime>)> = sqlx::query_as(
        "SELECT status, currency::text, balance, expires_at FROM gift_cards WHERE code_hash = $1 AND status <> 'disabled'",
    )
    .bind(hash(&n))
    .fetch_optional(pool)
    .await
    .map_err(db_err)?;
    let now = OffsetDateTime::now_utc();
    Ok(row
        .map(|(st, currency, bal, expires_at)| public_balance(&st, currency, bal, expires_at, now)))
}

/// Redeem the full balance into the customer's credit. Unknown, used,
/// disabled and expired codes all answer the same error.
pub async fn redeem(pool: &PgPool, customer: Uuid, code: &str) -> AppResult<(String, Decimal)> {
    let n = normalize(code);
    if n.len() != 16 {
        return Err(AppError::Validation("error.gift_card_invalid"));
    }
    let mut tx = pool.begin().await.map_err(db_err)?;
    let row: Option<(Uuid, String, Decimal, String)> = sqlx::query_as(
        "SELECT id, currency::text, balance, code_last4 FROM gift_cards
         WHERE code_hash = $1 AND status = 'active' AND balance > 0 AND (expires_at IS NULL OR expires_at > now()) FOR UPDATE",
    )
    .bind(hash(&n))
    .fetch_optional(&mut *tx)
    .await
    .map_err(db_err)?;
    let (id, currency, bal, last4) = row.ok_or(AppError::Validation("error.gift_card_invalid"))?;
    sqlx::query("UPDATE gift_cards SET balance = 0, status = 'redeemed', redeemed_by = $2, redeemed_at = now() WHERE id = $1")
        .bind(id)
        .bind(customer)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    sqlx::query("INSERT INTO credit_ledger (id, customer_id, currency, amount, kind, note) VALUES ($1,$2,$3,$4,'gift_card',$5)")
        .bind(Uuid::new_v4())
        .bind(customer)
        .bind(&currency)
        .bind(bal)
        .bind(format!("Gift card ****{last4}"))
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;
    Ok((currency, bal))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn codes() {
        let c = generate();
        assert_eq!(c.len(), 19);
        assert_eq!(normalize(&c).len(), 16);
        assert_eq!(hash(&c.to_lowercase()), hash(&c.replace('-', " ")));
        assert!(!normalize(&c).contains('O') && !normalize(&c).contains('0'));
    }

    #[test]
    fn public_balance_view() {
        let now = OffsetDateTime::from_unix_timestamp(1_700_000_000).unwrap();
        let future = now + time::Duration::days(30);
        let past = now - time::Duration::days(1);
        let bal425: Decimal = "42.5".parse().unwrap();
        let bal10: Decimal = "10".parse().unwrap();
        let active = public_balance("active", "EUR".into(), bal425, Some(future), now);
        assert_eq!(active.status, "active");
        assert_eq!(active.balance, bal425);
        let expired = public_balance("active", "USD".into(), bal10, Some(past), now);
        assert_eq!(expired.status, "expired");
        assert_eq!(expired.balance, Decimal::ZERO);
        let redeemed = public_balance("redeemed", "EUR".into(), Decimal::ZERO, None, now);
        assert_eq!(redeemed.status, "redeemed");
        let zero_bal = public_balance("active", "EUR".into(), Decimal::ZERO, None, now);
        assert_eq!(zero_bal.status, "redeemed");
    }
}
