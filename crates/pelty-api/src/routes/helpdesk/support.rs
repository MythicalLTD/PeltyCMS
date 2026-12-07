//! Support desk extras (`tickets.manage`): canned replies, tags, merge/split,
//! department transfer/escalation, escalation rules, SLA metrics, staff list;
//! client ratings.
use std::marker::PhantomData;

use crate::error::ApiResult;
use crate::extract::{perms, CurrentUser, RequirePermission};
use crate::routes::customers::customer_of;
use crate::routes::tickets::{admin_get, notify_customer_with, notify_staff};
use crate::AppState;
use axum::extract::{Path, Query, State};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use pelty_core::AppError;
use pelty_database::support::{self, EscalationRule};
use pelty_database::tickets::{self, PRIORITIES};
use pelty_database::{audit, jobs};
use pelty_extensions::events::DomainEvent;
use serde::Deserialize;
use serde_json::{json, Value};
use time::OffsetDateTime;
use uuid::Uuid;

pub const ESCALATE_JOB: &str = "tickets.escalate";

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/client/tickets/{id}/rate", post(client_rate))
        .route("/admin/ticket-canned", get(canned_list).post(canned_create))
        .route("/admin/ticket-satisfaction", get(satisfaction))
        .route(
            "/admin/ticket-canned/{id}",
            put(canned_update).delete(canned_delete),
        )
        .route("/admin/ticket-staff", get(staff))
        .route("/admin/ticket-sla", get(sla))
        .route("/admin/ticket-departments-sla", get(department_slas))
        .route(
            "/admin/ticket-departments/{id}/sla",
            put(set_department_sla),
        )
        .route(
            "/admin/ticket-departments/{id}/hours",
            get(department_hours_get).put(department_hours_put),
        )
        .route("/admin/ticket-escalations", get(rules).post(rule_create))
        .route("/admin/ticket-escalations/run", post(rules_run))
        .route(
            "/admin/settings/ticket-auto-close",
            get(auto_close_get).put(auto_close_put),
        )
        .route(
            "/admin/ticket-escalations/{id}",
            put(rule_update).delete(rule_delete),
        )
        .route("/admin/tickets/{id}/tags", put(set_tags))
        .route("/admin/tickets/{id}/merge", post(merge))
        .route("/admin/tickets/{id}/split", post(split))
        .route("/admin/tickets/{id}/transfer", post(transfer))
}

fn text(v: &str, max: usize, code: &'static str) -> ApiResult<String> {
    let t = v.trim();
    if t.is_empty() || t.chars().count() > max {
        return Err(AppError::Validation(code).into());
    }
    Ok(t.to_string())
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct RateBody {
    pub rating: i16,
    #[serde(default)]
    pub comment: String,
}

#[utoipa::path(post, path = "/api/v1/client/tickets/{id}/rate", request_body = RateBody, responses((status = 200), (status = 422)))]
pub async fn client_rate(
    State(s): State<AppState>,
    u: CurrentUser,
    Path(id): Path<Uuid>,
    Json(b): Json<RateBody>,
) -> ApiResult<Json<Value>> {
    let c = customer_of(&s, &u).await?;
    if !(1..=5).contains(&b.rating) || b.comment.chars().count() > 2000 {
        return Err(AppError::Validation("error.invalid_rating").into());
    }
    support::rate(&s.pool, id, c, b.rating, b.comment.trim()).await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct DepQuery {
    pub department_id: Option<Uuid>,
}

#[utoipa::path(get, path = "/api/v1/admin/ticket-canned", params(DepQuery), responses((status = 200)))]
pub async fn canned_list(
    State(s): State<AppState>,
    _p: RequirePermission<perms::TicketsManage>,
    Query(q): Query<DepQuery>,
) -> ApiResult<Json<Value>> {
    Ok(Json(
        json!({ "items": support::canned(&s.pool, q.department_id).await? }),
    ))
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct CannedBody {
    pub title: String,
    pub body: String,
    #[serde(default)]
    pub department_id: Option<Uuid>,
    /// Free-text grouping shown in the reply picker (WHMCS categories).
    #[serde(default)]
    pub category: String,
}

async fn save_canned(s: &AppState, id: Option<Uuid>, b: CannedBody) -> ApiResult<Json<Value>> {
    let title = text(&b.title, 150, "error.invalid_title")?;
    let body = text(&b.body, 20000, "error.invalid_message")?;
    if b.category.chars().count() > 100 {
        return Err(AppError::Validation("error.invalid_category").into());
    }
    let r =
        support::upsert_canned(&s.pool, id, &title, &body, b.department_id, &b.category).await?;
    Ok(Json(json!(r)))
}

#[utoipa::path(post, path = "/api/v1/admin/ticket-canned", request_body = CannedBody, responses((status = 200), (status = 422)))]
pub async fn canned_create(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::TicketsManage>,
    Json(b): Json<CannedBody>,
) -> ApiResult<Json<Value>> {
    let out = save_canned(&s, None, b).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "ticket.canned_created",
        None,
        u.ip.as_deref(),
        json!({}),
    )
    .await?;
    Ok(out)
}

#[utoipa::path(put, path = "/api/v1/admin/ticket-canned/{id}", request_body = CannedBody, responses((status = 200), (status = 404)))]
pub async fn canned_update(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::TicketsManage>,
    Path(id): Path<Uuid>,
    Json(b): Json<CannedBody>,
) -> ApiResult<Json<Value>> {
    let out = save_canned(&s, Some(id), b).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "ticket.canned_updated",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({}),
    )
    .await?;
    Ok(out)
}

#[utoipa::path(delete, path = "/api/v1/admin/ticket-canned/{id}", responses((status = 200), (status = 404)))]
pub async fn canned_delete(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::TicketsManage>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    support::delete_canned(&s.pool, id).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "ticket.canned_deleted",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({}),
    )
    .await?;
    Ok(Json(json!({ "ok": true })))
}

