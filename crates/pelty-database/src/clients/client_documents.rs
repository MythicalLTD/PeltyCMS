//! Per-customer documents (WHMCS client files). Bytes live in Postgres; the
//! client area only sees rows with `admin_only = false`.
use crate::db_err;
use pelty_core::{AppError, AppResult};
use serde::Serialize;
use sqlx::{FromRow, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

pub const MAX_PER_CUSTOMER: i64 = 50;

/// Malware-scan outcome stored with the document (WHMCS-style stub).
pub const SCAN_SKIPPED: &str = "skipped";
pub const SCAN_CLEAN: &str = "clean";
pub const SCAN_UNSCANNED: &str = "unscanned";

const COLS: &str = "id, customer_id, uploaded_by, title, description, filename, content_type,
    size_bytes, admin_only, scan_status, created_at";

#[derive(Debug, Clone, FromRow, Serialize, utoipa::ToSchema)]
pub struct ClientDocument {
    pub id: Uuid,
    pub customer_id: Uuid,
    pub uploaded_by: Option<Uuid>,
    pub title: String,
    pub description: String,
    pub filename: String,
    pub content_type: String,
    pub size_bytes: i64,
    pub admin_only: bool,
    pub scan_status: String,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String)]
    pub created_at: OffsetDateTime,
}

pub struct NewDocument<'a> {
    pub customer_id: Uuid,
    pub uploaded_by: Option<Uuid>,
    pub title: &'a str,
    pub description: &'a str,
    pub filename: &'a str,
    pub content_type: &'a str,
    pub sha256: &'a [u8],
    pub data: &'a [u8],
    pub admin_only: bool,
    pub scan_status: &'a str,
}

fn check_meta(title: &str, description: &str, filename: &str, data: &[u8]) -> AppResult<()> {
    let title = title.trim();
    if title.is_empty()
        || title.len() > 200
        || description.len() > 2000
        || filename.is_empty()
        || filename.len() > 120
    {
        return Err(AppError::Validation("error.validation"));
    }
    if data.is_empty() || data.len() > pelty_core::config::upload_limits().download {
        return Err(AppError::BadRequest("error.client_document.too_large"));
    }
    Ok(())
}

pub async fn create(pool: &PgPool, n: NewDocument<'_>) -> AppResult<ClientDocument> {
    check_meta(n.title, n.description, n.filename, n.data)?;
    let count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM client_documents WHERE customer_id = $1")
            .bind(n.customer_id)
            .fetch_one(pool)
            .await
            .map_err(db_err)?;
    if count >= MAX_PER_CUSTOMER {
        return Err(AppError::Validation("error.client_document.too_many"));
    }
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "INSERT INTO client_documents
            (customer_id, uploaded_by, title, description, filename, content_type,
             size_bytes, sha256, data, admin_only, scan_status)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)
         RETURNING {COLS}"
    )))
    .bind(n.customer_id)
    .bind(n.uploaded_by)
    .bind(n.title.trim())
    .bind(n.description)
    .bind(n.filename)
    .bind(n.content_type)
    .bind(n.data.len() as i64)
    .bind(n.sha256)
    .bind(n.data)
    .bind(n.admin_only)
    .bind(n.scan_status)
    .fetch_one(pool)
    .await
    .map_err(db_err)
}

/// Staff: every document for the customer.
pub async fn list_admin(pool: &PgPool, customer: Uuid) -> AppResult<Vec<ClientDocument>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS} FROM client_documents WHERE customer_id = $1 ORDER BY created_at DESC"
    )))
    .bind(customer)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

/// Client area: hide admin-only files.
pub async fn list_client(pool: &PgPool, customer: Uuid) -> AppResult<Vec<ClientDocument>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS} FROM client_documents
         WHERE customer_id = $1 AND NOT admin_only
         ORDER BY created_at DESC"
    )))
    .bind(customer)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

/// `(filename, content_type, bytes)`. `client` restricts to the caller's
/// non-admin-only rows; `None` is staff (any document for that customer).
pub async fn fetch(
    pool: &PgPool,
    customer: Uuid,
    id: Uuid,
    client: bool,
) -> AppResult<Option<(String, String, Vec<u8>)>> {
    let row = if client {
        sqlx::query_as::<_, (String, String, Vec<u8>, String)>(sqlx::AssertSqlSafe(
            "SELECT filename, content_type, data, scan_status FROM client_documents
             WHERE id = $1 AND customer_id = $2 AND NOT admin_only",
        ))
        .bind(id)
        .bind(customer)
        .fetch_optional(pool)
        .await
        .map_err(db_err)?
    } else {
        sqlx::query_as::<_, (String, String, Vec<u8>, String)>(sqlx::AssertSqlSafe(
            "SELECT filename, content_type, data, scan_status FROM client_documents
             WHERE id = $1 AND customer_id = $2",
        ))
        .bind(id)
        .bind(customer)
        .fetch_optional(pool)
        .await
        .map_err(db_err)?
    };
    let Some((name, ct, data, status)) = row else {
        return Ok(None);
    };
    if client && status == SCAN_UNSCANNED {
        return Err(AppError::NotFound);
    }
    Ok(Some((name, ct, data)))
}

pub async fn set_admin_only(
    pool: &PgPool,
    customer: Uuid,
    id: Uuid,
    admin_only: bool,
) -> AppResult<ClientDocument> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "UPDATE client_documents SET admin_only = $3
         WHERE id = $1 AND customer_id = $2
         RETURNING {COLS}"
    )))
    .bind(id)
    .bind(customer)
    .bind(admin_only)
    .fetch_optional(pool)
    .await
    .map_err(db_err)?
    .ok_or(AppError::NotFound)
}

pub async fn delete(pool: &PgPool, customer: Uuid, id: Uuid) -> AppResult<()> {
    let r = sqlx::query("DELETE FROM client_documents WHERE id = $1 AND customer_id = $2")
        .bind(id)
        .bind(customer)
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
    use super::*;

    #[test]
    fn rejects_empty_and_huge_meta() {
        assert!(check_meta("", "", "a.txt", b"x").is_err());
        assert!(check_meta("t", &"x".repeat(2001), "a.txt", b"x").is_err());
        assert!(check_meta("ok", "", "a.txt", b"").is_err());
        assert!(check_meta("ok", "", "a.txt", b"hello").is_ok());
    }
}
