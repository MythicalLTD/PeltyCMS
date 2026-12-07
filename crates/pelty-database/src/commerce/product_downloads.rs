//! Per-product downloadable files and external links (WHMCS product downloads).
//! Clients only see rows when they own an active service of that product.
use crate::db_err;
use pelty_core::{AppError, AppResult};
use serde::Serialize;
use sqlx::{FromRow, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

pub const MAX_PER_PRODUCT: i64 = 50;

const COLS: &str = "id, product_id, title, description, kind, filename, content_type,
    size_bytes, url, sort_order, created_at";

#[derive(Debug, Clone, FromRow, Serialize, utoipa::ToSchema)]
pub struct ProductDownload {
    pub id: Uuid,
    pub product_id: Uuid,
    pub title: String,
    pub description: String,
    pub kind: String,
    pub filename: Option<String>,
    pub content_type: Option<String>,
    pub size_bytes: Option<i64>,
    pub url: Option<String>,
    pub sort_order: i32,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String)]
    pub created_at: OffsetDateTime,
}

pub struct NewFile<'a> {
    pub product_id: Uuid,
    pub title: &'a str,
    pub description: &'a str,
    pub filename: &'a str,
    pub content_type: &'a str,
    pub sha256: &'a [u8],
    pub data: &'a [u8],
    pub sort_order: i32,
}

pub struct NewLink<'a> {
    pub product_id: Uuid,
    pub title: &'a str,
    pub description: &'a str,
    pub url: &'a str,
    pub sort_order: i32,
}

fn check_meta(title: &str, description: &str) -> AppResult<()> {
    let title = title.trim();
    if title.is_empty() || title.len() > 200 || description.len() > 2000 {
        return Err(AppError::Validation("error.validation"));
    }
    Ok(())
}

/// External links must be plain http(s); no javascript:/data: schemes.
pub fn validate_url(raw: &str) -> AppResult<&str> {
    let url = raw.trim();
    if url.is_empty() || url.len() > 2000 {
        return Err(AppError::Validation("error.product_download.url"));
    }
    let lower = url.to_ascii_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("http://")) {
        return Err(AppError::Validation("error.product_download.url"));
    }
    if url
        .chars()
        .any(|c| c.is_control() || c == ' ' || c == '<' || c == '>')
    {
        return Err(AppError::Validation("error.product_download.url"));
    }
    Ok(url)
}

async fn ensure_capacity(pool: &PgPool, product_id: Uuid) -> AppResult<()> {
    let count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM product_downloads WHERE product_id = $1")
            .bind(product_id)
            .fetch_one(pool)
            .await
            .map_err(db_err)?;
    if count >= MAX_PER_PRODUCT {
        return Err(AppError::Validation("error.product_download.too_many"));
    }
    Ok(())
}

pub async fn create_file(pool: &PgPool, n: NewFile<'_>) -> AppResult<ProductDownload> {
    check_meta(n.title, n.description)?;
    if n.filename.is_empty() || n.filename.len() > 120 {
        return Err(AppError::Validation("error.validation"));
    }
    if n.data.is_empty() || n.data.len() > pelty_core::config::upload_limits().download {
        return Err(AppError::BadRequest("error.product_download.too_large"));
    }
    ensure_capacity(pool, n.product_id).await?;
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "INSERT INTO product_downloads
            (product_id, title, description, kind, filename, content_type,
             size_bytes, sha256, data, sort_order)
         VALUES ($1,$2,$3,'file',$4,$5,$6,$7,$8,$9)
         RETURNING {COLS}"
    )))
    .bind(n.product_id)
    .bind(n.title.trim())
    .bind(n.description)
    .bind(n.filename)
    .bind(n.content_type)
    .bind(n.data.len() as i64)
    .bind(n.sha256)
    .bind(n.data)
    .bind(n.sort_order)
    .fetch_one(pool)
    .await
    .map_err(db_err)
}

pub async fn create_link(pool: &PgPool, n: NewLink<'_>) -> AppResult<ProductDownload> {
    check_meta(n.title, n.description)?;
    let url = validate_url(n.url)?;
    ensure_capacity(pool, n.product_id).await?;
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "INSERT INTO product_downloads
            (product_id, title, description, kind, url, sort_order)
         VALUES ($1,$2,$3,'link',$4,$5)
         RETURNING {COLS}"
    )))
    .bind(n.product_id)
    .bind(n.title.trim())
    .bind(n.description)
    .bind(url)
    .bind(n.sort_order)
    .fetch_one(pool)
    .await
    .map_err(db_err)
}

