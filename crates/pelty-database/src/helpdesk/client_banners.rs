//! Client-area banners: scheduled, dismissible alerts shown to signed-in clients
//! (WHMCS-style client area announcements / alert bar), distinct from news posts.
use crate::db_err;
use pelty_core::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

const COLS: &str = "id, title, body, tone, link_url, link_label, starts_at, ends_at, is_active, dismissible, sort_order, created_at, updated_at";

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Banner {
    pub id: Uuid,
    pub title: String,
    pub body: String,
    pub tone: String,
    pub link_url: String,
    pub link_label: String,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>)]
    pub starts_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>)]
    pub ends_at: Option<OffsetDateTime>,
    pub is_active: bool,
    pub dismissible: bool,
    pub sort_order: i32,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String)]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String)]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, Deserialize, Serialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct BannerInput {
    pub title: String,
    #[serde(default)]
    pub body: String,
    #[serde(default = "default_tone")]
    pub tone: String,
    #[serde(default)]
    pub link_url: String,
    #[serde(default)]
    pub link_label: String,
    #[serde(default, with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>)]
    pub starts_at: Option<OffsetDateTime>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>)]
    pub ends_at: Option<OffsetDateTime>,
    #[serde(default = "default_true")]
    pub is_active: bool,
    #[serde(default = "default_true")]
    pub dismissible: bool,
    #[serde(default)]
    pub sort_order: i32,
}

fn default_tone() -> String {
    "info".into()
}
fn default_true() -> bool {
    true
}

fn validate(b: &BannerInput) -> AppResult<()> {
    let title = b.title.trim();
    if title.is_empty() || title.chars().count() > 200 {
        return Err(AppError::Validation("error.validation"));
    }
    if b.body.chars().count() > 2000 {
        return Err(AppError::Validation("error.validation"));
    }
    if !matches!(b.tone.as_str(), "info" | "success" | "warning" | "danger") {
        return Err(AppError::Validation("error.validation"));
    }
    if b.link_url.chars().count() > 500 || b.link_label.chars().count() > 80 {
        return Err(AppError::Validation("error.validation"));
    }
    if !b.link_url.is_empty() {
        let ok = b.link_url.starts_with('/')
            || b.link_url.starts_with("https://")
            || b.link_url.starts_with("http://");
        if !ok || b.link_url.contains('\n') || b.link_url.contains('\r') {
            return Err(AppError::Validation("error.validation"));
        }
    }
    if let (Some(s), Some(e)) = (b.starts_at, b.ends_at) {
        if e <= s {
            return Err(AppError::Validation("error.validation"));
        }
    }
    Ok(())
}

pub async fn list_admin(pool: &PgPool) -> AppResult<Vec<Banner>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS} FROM client_banners ORDER BY sort_order, created_at DESC, id"
    )))
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

/// Active banners visible to a signed-in client, excluding ones they dismissed.
pub async fn list_for_client(pool: &PgPool, user_id: Uuid) -> AppResult<Vec<Banner>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS} FROM client_banners b
         WHERE b.is_active
           AND (b.starts_at IS NULL OR b.starts_at <= now())
           AND (b.ends_at IS NULL OR b.ends_at > now())
           AND NOT EXISTS (
             SELECT 1 FROM client_banner_dismissals d
             WHERE d.banner_id = b.id AND d.user_id = $1
           )
         ORDER BY b.sort_order, b.created_at DESC, b.id
         LIMIT 20"
    )))
    .bind(user_id)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

pub async fn create(pool: &PgPool, b: &BannerInput) -> AppResult<Banner> {
    validate(b)?;
    let id = Uuid::new_v4();
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "INSERT INTO client_banners
           (id, title, body, tone, link_url, link_label, starts_at, ends_at, is_active, dismissible, sort_order)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)
         RETURNING {COLS}"
    )))
    .bind(id)
    .bind(b.title.trim())
    .bind(b.body.trim())
    .bind(&b.tone)
    .bind(b.link_url.trim())
    .bind(b.link_label.trim())
    .bind(b.starts_at)
    .bind(b.ends_at)
    .bind(b.is_active)
    .bind(b.dismissible)
    .bind(b.sort_order)
    .fetch_one(pool)
    .await
    .map_err(db_err)
}

pub async fn update(pool: &PgPool, id: Uuid, b: &BannerInput) -> AppResult<Banner> {
    validate(b)?;
    let row = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "UPDATE client_banners SET
           title=$2, body=$3, tone=$4, link_url=$5, link_label=$6,
           starts_at=$7, ends_at=$8, is_active=$9, dismissible=$10, sort_order=$11, updated_at=now()
         WHERE id=$1
         RETURNING {COLS}"
    )))
    .bind(id)
    .bind(b.title.trim())
    .bind(b.body.trim())
    .bind(&b.tone)
    .bind(b.link_url.trim())
    .bind(b.link_label.trim())
    .bind(b.starts_at)
    .bind(b.ends_at)
    .bind(b.is_active)
    .bind(b.dismissible)
    .bind(b.sort_order)
    .fetch_optional(pool)
    .await
    .map_err(db_err)?;
    row.ok_or(AppError::NotFound)
}

pub async fn delete(pool: &PgPool, id: Uuid) -> AppResult<()> {
    let r = sqlx::query("DELETE FROM client_banners WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await
        .map_err(db_err)?;
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    Ok(())
}

/// Persist a dismissal when the banner exists, is active in window, and allows dismiss.
pub async fn dismiss(pool: &PgPool, banner_id: Uuid, user_id: Uuid) -> AppResult<()> {
    let ok: Option<(bool,)> = sqlx::query_as(
        "SELECT dismissible FROM client_banners
         WHERE id = $1 AND is_active
           AND (starts_at IS NULL OR starts_at <= now())
           AND (ends_at IS NULL OR ends_at > now())",
    )
    .bind(banner_id)
    .fetch_optional(pool)
    .await
    .map_err(db_err)?;
    match ok {
        Some((true,)) => {}
        Some((false,)) => return Err(AppError::Validation("error.validation")),
        None => return Err(AppError::NotFound),
    }
    sqlx::query(
        "INSERT INTO client_banner_dismissals (banner_id, user_id) VALUES ($1,$2)
         ON CONFLICT (banner_id, user_id) DO NOTHING",
    )
    .bind(banner_id)
    .bind(user_id)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(())
}