#[utoipa::path(get, path = "/api/v1/admin/ticket-staff", responses((status = 200)))]
pub async fn staff(
    State(s): State<AppState>,
    _p: RequirePermission<perms::TicketsManage>,
) -> ApiResult<Json<Value>> {
    Ok(Json(json!({ "items": support::staff(&s.pool).await? })))
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct SlaQuery {
    pub days: Option<i64>,
}

#[utoipa::path(get, path = "/api/v1/admin/ticket-sla", params(SlaQuery), responses((status = 200)))]
pub async fn sla(
    State(s): State<AppState>,
    _p: RequirePermission<perms::TicketsManage>,
    Query(q): Query<SlaQuery>,
) -> ApiResult<Json<Value>> {
    let days = q.days.unwrap_or(30).clamp(1, 3650);
    let since = OffsetDateTime::now_utc() - time::Duration::days(days);
    Ok(Json(
        json!({ "days": days, "items": support::sla(&s.pool, since).await? }),
    ))
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct SatisfactionQuery {
    pub days: Option<i64>,
    pub department_id: Option<Uuid>,
    #[serde(default)]
    pub low: bool,
}

/// CSAT report: distribution, per department / staff, recent comments.
#[utoipa::path(get, path = "/api/v1/admin/ticket-satisfaction", params(SatisfactionQuery), responses((status = 200), (status = 403)))]
pub async fn satisfaction(
    State(s): State<AppState>,
    _p: RequirePermission<perms::TicketsManage>,
    Query(q): Query<SatisfactionQuery>,
) -> ApiResult<Json<Value>> {
    let days = q.days.unwrap_or(30).clamp(1, 3650);
    let since = OffsetDateTime::now_utc() - time::Duration::days(days);
    let r = pelty_database::satisfaction::report(&s.pool, since, q.department_id, q.low).await?;
    Ok(Json(json!({ "days": days, "report": r })))
}

#[utoipa::path(get, path = "/api/v1/admin/ticket-departments-sla", responses((status = 200)))]
pub async fn department_slas(
    State(s): State<AppState>,
    _p: RequirePermission<perms::TicketsManage>,
) -> ApiResult<Json<Value>> {
    Ok(Json(
        json!({ "items": support::department_slas(&s.pool).await? }),
    ))
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct DepartmentSlaBody {
    #[serde(default)]
    pub email: String,
    pub sla_first_response_minutes: Option<i32>,
}

#[utoipa::path(put, path = "/api/v1/admin/ticket-departments/{id}/sla", request_body = DepartmentSlaBody, responses((status = 200), (status = 422)))]
pub async fn set_department_sla(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::TicketsManage>,
    Path(id): Path<Uuid>,
    Json(b): Json<DepartmentSlaBody>,
) -> ApiResult<Json<Value>> {
    let email = b.email.trim();
    if !email.is_empty() && (email.len() > 254 || !email.contains('@')) {
        return Err(AppError::Validation("error.invalid_email").into());
    }
    if b.sla_first_response_minutes.is_some_and(|m| m <= 0) {
        return Err(AppError::Validation("error.invalid_sla").into());
    }
    support::set_department_sla(&s.pool, id, email, b.sla_first_response_minutes).await?;
    pelty_database::ticket_sla::sync_department_first_response(
        &s.pool,
        id,
        b.sla_first_response_minutes,
    )
    .await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "ticket.department_sla_set",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({}),
    )
    .await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct DepartmentHoursBody {
    pub hours: Vec<pelty_database::live_chat::OpeningHours>,
}

#[utoipa::path(get, path = "/api/v1/admin/ticket-departments/{id}/hours", responses((status = 200), (status = 404)))]
pub async fn department_hours_get(
    State(s): State<AppState>,
    _p: RequirePermission<perms::TicketsManage>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let hours = pelty_database::department_hours::get(&s.pool, id).await?;
    let now = OffsetDateTime::now_utc();
    Ok(Json(json!({
        "hours": hours,
        "is_open": pelty_database::department_hours::is_open(&hours, now),
    })))
}

#[utoipa::path(put, path = "/api/v1/admin/ticket-departments/{id}/hours", request_body = DepartmentHoursBody, responses((status = 200), (status = 404), (status = 422)))]
pub async fn department_hours_put(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::TicketsManage>,
    Path(id): Path<Uuid>,
    Json(b): Json<DepartmentHoursBody>,
) -> ApiResult<Json<Value>> {
    let hours = pelty_database::department_hours::set(&s.pool, id, &b.hours).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "ticket.department_hours_set",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({ "windows": hours.len() }),
    )
    .await?;
    let now = OffsetDateTime::now_utc();
    Ok(Json(json!({
        "hours": hours,
        "is_open": pelty_database::department_hours::is_open(&hours, now),
    })))
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct RuleBody {
    pub name: String,
    pub department_id: Option<Uuid>,
    #[serde(default)]
    pub statuses: Vec<String>,
    pub priority: Option<String>,
    pub after_minutes: i32,
    pub set_priority: Option<String>,
    pub set_department: Option<Uuid>,
    pub assign_to: Option<Uuid>,
    pub add_tag: Option<String>,
    #[serde(default = "yes")]
    pub is_active: bool,
}

fn yes() -> bool {
    true
}

fn prio_ok(p: &Option<String>) -> ApiResult<()> {
    match p {
        Some(p) if !PRIORITIES.contains(&p.as_str()) => {
            Err(AppError::Validation("error.invalid_priority").into())
        }
        _ => Ok(()),
    }
}

async fn save_rule(s: &AppState, id: Option<Uuid>, b: RuleBody) -> ApiResult<Json<Value>> {
    let name = text(&b.name, 100, "error.invalid_name")?;
    let statuses = if b.statuses.is_empty() {
        vec!["open".to_string(), "customer_reply".to_string()]
    } else {
        b.statuses
    };
    for x in &statuses {
        if x == "closed" || !pelty_database::ticket_statuses::exists(&s.pool, x).await? {
            return Err(AppError::Validation("error.invalid_status").into());
        }
    }
    prio_ok(&b.priority)?;
    prio_ok(&b.set_priority)?;
    if !(1..=525_600).contains(&b.after_minutes) {
        return Err(AppError::Validation("error.invalid_minutes").into());
    }
    let add_tag = match b
        .add_tag
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
    {
        Some(t) => {
            Some(support::normalize_tag(t).ok_or(AppError::Validation("error.invalid_tag"))?)
        }
        None => None,
    };
    if let Some(a) = b.assign_to {
        if !support::staff(&s.pool).await?.iter().any(|x| x.id == a) {
            return Err(AppError::Validation("error.invalid_assignee").into());
        }
    }
    let r = EscalationRule {
        id: id.unwrap_or_default(),
        name,
        department_id: b.department_id,
        statuses,
        priority: b.priority,
        after_minutes: b.after_minutes,
        set_priority: b.set_priority,
        set_department: b.set_department,
        assign_to: b.assign_to,
        add_tag,
        is_active: b.is_active,
    };
    Ok(Json(json!(support::upsert_rule(&s.pool, id, &r).await?)))
}

#[utoipa::path(get, path = "/api/v1/admin/ticket-escalations", responses((status = 200)))]
pub async fn rules(
    State(s): State<AppState>,
    _p: RequirePermission<perms::TicketsManage>,
) -> ApiResult<Json<Value>> {
    Ok(Json(json!({ "items": support::rules(&s.pool).await? })))
}

#[utoipa::path(post, path = "/api/v1/admin/ticket-escalations", request_body = RuleBody, responses((status = 200), (status = 422)))]
pub async fn rule_create(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::TicketsManage>,
    Json(b): Json<RuleBody>,
) -> ApiResult<Json<Value>> {
    let out = save_rule(&s, None, b).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "ticket.escalation_rule_created",
        None,
        u.ip.as_deref(),
        json!({}),
    )
    .await?;
    Ok(out)
}

#[utoipa::path(put, path = "/api/v1/admin/ticket-escalations/{id}", request_body = RuleBody, responses((status = 200), (status = 404)))]
pub async fn rule_update(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::TicketsManage>,
    Path(id): Path<Uuid>,
    Json(b): Json<RuleBody>,
) -> ApiResult<Json<Value>> {
    let out = save_rule(&s, Some(id), b).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "ticket.escalation_rule_updated",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({}),
    )
    .await?;
    Ok(out)
}

#[utoipa::path(delete, path = "/api/v1/admin/ticket-escalations/{id}", responses((status = 200), (status = 404)))]
pub async fn rule_delete(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::TicketsManage>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    support::delete_rule(&s.pool, id).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "ticket.escalation_rule_deleted",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({}),
    )
    .await?;
    Ok(Json(json!({ "ok": true })))
}

