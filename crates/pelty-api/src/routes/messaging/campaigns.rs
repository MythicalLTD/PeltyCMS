//! Mass mail campaigns (`campaigns.manage`), the client's marketing opt-out
//! and the public, scanner-safe unsubscribe endpoint.
use crate::error::ApiResult;
use crate::extract::{perms, CurrentUser, RequirePermission};
use crate::routes::customers::customer_of;
use crate::AppState;
use axum::extract::{Path, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use pelty_core::AppError;
use pelty_database::audit;
use pelty_database::campaigns::{self as cp, CampaignInput, Segment};
use pelty_notifications::template::{render, render_html, text_to_html};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

pub const JOB_KIND: &str = "campaign.send";
const BATCH: i64 = 50;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/admin/campaigns", get(list).post(create))
        .route("/admin/campaigns/preview", post(preview))
        .route(
            "/admin/campaigns/{id}",
            get(detail).put(update).delete(remove),
        )
        .route("/admin/campaigns/{id}/send", post(send))
        .route("/admin/campaigns/{id}/dry-run", post(dry_run))
        .route("/admin/campaigns/{id}/progress", get(progress))
        .route("/admin/campaigns/{id}/cancel", post(cancel))
        .route(
            "/admin/campaigns/{id}/schedule",
            post(schedule).delete(unschedule),
        )
        .route("/client/marketing", get(my_pref).put(set_pref))
        .route("/unsubscribe/{token}", get(unsub_lookup).post(unsub_apply))
}

const SAMPLE_N: i64 = 5;

fn sample_json(rows: &[pelty_database::campaigns::SegmentSample]) -> Vec<Value> {
    rows.iter()
        .map(|r| {
            json!({
                "customer_id": r.customer_id,
                "email": r.email,
                "name": format!("{} {}", r.first_name, r.last_name).trim(),
            })
        })
        .collect()
}

/// Render subject/body with the first sample's merge fields (no send, no footer URL).
fn render_sample(
    s: &AppState,
    subject: &str,
    body: &str,
    row: Option<&pelty_database::campaigns::SegmentSample>,
) -> (String, String) {
    let (fn_, ln, email, company, city, country) = match row {
        Some(r) => (
            r.first_name.as_str(),
            r.last_name.as_str(),
            r.email.as_str(),
            r.company_name.as_str(),
            r.city.as_str(),
            r.country.as_str(),
        ),
        None => (
            "Ada",
            "Lovelace",
            "ada@example.com",
            "Analytical Engines",
            "London",
            "GB",
        ),
    };
    let name = format!("{fn_} {ln}").trim().to_string();
    let company_i18n = s.i18n.t(&s.cfg.default_locale, "app.name");
    let v = crate::mail::vars(&[
        ("first_name", fn_),
        ("last_name", ln),
        ("name", name.as_str()),
        ("email", email),
        ("company_name", company),
        ("city", city),
        ("country", country),
        ("company", company_i18n),
        (
            "unsubscribe_url",
            "https://example.invalid/unsubscribe/preview",
        ),
    ]);
    (
        render(subject, &v, false).replace(['\r', '\n'], " "),
        render(body, &v, false),
    )
}

type Cm = RequirePermission<perms::CampaignsManage>;

#[utoipa::path(get, path = "/api/v1/admin/campaigns", responses((status = 200), (status = 403)))]
pub async fn list(State(s): State<AppState>, _p: Cm) -> ApiResult<Json<Value>> {
    Ok(Json(json!({ "items": cp::list(&s.pool).await? })))
}

#[utoipa::path(post, path = "/api/v1/admin/campaigns/preview", request_body = Segment, responses((status = 200)))]
pub async fn preview(
    State(s): State<AppState>,
    _p: Cm,
    Json(seg): Json<Segment>,
) -> ApiResult<Json<Value>> {
    let recipients = cp::count_segment(&s.pool, &seg).await?;
    let samples = cp::sample_segment(&s.pool, &seg, SAMPLE_N).await?;
    Ok(Json(json!({
        "recipients": recipients,
        "samples": sample_json(&samples),
    })))
}

#[utoipa::path(post, path = "/api/v1/admin/campaigns", request_body = CampaignInput, responses((status = 200), (status = 422)))]
pub async fn create(
    State(s): State<AppState>,
    RequirePermission(u, _): Cm,
    Json(b): Json<CampaignInput>,
) -> ApiResult<Json<Value>> {
    let id = cp::create(&s.pool, u.user_id, &b).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "campaign.created",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({ "name": b.name.trim() }),
    )
    .await?;
    Ok(Json(json!({ "id": id })))
}

