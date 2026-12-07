//! Staff SMS message log (billing alert texts).
use crate::error::ApiResult;
use crate::extract::{perms, RequirePermission};
use crate::AppState;
use axum::extract::{Path, Query, State};
use axum::routing::get;
use axum::{Json, Router};
use pelty_core::AppError;
use pelty_database::sms_log;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/admin/sms-log", get(admin_list))
        .route("/admin/sms-log/{id}", get(admin_get))
}

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    pub user_id: Option<Uuid>,
    pub q: Option<String>,
    #[serde(default = "default_limit")]
    pub limit: i64,
    #[serde(default)]
    pub offset: i64,
}

fn default_limit() -> i64 {
    50
}

fn q(s: &Option<String>) -> Option<&str> {
    s.as_deref().map(str::trim).filter(|x| !x.is_empty())
}

#[utoipa::path(get, path = "/api/v1/admin/sms-log", responses((status = 200), (status = 403)))]
pub async fn admin_list(
    State(s): State<AppState>,
    _p: RequirePermission<perms::CustomersManage>,
    Query(f): Query<ListQuery>,
) -> ApiResult<Json<Value>> {
    let (items, total) = sms_log::list(&s.pool, f.user_id, q(&f.q), f.limit, f.offset).await?;
    Ok(Json(json!({ "items": items, "total": total })))
}

#[utoipa::path(get, path = "/api/v1/admin/sms-log/{id}", responses((status = 200), (status = 404)))]
pub async fn admin_get(
    State(s): State<AppState>,
    _p: RequirePermission<perms::CustomersManage>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let d = sms_log::get(&s.pool, id).await?.ok_or(AppError::NotFound)?;
    Ok(Json(json!(d)))
}
