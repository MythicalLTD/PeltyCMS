//! Affiliate program: public referral link (sets a tracking cookie), client
//! dashboard + payout requests, admin management (`affiliates.manage`) with
//! approve/pay and a configurable minimum payout.
use crate::error::ApiResult;
use crate::extract::{perms, CurrentUser, RequirePermission};
use crate::routes::ListQuery;
use crate::AppState;
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use pelty_core::AppError;
use pelty_database::affiliates::{self, AffiliateSettings, AffiliateUpdate};
use pelty_database::{audit, credit, customers};
use pelty_extensions::events::DomainEvent;
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

pub const REF_COOKIE: &str = "pelty_ref";
const REF_MAX_AGE: i64 = 60 * 60 * 24 * 30;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/affiliates/r/{code}", get(track))
        .route("/affiliates/track", post(track_json))
        .route("/client/affiliate", get(client_get).post(client_enroll))
        .route("/client/affiliate/payouts", post(client_payout))
        .route("/admin/affiliates", get(admin_list))
        .route(
            "/admin/affiliates/settings",
            get(admin_settings_get).put(admin_settings_put),
        )
        .route("/admin/affiliates/{id}", put(admin_update))
        .route("/admin/affiliates/payouts", get(admin_payouts))
        .route("/admin/affiliates/payouts/{id}", post(admin_process))
}

/// Called from registration: attribute the new user if a tracking cookie is set.
pub(crate) async fn attribute_signup(s: &AppState, headers: &HeaderMap, user_id: Uuid) {
    if let Some(code) = crate::extract::cookie(headers, REF_COOKIE) {
        if let Err(e) = affiliates::attribute(&s.pool, user_id, &code).await {
            tracing::warn!(error = %e, "affiliate attribution failed");
        }
    }
}

