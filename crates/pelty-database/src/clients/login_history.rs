//! Durable successful client sign-ins (WHMCS Login History parity).
use crate::clients::customers;
use crate::db_err;
use pelty_core::AppResult;
use serde::Serialize;
use sqlx::{FromRow, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct LoginEntry {
    pub id: Uuid,
    pub customer_id: Uuid,
    pub user_id: Uuid,
    pub ip: Option<String>,
    pub user_agent: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

const COLS: &str = "id, customer_id, user_id, ip, user_agent, created_at";

fn clip_ua(ua: Option<&str>) -> Option<String> {
    ua.map(|u| u.chars().take(512).collect())
}

async fn customer_for_login(pool: &PgPool, user_id: Uuid) -> AppResult<Option<Uuid>> {
    if let Some(id) = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM (
             SELECT id FROM customers WHERE owner_user_id = $1
             UNION ALL
             SELECT customer_id AS id FROM customer_subaccounts WHERE user_id = $1
         ) c LIMIT 1",
    )
    .bind(user_id)
    .fetch_optional(pool)
    .await
    .map_err(db_err)?
    {
        return Ok(Some(id));
    }
    // Staff never get a lazy client profile from a sign-in.
    let staff: bool = sqlx::query_scalar(
        "SELECT EXISTS (
             SELECT 1 FROM user_roles ur
             JOIN roles r ON r.id = ur.role_id
             WHERE ur.user_id = $1 AND r.name <> 'customer'
         )",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await
    .map_err(db_err)?;
    if staff {
        return Ok(None);
    }
    Ok(Some(customers::id_for_user(pool, user_id).await?))
}

/// Record a successful sign-in when the user belongs to a customer account
/// (owner or sub-account). Staff-only users are skipped.
pub async fn record(
    pool: &PgPool,
    user_id: Uuid,
    ip: Option<&str>,
    user_agent: Option<&str>,
) -> AppResult<Option<Uuid>> {
    let Some(customer_id) = customer_for_login(pool, user_id).await? else {
        return Ok(None);
    };
    let ua = clip_ua(user_agent);
    sqlx::query_scalar(
        "INSERT INTO client_login_history (customer_id, user_id, ip, user_agent)
         VALUES ($1, $2, $3, $4)
         RETURNING id",
    )
    .bind(customer_id)
    .bind(user_id)
    .bind(ip)
    .bind(ua.as_deref())
    .fetch_optional(pool)
    .await
    .map_err(db_err)
}

/// Newest successful sign-ins for a customer (owners + sub-accounts).
pub async fn for_customer(
    pool: &PgPool,
    customer_id: Uuid,
    limit: i64,
) -> AppResult<Vec<LoginEntry>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS} FROM client_login_history
         WHERE customer_id = $1
         ORDER BY created_at DESC, id DESC
         LIMIT $2"
    )))
    .bind(customer_id)
    .bind(limit.clamp(1, 500))
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

/// Newest successful sign-ins for one user (their own client history).
pub async fn for_user(pool: &PgPool, user_id: Uuid, limit: i64) -> AppResult<Vec<LoginEntry>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS} FROM client_login_history
         WHERE user_id = $1
         ORDER BY created_at DESC, id DESC
         LIMIT $2"
    )))
    .bind(user_id)
    .bind(limit.clamp(1, 200))
    .fetch_all(pool)
    .await
    .map_err(db_err)
}
