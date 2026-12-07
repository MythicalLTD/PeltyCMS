//! Admin-managed cancellation reasons; clients list enabled options.
use crate::error::ApiResult;
use crate::extract::{perms, CurrentUser, RequirePermission};
use crate::AppState;
use axum::extract::{Path, State};
use axum::routing::{delete, get, patch, post};
use axum::{Json, Router};
use pelty_database::{audit, cancellation_reasons as cr};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/client/cancellation-reasons", get(client_list))
        .route(
            "/admin/cancellation-reasons",
            get(admin_list).post(admin_create),
        )
        .route(
            "/admin/cancellation-reasons/{id}",
            patch(admin_patch).delete(admin_delete),
        )
        .route("/admin/cancellation-reasons/{id}/move", post(admin_move))
}

#[utoipa::path(get, path = "/api/v1/client/cancellation-reasons", responses((status = 200), (status = 401)))]
pub async fn client_list(State(s): State<AppState>, _u: CurrentUser) -> ApiResult<Json<Value>> {
    Ok(Json(json!({ "items": cr::list_enabled(&s.pool).await? })))
}

#[utoipa::path(get, path = "/api/v1/admin/cancellation-reasons", responses((status = 200), (status = 403)))]
pub async fn admin_list(
    State(s): State<AppState>,
    _p: RequirePermission<perms::ServicesManage>,
) -> ApiResult<Json<Value>> {
    Ok(Json(json!({ "items": cr::list_all(&s.pool).await? })))
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewReason {
    pub label: String,
    #[serde(default)]
    pub requires_note: bool,
}

#[utoipa::path(post, path = "/api/v1/admin/cancellation-reasons", request_body = NewReason, responses((status = 200), (status = 422)))]
pub async fn admin_create(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::ServicesManage>,
    Json(b): Json<NewReason>,
) -> ApiResult<Json<Value>> {
    let id = cr::create(&s.pool, &b.label, b.requires_note).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "cancellation_reason.created",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({}),
    )
    .await?;
    Ok(Json(json!({ "id": id })))
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PatchReason {
    pub label: Option<String>,
    pub requires_note: Option<bool>,
    pub enabled: Option<bool>,
    pub sort_order: Option<i32>,
}

#[utoipa::path(patch, path = "/api/v1/admin/cancellation-reasons/{id}", request_body = PatchReason, responses((status = 200), (status = 404)))]
pub async fn admin_patch(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::ServicesManage>,
    Path(id): Path<Uuid>,
    Json(b): Json<PatchReason>,
) -> ApiResult<Json<Value>> {
    if b.label.is_none()
        && b.requires_note.is_none()
        && b.enabled.is_none()
        && b.sort_order.is_none()
    {
        return Ok(Json(json!({ "ok": true })));
    }
    cr::patch(
        &s.pool,
        id,
        b.label.as_deref(),
        b.requires_note,
        b.enabled,
        b.sort_order,
    )
    .await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "cancellation_reason.updated",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({}),
    )
    .await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct MoveReason {
    /// `-1` (up) or `1` (down) in the admin catalog list.
    pub delta: i32,
}

#[utoipa::path(post, path = "/api/v1/admin/cancellation-reasons/{id}/move", request_body = MoveReason, responses((status = 200), (status = 404), (status = 422)))]
pub async fn admin_move(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::ServicesManage>,
    Path(id): Path<Uuid>,
    Json(b): Json<MoveReason>,
) -> ApiResult<Json<Value>> {
    cr::move_by(&s.pool, id, b.delta).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "cancellation_reason.updated",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({ "delta": b.delta }),
    )
    .await?;
    Ok(Json(json!({ "ok": true })))
}

#[utoipa::path(delete, path = "/api/v1/admin/cancellation-reasons/{id}", responses((status = 200), (status = 404)))]
pub async fn admin_delete(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::ServicesManage>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    cr::delete(&s.pool, id).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "cancellation_reason.deleted",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({}),
    )
    .await?;
    Ok(Json(json!({ "ok": true })))
}
