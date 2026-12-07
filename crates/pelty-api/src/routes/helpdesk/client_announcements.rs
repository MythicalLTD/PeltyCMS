//! Timed client-area announcement banners: admin CRUD (`content.manage`) and
//! the active list for signed-in clients.
use crate::error::ApiResult;
use crate::extract::{perms, CurrentUser, RequirePermission};
use crate::AppState;
use axum::extract::{Path, State};
use axum::routing::{get, put};
use axum::{Json, Router};
use pelty_core::AppError;
use pelty_database::audit;
use pelty_database::client_announcements::{
    self as ca, ClientAnnouncement, ClientAnnouncementInput,
};
use serde_json::{json, Value};
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/admin/client-announcements",
            get(admin_list).post(admin_create),
        )
        .route(
            "/admin/client-announcements/{id}",
            put(admin_update).delete(admin_delete),
        )
        .route("/client/announcements/active", get(client_active))
}

#[utoipa::path(get, path = "/api/v1/admin/client-announcements", responses((status = 200), (status = 403)))]
pub async fn admin_list(
    State(s): State<AppState>,
    _p: RequirePermission<perms::ContentManage>,
) -> ApiResult<Json<Value>> {
    Ok(Json(json!({ "items": ca::list(&s.pool).await? })))
}

#[utoipa::path(post, path = "/api/v1/admin/client-announcements", request_body = ClientAnnouncementInput, responses((status = 200, body = ClientAnnouncement), (status = 403), (status = 422)))]
pub async fn admin_create(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::ContentManage>,
    Json(i): Json<ClientAnnouncementInput>,
) -> ApiResult<Json<ClientAnnouncement>> {
    let a = ca::create(&s.pool, &i).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "client_announcement.created",
        Some(&a.id.to_string()),
        u.ip.as_deref(),
        json!({ "title": a.title }),
    )
    .await?;
    Ok(Json(a))
}

#[utoipa::path(put, path = "/api/v1/admin/client-announcements/{id}", request_body = ClientAnnouncementInput, params(("id" = Uuid, Path)), responses((status = 200, body = ClientAnnouncement), (status = 403), (status = 404), (status = 422)))]
pub async fn admin_update(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::ContentManage>,
    Path(id): Path<Uuid>,
    Json(i): Json<ClientAnnouncementInput>,
) -> ApiResult<Json<ClientAnnouncement>> {
    let a = ca::update(&s.pool, id, &i).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "client_announcement.updated",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({ "title": a.title, "enabled": a.enabled }),
    )
    .await?;
    Ok(Json(a))
}

#[utoipa::path(delete, path = "/api/v1/admin/client-announcements/{id}", params(("id" = Uuid, Path)), responses((status = 200), (status = 403), (status = 404)))]
pub async fn admin_delete(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::ContentManage>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    if !ca::delete(&s.pool, id).await? {
        return Err(AppError::NotFound.into());
    }
    audit::record(
        &s.pool,
        Some(u.user_id),
        "client_announcement.deleted",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({}),
    )
    .await?;
    Ok(Json(json!({ "ok": true })))
}

/// Active banners for the signed-in client area.
#[utoipa::path(get, path = "/api/v1/client/announcements/active", responses((status = 200), (status = 401)))]
pub async fn client_active(
    State(s): State<AppState>,
    _u: CurrentUser,
) -> ApiResult<Json<Value>> {
    Ok(Json(json!({ "items": ca::active(&s.pool).await? })))
}