/// Enqueue an escalation pass now (durable job; the worker also schedules one
/// every few minutes).
#[utoipa::path(post, path = "/api/v1/admin/ticket-escalations/run", responses((status = 200)))]
pub async fn rules_run(
    State(s): State<AppState>,
    _p: RequirePermission<perms::TicketsManage>,
) -> ApiResult<Json<Value>> {
    let id = jobs::enqueue(
        &s.pool,
        ESCALATE_JOB,
        json!({ "manual": true }),
        None,
        None,
        3,
    )
    .await?;
    Ok(Json(json!({ "job_id": id })))
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct TagsBody {
    pub tags: Vec<String>,
}

#[utoipa::path(put, path = "/api/v1/admin/tickets/{id}/tags", request_body = TagsBody, responses((status = 200), (status = 422)))]
pub async fn set_tags(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::TicketsManage>,
    Path(id): Path<Uuid>,
    Json(b): Json<TagsBody>,
) -> ApiResult<Json<Value>> {
    s.tickets().get(id, None).await?.ok_or(AppError::NotFound)?;
    if b.tags.len() > 20 {
        return Err(AppError::Validation("error.invalid_tag").into());
    }
    let mut tags = b
        .tags
        .iter()
        .map(|t| support::normalize_tag(t).ok_or(AppError::Validation("error.invalid_tag")))
        .collect::<Result<Vec<_>, _>>()?;
    tags.sort();
    tags.dedup();
    support::set_tags(&s.pool, id, &tags).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "ticket.tags_set",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({ "tags": tags }),
    )
    .await?;
    Ok(Json(json!({ "tags": tags })))
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct MergeBody {
    /// Ticket that receives this ticket's messages.
    pub target_id: Uuid,
}

#[utoipa::path(post, path = "/api/v1/admin/tickets/{id}/merge", request_body = MergeBody, responses((status = 200), (status = 404), (status = 422)))]
pub async fn merge(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::TicketsManage>,
    Path(id): Path<Uuid>,
    Json(b): Json<MergeBody>,
) -> ApiResult<Json<Value>> {
    support::merge(&s.pool, id, b.target_id, Some(u.user_id)).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "ticket.merged",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({ "into": b.target_id }),
    )
    .await?;
    Ok(Json(json!({ "ticket_id": b.target_id })))
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct SplitBody {
    pub message_ids: Vec<Uuid>,
    pub subject: String,
}

#[utoipa::path(post, path = "/api/v1/admin/tickets/{id}/split", request_body = SplitBody, responses((status = 200), (status = 422)))]
pub async fn split(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::TicketsManage>,
    Path(id): Path<Uuid>,
    Json(b): Json<SplitBody>,
) -> ApiResult<Json<Value>> {
    let subject = text(&b.subject, 200, "error.invalid_subject")?;
    let mut ids = b.message_ids;
    ids.sort();
    ids.dedup();
    let new = support::split(&s.pool, id, &ids, &subject).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "ticket.split",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({ "new_ticket": new }),
    )
    .await?;
    Ok(Json(json!({ "ticket_id": new })))
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct TransferBody {
    /// Active department to move the ticket into.
    pub department_id: Uuid,
    /// Mark the ticket escalated (sets `escalated_at`, tags `escalated`).
    #[serde(default)]
    pub escalate: bool,
    /// Optional priority change applied with the transfer.
    #[serde(default)]
    pub priority: Option<String>,
    /// Client-visible reply posted with the transfer (WHMCS Message).
    #[serde(default)]
    pub message: String,
    /// When true (default), clear the assignee so the new department can claim it.
    #[serde(default = "transfer_unassign_default")]
    pub unassign: bool,
    /// Skip mailing the client about a public transfer message.
    #[serde(default)]
    pub suppress_email: bool,
}

fn transfer_unassign_default() -> bool {
    true
}

/// Transfer a ticket to another department (WHMCS Transfer / Escalate).
#[utoipa::path(
    post,
    path = "/api/v1/admin/tickets/{id}/transfer",
    request_body = TransferBody,
    responses((status = 200), (status = 404), (status = 422))
)]
pub async fn transfer(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::TicketsManage>,
    Path(id): Path<Uuid>,
    Json(b): Json<TransferBody>,
) -> ApiResult<Json<Value>> {
    let priority = match b
        .priority
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        Some(p) if PRIORITIES.contains(&p) => Some(p.to_string()),
        Some(_) => return Err(AppError::Validation("error.invalid_priority").into()),
        None => None,
    };
    let message = b.message.trim();
    if message.chars().count() > 20000 {
        return Err(AppError::Validation("error.invalid_message").into());
    }
    let moved = support::transfer(
        &s.pool,
        id,
        b.department_id,
        priority.as_deref(),
        b.escalate,
        b.unassign,
    )
    .await?;
    let mut note = format!(
        "Transferred from {} to {}.",
        moved.from_department_name, moved.to_department_name
    );
    if b.escalate {
        note.push_str(" Escalated.");
    }
    tickets::reply(&s.pool, id, u.user_id, true, true, &note, &[]).await?;
    if !message.is_empty() {
        tickets::reply(&s.pool, id, u.user_id, true, false, message, &[]).await?;
    }
    audit::record(
        &s.pool,
        Some(u.user_id),
        "ticket.transferred",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({
            "from_department_id": moved.from_department_id,
            "to_department_id": b.department_id,
            "from": moved.from_department_name,
            "to": moved.to_department_name,
            "escalate": b.escalate,
            "priority": priority,
            "unassign": b.unassign,
            "message": !message.is_empty(),
        }),
    )
    .await?;
    s.emit(DomainEvent::new(
        "ticket.transferred",
        json!({
            "ticket_id": id,
            "from_department_id": moved.from_department_id,
            "to_department_id": b.department_id,
            "escalate": b.escalate,
            "by": u.user_id,
        }),
    ));
    let t = s.tickets().get(id, None).await?.ok_or(AppError::NotFound)?;
    notify_staff(&s, &t, &note).await?;
    if !message.is_empty() && !b.suppress_email {
        notify_customer_with(&s, &t, "ticket_reply").await?;
        s.emit(DomainEvent::new(
            "ticket.replied",
            json!({ "ticket_id": id, "by_staff": true }),
        ));
    }
    admin_get(
        State(s),
        RequirePermission::<perms::TicketsManage>(u, PhantomData),
        Path(id),
    )
    .await
}

