//! Ticket tag catalog (`tickets.manage`): create, rename colour, delete;
//! assignment stays on `PUT /admin/tickets/{id}/tags`.
use crate::error::ApiResult;
use crate::extract::{perms, RequirePermission};
use crate::AppState;
use axum::extract::{Path, State};
use axum::routing::{get, put};
use axum::{Json, Router};
use pelty_database::audit;
use pelty_database::ticket_tags::{self as tags, TagInput};
use serde_json::{json, Value};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/admin/ticket-tags", get(list).post(create))
        .route("/admin/ticket-tags/{tag}", put(update).delete(delete))
}

type Tm = RequirePermission<perms::TicketsManage>;

#[utoipa::path(get, path = "/api/v1/admin/ticket-tags", responses((status = 200), (status = 403)))]
pub async fn list(State(s): State<AppState>, _p: Tm) -> ApiResult<Json<Value>> {
    Ok(Json(json!({ "items": tags::list(&s.pool).await? })))
}

#[utoipa::path(
    post,
    path = "/api/v1/admin/ticket-tags",
    request_body = TagInput,
    responses((status = 200), (status = 403), (status = 409), (status = 422))
)]
pub async fn create(
    State(s): State<AppState>,
    RequirePermission(u, _): Tm,
    Json(b): Json<TagInput>,
) -> ApiResult<Json<Value>> {
    let tag = tags::create(&s.pool, &b).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "ticket.tag_created",
        Some(&tag),
        u.ip.as_deref(),
        json!({ "name": b.name.trim(), "color": b.color }),
    )
    .await?;
    Ok(Json(json!({ "tag": tag })))
}

#[utoipa::path(
    put,
    path = "/api/v1/admin/ticket-tags/{tag}",
    request_body = TagInput,
    responses((status = 200), (status = 403), (status = 404), (status = 422))
)]
pub async fn update(
    State(s): State<AppState>,
    RequirePermission(u, _): Tm,
    Path(tag): Path<String>,
    Json(b): Json<TagInput>,
) -> ApiResult<Json<Value>> {
    tags::update(&s.pool, &tag, &b).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "ticket.tag_updated",
        Some(&tag),
        u.ip.as_deref(),
        json!({ "name": b.name.trim(), "color": b.color }),
    )
    .await?;
    Ok(Json(json!({ "tag": tag })))
}

#[utoipa::path(
    delete,
    path = "/api/v1/admin/ticket-tags/{tag}",
    responses((status = 200), (status = 403), (status = 404), (status = 422))
)]
pub async fn delete(
    State(s): State<AppState>,
    RequirePermission(u, _): Tm,
    Path(tag): Path<String>,
) -> ApiResult<Json<Value>> {
    tags::delete(&s.pool, &tag).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "ticket.tag_deleted",
        Some(&tag),
        u.ip.as_deref(),
        json!({}),
    )
    .await?;
    Ok(Json(json!({ "ok": true })))
}