#[utoipa::path(get, path = "/api/v1/admin/campaigns/{id}", responses((status = 200), (status = 404)))]
pub async fn detail(
    State(s): State<AppState>,
    _p: Cm,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    Ok(Json(json!({ "campaign": cp::get(&s.pool, id).await? })))
}

#[utoipa::path(put, path = "/api/v1/admin/campaigns/{id}", request_body = CampaignInput, responses((status = 200), (status = 409)))]
pub async fn update(
    State(s): State<AppState>,
    RequirePermission(u, _): Cm,
    Path(id): Path<Uuid>,
    Json(b): Json<CampaignInput>,
) -> ApiResult<Json<Value>> {
    cp::update(&s.pool, id, &b).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "campaign.updated",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({ "name": b.name.trim() }),
    )
    .await?;
    Ok(Json(json!({ "ok": true })))
}

#[utoipa::path(delete, path = "/api/v1/admin/campaigns/{id}", responses((status = 200), (status = 409)))]
pub async fn remove(
    State(s): State<AppState>,
    RequirePermission(u, _): Cm,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    cp::delete(&s.pool, id).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "campaign.deleted",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({}),
    )
    .await?;
    Ok(Json(json!({ "ok": true })))
}

#[utoipa::path(post, path = "/api/v1/admin/campaigns/{id}/send", responses((status = 200), (status = 409)))]
pub async fn send(
    State(s): State<AppState>,
    RequirePermission(u, _): Cm,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let n = cp::queue(&s.pool, id).await?;
    enqueue(&s, id).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "campaign.queued",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({ "recipients": n }),
    )
    .await?;
    Ok(Json(json!({ "recipients": n })))
}

/// Count recipients and render a sample message without queueing or sending.
#[utoipa::path(post, path = "/api/v1/admin/campaigns/{id}/dry-run", responses((status = 200), (status = 404), (status = 409)))]
pub async fn dry_run(
    State(s): State<AppState>,
    _p: Cm,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let c = cp::get(&s.pool, id).await?;
    if c.status != "draft" && c.status != "scheduled" {
        return Err(AppError::Conflict("error.campaign_not_draft").into());
    }
    let seg = cp::segment_of(&c);
    let recipients = cp::count_segment(&s.pool, &seg).await?;
    let samples = cp::sample_segment(&s.pool, &seg, SAMPLE_N).await?;
    let (subject, text) = render_sample(&s, &c.subject, &c.body, samples.first());
    Ok(Json(json!({
        "dry_run": true,
        "recipients": recipients,
        "samples": sample_json(&samples),
        "subject": subject,
        "text": text,
    })))
}

/// Recipient counters plus the latest `campaign.send` job for live send UX.
#[utoipa::path(get, path = "/api/v1/admin/campaigns/{id}/progress", responses((status = 200), (status = 404)))]
pub async fn progress(
    State(s): State<AppState>,
    _p: Cm,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let c = cp::get(&s.pool, id).await?;
    let done = c.sent + c.failed + c.skipped;
    let percent = if c.total > 0 {
        ((done as f64 / c.total as f64) * 100.0).round() as i64
    } else {
        0
    };
    let job =
        pelty_database::jobs::latest_for_payload_id(&s.pool, JOB_KIND, &id.to_string()).await?;
    let open_jobs =
        pelty_database::jobs::open_count_for_payload_id(&s.pool, JOB_KIND, &id.to_string()).await?;
    let rfc3339 = |t: time::OffsetDateTime| {
        t.format(&time::format_description::well_known::Rfc3339)
            .unwrap_or_default()
    };
    // Job's Serialize attrs keep run_at / finished_at as RFC 3339.
    let job_json = match job {
        Some(j) => {
            let v = serde_json::to_value(&j).map_err(AppError::internal)?;
            Some(json!({
                "id": v["id"],
                "status": v["status"],
                "attempts": v["attempts"],
                "max_attempts": v["max_attempts"],
                "last_error": v["last_error"],
                "result": v["result"],
                "run_at": v["run_at"],
                "finished_at": v["finished_at"],
            }))
        }
        None => None,
    };
    Ok(Json(json!({
        "campaign_id": c.id,
        "status": c.status,
        "total": c.total,
        "sent": c.sent,
        "failed": c.failed,
        "skipped": c.skipped,
        "pending": c.pending,
        "percent": percent,
        "queued_at": c.queued_at.map(rfc3339),
        "finished_at": c.finished_at.map(rfc3339),
        "open_jobs": open_jobs,
        "job": job_json,
    })))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct ScheduleBody {
    /// RFC 3339 time in the future.
    pub send_at: String,
}

/// Hold a draft until `send_at`; the worker snapshots recipients then.
#[utoipa::path(post, path = "/api/v1/admin/campaigns/{id}/schedule", request_body = ScheduleBody, responses((status = 200), (status = 409), (status = 422)))]
pub async fn schedule(
    State(s): State<AppState>,
    RequirePermission(u, _): Cm,
    Path(id): Path<Uuid>,
    Json(b): Json<ScheduleBody>,
) -> ApiResult<Json<Value>> {
    let at =
        time::OffsetDateTime::parse(&b.send_at, &time::format_description::well_known::Rfc3339)
            .map_err(|_| AppError::Validation("error.schedule_in_past"))?;
    if cp::count_segment(&s.pool, &cp::segment_of(&cp::get(&s.pool, id).await?)).await? == 0 {
        return Err(AppError::Conflict("error.campaign_empty").into());
    }
    cp::schedule(&s.pool, id, at).await?;
    pelty_database::jobs::enqueue(
        &s.pool,
        JOB_KIND,
        json!({ "id": id, "scheduled": true }),
        Some(at),
        None,
        5,
    )
    .await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "campaign.scheduled",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({ "send_at": b.send_at }),
    )
    .await?;
    Ok(Json(json!({ "ok": true })))
}