#[utoipa::path(get, path = "/api/v1/admin/settings/ticket-auto-close", responses((status = 200), (status = 403)))]
pub async fn auto_close_get(
    State(s): State<AppState>,
    _p: RequirePermission<perms::TicketsManage>,
) -> ApiResult<Json<Value>> {
    Ok(Json(json!(
        pelty_database::support::get_auto_close(&s.pool).await?
    )))
}

#[utoipa::path(put, path = "/api/v1/admin/settings/ticket-auto-close", request_body = pelty_database::support::AutoCloseSettings, responses((status = 200), (status = 422)))]
pub async fn auto_close_put(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::TicketsManage>,
    Json(b): Json<pelty_database::support::AutoCloseSettings>,
) -> ApiResult<Json<Value>> {
    b.validate().map_err(AppError::Validation)?;
    pelty_database::support::put_auto_close(&s.pool, &b).await?;
    pelty_database::audit::record(
        &s.pool,
        Some(u.user_id),
        "settings.ticket_auto_close",
        None,
        u.ip.as_deref(),
        json!({ "hours": b.hours }),
    )
    .await?;
    Ok(Json(json!(b)))
}

/// Close idle tickets and mail each customer (`ticket_auto_closed` + feedback request).
pub async fn run_auto_close(s: &AppState) -> pelty_core::AppResult<usize> {
    let cfg = pelty_database::support::get_auto_close(&s.pool).await?;
    let ids = pelty_database::support::close_inactive(&s.pool, cfg.hours, &cfg.statuses).await?;
    for id in &ids {
        if let Some(t) = s.tickets().get(*id, None).await? {
            if let Err(e) =
                crate::routes::tickets::notify_customer_with(s, &t, "ticket_auto_closed").await
            {
                tracing::warn!(error = ?e.0, ticket = %id, "auto-close mail failed");
            }
            crate::routes::tickets::request_feedback(s, &t).await;
            s.emit(pelty_extensions::events::DomainEvent::new(
                "ticket.closed",
                json!({ "ticket_id": id, "reason": "inactive" }),
            ));
        }
    }
    Ok(ids.len())
}
//! escalation rules, SLA metrics, staff list; client ratings.
use pelty_database::ticket_macros;
use pelty_database::tickets::PRIORITIES;
use pelty_database::{audit, jobs, users};
            "/admin/tickets/{ticket_id}/canned/{id}/insert",
            post(canned_insert),
    /// Lower sorts first in the ticket reply picker.
    pub sort_order: i32,
    if !(-1_000_000..=1_000_000).contains(&b.sort_order) {
        return Err(AppError::Validation("error.validation").into());
    let r = support::upsert_canned(
        &title,
        &body,
        &b.category,
        b.sort_order,
/// Expand placeholders for a ticket and bump the canned reply's use counter.
    path = "/api/v1/admin/tickets/{ticket_id}/canned/{id}/insert",
pub async fn canned_insert(
    Path((ticket_id, id)): Path<(Uuid, Uuid)>,
    let t = s
        .tickets()
        .get(ticket_id, None)
        .await?
        .ok_or(AppError::NotFound)?;
    let canned = support::canned_by_id(&s.pool, id).await?;
    if canned.department_id.is_some_and(|d| d != t.department_id) {
        return Err(AppError::Validation("error.validation").into());
    let me = users::find(&s.pool, u.user_id).await?;
    let staff_name = me
        .as_ref()
        .map(|x| {
            if x.display_name.trim().is_empty() {
                x.email.as_str()
            } else {
                x.display_name.as_str()
        })
        .unwrap_or("");
    let body = ticket_macros::render(
        &canned.body,
        &ticket_macros::Vars {
            customer_name: &t.customer_name,
            customer_email: &t.customer_email,
            ticket_number: t.number,
            ticket_subject: &t.subject,
            department: &t.department_name,
            staff_name,
        },
    let updated = support::bump_canned_uses(&s.pool, id).await?;
        "ticket.canned_inserted",
        Some(&ticket_id.to_string()),
        json!({ "canned_id": id }),
    Ok(Json(json!({
        "body": body,
        "canned": updated,
    })))
    support::merge(&s.pool, id, b.target_id).await?;
            "/admin/settings/ticket-feedback-request",
            get(feedback_request_get).put(feedback_request_put),
#[utoipa::path(get, path = "/api/v1/admin/settings/ticket-feedback-request", responses((status = 200), (status = 403)))]
pub async fn feedback_request_get(
        pelty_database::support::get_feedback_request(&s.pool).await?
#[utoipa::path(put, path = "/api/v1/admin/settings/ticket-feedback-request", request_body = pelty_database::support::FeedbackRequestSettings, responses((status = 200), (status = 403)))]
pub async fn feedback_request_put(
    Json(b): Json<pelty_database::support::FeedbackRequestSettings>,
    pelty_database::support::put_feedback_request(&s.pool, &b).await?;
        "settings.ticket_feedback_request",
        json!({ "enabled": b.enabled }),
/// Close idle tickets and mail each customer (`ticket_auto_closed` + optional feedback).
            "/admin/ticket-departments/{id}/escalation",
            put(set_department_escalation),
        "items": support::staff(&s.pool).await?,
        "roles": support::staff_roles(&s.pool).await?,
pub struct DepartmentEscalationBody {
    /// Minutes without a reply before auto-escalation; null disables.
    pub escalate_after_minutes: Option<i32>,
    pub escalate_to_department: Option<Uuid>,
    /// Staff role (group) to assign from.
    pub escalate_to_role: Option<Uuid>,
#[utoipa::path(put, path = "/api/v1/admin/ticket-departments/{id}/escalation", request_body = DepartmentEscalationBody, responses((status = 200), (status = 422)))]
pub async fn set_department_escalation(
    Json(b): Json<DepartmentEscalationBody>,
    support::set_department_escalation(
        b.escalate_after_minutes,
        b.escalate_to_department,
        b.escalate_to_role,
        "ticket.department_escalation_set",
            "after_minutes": b.escalate_after_minutes,
            "to_department": b.escalate_to_department,
            "to_role": b.escalate_to_role,
    pub assign_role: Option<Uuid>,
    if let Some(role) = b.assign_role {
        match pelty_database::staff::role(&s.pool, role).await {
            Ok(_) => {}
            Err(AppError::NotFound) => {
                return Err(AppError::Validation("error.unknown_role").into());
            Err(e) => return Err(e.into()),
        assign_role: b.assign_role,
/// Close idle tickets and mail each customer (`ticket_auto_closed`).
            "/admin/tickets/{ticket_id}/canned/{id}/preview",
            post(canned_preview),
    /// When true, only active canned replies (ticket reply composer).
    pub for_reply: bool,
        json!({ "items": support::canned(&s.pool, q.department_id, q.for_reply).await? }),
        b.is_active,
fn canned_available(canned: &support::CannedReply, department_id: Uuid) -> Result<(), AppError> {
    if !canned.is_active {
        return Err(AppError::Validation("error.canned_unavailable"));
    if canned.department_id.is_some_and(|d| d != department_id) {
        return Err(AppError::Validation("error.validation"));
    Ok(())
async fn expand_canned_for_ticket(
    pool: &sqlx::PgPool,
    staff_id: Uuid,
    t: &pelty_database::tickets::Ticket,
    canned: &support::CannedReply,
) -> ApiResult<String> {
    let me = users::find(pool, staff_id).await?;
    Ok(ticket_macros::render(
/// Expand placeholders without recording usage (review before insert).
    path = "/api/v1/admin/tickets/{ticket_id}/canned/{id}/preview",
pub async fn canned_preview(
    canned_available(&canned, t.department_id)?;
    let body = expand_canned_for_ticket(&s.pool, u.user_id, &t, &canned).await?;
        "title": canned.title,
        "canned_id": id,
#[derive(Debug, Default, Deserialize, utoipa::ToSchema)]
pub struct CannedInsertBody {
    /// Text after staff edits in the preview dialog.
    pub body: Option<String>,
    request_body = CannedInsertBody,
    body: Option<Json<CannedInsertBody>>,
    let b = body.map(|Json(b)| b).unwrap_or_default();
    canned_available(&canned, t.department_id)?;
    let body = match b.body {
        Some(x) => x,
        None => expand_canned_for_ticket(&s.pool, u.user_id, &t, &canned).await?,
    if body.trim().is_empty() {
