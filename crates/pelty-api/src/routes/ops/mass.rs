//! Admin list mass actions (WHMCS "With selected…") for clients, services,
//! tickets and domains. Invoices and orders use `bulk.rs`. Each id is handled
//! on its own and reported back, so one bad row never blocks the rest.
use crate::error::{ApiError, ApiResult};
use crate::extract::{perms, CurrentUser, Permission, RequirePermission};
use crate::AppState;
use axum::extract::{Path, State};
use axum::routing::post;
use axum::{Json, Router};
use pelty_core::AppError;
use pelty_database::service_changes as cancellations;
use pelty_database::{audit, client_groups, mass};
use pelty_extensions::events::DomainEvent;
use serde::Deserialize;
use serde_json::{json, Value};
use std::marker::PhantomData;
use uuid::Uuid;

pub const MAX_IDS: usize = 500;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/admin/mass/customers", post(customers))
        .route("/admin/mass/services", post(services))
        .route("/admin/mass/tickets", post(tickets))
        .route("/admin/mass/domains", post(domains))
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct MassBody {
    pub ids: Vec<Uuid>,
    /// customers: set_status | set_group · services: suspend | unsuspend | terminate | cancel |
    /// cancel_end_of_period ·
    /// tickets: set_status | set_priority | assign · domains: auto_renew_on | auto_renew_off
    /// (bulk renew uses POST /admin/domains/bulk action=renew)
    pub action: String,
    /// Status, priority, group id or staff id (null clears group / assignee).
    #[serde(default)]
    pub value: Value,
}

fn ids(b: &MassBody) -> Result<Vec<Uuid>, ApiError> {
    let mut v = b.ids.clone();
    v.sort();
    v.dedup();
    if v.is_empty() || v.len() > MAX_IDS {
        return Err(AppError::Validation("error.mass_ids").into());
    }
    Ok(v)
}

fn as_uuid(v: &Value) -> Result<Option<Uuid>, ApiError> {
    match v {
        Value::Null => Ok(None),
        Value::String(s) => s
            .parse()
            .map(Some)
            .map_err(|_| AppError::Validation("error.validation").into()),
        _ => Err(AppError::Validation("error.validation").into()),
    }
}

fn err_code(e: &ApiError) -> String {
    e.0.code().to_string()
}

fn service_reason(v: &Value, max: usize) -> String {
    v.as_str()
        .unwrap_or("")
        .chars()
        .take(max)
        .collect::<String>()
}

async fn mass_cancel_end_of_period(
    s: &AppState,
    u: &CurrentUser,
    id: Uuid,
    reason: &str,
) -> Result<(), ApiError> {
    let pre = crate::addon_ext::pre_event(
        s,
        "service.before_cancellation_request",
        json!({ "service_id": id, "kind": "end_of_period", "reason": reason, "user_id": u.user_id }),
    )
    .await?;
    let reason = pre
        .get("reason")
        .and_then(Value::as_str)
        .filter(|r| r.len() <= 2000)
        .map(str::to_string)
        .unwrap_or_else(|| reason.to_string());
    let r = cancellations::request_cancel(&s.pool, id, "end_of_period", &reason, Some(u.user_id))
        .await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "service.cancellation_requested",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({ "request_id": r.id, "kind": r.kind, "mass": true }),
    )
    .await?;
    s.emit(DomainEvent::new(
        "service.cancellation_requested",
        json!({ "service_id": id, "request_id": r.id, "kind": r.kind, "reason": reason }),
    ));
    let d = cancellations::decide(&s.pool, r.id, true, &reason, u.user_id).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "service.cancellation_decided",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({ "request_id": r.id, "status": d.request.status, "mass": true }),
    )
    .await?;
    s.emit(DomainEvent::new(
        "service.cancellation_decided",
        json!({ "service_id": id, "request_id": r.id, "status": d.request.status, "approved": true }),
    ));
    if d.cancel_now {
        crate::routes::service_changes::cancel_service(s, id, Some(u.user_id)).await?;
    }
    Ok(())
}

async fn finish(
    s: &AppState,
    u: &CurrentUser,
    entity: &str,
    action: &str,
    out: Vec<Value>,
) -> ApiResult<Json<Value>> {
    let ok = out.iter().filter(|r| r["ok"] == true).count();
    audit::record(
        &s.pool,
        Some(u.user_id),
        &format!("{entity}.mass"),
        None,
        u.ip.as_deref(),
        json!({ "action": action, "count": out.len(), "ok": ok }),
    )
    .await?;
    Ok(Json(
        json!({ "ok": ok, "failed": out.len() - ok, "results": out }),
    ))
}

fn row(id: Uuid, r: Result<(), ApiError>) -> Value {
    match r {
        Ok(()) => json!({ "id": id, "ok": true }),
        Err(e) => json!({ "id": id, "ok": false, "error": err_code(&e) }),
    }
}

fn perm<P: Permission>(u: &CurrentUser) -> RequirePermission<P> {
    RequirePermission(u.clone(), PhantomData)
}

