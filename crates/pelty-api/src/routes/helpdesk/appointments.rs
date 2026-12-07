//! Staff appointment calendar for support callbacks (`todos.manage`).
use crate::error::ApiResult;
use crate::extract::{perms, RequirePermission};
use crate::AppState;
use axum::extract::{Path, Query, State};
use axum::routing::get;
use axum::{Json, Router};
use pelty_core::AppError;
use pelty_database::appointments::{self, AppointmentInput};
use pelty_database::audit;
use serde::Deserialize;
use serde_json::{json, Value};
use time::Date;
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/admin/appointments",
            get(list_appointments).post(create_appointment),
        )
        .route(
            "/admin/appointments/{id}",
            axum::routing::put(update_appointment).delete(delete_appointment),
        )
}

type Tm = RequirePermission<perms::TodosManage>;

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct AppointmentQuery {
    /// Inclusive YYYY-MM-DD
    pub from: Option<String>,
    /// Inclusive YYYY-MM-DD
    pub to: Option<String>,
}

fn parse_day(s: Option<&str>) -> ApiResult<Option<Date>> {
    match s.map(str::trim).filter(|x| !x.is_empty()) {
        None => Ok(None),
        Some(raw) => Date::parse(raw, &time::format_description::well_known::Iso8601::DATE)
            .map(Some)
            .map_err(|_| AppError::Validation("error.validation").into()),
    }
}

#[utoipa::path(get, path = "/api/v1/admin/appointments", params(AppointmentQuery), responses((status = 200), (status = 403), (status = 422)))]
pub async fn list_appointments(
    State(s): State<AppState>,
    _p: Tm,
    Query(q): Query<AppointmentQuery>,
) -> ApiResult<Json<Value>> {
    let from = parse_day(q.from.as_deref())?;
    let to = parse_day(q.to.as_deref())?;
    Ok(Json(json!({
        "items": appointments::list(&s.pool, from, to).await?
    })))
}

#[utoipa::path(post, path = "/api/v1/admin/appointments", request_body = AppointmentInput, responses((status = 200), (status = 404), (status = 422)))]
pub async fn create_appointment(
    State(s): State<AppState>,
    RequirePermission(u, _): Tm,
    Json(b): Json<AppointmentInput>,
) -> ApiResult<Json<Value>> {
    let id = appointments::create(&s.pool, u.user_id, &b).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "appointment.created",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({ "customer_id": b.customer_id, "scheduled_on": b.scheduled_on.to_string() }),
    )
    .await?;
    Ok(Json(json!({ "id": id })))
}

#[utoipa::path(put, path = "/api/v1/admin/appointments/{id}", request_body = AppointmentInput, responses((status = 200), (status = 404), (status = 422)))]
pub async fn update_appointment(
    State(s): State<AppState>,
    RequirePermission(u, _): Tm,
    Path(id): Path<Uuid>,
    Json(b): Json<AppointmentInput>,
) -> ApiResult<Json<Value>> {
    appointments::update(&s.pool, id, &b).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "appointment.updated",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({ "customer_id": b.customer_id, "scheduled_on": b.scheduled_on.to_string() }),
    )
    .await?;
    Ok(Json(json!({ "ok": true })))
}

#[utoipa::path(delete, path = "/api/v1/admin/appointments/{id}", responses((status = 200), (status = 404)))]
pub async fn delete_appointment(
    State(s): State<AppState>,
    RequirePermission(u, _): Tm,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    appointments::delete(&s.pool, id).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "appointment.deleted",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({}),
    )
    .await?;
    Ok(Json(json!({ "ok": true })))
}
    /// `scheduled` (default), `completed`, `cancelled`, or `all`
    pub status: Option<String>,
    /// Filter by assigned staff user id
    pub assigned_to: Option<Uuid>,
        "items": appointments::list(
            &s.pool,
            from,
            to,
            q.status.as_deref(),
            q.assigned_to,
        .await?
        json!({
            "customer_id": b.customer_id,
            "scheduled_on": b.scheduled_on.map(|d| d.to_string()),
            "starts_at": b.starts_at.map(|t| t.to_string()),
            "status": b.status,
        }),
        json!({
            "customer_id": b.customer_id,
            "scheduled_on": b.scheduled_on.map(|d| d.to_string()),
            "starts_at": b.starts_at.map(|t| t.to_string()),
            "status": b.status,
        }),
