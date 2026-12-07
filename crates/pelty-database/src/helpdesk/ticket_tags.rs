//! Admin ticket tag catalog (WHMCS-style predefined tags with colour).
//! Assignment rows live in `ticket_tags`; this module manages the catalog
//! and helpers used when staff set tags on a ticket.
use crate::db_err;
use crate::support::normalize_tag;
use pelty_core::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool};
use time::OffsetDateTime;

pub const COLORS: &[&str] = &["default", "secondary", "destructive", "outline"];

#[derive(Debug, Clone, FromRow, Serialize, utoipa::ToSchema)]
pub struct TagDef {
    pub tag: String,
    pub name: String,
    pub color: String,
    pub tickets: i64,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct TagInput {
    /// Identifier; normalised like assignment tags. Required on create.
    #[serde(default)]
    pub tag: String,
    pub name: String,
    #[serde(default = "default_color")]
    pub color: String,
}

fn default_color() -> String {
    "secondary".into()
}

fn v() -> AppError {
    AppError::Validation("error.invalid_tag")
}

pub fn validate(i: &TagInput, creating: bool) -> AppResult<Option<String>> {
    let n = i.name.trim().chars().count();
    if n == 0 || n > 60 || !COLORS.contains(&i.color.as_str()) {
        return Err(v());
    }
    if !creating {
        return Ok(None);
    }
    normalize_tag(&i.tag).map(Some).ok_or_else(v)
}

pub async fn list(pool: &PgPool) -> AppResult<Vec<TagDef>> {
    sqlx::query_as(
        "SELECT c.tag, c.name, c.color, c.created_at,
            (SELECT count(*)::bigint FROM ticket_tags t WHERE t.tag = c.tag) AS tickets
         FROM ticket_tag_catalog c
         ORDER BY c.name, c.tag",
    )
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

pub async fn create(pool: &PgPool, i: &TagInput) -> AppResult<String> {
    let tag = validate(i, true)?.ok_or_else(v)?;
    let r = sqlx::query(
        "INSERT INTO ticket_tag_catalog (tag, name, color) VALUES ($1,$2,$3) ON CONFLICT DO NOTHING",
    )
    .bind(&tag)
    .bind(i.name.trim())
    .bind(&i.color)
    .execute(pool)
    .await
    .map_err(db_err)?;
    if r.rows_affected() == 0 {
        return Err(AppError::Conflict("error.ticket_tag_exists"));
    }
    Ok(tag)
}

/// Update display name / colour. `tag` path is the existing identifier.
pub async fn update(pool: &PgPool, tag: &str, i: &TagInput) -> AppResult<()> {
    let key = normalize_tag(tag).ok_or_else(v)?;
    validate(i, false)?;
    let r = sqlx::query("UPDATE ticket_tag_catalog SET name = $2, color = $3 WHERE tag = $1")
        .bind(&key)
        .bind(i.name.trim())
        .bind(&i.color)
        .execute(pool)
        .await
        .map_err(db_err)?;
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    Ok(())
}

/// Remove the catalog entry and strip the tag from every ticket.
pub async fn delete(pool: &PgPool, tag: &str) -> AppResult<()> {
    let key = normalize_tag(tag).ok_or_else(v)?;
    let mut tx = pool.begin().await.map_err(db_err)?;
    let r = sqlx::query("DELETE FROM ticket_tag_catalog WHERE tag = $1")
        .bind(&key)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    sqlx::query("DELETE FROM ticket_tags WHERE tag = $1")
        .bind(&key)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    tx.commit().await.map_err(db_err)
}

/// Ensure each tag exists in the catalog (name defaults to the slug).
pub async fn ensure(pool: &PgPool, tags: &[String]) -> AppResult<()> {
    if tags.is_empty() {
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO ticket_tag_catalog (tag, name)
         SELECT t, t FROM unnest($1::text[]) AS t
         ON CONFLICT DO NOTHING",
    )
    .bind(tags)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_normalises_and_rejects() {
        let ok = TagInput {
            tag: " VIP Client ".into(),
            name: "VIP".into(),
            color: "destructive".into(),
        };
        assert_eq!(validate(&ok, true).unwrap().as_deref(), Some("vip-client"));
        let bad = TagInput {
            tag: "!!".into(),
            name: "x".into(),
            color: "secondary".into(),
        };
        assert!(validate(&bad, true).is_err());
        let color = TagInput {
            tag: "ok".into(),
            name: "Ok".into(),
            color: "neon".into(),
        };
        assert!(validate(&color, true).is_err());
        let upd = TagInput {
            tag: String::new(),
            name: "VIP clients".into(),
            color: "default".into(),
        };
        assert_eq!(validate(&upd, false).unwrap(), None);
    }
}
