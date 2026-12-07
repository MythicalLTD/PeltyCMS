//! WHMCS "Email Message Log" (staff, all mail with body and resend) and the
//! client area "Email History" (own mail only).
use crate::error::ApiResult;
use crate::extract::{perms, CurrentUser, RequirePermission};
use crate::routes::admin::parse_bound;
use crate::AppState;
use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use pelty_core::AppError;
use pelty_database::email_log::EmailLogFilter;
use pelty_database::{audit, email_log};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/admin/email-log", get(admin_list))
        .route("/admin/email-log/{id}", get(admin_get))
        .route("/admin/email-log/{id}/resend", post(admin_resend))
        .route("/client/emails", get(client_list))
        .route("/client/emails/{id}", get(client_get))
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct ListQuery {
    pub user_id: Option<Uuid>,
    /// Free-text over recipient or subject.
    pub q: Option<String>,
    /// Recipient ("To") substring — WHMCS Email Message Log filter.
    #[serde(alias = "recipient")]
    pub to: Option<String>,
    /// Subject substring.
    pub subject: Option<String>,
    /// Exact status: `sent` or `failed`.
    pub status: Option<String>,
    /// From (inclusive): `YYYY-MM-DD` or RFC 3339.
    pub from: Option<String>,
    /// Until: `YYYY-MM-DD` (whole day, inclusive) or RFC 3339 (exclusive).
    #[serde(alias = "to_date")]
    pub until: Option<String>,
    #[serde(default = "default_limit")]
    pub limit: i64,
    #[serde(default)]
    pub offset: i64,
}

fn default_limit() -> i64 {
    50
}

fn trim(s: &Option<String>) -> Option<String> {
    s.as_deref()
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .map(|v| v.chars().take(200).collect())
}

fn list_filter(f: &ListQuery, force_user: Option<Uuid>) -> ApiResult<EmailLogFilter> {
    let bound = |v: &Option<String>, end| -> ApiResult<Option<time::OffsetDateTime>> {
        match trim(v) {
            None => Ok(None),
            Some(v) => parse_bound(&v, end)
                .map(Some)
                .ok_or_else(|| AppError::Validation("error.invalid_range").into()),
        }
    };
    let (from, until) = (bound(&f.from, false)?, bound(&f.until, true)?);
    if let (Some(a), Some(b)) = (from, until) {
        if a >= b {
            return Err(AppError::Validation("error.invalid_range").into());
        }
    }
    let status = trim(&f.status);
    if let Some(ref s) = status {
        if s != "sent" && s != "failed" {
            return Err(AppError::Validation("error.invalid_status").into());
        }
    }
    Ok(EmailLogFilter {
        user_id: force_user.or(f.user_id),
        q: trim(&f.q),
        to: trim(&f.to),
        subject: trim(&f.subject),
        status,
        from,
        until,
    })
}

#[utoipa::path(
    get,
    path = "/api/v1/admin/email-log",
    params(ListQuery),
    responses((status = 200), (status = 403), (status = 422))
)]
pub async fn admin_list(
    State(s): State<AppState>,
    _p: RequirePermission<perms::CustomersManage>,
    Query(f): Query<ListQuery>,
) -> ApiResult<Json<Value>> {
    let filter = list_filter(&f, None)?;
    let (items, total) = email_log::list(&s.pool, &filter, f.limit, f.offset).await?;
    Ok(Json(json!({ "items": items, "total": total })))
}

#[utoipa::path(get, path = "/api/v1/admin/email-log/{id}", responses((status = 200), (status = 404)))]
pub async fn admin_get(
    State(s): State<AppState>,
    _p: RequirePermission<perms::CustomersManage>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let d = email_log::get(&s.pool, id)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(Json(json!(d)))
}

#[utoipa::path(post, path = "/api/v1/admin/email-log/{id}/resend", responses((status = 200), (status = 404), (status = 409)))]
pub async fn admin_resend(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::CustomersManage>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let d = email_log::get(&s.pool, id)
        .await?
        .ok_or(AppError::NotFound)?;
    if d.body_text == crate::mail::REDACTED {
        return Err(AppError::Conflict("error.email_not_resendable").into());
    }
    crate::mail::resend_logged(&s, &d).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "email.resent",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({ "template": d.entry.template }),
    )
    .await?;
    Ok(Json(json!({ "ok": true })))
}

#[utoipa::path(get, path = "/api/v1/client/emails", params(ListQuery), responses((status = 200), (status = 401)))]
pub async fn client_list(
    State(s): State<AppState>,
    u: CurrentUser,
    Query(f): Query<ListQuery>,
) -> ApiResult<Json<Value>> {
    let filter = list_filter(&f, Some(u.user_id))?;
    let (items, total) = email_log::list(&s.pool, &filter, f.limit, f.offset).await?;
    Ok(Json(json!({ "items": items, "total": total })))
}

#[utoipa::path(get, path = "/api/v1/client/emails/{id}", responses((status = 200), (status = 404)))]
pub async fn client_get(
    State(s): State<AppState>,
    u: CurrentUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let d = email_log::get(&s.pool, id)
        .await?
        .filter(|d| d.entry.user_id == Some(u.user_id))
        .ok_or(AppError::NotFound)?;
    Ok(Json(json!(d)))
}