#[utoipa::path(post, path = "/api/v1/admin/mass/customers", request_body = MassBody, responses((status = 200), (status = 403), (status = 422)))]
pub async fn customers(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::CustomersManage>,
    Json(b): Json<MassBody>,
) -> ApiResult<Json<Value>> {
    let list = ids(&b)?;
    let mut out = Vec::new();
    match b.action.as_str() {
        "set_status" => {
            let st = b
                .value
                .as_str()
                .filter(|v| mass::CUSTOMER_STATUSES.contains(v))
                .ok_or(AppError::Validation("error.invalid_status"))?;
            for id in list {
                out.push(row(
                    id,
                    mass::customer_status(&s.pool, id, st)
                        .await
                        .map_err(Into::into),
                ));
            }
        }
        "set_group" => {
            let g = as_uuid(&b.value)?;
            for id in list {
                let r = client_groups::assign(&s.pool, id, g)
                    .await
                    .map_err(ApiError::from)
                    .and_then(|f| {
                        if f {
                            Ok(())
                        } else {
                            Err(AppError::NotFound.into())
                        }
                    });
                out.push(row(id, r));
            }
        }
        _ => return Err(AppError::Validation("error.invalid_action").into()),
    }
    finish(&s, &u, "customer", &b.action, out).await
}

#[utoipa::path(post, path = "/api/v1/admin/mass/services", request_body = MassBody, responses((status = 200), (status = 403), (status = 422)))]
pub async fn services(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::ServicesManage>,
    Json(b): Json<MassBody>,
) -> ApiResult<Json<Value>> {
    let list = ids(&b)?;
    let mut out = Vec::new();
    match b.action.as_str() {
        "cancel_end_of_period" => {
            let reason = service_reason(&b.value, 2000);
            for id in list {
                out.push(row(
                    id,
                    mass_cancel_end_of_period(&s, &u, id, &reason).await,
                ));
            }
        }
        "suspend" | "unsuspend" | "terminate" | "cancel" => {
            let reason = service_reason(&b.value, 500);
            for id in list {
                // Same path as the single-service action: transition, provisioning hook, event.
                let body = serde_json::from_value(json!({ "action": b.action, "reason": reason }))
                    .map_err(|_| AppError::Validation("error.validation"))?;
                let r = crate::routes::billing::admin_service_action(
                    State(s.clone()),
                    perm(&u),
                    Path(id),
                    Json(body),
                )
                .await
                .map(|_| ());
                out.push(row(id, r));
            }
        }
        _ => return Err(AppError::Validation("error.invalid_action").into()),
    }
    finish(&s, &u, "service", &b.action, out).await
}

#[utoipa::path(post, path = "/api/v1/admin/mass/tickets", request_body = MassBody, responses((status = 200), (status = 403), (status = 422)))]
pub async fn tickets(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::TicketsManage>,
    Json(b): Json<MassBody>,
) -> ApiResult<Json<Value>> {
    let list = ids(&b)?;
    let patch = match b.action.as_str() {
        "set_status" => json!({ "status": b.value }),
        "set_priority" => json!({ "priority": b.value }),
        "assign" => json!({ "assigned_to": b.value }),
        _ => return Err(AppError::Validation("error.invalid_action").into()),
    };
    let mut out = Vec::new();
    for id in list {
        let body = serde_json::from_value(patch.clone())
            .map_err(|_| AppError::Validation("error.validation"))?;
        let r =
            crate::routes::tickets::admin_update(State(s.clone()), perm(&u), Path(id), Json(body))
                .await
                .map(|_| ());
        out.push(row(id, r));
    }
    finish(&s, &u, "ticket", &b.action, out).await
}

#[utoipa::path(post, path = "/api/v1/admin/mass/domains", request_body = MassBody, responses((status = 200), (status = 403), (status = 422)))]
pub async fn domains(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::ServicesManage>,
    Json(b): Json<MassBody>,
) -> ApiResult<Json<Value>> {
    let list = ids(&b)?;
    let on = match b.action.as_str() {
        "auto_renew_on" => true,
        "auto_renew_off" => false,
        _ => return Err(AppError::Validation("error.invalid_action").into()),
    };
    let mut out = Vec::new();
    for id in list {
        out.push(row(
            id,
            mass::domain_auto_renew(&s.pool, id, on)
                .await
                .map_err(Into::into),
        ));
    }
    finish(&s, &u, "domain", &b.action, out).await
}
    /// customers: set_status | set_group | set_tax_exempt | password_reset · services: suspend | unsuspend | terminate | cancel ·
fn as_bool(v: &Value) -> Result<bool, ApiError> {
        Value::Bool(b) => Ok(*b),
        Value::String(s) if s == "true" => Ok(true),
        Value::String(s) if s == "false" => Ok(false),
        "set_tax_exempt" => {
            let ex = as_bool(&b.value)?;
                    mass::customer_tax_exempt(&s.pool, id, ex)
        "password_reset" => {
                    crate::routes::account::admin_password_reset_for_customer(
                        &s,
                        id,
                        u.ip.as_deref(),
                    )
                    .map_err(Into::into),
    if !matches!(
        b.action.as_str(),
        "suspend" | "unsuspend" | "terminate" | "cancel"
    ) {
        return Err(AppError::Validation("error.invalid_action").into());
    let reason = b
        .value
        .as_str()
        .take(500)
        .collect::<String>();
        // Same path as the single-service action: transition, provisioning hook, event.
        let body = serde_json::from_value(json!({ "action": b.action, "reason": reason }))
        let r = crate::routes::billing::admin_service_action(
            State(s.clone()),
            perm(&u),
            Path(id),
            Json(body),
        )
        .await
        .map(|_| ());
    /// customers: set_status | set_group · services: suspend | unsuspend | terminate | cancel ·
    /// tickets: set_status | set_priority | assign | set_department · domains: auto_renew_on | auto_renew_off
        "set_department" => json!({ "department_id": b.value }),
