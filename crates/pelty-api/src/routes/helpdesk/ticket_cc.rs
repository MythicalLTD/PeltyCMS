//! Ticket CC recipients for staff and clients.
use crate::error::ApiResult;
use crate::extract::{perms, CurrentUser, RequirePermission};
use crate::routes::customers::customer_for;
use crate::AppState;
use axum::extract::{Path, State};
use axum::routing::{delete, get};
use axum::{Json, Router};
use pelty_core::AppError;
use pelty_database::audit;
use pelty_database::ticket_cc::{self, CcBody};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/admin/tickets/{id}/cc",
            get(admin_list).put(admin_set).post(admin_add),
        )
        .route("/admin/tickets/{id}/cc/{email}", delete(admin_remove))
        .route(
            "/client/tickets/{id}/cc",
            get(client_list).put(client_set).post(client_add),
        )
        .route("/client/tickets/{id}/cc/{email}", delete(client_remove))
}

type Tm = RequirePermission<perms::TicketsManage>;

#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CcAddBody {
    pub email: String,
}

async fn client_owns(s: &AppState, u: &CurrentUser, id: Uuid) -> ApiResult<()> {
    let cid = customer_for(s, u, "tickets").await?;
    s.tickets()
        .get(id, Some(cid))
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(())
}

#[utoipa::path(get, path = "/api/v1/admin/tickets/{id}/cc", responses((status = 200), (status = 403), (status = 404)))]
pub async fn admin_list(
    State(s): State<AppState>,
    _p: Tm,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    Ok(Json(
        json!({ "items": ticket_cc::list(&s.pool, id).await? }),
    ))
}

#[utoipa::path(put, path = "/api/v1/admin/tickets/{id}/cc", request_body = CcBody, responses((status = 200), (status = 403), (status = 404), (status = 422)))]
pub async fn admin_set(
    State(s): State<AppState>,
    RequirePermission(u, _): Tm,
    Path(id): Path<Uuid>,
    Json(b): Json<CcBody>,
) -> ApiResult<Json<Value>> {
    let items = ticket_cc::set(&s.pool, id, &b.emails, Some(u.user_id)).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "ticket.cc_set",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({ "count": items.len() }),
    )
    .await?;
    Ok(Json(json!({ "items": items })))
}

#[utoipa::path(post, path = "/api/v1/admin/tickets/{id}/cc", request_body = CcAddBody, responses((status = 200), (status = 403), (status = 404), (status = 422)))]
pub async fn admin_add(
    State(s): State<AppState>,
    RequirePermission(u, _): Tm,
    Path(id): Path<Uuid>,
    Json(b): Json<CcAddBody>,
) -> ApiResult<Json<Value>> {
    let items = ticket_cc::add(&s.pool, id, &b.email, Some(u.user_id)).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "ticket.cc_added",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({ "email": b.email.trim().to_lowercase() }),
    )
    .await?;
    Ok(Json(json!({ "items": items })))
}

#[utoipa::path(delete, path = "/api/v1/admin/tickets/{id}/cc/{email}", responses((status = 200), (status = 403), (status = 404)))]
pub async fn admin_remove(
    State(s): State<AppState>,
    RequirePermission(u, _): Tm,
    Path((id, email)): Path<(Uuid, String)>,
) -> ApiResult<Json<Value>> {
    let items = ticket_cc::remove(&s.pool, id, &email).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "ticket.cc_removed",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({ "email": email.trim().to_lowercase() }),
    )
    .await?;
    Ok(Json(json!({ "items": items })))
}

#[utoipa::path(get, path = "/api/v1/client/tickets/{id}/cc", responses((status = 200), (status = 404)))]
pub async fn client_list(
    State(s): State<AppState>,
    u: CurrentUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    client_owns(&s, &u, id).await?;
    Ok(Json(
        json!({ "items": ticket_cc::list(&s.pool, id).await? }),
    ))
}

#[utoipa::path(put, path = "/api/v1/client/tickets/{id}/cc", request_body = CcBody, responses((status = 200), (status = 404), (status = 422)))]
pub async fn client_set(
    State(s): State<AppState>,
    u: CurrentUser,
    Path(id): Path<Uuid>,
    Json(b): Json<CcBody>,
) -> ApiResult<Json<Value>> {
    client_owns(&s, &u, id).await?;
    let items = ticket_cc::set(&s.pool, id, &b.emails, Some(u.user_id)).await?;
    Ok(Json(json!({ "items": items })))
}

#[utoipa::path(post, path = "/api/v1/client/tickets/{id}/cc", request_body = CcAddBody, responses((status = 200), (status = 404), (status = 422)))]
pub async fn client_add(
    State(s): State<AppState>,
    u: CurrentUser,
    Path(id): Path<Uuid>,
    Json(b): Json<CcAddBody>,
) -> ApiResult<Json<Value>> {
    client_owns(&s, &u, id).await?;
    let items = ticket_cc::add(&s.pool, id, &b.email, Some(u.user_id)).await?;
    Ok(Json(json!({ "items": items })))
}

#[utoipa::path(delete, path = "/api/v1/client/tickets/{id}/cc/{email}", responses((status = 200), (status = 404)))]
pub async fn client_remove(
    State(s): State<AppState>,
    u: CurrentUser,
    Path((id, email)): Path<(Uuid, String)>,
) -> ApiResult<Json<Value>> {
    client_owns(&s, &u, id).await?;
    let items = ticket_cc::remove(&s.pool, id, &email).await?;
    Ok(Json(json!({ "items": items })))
}