/// Referral link: remembers the code for 30 days, then sends the visitor to signup.
#[utoipa::path(get, path = "/api/v1/affiliates/r/{code}", responses((status = 303)))]
pub async fn track(State(s): State<AppState>, Path(code): Path<String>) -> ApiResult<Response> {
    let mut res = (StatusCode::SEE_OTHER, [(header::LOCATION, "/register")]).into_response();
    if affiliates::code_exists(&s.pool, &code).await? {
        res.headers_mut().append(
            header::SET_COOKIE,
            crate::routes::auth::cookie_header(&s, REF_COOKIE, &code, REF_MAX_AGE, true),
        );
    }
    Ok(res)
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct TrackBody {
    pub code: String,
}

/// SPA landing (`/r/:code`): validates the code and sets the tracking cookie.
#[utoipa::path(post, path = "/api/v1/affiliates/track", request_body = TrackBody, responses((status = 200)))]
pub async fn track_json(
    State(s): State<AppState>,
    Json(b): Json<TrackBody>,
) -> ApiResult<Response> {
    let valid = affiliates::code_exists(&s.pool, &b.code).await?;
    let mut res = Json(json!({ "valid": valid })).into_response();
    if valid {
        res.headers_mut().append(
            header::SET_COOKIE,
            crate::routes::auth::cookie_header(&s, REF_COOKIE, &b.code, REF_MAX_AGE, true),
        );
    }
    Ok(res)
}

/// Mail every active user holding `affiliates.manage` about a payout request.
async fn notify_staff(s: &AppState, email: &str, amount: &str) -> ApiResult<()> {
    let link = format!("{}/admin/affiliates", s.cfg.public_url);
    for (to, locale) in affiliates::staff_recipients(&s.pool, "affiliates.manage").await? {
        let locale = locale
            .filter(|l| s.i18n.has(l))
            .unwrap_or_else(|| s.cfg.default_locale.clone());
        crate::mail::enqueue(
            s,
            "affiliate_payout_requested",
            &locale,
            &to,
            crate::mail::vars(&[("affiliate", email), ("amount", amount), ("link", &link)]),
        )
        .await?;
    }
    Ok(())
}

async fn mail_affiliate(
    s: &AppState,
    affiliate_id: Uuid,
    template: &str,
    vars: &[(&str, &str)],
) {
    let Ok(Some((_, to, locale))) = affiliates::affiliate_contact(&s.pool, affiliate_id).await
    else {
        return;
    };
    let locale = locale
        .filter(|l| s.i18n.has(l))
        .unwrap_or_else(|| s.cfg.default_locale.clone());
    let link = format!("{}/affiliate", s.cfg.public_url.trim_end_matches('/'));
    let mut v: Vec<(&str, &str)> = vec![("affiliate", &to), ("link", &link)];
    v.extend_from_slice(vars);
    if let Err(e) = crate::mail::enqueue(
        s,
        template,
        &locale,
        &to,
        crate::mail::vars(&v),
    )
    .await
    {
        tracing::warn!(error = %e, template, "affiliate payout mail failed");
    }
}

async fn on_payout_processed(
    s: &AppState,
    p: &affiliates::Payout,
    actor: Uuid,
) -> ApiResult<()> {
    let amount = format!("{} {}", p.amount, p.currency);
    s.emit(DomainEvent::new(
        "affiliate.payout_processed",
        json!({
            "payout_id": p.id,
            "affiliate_id": p.affiliate_id,
            "status": p.status,
            "amount": p.amount.to_string(),
            "currency": p.currency,
        }),
    ));
    match p.status.as_str() {
        "paid" => {
            s.emit(DomainEvent::new(
                "affiliate.payout_paid",
                json!({
                    "payout_id": p.id,
                    "affiliate_id": p.affiliate_id,
                    "amount": p.amount.to_string(),
                    "currency": p.currency,
                }),
            ));
            mail_affiliate(
                s,
                p.affiliate_id,
                "affiliate_payout_paid",
                &[("amount", &amount)],
            )
            .await;
            let cfg = affiliates::settings(&s.pool).await?;
            if cfg.pay_to_credit {
                let Some((user_id, _, _)) =
                    affiliates::affiliate_contact(&s.pool, p.affiliate_id).await?
                else {
                    return Ok(());
                };
                let customer = customers::id_for_user(&s.pool, user_id).await?;
                let note = format!("Affiliate payout {}", p.id);
                credit::adjust(
                    &s.pool,
                    customer,
                    &p.currency,
                    p.amount,
                    &note,
                    Some(actor),
                )
                .await?;
            }
        }
        "rejected" => {
            s.emit(DomainEvent::new(
                "affiliate.payout_rejected",
                json!({
                    "payout_id": p.id,
                    "affiliate_id": p.affiliate_id,
                    "amount": p.amount.to_string(),
                    "currency": p.currency,
                    "reason": p.note,
                }),
            ));
            let reason = if p.note.is_empty() { "—" } else { &p.note };
            mail_affiliate(
                s,
                p.affiliate_id,
                "affiliate_payout_rejected",
                &[("amount", &amount), ("reason", reason)],
            )
            .await;
        }
        _ => {}
    }
    Ok(())
}

async fn dashboard(s: &AppState, a: affiliates::Affiliate) -> ApiResult<Json<Value>> {
    let balances = affiliates::balances(&s.pool, a.id).await?;
    let commissions = affiliates::commissions(&s.pool, a.id).await?;
    let payouts = affiliates::payouts(&s.pool, Some(a.id)).await?;
    let settings = affiliates::settings(&s.pool).await?;
    let link = format!("/r/{}", a.code);
    Ok(Json(json!({
        "enrolled": true, "affiliate": a, "link": link,
        "balances": balances, "commissions": commissions, "payouts": payouts,
        "settings": settings,
    })))
}

#[utoipa::path(get, path = "/api/v1/client/affiliate", responses((status = 200), (status = 401)))]
pub async fn client_get(State(s): State<AppState>, u: CurrentUser) -> ApiResult<Json<Value>> {
    match affiliates::for_user(&s.pool, u.user_id).await? {
        Some(a) => dashboard(&s, a).await,
        None => Ok(Json(json!({
            "enrolled": false,
            "settings": affiliates::settings(&s.pool).await?,
        }))),
    }
}

#[utoipa::path(post, path = "/api/v1/client/affiliate", responses((status = 200), (status = 401)))]
pub async fn client_enroll(State(s): State<AppState>, u: CurrentUser) -> ApiResult<Json<Value>> {
    let a = affiliates::enroll(&s.pool, u.user_id).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "affiliate.enrolled",
        Some(&a.id.to_string()),
        u.ip.as_deref(),
        json!({}),
    )
    .await?;
    dashboard(&s, a).await
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PayoutBody {
    pub currency: String,
    #[schema(value_type = String)]
    pub amount: Decimal,
}

#[utoipa::path(post, path = "/api/v1/client/affiliate/payouts", request_body = PayoutBody, responses((status = 200), (status = 403), (status = 422)))]
pub async fn client_payout(
    State(s): State<AppState>,
    u: CurrentUser,
    Json(b): Json<PayoutBody>,
) -> ApiResult<Json<Value>> {
    let a = affiliates::for_user(&s.pool, u.user_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let id =
        affiliates::request_payout(&s.pool, a.id, &b.currency.to_uppercase(), b.amount).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "affiliate.payout_requested",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({ "amount": b.amount, "currency": b.currency }),
    )
    .await?;
    let cur = b.currency.to_uppercase();
    s.emit(pelty_extensions::events::DomainEvent::new(
        "affiliate.payout_requested",
        json!({ "payout_id": id, "affiliate_id": a.id, "amount": b.amount, "currency": cur }),
    ));
    let email = affiliates::user_email(&s.pool, u.user_id).await?;
    notify_staff(&s, &email, &format!("{} {}", b.amount, cur)).await?;
    Ok(Json(json!({ "id": id })))
}

#[utoipa::path(get, path = "/api/v1/admin/affiliates", responses((status = 200), (status = 403)))]
pub async fn admin_list(
    State(s): State<AppState>,
    _p: RequirePermission<perms::AffiliatesManage>,
    Query(q): Query<ListQuery>,
) -> ApiResult<Json<Value>> {
    let (lim, off, page, per) = q.bounds();
    let (items, total) = affiliates::list(&s.pool, lim, off).await?;
    Ok(Json(crate::routes::paged(items, page, per, total)))
}

#[utoipa::path(put, path = "/api/v1/admin/affiliates/{id}", request_body = AffiliateUpdate, responses((status = 200), (status = 404), (status = 422)))]
pub async fn admin_update(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::AffiliatesManage>,
    Path(id): Path<Uuid>,
    Json(b): Json<AffiliateUpdate>,
) -> ApiResult<Json<Value>> {
    affiliates::update(&s.pool, id, &b).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "affiliate.updated",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({ "commission_percent": b.commission_percent, "status": b.status }),
    )
    .await?;
    Ok(Json(json!({ "ok": true })))
}

