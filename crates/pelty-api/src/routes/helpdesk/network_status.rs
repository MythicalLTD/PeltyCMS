//! Network / service status issues: public status page and staff editor
//! (`status.manage`). Every status change is recorded as a timeline update
//! and emitted as a `network_issue.*` domain event so outgoing webhooks
//! (and plugins) can react to the public status page.
use crate::error::ApiResult;
use crate::extract::{perms, RequirePermission};
use crate::AppState;
use axum::extract::{Path, State};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use pelty_database::audit;
use pelty_database::network_status::{self as ns, IssueBody, UpdateBody};
use pelty_extensions::events::DomainEvent;
use serde_json::{json, Value};
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/public/network-status", get(public_status))
        .route("/admin/network-issues", get(admin_list).post(create))
        .route("/admin/network-issues/{id}", put(update).delete(remove))
        .route("/admin/network-issues/{id}/updates", post(add_update))
}

/// Public: open issues plus anything resolved in the last 14 days.
#[utoipa::path(get, path = "/api/v1/public/network-status", responses((status = 200)))]
pub async fn public_status(State(s): State<AppState>) -> ApiResult<Json<Value>> {
    let items = ns::list(&s.pool, true, 100).await?;
    let open = items
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|i| i["status"] != "resolved" && i["status"] != "scheduled")
                .count()
        })
        .unwrap_or(0);
    Ok(Json(json!({ "operational": open == 0, "items": items })))
}

#[utoipa::path(get, path = "/api/v1/admin/network-issues", responses((status = 200), (status = 403)))]
pub async fn admin_list(
    State(s): State<AppState>,
    RequirePermission(_u, _): RequirePermission<perms::StatusManage>,
) -> ApiResult<Json<Value>> {
    Ok(Json(
        json!({ "items": ns::list(&s.pool, false, 200).await? }),
    ))
}

#[utoipa::path(post, path = "/api/v1/admin/network-issues", request_body = IssueBody, responses((status = 200), (status = 422)))]
pub async fn create(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::StatusManage>,
    Json(b): Json<IssueBody>,
) -> ApiResult<Json<Value>> {
    let id = ns::create(&s.pool, &b, u.user_id).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "network_issue.created",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({ "status": b.status }),
    )
    .await?;
    s.emit(DomainEvent::new(
        "network_issue.created",
        json!({
            "issue_id": id,
            "title": b.title.trim(),
            "kind": b.kind,
            "priority": b.priority,
            "status": b.status,
            "component": b.component.trim(),
            "by": u.user_id,
        }),
    ));
    Ok(Json(json!({ "id": id })))
}

#[utoipa::path(put, path = "/api/v1/admin/network-issues/{id}", request_body = IssueBody, responses((status = 200), (status = 404), (status = 422)))]
pub async fn update(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::StatusManage>,
    Path(id): Path<Uuid>,
    Json(b): Json<IssueBody>,
) -> ApiResult<Json<Value>> {
    ns::update(&s.pool, id, &b).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "network_issue.updated",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({ "status": b.status }),
    )
    .await?;
    s.emit(DomainEvent::new(
        "network_issue.updated",
        json!({
            "issue_id": id,
            "title": b.title.trim(),
            "kind": b.kind,
            "priority": b.priority,
            "status": b.status,
            "component": b.component.trim(),
            "by": u.user_id,
        }),
    ));
    Ok(Json(json!({ "ok": true })))
}

#[utoipa::path(post, path = "/api/v1/admin/network-issues/{id}/updates", request_body = UpdateBody, responses((status = 200), (status = 404), (status = 422)))]
pub async fn add_update(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::StatusManage>,
    Path(id): Path<Uuid>,
    Json(b): Json<UpdateBody>,
) -> ApiResult<Json<Value>> {
    ns::add_update(&s.pool, id, &b, u.user_id).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "network_issue.update_posted",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({ "status": b.status }),
    )
    .await?;
    s.emit(DomainEvent::new(
        "network_issue.update_posted",
        json!({
            "issue_id": id,
            "status": b.status,
            "message": b.message.trim(),
            "by": u.user_id,
        }),
    ));
    Ok(Json(json!({ "ok": true })))
}

