//! Affiliate signup custom fields (WHMCS `tblcustomfields` type=`affiliate`).
use crate::db_err;
use pelty_core::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool};
use std::collections::HashMap;
use uuid::Uuid;

fn v() -> AppError {
    AppError::Validation("error.validation")
}

pub const FIELD_TYPES: [&str; 5] = ["text", "textarea", "dropdown", "checkbox", "link"];

#[derive(Debug, Clone, FromRow, Serialize, utoipa::ToSchema)]
pub struct AffiliateField {
    pub id: Uuid,
    pub name: String,
    pub description: String,
    pub field_type: String,
    pub options: Vec<String>,
    pub required: bool,
    pub admin_only: bool,
    pub sort_order: i32,
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct FieldInput {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub field_type: String,
    #[serde(default)]
    pub options: Vec<String>,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub admin_only: bool,
    #[serde(default)]
    pub sort_order: i32,
}

fn check_field(f: &FieldInput) -> AppResult<Vec<String>> {
    let n = f.name.trim().chars().count();
    if n == 0
        || n > 120
        || f.description.chars().count() > 500
        || !FIELD_TYPES.contains(&f.field_type.as_str())
    {
        return Err(v());
    }
    let opts: Vec<String> = f
        .options
        .iter()
        .map(|o| o.trim().to_string())
        .filter(|o| !o.is_empty())
        .collect();
    if f.field_type == "dropdown"
        && (opts.is_empty() || opts.len() > 100 || opts.iter().any(|o| o.chars().count() > 120))
    {
        return Err(v());
    }
    Ok(if f.field_type == "dropdown" {
        opts
    } else {
        Vec::new()
    })
}

/// Validate and normalise one value. Empty = unset.
pub fn check_value(f: &AffiliateField, raw: &str) -> AppResult<String> {
    let val = raw.trim();
    if val.chars().count() > 2000 {
        return Err(v());
    }
    if val.is_empty() {
        return if f.required {
            Err(AppError::Validation("error.field_required"))
        } else {
            Ok(String::new())
        };
    }
    match f.field_type.as_str() {
        "dropdown" if !f.options.iter().any(|o| o == val) => Err(v()),
        "checkbox" if val != "1" && val != "0" => Err(v()),
        "checkbox" if f.required && val == "0" => Err(AppError::Validation("error.field_required")),
        "link"
            if !(val.starts_with("https://") || val.starts_with("http://"))
                || val.contains(char::is_whitespace) =>
        {
            Err(v())
        }
        "text" | "link" | "dropdown" if val.contains('\n') => Err(v()),
        _ => Ok(val.to_string()),
    }
}

const FCOLS: &str = "id, name, description, field_type, options, required, admin_only, sort_order";

pub async fn fields(pool: &PgPool, include_admin_only: bool) -> AppResult<Vec<AffiliateField>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {FCOLS} FROM affiliate_fields WHERE ($1 OR NOT admin_only) ORDER BY sort_order, name"
    )))
    .bind(include_admin_only)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

pub async fn create_field(pool: &PgPool, f: &FieldInput) -> AppResult<Uuid> {
    let opts = check_field(f)?;
    sqlx::query_scalar(
        "INSERT INTO affiliate_fields (name, description, field_type, options, required, admin_only, sort_order)
         VALUES ($1,$2,$3,$4,$5,$6,$7) RETURNING id",
    )
    .bind(f.name.trim())
    .bind(f.description.trim())
    .bind(&f.field_type)
    .bind(&opts)
    .bind(f.required)
    .bind(f.admin_only)
    .bind(f.sort_order)
    .fetch_one(pool)
    .await
    .map_err(db_err)
}

pub async fn update_field(pool: &PgPool, id: Uuid, f: &FieldInput) -> AppResult<()> {
    let opts = check_field(f)?;
    let r = sqlx::query(
        "UPDATE affiliate_fields SET name=$2, description=$3, field_type=$4, options=$5,
         required=$6, admin_only=$7, sort_order=$8 WHERE id=$1",
    )
    .bind(id)
    .bind(f.name.trim())
    .bind(f.description.trim())
    .bind(&f.field_type)
    .bind(&opts)
    .bind(f.required)
    .bind(f.admin_only)
    .bind(f.sort_order)
    .execute(pool)
    .await
    .map_err(db_err)?;
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    Ok(())
}

pub async fn delete_field(pool: &PgPool, id: Uuid) -> AppResult<()> {
    let r = sqlx::query("DELETE FROM affiliate_fields WHERE id=$1")
        .bind(id)
        .execute(pool)
        .await
        .map_err(db_err)?;
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    Ok(())
}

pub async fn values(pool: &PgPool, affiliate: Uuid) -> AppResult<HashMap<Uuid, String>> {
    let rows: Vec<(Uuid, String)> =
        sqlx::query_as("SELECT field_id, value FROM affiliate_field_values WHERE affiliate_id=$1")
            .bind(affiliate)
            .fetch_all(pool)
            .await
            .map_err(db_err)?;
    Ok(rows.into_iter().collect())
}