pub async fn list_for_product(pool: &PgPool, product_id: Uuid) -> AppResult<Vec<ProductDownload>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS} FROM product_downloads
         WHERE product_id = $1
         ORDER BY sort_order, created_at, id"
    )))
    .bind(product_id)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

/// All product downloads the customer may access via an active service.
pub async fn list_for_customer(
    pool: &PgPool,
    customer_id: Uuid,
) -> AppResult<Vec<ProductDownload>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS_PREFIX}
         FROM product_downloads d
         WHERE EXISTS (
           SELECT 1 FROM services s
           WHERE s.product_id = d.product_id
             AND s.customer_id = $1 AND s.status = 'active'
         )
         ORDER BY d.sort_order, d.created_at, d.id"
    )))
    .bind(customer_id)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

/// Downloads attached to the product of an owned active service.
pub async fn list_for_service(
    pool: &PgPool,
    customer_id: Uuid,
    service_id: Uuid,
) -> AppResult<Option<Vec<ProductDownload>>> {
    let product: Option<Uuid> = sqlx::query_scalar(
        "SELECT product_id FROM services
         WHERE id = $1 AND customer_id = $2 AND status = 'active'",
    )
    .bind(service_id)
    .bind(customer_id)
    .fetch_optional(pool)
    .await
    .map_err(db_err)?;
    let Some(product_id) = product else {
        return Ok(None);
    };
    Ok(Some(list_for_product(pool, product_id).await?))
}

/// `(filename, content_type, bytes)` for a file download when `customer` may
/// access it (`None` = staff, any product). Links return `None`.
pub async fn fetch_file(
    pool: &PgPool,
    id: Uuid,
    customer: Option<Uuid>,
) -> AppResult<Option<(String, String, Vec<u8>)>> {
    let sql = match customer {
        Some(_) => {
            "SELECT d.filename, d.content_type, d.data
             FROM product_downloads d
             WHERE d.id = $2 AND d.kind = 'file'
               AND EXISTS (
                 SELECT 1 FROM services s
                 WHERE s.product_id = d.product_id
                   AND s.customer_id = $1 AND s.status = 'active'
               )"
        }
        None => {
            "SELECT d.filename, d.content_type, d.data
             FROM product_downloads d
             WHERE d.id = $2 AND d.kind = 'file' AND $1::uuid IS NULL"
        }
    };
    let row: Option<(String, String, Vec<u8>)> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(customer)
        .bind(id)
        .fetch_optional(pool)
        .await
        .map_err(db_err)?;
    Ok(row)
}

/// Link URL when the customer (or staff with `None`) may see it.
pub async fn fetch_link(
    pool: &PgPool,
    id: Uuid,
    customer: Option<Uuid>,
) -> AppResult<Option<String>> {
    let sql = match customer {
        Some(_) => {
            "SELECT d.url FROM product_downloads d
             WHERE d.id = $2 AND d.kind = 'link'
               AND EXISTS (
                 SELECT 1 FROM services s
                 WHERE s.product_id = d.product_id
                   AND s.customer_id = $1 AND s.status = 'active'
               )"
        }
        None => {
            "SELECT d.url FROM product_downloads d
             WHERE d.id = $2 AND d.kind = 'link' AND $1::uuid IS NULL"
        }
    };
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(customer)
        .bind(id)
        .fetch_optional(pool)
        .await
        .map_err(db_err)
}

pub async fn delete(pool: &PgPool, product_id: Uuid, id: Uuid) -> AppResult<()> {
    let r = sqlx::query("DELETE FROM product_downloads WHERE id = $1 AND product_id = $2")
        .bind(id)
        .bind(product_id)
        .execute(pool)
        .await
        .map_err(db_err)?;
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    Ok(())
}

/// Column list with `d.` prefix for joins.
const COLS_PREFIX: &str = "d.id, d.product_id, d.title, d.description, d.kind, d.filename,
    d.content_type, d.size_bytes, d.url, d.sort_order, d.created_at";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_bad_urls() {
        assert!(validate_url("").is_err());
        assert!(validate_url("javascript:alert(1)").is_err());
        assert!(validate_url("ftp://example.com/a").is_err());
        assert!(validate_url("https://example.com/a b").is_err());
        assert_eq!(
            validate_url(" https://cdn.example/file.zip ").unwrap(),
            "https://cdn.example/file.zip"
        );
        assert!(validate_url("http://example.com/x").is_ok());
    }

    #[test]
    fn rejects_empty_meta() {
        assert!(check_meta("", "").is_err());
        assert!(check_meta("ok", &"x".repeat(2001)).is_err());
        assert!(check_meta("ok", "").is_ok());
    }
}
