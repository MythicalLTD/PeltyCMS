//! Client-area banner manager: staff CRUD (`content.manage`) and client list/dismiss.
use crate::error::ApiResult;
use crate::extract::{perms, CurrentUser, RequirePermission};
use crate::AppState;
use axum::extract::{Path, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use pelty_database::audit;
use pelty_database::client_banners::{self as banners, BannerInput};
use serde_json::{json, Value};
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/admin/client-banners",
            get(admin_list).post(admin_create),
        )
        .route(
            "/admin/client-banners/{id}",
            axum::routing::put(admin_update).delete(admin_delete),
        )
        .route("/client/banners", get(client_list))
        .route("/client/banners/{id}/dismiss", post(client_dismiss))
}

type Cm = RequirePermission<perms::ContentManage>;

#[utoipa::path(get, path = "/api/v1/admin/client-banners", responses((status = 200), (status = 403)))]
pub async fn admin_list(State(s): State<AppState>, _: Cm) -> ApiResult<Json<Value>> {
    Ok(Json(json!({ "items": banners::list_admin(&s.pool).await? })))
}

#[utoipa::path(post, path = "/api/v1/admin/client-banners", request_body = BannerInput, responses((status = 200), (status = 422)))]
pub async fn admin_create(
    State(s): State<AppState>,
    RequirePermission(u, _): Cm,
    Json(b): Json<BannerInput>,
) -> ApiResult<Json<Value>> {
    let row = banners::create(&s.pool, &b).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "client_banner.created",
        Some(&row.id.to_string()),
        u.ip.as_deref(),
        json!({ "tone": row.tone, "is_active": row.is_active }),
    )
    .await?;
    Ok(Json(json!({ "banner": row })))
}

#[utoipa::path(put, path = "/api/v1/admin/client-banners/{id}", request_body = BannerInput, responses((status = 200), (status = 404), (status = 422)))]
pub async fn admin_update(
    State(s): State<AppState>,
    RequirePermission(u, _): Cm,
    Path(id): Path<Uuid>,
    Json(b): Json<BannerInput>,
) -> ApiResult<Json<Value>> {
    let row = banners::update(&s.pool, id, &b).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "client_banner.updated",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({ "tone": row.tone, "is_active": row.is_active }),
    )
    .await?;
    Ok(Json(json!({ "banner": row })))
}

#[utoipa::path(delete, path = "/api/v1/admin/client-banners/{id}", responses((status = 200), (status = 404)))]
pub async fn admin_delete(
    State(s): State<AppState>,
    RequirePermission(u, _): Cm,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    banners::delete(&s.pool, id).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "client_banner.deleted",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({}),
    )
    .await?;
    Ok(Json(json!({ "ok": true })))
}

#[utoipa::path(get, path = "/api/v1/client/banners", responses((status = 200), (status = 401)))]
pub async fn client_list(State(s): State<AppState>, u: CurrentUser) -> ApiResult<Json<Value>> {
    Ok(Json(
        json!({ "items": banners::list_for_client(&s.pool, u.user_id).await? }),
    ))
}

#[utoipa::path(post, path = "/api/v1/client/banners/{id}/dismiss", responses((status = 200), (status = 404), (status = 422)))]
pub async fn client_dismiss(
    State(s): State<AppState>,
    u: CurrentUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    banners::dismiss(&s.pool, id, u.user_id).await?;
    Ok(Json(json!({ "ok": true })))
}