pub async fn affiliate_exists(pool: &PgPool, affiliate: Uuid) -> AppResult<()> {
    let ok: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM affiliates WHERE id=$1)")
        .bind(affiliate)
        .fetch_one(pool)
        .await
        .map_err(db_err)?;
    if !ok {
        return Err(AppError::NotFound);
    }
    Ok(())
}

/// Save values for fields visible to the caller (`staff` = all fields).
/// Fields not in `input` keep their value, but required visible fields must
/// end up non-empty. Unknown / hidden field ids are rejected.
pub async fn set_values(
    pool: &PgPool,
    affiliate: Uuid,
    staff: bool,
    input: &HashMap<Uuid, String>,
) -> AppResult<()> {
    affiliate_exists(pool, affiliate).await?;
    let fs = fields(pool, staff).await?;
    if input.keys().any(|k| !fs.iter().any(|f| f.id == *k)) {
        return Err(v());
    }
    let current = values(pool, affiliate).await?;
    let mut tx = pool.begin().await.map_err(db_err)?;
    for f in &fs {
        let raw = match input.get(&f.id) {
            Some(x) => x.as_str(),
            None => current.get(&f.id).map(String::as_str).unwrap_or(""),
        };
        let val = check_value(f, raw)?;
        if !input.contains_key(&f.id) {
            continue;
        }
        if val.is_empty() {
            sqlx::query("DELETE FROM affiliate_field_values WHERE affiliate_id=$1 AND field_id=$2")
                .bind(affiliate)
                .bind(f.id)
                .execute(&mut *tx)
                .await
                .map_err(db_err)?;
        } else {
            sqlx::query(
                "INSERT INTO affiliate_field_values (affiliate_id, field_id, value) VALUES ($1,$2,$3)
                 ON CONFLICT (affiliate_id, field_id) DO UPDATE SET value = EXCLUDED.value",
            )
            .bind(affiliate)
            .bind(f.id)
            .bind(&val)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
        }
    }
    tx.commit().await.map_err(db_err)
}

/// Check signup payload against client-visible fields before enroll.
pub async fn validate_signup(pool: &PgPool, input: &HashMap<Uuid, String>) -> AppResult<()> {
    let fs = fields(pool, false).await?;
    if input.keys().any(|k| !fs.iter().any(|f| f.id == *k)) {
        return Err(v());
    }
    for f in &fs {
        let raw = input.get(&f.id).map(String::as_str).unwrap_or("");
        check_value(f, raw)?;
    }
    Ok(())
}

/// Persist signup values after a new affiliate row exists.
pub async fn apply_signup(
    pool: &PgPool,
    affiliate: Uuid,
    input: &HashMap<Uuid, String>,
) -> AppResult<()> {
    set_values(pool, affiliate, false, input).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(t: &str, required: bool) -> AffiliateField {
        AffiliateField {
            id: Uuid::new_v4(),
            name: "F".into(),
            description: String::new(),
            field_type: t.into(),
            options: vec!["A".into(), "B".into()],
            required,
            admin_only: false,
            sort_order: 0,
        }
    }

    #[test]
    fn values_are_validated_per_type() {
        assert_eq!(check_value(&f("text", false), "  hi ").unwrap(), "hi");
        assert!(check_value(&f("text", false), "a\nb").is_err());
        assert_eq!(check_value(&f("textarea", false), "a\nb").unwrap(), "a\nb");
        assert!(check_value(&f("text", true), " ").is_err());
        assert_eq!(check_value(&f("text", false), "").unwrap(), "");
        assert!(check_value(&f("dropdown", false), "C").is_err());
        assert_eq!(check_value(&f("dropdown", false), "B").unwrap(), "B");
        assert!(check_value(&f("checkbox", false), "yes").is_err());
        assert!(check_value(&f("checkbox", true), "0").is_err());
        assert!(check_value(&f("link", false), "javascript:alert(1)").is_err());
        assert!(check_value(&f("link", false), "https://ok.example/x").is_ok());
        assert!(check_value(&f("text", false), &"x".repeat(2001)).is_err());
    }

    #[test]
    fn field_definitions() {
        let base = FieldInput {
            name: "Site".into(),
            description: String::new(),
            field_type: "dropdown".into(),
            options: vec![" ".into()],
            required: false,
            admin_only: false,
            sort_order: 0,
        };
        assert!(check_field(&base).is_err());
        assert_eq!(
            check_field(&FieldInput {
                options: vec![" a ".into(), "".into()],
                ..base.clone()
            })
            .unwrap(),
            vec!["a".to_string()]
        );
        assert!(check_field(&FieldInput {
            field_type: "bogus".into(),
            options: vec![],
            ..base
        })
        .is_err());
    }
}