#[utoipa::path(delete, path = "/api/v1/admin/campaigns/{id}/schedule", responses((status = 200), (status = 409)))]
pub async fn unschedule(
    State(s): State<AppState>,
    RequirePermission(u, _): Cm,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    cp::unschedule(&s.pool, id).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "campaign.unscheduled",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({}),
    )
    .await?;
    Ok(Json(json!({ "ok": true })))
}

#[utoipa::path(post, path = "/api/v1/admin/campaigns/{id}/cancel", responses((status = 200), (status = 409)))]
pub async fn cancel(
    State(s): State<AppState>,
    RequirePermission(u, _): Cm,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    cp::cancel(&s.pool, id).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "campaign.cancelled",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({}),
    )
    .await?;
    Ok(Json(json!({ "ok": true })))
}

#[utoipa::path(get, path = "/api/v1/client/marketing", responses((status = 200)))]
pub async fn my_pref(State(s): State<AppState>, u: CurrentUser) -> ApiResult<Json<Value>> {
    let c = customer_of(&s, &u).await?;
    Ok(Json(json!({ "opt_out": cp::opt_out(&s.pool, c).await? })))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct PrefBody {
    pub opt_out: bool,
}

#[utoipa::path(put, path = "/api/v1/client/marketing", request_body = PrefBody, responses((status = 200)))]
pub async fn set_pref(
    State(s): State<AppState>,
    u: CurrentUser,
    Json(b): Json<PrefBody>,
) -> ApiResult<Json<Value>> {
    let c = customer_of(&s, &u).await?;
    cp::set_opt_out(&s.pool, c, b.opt_out).await?;
    Ok(Json(json!({ "ok": true })))
}

/// Lookup only: link scanners prefetching the URL never unsubscribe anyone.
#[utoipa::path(get, path = "/api/v1/unsubscribe/{token}", responses((status = 200), (status = 404)))]
pub async fn unsub_lookup(
    State(s): State<AppState>,
    Path(token): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let e = cp::unsubscribe(&s.pool, token, false)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(Json(json!({ "email": e })))
}

/// No CSRF/session: the unguessable token is the credential.
#[utoipa::path(post, path = "/api/v1/unsubscribe/{token}", responses((status = 200), (status = 404)))]
pub async fn unsub_apply(
    State(s): State<AppState>,
    Path(token): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let e = cp::unsubscribe(&s.pool, token, true)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(Json(json!({ "email": e, "unsubscribed": true })))
}

async fn enqueue(s: &AppState, id: Uuid) -> pelty_core::AppResult<()> {
    pelty_database::jobs::enqueue(&s.pool, JOB_KIND, json!({ "id": id }), None, None, 5).await?;
    Ok(())
}

/// Worker: send one batch; re-enqueue while recipients are pending. Each
/// recipient is marked sent/failed once, so a retried job never double-sends
/// an already-recorded recipient.
pub async fn run_job(s: &AppState, payload: &Value) -> Result<Value, String> {
    let id: Uuid = payload["id"]
        .as_str()
        .and_then(|v| v.parse().ok())
        .ok_or("missing id")?;
    if payload["scheduled"] == true {
        // A stale job (unscheduled, rescheduled later, cancelled) does nothing.
        let c = cp::get(&s.pool, id).await.map_err(|e| e.to_string())?;
        let due = c
            .scheduled_at
            .is_some_and(|t| t <= time::OffsetDateTime::now_utc());
        if c.status != "scheduled" || !due {
            return Ok(json!({ "skipped": true }));
        }
        match cp::queue(&s.pool, id).await {
            Ok(_) => {}
            Err(AppError::Conflict(_)) => {
                cp::cancel(&s.pool, id).await.map_err(|e| e.to_string())?;
                return Ok(json!({ "skipped": true, "empty": true }));
            }
            Err(e) => return Err(e.to_string()),
        }
    }
    let Some((c, batch)) = cp::next_batch(&s.pool, id, BATCH)
        .await
        .map_err(|e| e.to_string())?
    else {
        return Ok(json!({ "skipped": true }));
    };
    let m = s.active_mailer();
    let mut sent = 0;
    for r in &batch {
        let locale = r
            .locale
            .clone()
            .filter(|l| s.i18n.has(l))
            .unwrap_or_else(|| s.cfg.default_locale.clone());
        let url = format!("{}/unsubscribe/{}", s.cfg.public_url, r.unsub_token);
        let v = crate::mail::vars(&[
            ("first_name", &r.first_name),
            ("last_name", &r.last_name),
            ("name", format!("{} {}", r.first_name, r.last_name).trim()),
            ("email", &r.email),
            ("company_name", &r.company_name),
            ("city", &r.city),
            ("country", &r.country),
            ("company", s.i18n.t(&locale, "app.name")),
            ("unsubscribe_url", &url),
        ]);
        let footer = s.i18n.t(&locale, "campaign.footer");
        let text = format!("{}\n\n--\n{footer}\n{url}", render(&c.body, &v, false));
        let html = match c.html.as_deref().map(str::trim).filter(|h| !h.is_empty()) {
            Some(h) => render_html(h, &v),
            None => text_to_html(&text),
        };
        let email = pelty_notifications::Email {
            to: r.email.clone(),
            subject: render(&c.subject, &v, false).replace(['\r', '\n'], " "),
            html,
            text,
            list_unsubscribe: Some(format!(
                "{}/api/v1/unsubscribe/{}",
                s.cfg.public_url, r.unsub_token
            )),
        };
        let res = m.send(&email).await;
        cp::mark(
            &s.pool,
            id,
            r.customer_id,
            res.as_ref().err().map(String::as_str),
        )
        .await
        .map_err(|e| e.to_string())?;
        if res.is_ok() {
            sent += 1;
        }
    }
    if cp::finish_if_done(&s.pool, id)
        .await
        .map_err(|e| e.to_string())?
    {
        return Ok(json!({ "sent": sent, "done": true }));
    }
    enqueue(s, id).await.map_err(|e| e.to_string())?;
    Ok(json!({ "sent": sent, "done": false }))
}
use pelty_notifications::template::{render, text_to_html};
#[utoipa::path(post, path = "/api/v1/admin/campaigns/preview", request_body = Segment, responses((status = 200), (status = 422)))]
    Ok(Json(json!(cp::preview_segment(&s.pool, &seg).await?)))
/// Dry-run count for a saved campaign's segment (no queue / no send).
#[utoipa::path(post, path = "/api/v1/admin/campaigns/{id}/dry-run", responses((status = 200), (status = 404), (status = 422)))]
    let seg: Segment = serde_json::from_value(c.segment).unwrap_or_default();
    Ok(Json(json!(cp::preview_segment(&s.pool, &seg).await?)))
    if cp::count_segment(
        &serde_json::from_value(cp::get(&s.pool, id).await?.segment).unwrap_or_default(),
    .await?
        == 0
            html: text_to_html(&text),
use pelty_database::storefront as sf;
    Ok(Json(
        json!({ "recipients": cp::count_segment(&s.pool, &seg).await? }),
    ))
        .or(sf::cart_recovery_unsubscribe(&s.pool, token, false).await?);
    let e = e.ok_or(AppError::NotFound)?;
        .or(sf::cart_recovery_unsubscribe(&s.pool, token, true).await?);
    let e = e.ok_or(AppError::NotFound)?;