#[utoipa::path(delete, path = "/api/v1/admin/network-issues/{id}", responses((status = 200), (status = 404)))]
pub async fn remove(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::StatusManage>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    ns::delete(&s.pool, id).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "network_issue.deleted",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({}),
    )
    .await?;
    s.emit(DomainEvent::new(
        "network_issue.deleted",
        json!({ "issue_id": id, "by": u.user_id }),
    ));
    Ok(Json(json!({ "ok": true })))
}
//! (`status.manage`). Every status change is recorded as a timeline update.
//! Optional `server_id` / `product_id` links highlight issues for signed-in
//! clients whose services match (WHMCS-style "affects you").
use axum::http::HeaderMap;
/// Optional customer for the public page (same pattern as the storefront).
async fn maybe_customer(s: &AppState, headers: &HeaderMap) -> Option<Uuid> {
    let tok = crate::extract::cookie(headers, crate::extract::SESSION_COOKIE)?;
    let ctx = pelty_database::sessions::resolve(
        &pelty_auth::token::hash(&tok),
        s.auth.idle,
        time::Duration::seconds(60),
    .await
    .ok()??;
    if pelty_database::storefront::contact_for_user(&s.pool, ctx.user_id)
        .await
        .ok()?
        .is_some()
    {
        return None;
    }
    s.clients().id_for_user(ctx.user_id).await.ok()
/// When a client session is present, matching server/product links set `affects_me`.
pub async fn public_status(
    headers: HeaderMap,
    let mut items = ns::list(&s.pool, true, 100).await?;
    if let Some(cid) = maybe_customer(&s, &headers).await {
        ns::annotate_affects_me(&s.pool, &mut items, cid).await?;
    }
        json!({ "status": b.status, "server_id": b.server_id, "product_id": b.product_id }),
        json!({ "status": b.status, "server_id": b.server_id, "product_id": b.product_id }),
//! Public visitors can double-opt-in to email updates for new incidents.
use pelty_core::AppError;
use pelty_database::network_status_subs as subs;
use serde::Deserialize;
        .route("/public/network-status/subscribe", post(subscribe))
        .route(
            "/public/network-status/confirm/{token}",
            get(confirm_lookup).post(confirm_apply),
        )
        .route(
            "/public/network-status/unsubscribe/{token}",
            get(unsub_lookup).post(unsub_apply),
        )
#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct SubscribeBody {
    pub email: String,
    #[serde(default)]
    pub locale: Option<String>,
    /// Honeypot: real browsers leave this empty.
    #[serde(default)]
    pub website: String,
/// Request a status-page subscription. Always returns ok (anti-enumeration);
/// confirmation mail is only sent for real addresses that need confirming.
#[utoipa::path(
    post,
    path = "/api/v1/public/network-status/subscribe",
    request_body = SubscribeBody,
    responses((status = 200), (status = 422), (status = 429))
)]
pub async fn subscribe(
    ext: axum::http::Extensions,
    Json(b): Json<SubscribeBody>,
    let ip = ip_of(&ext);
    if !s.auth_limiter.check(&format!("status-sub:{ip}")) {
        return Err(AppError::RateLimited.into());
    if !b.website.trim().is_empty() {
        return Ok(Json(json!({ "ok": true })));
    let locale = b
        .locale
        .as_deref()
        .map(str::trim)
        .filter(|l| !l.is_empty() && s.i18n.has(l))
        .unwrap_or(s.cfg.default_locale.as_str());
    let row = match subs::request(&s.pool, &b.email, locale).await {
        Ok(r) => r,
        Err(AppError::Validation(_)) => {
            return Err(AppError::Validation("error.invalid_email").into())
        }
        Err(e) => return Err(e.into()),
    };
    if row.confirmed_at.is_none() {
        let link = format!(
            "{}/status/confirm/{}",
            s.cfg.public_url.trim_end_matches('/'),
            row.confirm_token
        );
        let mut v = crate::mail::vars(&[("email", &row.email), ("link", &link)]);
        v.insert(
            "company".into(),
            s.i18n.t(&row.locale, "app.name").to_string(),
        );
        crate::mail::enqueue(&s, "status_subscribe_confirm", &row.locale, &row.email, v).await?;
#[utoipa::path(get, path = "/api/v1/public/network-status/confirm/{token}", responses((status = 200), (status = 404)))]
pub async fn confirm_lookup(
    Path(token): Path<Uuid>,
    let row = subs::by_confirm_token(&s.pool, token)
        .await?
        .ok_or(AppError::NotFound)?;
        json!({ "email": row.email, "confirmed": row.confirmed_at.is_some() }),
#[utoipa::path(post, path = "/api/v1/public/network-status/confirm/{token}", responses((status = 200), (status = 404)))]
pub async fn confirm_apply(
    Path(token): Path<Uuid>,
    let row = subs::confirm(&s.pool, token).await?;
    Ok(Json(json!({ "email": row.email, "confirmed": true })))
#[utoipa::path(get, path = "/api/v1/public/network-status/unsubscribe/{token}", responses((status = 200), (status = 404)))]
pub async fn unsub_lookup(
    Path(token): Path<Uuid>,
    let email = subs::lookup_unsub(&s.pool, token)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(Json(json!({ "email": email })))
#[utoipa::path(post, path = "/api/v1/public/network-status/unsubscribe/{token}", responses((status = 200), (status = 404)))]
pub async fn unsub_apply(
    Path(token): Path<Uuid>,
    let email = subs::unsubscribe(&s.pool, token).await?;
    Ok(Json(json!({ "email": email, "unsubscribed": true })))
    let subscribers = subs::confirmed_count(&s.pool).await?;
    Ok(Json(json!({
        "items": ns::list(&s.pool, false, 200).await?,
        "subscribers": subscribers,
    })))
    notify_subscribers(
        &s,
        &b.title,
        &b.component,
        &b.kind,
        &b.status,
        b.description.trim(),
    .await;
    if let Some((title, component, kind)) = issue_meta(&s, id).await {
        notify_subscribers(&s, &title, &component, &kind, &b.status, b.message.trim()).await;
fn ip_of(ext: &axum::http::Extensions) -> String {
    ext.get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
        .map(|c| c.0.ip().to_string())
        .unwrap_or_else(|| "unknown".into())
async fn issue_meta(s: &AppState, id: Uuid) -> Option<(String, String, String)> {
    sqlx::query_as::<_, (String, String, String)>(
        "SELECT title, component, kind FROM network_issues WHERE id = $1",
    .bind(id)
    .fetch_optional(&s.pool)
    .ok()?
async fn notify_subscribers(
    s: &AppState,
    title: &str,
    component: &str,
    kind: &str,
    status: &str,
    message: &str,
) {
    let Ok(list) = subs::confirmed(&s.pool).await else {
        return;
    };
    let base = s.cfg.public_url.trim_end_matches('/');
    let page = format!("{base}/status");
    for sub in list {
        let unsub = format!("{base}/status/unsubscribe/{}", sub.unsub_token);
        let api_unsub = format!(
            "{base}/api/v1/public/network-status/unsubscribe/{}",
            sub.unsub_token
        );
        let mut v = crate::mail::vars(&[
            ("title", title),
            ("component", component),
            ("kind", kind),
            ("status", status),
            ("message", message),
            ("link", &page),
            ("unsubscribe_url", &unsub),
            ("list_unsubscribe", &api_unsub),
        ]);
        v.insert(
            "company".into(),
            s.i18n.t(&sub.locale, "app.name").to_string(),
        );
        let _ = crate::mail::enqueue(s, "status_issue_update", &sub.locale, &sub.email, v).await;
//! clients whose services match (WHMCS-style "affects you"). Public visitors
//! can double-opt-in to email updates for new incidents and timeline posts.
    let operational = ns::public_operational(&items, time::OffsetDateTime::now_utc());
    Ok(Json(json!({ "operational": operational, "items": items })))
        .route("/admin/network-status/subscribers", get(admin_subscribers))
            "/admin/network-status/subscribers/{id}",
            axum::routing::delete(admin_remove_subscriber),
/// Staff: list pending and confirmed status-page subscribers (no tokens).
#[utoipa::path(get, path = "/api/v1/admin/network-status/subscribers", responses((status = 200), (status = 403)))]
pub async fn admin_subscribers(
    let items = subs::admin_list(&s.pool, 200).await?;
        "items": items,
        "confirmed": items.iter().filter(|r| r.confirmed_at.is_some()).count(),
        "pending": items.iter().filter(|r| r.confirmed_at.is_none()).count(),
#[utoipa::path(delete, path = "/api/v1/admin/network-status/subscribers/{id}", responses((status = 200), (status = 403), (status = 404)))]
pub async fn admin_remove_subscriber(
    subs::admin_remove(&s.pool, id).await?;
        "network_status.subscriber_removed",
