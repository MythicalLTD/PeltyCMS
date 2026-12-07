//! Reusable nameserver templates (WHMCS-style named ns1/ns2/... sets).
use crate::db_err;
use crate::domains::normalize_ns;
use pelty_core::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

const MAX_TEMPLATES: i64 = 100;
const MAX_NAME: usize = 100;
const MAX_DESC: usize = 500;

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct NsTemplate {
    pub id: Uuid,
    pub name: String,
    pub description: String,
    pub nameservers: Vec<String>,
    pub sort_order: i32,
    pub active: bool,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NsTemplateInput {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub nameservers: Vec<String>,
    #[serde(default)]
    pub sort_order: i32,
    #[serde(default = "default_active")]
    pub active: bool,
}

fn default_active() -> bool {
    true
}

fn map_write_err(e: sqlx::Error) -> AppError {
    match &e {
        sqlx::Error::Database(d) if d.constraint() == Some("domain_ns_templates_name_ci") => {
            AppError::Conflict("error.conflict")
        }
        _ => db_err(e),
    }
}

fn check(input: &NsTemplateInput) -> AppResult<Vec<String>> {
    let name = input.name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME {
        return Err(AppError::Validation("error.validation"));
    }
    if input.description.chars().count() > MAX_DESC {
        return Err(AppError::Validation("error.validation"));
    }
    if !(0..=10_000).contains(&input.sort_order) {
        return Err(AppError::Validation("error.validation"));
    }
    let ns = normalize_ns(&input.nameservers)?;
    if ns.len() < 2 {
        return Err(AppError::Validation("error.nameserver_count"));
    }
    Ok(ns)
}

pub async fn list(pool: &PgPool, active_only: bool) -> AppResult<Vec<NsTemplate>> {
    if active_only {
        sqlx::query_as(
            "SELECT id, name, description, nameservers, sort_order, active, created_at, updated_at
             FROM domain_ns_templates WHERE active
             ORDER BY sort_order, name, id LIMIT 200",
        )
        .fetch_all(pool)
        .await
        .map_err(db_err)
    } else {
        sqlx::query_as(
            "SELECT id, name, description, nameservers, sort_order, active, created_at, updated_at
             FROM domain_ns_templates
             ORDER BY sort_order, name, id LIMIT 200",
        )
        .fetch_all(pool)
        .await
        .map_err(db_err)
    }
}

pub async fn get(pool: &PgPool, id: Uuid) -> AppResult<NsTemplate> {
    sqlx::query_as(
        "SELECT id, name, description, nameservers, sort_order, active, created_at, updated_at
         FROM domain_ns_templates WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(db_err)?
    .ok_or(AppError::NotFound)
}

/// Active template only (for client/admin apply).
pub async fn get_active(pool: &PgPool, id: Uuid) -> AppResult<NsTemplate> {
    let t = get(pool, id).await?;
    if !t.active {
        return Err(AppError::NotFound);
    }
    Ok(t)
}

pub async fn create(pool: &PgPool, input: &NsTemplateInput) -> AppResult<NsTemplate> {
    let ns = check(input)?;
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM domain_ns_templates")
        .fetch_one(pool)
        .await
        .map_err(db_err)?;
    if count >= MAX_TEMPLATES {
        return Err(AppError::Validation("error.validation"));
    }
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO domain_ns_templates (id, name, description, nameservers, sort_order, active)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(id)
    .bind(input.name.trim())
    .bind(input.description.trim())
    .bind(&ns)
    .bind(input.sort_order)
    .bind(input.active)
    .execute(pool)
    .await
    .map_err(map_write_err)?;
    get(pool, id).await
}

pub async fn update(pool: &PgPool, id: Uuid, input: &NsTemplateInput) -> AppResult<NsTemplate> {
    let ns = check(input)?;
    let r = sqlx::query(
        "UPDATE domain_ns_templates
         SET name=$2, description=$3, nameservers=$4, sort_order=$5, active=$6, updated_at=now()
         WHERE id=$1",
    )
    .bind(id)
    .bind(input.name.trim())
    .bind(input.description.trim())
    .bind(&ns)
    .bind(input.sort_order)
    .bind(input.active)
    .execute(pool)
    .await
    .map_err(map_write_err)?;
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    get(pool, id).await
}

pub async fn delete(pool: &PgPool, id: Uuid) -> AppResult<()> {
    let r = sqlx::query("DELETE FROM domain_ns_templates WHERE id = $1")
        .bind(id)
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
    fn input_requires_two_nameservers() {
        let bad = NsTemplateInput {
            name: "Cloud".into(),
            description: "".into(),
            nameservers: vec!["ns1.only.test".into()],
            sort_order: 0,
            active: true,
        };
        assert!(check(&bad).is_err());
        let ok = NsTemplateInput {
            name: "Cloud".into(),
            description: "Primary cluster".into(),
            nameservers: vec!["NS1.Cloud.test".into(), "ns2.cloud.test".into()],
            sort_order: 1,
            active: true,
        };
        let ns = check(&ok).unwrap();
        assert_eq!(ns, vec!["ns1.cloud.test", "ns2.cloud.test"]);
        assert!(check(&NsTemplateInput {
            name: " ".into(),
            description: "".into(),
            nameservers: vec!["ns1.a.test".into(), "ns2.a.test".into()],
            sort_order: 0,
            active: true,
        })
        .is_err());
    }
}
