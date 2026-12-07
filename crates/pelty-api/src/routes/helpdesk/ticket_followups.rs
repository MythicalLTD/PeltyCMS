//! Ticket follow-up reminders for staff (`tickets.manage`).
use crate::error::ApiResult;
use crate::extract::{perms, RequirePermission};
use crate::AppState;
use axum::extract::{Path, Query, State};
use axum::routing::get;
use axum::{Json, Router};
use pelty_core::AppError;
use pelty_database::audit;
use pelty_database::ticket_followups::{self, FollowupInput};
use serde::Deserialize;
use serde_json::{json, Value};
use time::OffsetDateTime;
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/admin/ticket-followups", get(list_followups))
        .route(
            "/admin/ticket-followups/{id}",
            axum::routing::put(update_followup).delete(delete_followup),
        )
        .route(
            "/admin/tickets/{id}/followups",
            get(ticket_followups).post(create_followup),
        )
}

type Tm = RequirePermission<perms::TicketsManage>;

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct FollowupQuery {
    /// `open` (pending), `pending`, `done`, `cancelled`, or omit for all.
    pub status: Option<String>,
    pub assigned_to: Option<Uuid>,
    /// Only follow-ups assigned to the current staff user.
    #[serde(default)]
    pub mine: bool,
    /// RFC 3339 upper bound on due_at (inclusive).
    pub due_before: Option<String>,
    /// RFC 3339 lower bound on due_at (inclusive).
    pub due_after: Option<String>,
    /// Only pending follow-ups past due.
    #[serde(default)]
    pub overdue: bool,
}

fn parse_ts(raw: Option<&str>) -> ApiResult<Option<OffsetDateTime>> {
    match raw.map(str::trim).filter(|x| !x.is_empty()) {
        None => Ok(None),
        Some(s) => OffsetDateTime::parse(s, &time::format_description::well_known::Rfc3339)
            .map(Some)
            .map_err(|_| AppError::Validation("error.validation").into()),
    }
}

#[utoipa::path(
    get,
    path = "/api/v1/admin/ticket-followups",
    params(FollowupQuery),
    responses((status = 200), (status = 403), (status = 422))
)]
pub async fn list_followups(
    State(s): State<AppState>,
    RequirePermission(u, _): Tm,
    Query(q): Query<FollowupQuery>,
) -> ApiResult<Json<Value>> {
    let assigned = if q.mine {
        Some(u.user_id)
    } else {
        q.assigned_to
    };
    let items = ticket_followups::list(
        &s.pool,
        q.status.as_deref(),
        assigned,
        parse_ts(q.due_before.as_deref())?,
        parse_ts(q.due_after.as_deref())?,
        q.overdue,
    )
    .await?;
    Ok(Json(json!({ "items": items })))
}

#[utoipa::path(
    get,
    path = "/api/v1/admin/tickets/{id}/followups",
    responses((status = 200), (status = 403), (status = 404))
)]
pub async fn ticket_followups(
    State(s): State<AppState>,
    _p: Tm,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    Ok(Json(json!({
        "items": ticket_followups::for_ticket(&s.pool, id).await?
    })))
}

#[utoipa::path(
    post,
    path = "/api/v1/admin/tickets/{id}/followups",
    request_body = FollowupInput,
    responses((status = 200), (status = 403), (status = 404), (status = 422))
)]
pub async fn create_followup(
    State(s): State<AppState>,
    RequirePermission(u, _): Tm,
    Path(id): Path<Uuid>,
    Json(b): Json<FollowupInput>,
) -> ApiResult<Json<Value>> {
    let fid = ticket_followups::create(&s.pool, id, u.user_id, &b).await?;
    let due = b
        .due_at
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default();
    audit::record(
        &s.pool,
        Some(u.user_id),
        "ticket.followup_created",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({ "followup_id": fid, "due_at": due }),
    )
    .await?;
    Ok(Json(json!({ "id": fid })))
}

#[utoipa::path(
    put,
    path = "/api/v1/admin/ticket-followups/{id}",
    request_body = FollowupInput,
    responses((status = 200), (status = 403), (status = 404), (status = 422))
)]
pub async fn update_followup(
    State(s): State<AppState>,
    RequirePermission(u, _): Tm,
    Path(id): Path<Uuid>,
    Json(b): Json<FollowupInput>,
) -> ApiResult<Json<Value>> {
    ticket_followups::update(&s.pool, id, &b).await?;
    let due = b
        .due_at
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default();
    audit::record(
        &s.pool,
        Some(u.user_id),
        "ticket.followup_updated",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({ "due_at": due, "status": b.status }),
    )
    .await?;
    Ok(Json(json!({ "ok": true })))
}

#[utoipa::path(
    delete,
    path = "/api/v1/admin/ticket-followups/{id}",
    responses((status = 200), (status = 403), (status = 404))
)]
pub async fn delete_followup(
    State(s): State<AppState>,
    RequirePermission(u, _): Tm,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    ticket_followups::delete(&s.pool, id).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "ticket.followup_deleted",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({}),
    )
    .await?;
    Ok(Json(json!({ "ok": true })))
}