#[utoipa::path(get, path = "/api/v1/admin/affiliates/settings", responses((status = 200), (status = 403)))]
pub async fn admin_settings_get(
    State(s): State<AppState>,
    _p: RequirePermission<perms::AffiliatesManage>,
) -> ApiResult<Json<AffiliateSettings>> {
    Ok(Json(affiliates::settings(&s.pool).await?))
}

#[utoipa::path(put, path = "/api/v1/admin/affiliates/settings", request_body = AffiliateSettings, responses((status = 200), (status = 403), (status = 422)))]
pub async fn admin_settings_put(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::AffiliatesManage>,
    Json(b): Json<AffiliateSettings>,
) -> ApiResult<Json<Value>> {
    affiliates::set_settings(&s.pool, &b).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "affiliate.settings_updated",
        None,
        u.ip.as_deref(),
        json!({ "min_payout": b.min_payout, "pay_to_credit": b.pay_to_credit }),
    )
    .await?;
    Ok(Json(json!({ "ok": true })))
}

#[utoipa::path(get, path = "/api/v1/admin/affiliates/payouts", responses((status = 200), (status = 403)))]
pub async fn admin_payouts(
    State(s): State<AppState>,
    _p: RequirePermission<perms::AffiliatesManage>,
) -> ApiResult<Json<Value>> {
    Ok(Json(
        json!({ "items": affiliates::payouts(&s.pool, None).await? }),
    ))
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ProcessBody {
    /// `approved` | `paid` | `rejected`
    pub status: String,
    #[serde(default)]
    pub note: String,
}

#[utoipa::path(post, path = "/api/v1/admin/affiliates/payouts/{id}", request_body = ProcessBody, responses((status = 200), (status = 409), (status = 422)))]
pub async fn admin_process(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::AffiliatesManage>,
    Path(id): Path<Uuid>,
    Json(b): Json<ProcessBody>,
) -> ApiResult<Json<Value>> {
    let p = affiliates::process_payout(&s.pool, id, &b.status, &b.note).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "affiliate.payout_processed",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({ "status": b.status }),
    )
    .await?;
    on_payout_processed(&s, &p, u.user_id).await?;
    Ok(Json(json!({ "ok": true })))
}
//! dashboard + payout requests, admin management (`affiliates.manage`), and
//! WHMCS-parity signup custom fields.
use pelty_database::affiliate_fields::{self, FieldInput};
use pelty_database::affiliates::{self, AffiliateUpdate};
use std::collections::HashMap;
        .route("/client/affiliate/fields", put(client_set_fields))
            "/admin/affiliate-fields",
            get(list_fields).post(create_field),
            "/admin/affiliate-fields/{id}",
            put(update_field).delete(delete_field),
            "/admin/affiliates/{id}/fields",
            get(admin_values).put(admin_set_values),
    let fields = affiliate_fields::fields(&s.pool, false).await?;
    let mut vals = affiliate_fields::values(&s.pool, a.id).await?;
    vals.retain(|k, _| fields.iter().any(|f| f.id == *k));
        "fields": fields, "field_values": vals
        None => {
            let fields = affiliate_fields::fields(&s.pool, false).await?;
            Ok(Json(json!({ "enrolled": false, "fields": fields })))
#[derive(Debug, Default, Deserialize, utoipa::ToSchema)]
pub struct EnrollBody {
    #[schema(value_type = Object)]
    pub values: HashMap<Uuid, String>,
#[utoipa::path(post, path = "/api/v1/client/affiliate", request_body = EnrollBody, responses((status = 200), (status = 401), (status = 422)))]
pub async fn client_enroll(
    body: Option<Json<EnrollBody>>,
    if let Some(a) = affiliates::for_user(&s.pool, u.user_id).await? {
        return dashboard(&s, a).await;
    let values = body.map(|b| b.0.values).unwrap_or_default();
    affiliate_fields::validate_signup(&s.pool, &values).await?;
    affiliate_fields::apply_signup(&s.pool, a.id, &values).await?;
        json!({ "fields": values.len() }),
pub struct AffValuesBody {
    #[schema(value_type = Object)]
    pub values: HashMap<Uuid, String>,
#[utoipa::path(put, path = "/api/v1/client/affiliate/fields", request_body = AffValuesBody, responses((status = 200), (status = 404), (status = 422)))]
pub async fn client_set_fields(
    Json(b): Json<AffValuesBody>,
    affiliate_fields::set_values(&s.pool, a.id, false, &b.values).await?;
type Aff = RequirePermission<perms::AffiliatesManage>;
#[utoipa::path(get, path = "/api/v1/admin/affiliate-fields", responses((status = 200)))]
pub async fn list_fields(State(s): State<AppState>, _p: Aff) -> ApiResult<Json<Value>> {
        json!({ "items": affiliate_fields::fields(&s.pool, true).await? }),
#[utoipa::path(post, path = "/api/v1/admin/affiliate-fields", request_body = FieldInput, responses((status = 200), (status = 422)))]
pub async fn create_field(
    RequirePermission(u, _): Aff,
    Json(b): Json<FieldInput>,
    let id = affiliate_fields::create_field(&s.pool, &b).await?;
        "affiliate_field.created",
        json!({ "name": b.name }),
#[utoipa::path(put, path = "/api/v1/admin/affiliate-fields/{id}", request_body = FieldInput, responses((status = 200), (status = 404), (status = 422)))]
pub async fn update_field(
    RequirePermission(u, _): Aff,
    Json(b): Json<FieldInput>,
    affiliate_fields::update_field(&s.pool, id, &b).await?;
        "affiliate_field.updated",
#[utoipa::path(delete, path = "/api/v1/admin/affiliate-fields/{id}", responses((status = 200), (status = 404)))]
pub async fn delete_field(
    RequirePermission(u, _): Aff,
    affiliate_fields::delete_field(&s.pool, id).await?;
        "affiliate_field.deleted",
#[utoipa::path(get, path = "/api/v1/admin/affiliates/{id}/fields", responses((status = 200), (status = 404)))]
pub async fn admin_values(
    _p: Aff,
    affiliate_fields::affiliate_exists(&s.pool, id).await?;
        "fields": affiliate_fields::fields(&s.pool, true).await?,
        "values": affiliate_fields::values(&s.pool, id).await?
#[utoipa::path(put, path = "/api/v1/admin/affiliates/{id}/fields", request_body = AffValuesBody, responses((status = 200), (status = 404), (status = 422)))]
pub async fn admin_set_values(
    RequirePermission(u, _): Aff,
    Json(b): Json<AffValuesBody>,
    affiliate_fields::set_values(&s.pool, id, true, &b.values).await?;
        "affiliate.fields_updated",
        json!({ "count": b.values.len() }),
    _p: Aff,
    RequirePermission(u, _): Aff,
pub async fn admin_payouts(State(s): State<AppState>, _p: Aff) -> ApiResult<Json<Value>> {
    RequirePermission(u, _): Aff,
//! WHMCS-parity cookie duration / first vs last-click attribution settings.
use pelty_database::affiliates::{self, AffiliateSettings, AffiliateUpdate, AttributionMode};
            "/admin/settings/affiliates",
            get(get_settings).put(put_settings),
/// Signup or checkout: attribute the user when a tracking cookie is present.
    let Some(code) = crate::extract::cookie(headers, REF_COOKIE) else {
        return;
    };
    let mode = affiliates::get_settings(&s.pool)
        .await
        .map(|c| c.mode)
        .unwrap_or_default();
    if let Err(e) = affiliates::attribute(&s.pool, user_id, &code, mode).await {
        tracing::warn!(error = %e, "affiliate attribution failed");
/// Whether first-click mode should keep an existing valid referral cookie.
async fn keep_existing_cookie(s: &AppState, headers: &HeaderMap, cfg: &AffiliateSettings) -> bool {
    if cfg.mode != AttributionMode::FirstClick {
        return false;
    let Some(existing) = crate::extract::cookie(headers, REF_COOKIE) else {
        return false;
    };
    affiliates::code_exists(&s.pool, &existing)
        .await
        .unwrap_or(false)
async fn set_ref_cookie(
    s: &AppState,
    headers: &HeaderMap,
    code: &str,
    res: &mut Response,
) -> ApiResult<()> {
    let cfg = affiliates::get_settings(&s.pool).await?;
    if keep_existing_cookie(s, headers, &cfg).await {
        return Ok(());
    res.headers_mut().append(
        header::SET_COOKIE,
        crate::routes::auth::cookie_header(s, REF_COOKIE, code, cfg.cookie_max_age_secs(), true),
    );
/// Referral link: remembers the code for the configured lifetime, then sends
/// the visitor to signup.
pub async fn track(
    headers: HeaderMap,
    Path(code): Path<String>,
        set_ref_cookie(&s, &headers, &code, &mut res).await?;
    headers: HeaderMap,
        set_ref_cookie(&s, &headers, &b.code, &mut res).await?;
#[utoipa::path(get, path = "/api/v1/admin/settings/affiliates", responses((status = 200, body = AffiliateSettings), (status = 403)))]
pub async fn get_settings(
    Ok(Json(affiliates::get_settings(&s.pool).await?))
#[utoipa::path(put, path = "/api/v1/admin/settings/affiliates", request_body = AffiliateSettings, responses((status = 200, body = AffiliateSettings), (status = 422)))]
pub async fn put_settings(
    let b = b.normalized().map_err(AppError::Validation)?;
    affiliates::put_settings(&s.pool, &b).await?;
        "settings.affiliates",
        json!(b),
    Ok(Json(b))
        "balances": balances, "commissions": commissions, "payouts": payouts
        None => Ok(Json(json!({ "enrolled": false }))),
