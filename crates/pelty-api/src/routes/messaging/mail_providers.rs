//! HTTP mail providers (Mailgun, Brevo): admin settings, runtime mailer reload
//! and inbound bounce webhooks. Complements SMTP (`mail.smtp`).
use crate::error::ApiResult;
use crate::extract::{perms, RequirePermission};
use crate::routes::messaging::smtp;
use crate::AppState;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use pelty_core::{AppError, AppResult};
use pelty_database::{audit, settings};
use pelty_extensions::events::DomainEvent;
use pelty_notifications::providers::{brevo, mailgun};
use pelty_notifications::{BrevoMailer, Email, Mailer, MailgunMailer};
use pelty_payments::http::HttpTransport;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;
use std::sync::Arc;

pub const KEY: &str = "mail.http";

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/admin/settings/mail-http", get(get_http).put(put_http))
        .route("/admin/settings/mail-http/test", post(test_http))
        .route("/webhooks/mail/{provider}", post(bounce))
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Stored {
    /// `none` | `mailgun` | `brevo` — when set (and not `none`), overrides SMTP runtime.
    provider: String,
    mailgun_domain: String,
    mailgun_from: String,
    mailgun_eu: bool,
    mailgun_api_base: String,
    mailgun_api_key_sealed: Option<String>,
    mailgun_webhook_key_sealed: Option<String>,
    brevo_from_email: String,
    brevo_from_name: String,
    brevo_api_base: String,
    brevo_api_key_sealed: Option<String>,
    brevo_webhook_secret_sealed: Option<String>,
    /// Prefer sandbox / mock credentials (honesty flag for operators).
    sandbox: bool,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct MailHttpView {
    pub provider: String,
    pub mailgun_domain: String,
    pub mailgun_from: String,
    pub mailgun_eu: bool,
    pub mailgun_api_base: String,
    pub mailgun_api_key_set: bool,
    pub mailgun_webhook_key_set: bool,
    pub brevo_from_email: String,
    pub brevo_from_name: String,
    pub brevo_api_base: String,
    pub brevo_api_key_set: bool,
    pub brevo_webhook_secret_set: bool,
    pub sandbox: bool,
    /// Which transport is live: `mailgun` | `brevo` | `smtp` | `env` | `log`.
    pub active: String,
    pub encryption_available: bool,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct MailHttpInput {
    pub provider: String,
    #[serde(default)]
    pub mailgun_domain: String,
    #[serde(default)]
    pub mailgun_from: String,
    #[serde(default)]
    pub mailgun_eu: bool,
    #[serde(default)]
    pub mailgun_api_base: String,
    #[serde(default)]
    pub mailgun_api_key: Option<String>,
    #[serde(default)]
    pub clear_mailgun_api_key: bool,
    #[serde(default)]
    pub mailgun_webhook_key: Option<String>,
    #[serde(default)]
    pub clear_mailgun_webhook_key: bool,
    #[serde(default)]
    pub brevo_from_email: String,
    #[serde(default)]
    pub brevo_from_name: String,
    #[serde(default)]
    pub brevo_api_base: String,
    #[serde(default)]
    pub brevo_api_key: Option<String>,
    #[serde(default)]
    pub clear_brevo_api_key: bool,
    #[serde(default)]
    pub brevo_webhook_secret: Option<String>,
    #[serde(default)]
    pub clear_brevo_webhook_secret: bool,
    #[serde(default)]
    pub sandbox: bool,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct MailHttpTest {
    pub to: String,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct MailHttpTestResult {
    pub ok: bool,
    pub error: Option<String>,
    pub mailer: String,
}

async fn load(s: &AppState) -> AppResult<Stored> {
    Ok(settings::get(&s.pool, KEY)
        .await?
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default())
}

fn seal(s: &AppState, plain: &str) -> AppResult<String> {
    let sb = s
        .secret_box
        .as_ref()
        .ok_or(AppError::BadRequest("error.encryption_unavailable"))?;
    Ok(STANDARD.encode(sb.seal(plain.as_bytes())))
}

fn open(s: &AppState, sealed: &str) -> AppResult<String> {
    let sb = s
        .secret_box
        .as_ref()
        .ok_or(AppError::BadRequest("error.encryption_unavailable"))?;
    let raw = STANDARD
        .decode(sealed)
        .map_err(|_| AppError::Validation("error.smtp_invalid"))?;
    String::from_utf8(
        sb.open(&raw)
            .ok_or(AppError::Validation("error.smtp_invalid"))?,
    )
    .map_err(|_| AppError::Validation("error.smtp_invalid"))
}

fn active_name(s: &AppState) -> String {
    s.active_mailer().name().to_string()
}

fn view(s: &AppState, st: Stored) -> MailHttpView {
    MailHttpView {
        provider: if st.provider.is_empty() {
            "none".into()
        } else {
            st.provider
        },
        mailgun_domain: st.mailgun_domain,
        mailgun_from: st.mailgun_from,
        mailgun_eu: st.mailgun_eu,
        mailgun_api_base: st.mailgun_api_base,
        mailgun_api_key_set: st.mailgun_api_key_sealed.is_some(),
        mailgun_webhook_key_set: st.mailgun_webhook_key_sealed.is_some(),
        brevo_from_email: st.brevo_from_email,
        brevo_from_name: st.brevo_from_name,
        brevo_api_base: st.brevo_api_base,
        brevo_api_key_set: st.brevo_api_key_sealed.is_some(),
        brevo_webhook_secret_set: st.brevo_webhook_secret_sealed.is_some(),
        sandbox: st.sandbox,
        active: active_name(s),
        encryption_available: s.secret_box.is_some(),
    }
}

fn build_http(s: &AppState, st: &Stored) -> Result<Arc<dyn Mailer>, String> {
    let t: Arc<dyn HttpTransport> = s.http();
    match st.provider.as_str() {
        "mailgun" => {
            let key = st
                .mailgun_api_key_sealed
                .as_deref()
                .ok_or("mailgun api key required")?;
            let key = open(s, key).map_err(|e| e.to_string())?;
            if st.mailgun_domain.trim().is_empty() || st.mailgun_from.trim().is_empty() {
                return Err("mailgun domain/from required".into());
            }
            let mut m = MailgunMailer::new(
                key,
                st.mailgun_domain.trim(),
                st.mailgun_from.trim(),
                st.mailgun_eu,
                t,
            );
            if !st.mailgun_api_base.trim().is_empty() {
                m = m.with_base(st.mailgun_api_base.trim());
            }
            Ok(Arc::new(m))
        }
        "brevo" => {
            let key = st
                .brevo_api_key_sealed
                .as_deref()
                .ok_or("brevo api key required")?;
            let key = open(s, key).map_err(|e| e.to_string())?;
            if st.brevo_from_email.trim().is_empty() {
                return Err("brevo from_email required".into());
            }
            let mut m = BrevoMailer::new(
                key,
                st.brevo_from_email.trim(),
                st.brevo_from_name.trim(),
                t,
            );
            if !st.brevo_api_base.trim().is_empty() {
                m = m.with_base(st.brevo_api_base.trim());
            }
            Ok(Arc::new(m))
        }
        _ => Err("no http mail provider".into()),
    }
}

/// Rebuild runtime mailer: HTTP provider (if set) wins over SMTP settings.
pub async fn reload(s: &AppState) -> AppResult<()> {
    let http = load(s).await?;
    if matches!(http.provider.as_str(), "mailgun" | "brevo") {
        match build_http(s, &http) {
            Ok(m) => {
                if let Ok(mut g) = s.smtp_runtime.write() {
                    *g = Some(m);
                }
                return Ok(());
            }
            Err(e) => {
                tracing::error!(error = %e, provider = %http.provider, "HTTP mail settings unusable; falling back to SMTP");
            }
        }
    }
    smtp::reload_smtp_only(s).await
}

#[utoipa::path(get, path = "/api/v1/admin/settings/mail-http", responses((status = 200, body = MailHttpView), (status = 403)))]
pub async fn get_http(
    State(s): State<AppState>,
    _p: RequirePermission<perms::SettingsManage>,
) -> ApiResult<Json<MailHttpView>> {
    Ok(Json(view(&s, load(&s).await?)))
}

#[utoipa::path(put, path = "/api/v1/admin/settings/mail-http", request_body = MailHttpInput, responses((status = 200, body = MailHttpView), (status = 422)))]
pub async fn put_http(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::SettingsManage>,
    Json(i): Json<MailHttpInput>,
) -> ApiResult<Json<MailHttpView>> {
    let provider = i.provider.trim().to_ascii_lowercase();
    if !matches!(provider.as_str(), "none" | "mailgun" | "brevo") {
        return Err(AppError::Validation("error.smtp_invalid").into());
    }
    let mut st = load(&s).await?;
    st.provider = if provider == "none" {
        String::new()
    } else {
        provider
    };
    st.mailgun_domain = i.mailgun_domain.trim().to_string();
    st.mailgun_from = i.mailgun_from.trim().to_string();
    st.mailgun_eu = i.mailgun_eu;
    st.mailgun_api_base = i.mailgun_api_base.trim().to_string();
    st.brevo_from_email = i.brevo_from_email.trim().to_string();
    st.brevo_from_name = i.brevo_from_name.trim().to_string();
    st.brevo_api_base = i.brevo_api_base.trim().to_string();
    st.sandbox = i.sandbox;

    if i.clear_mailgun_api_key {
        st.mailgun_api_key_sealed = None;
    }
    if let Some(k) = i.mailgun_api_key.filter(|p| !p.is_empty()) {
        st.mailgun_api_key_sealed = Some(seal(&s, &k)?);
    }
    if i.clear_mailgun_webhook_key {
        st.mailgun_webhook_key_sealed = None;
    }
    if let Some(k) = i.mailgun_webhook_key.filter(|p| !p.is_empty()) {
        st.mailgun_webhook_key_sealed = Some(seal(&s, &k)?);
    }
    if i.clear_brevo_api_key {
        st.brevo_api_key_sealed = None;
    }
    if let Some(k) = i.brevo_api_key.filter(|p| !p.is_empty()) {
        st.brevo_api_key_sealed = Some(seal(&s, &k)?);
    }
    if i.clear_brevo_webhook_secret {
        st.brevo_webhook_secret_sealed = None;
    }
    if let Some(k) = i.brevo_webhook_secret.filter(|p| !p.is_empty()) {
        st.brevo_webhook_secret_sealed = Some(seal(&s, &k)?);
    }

    if matches!(st.provider.as_str(), "mailgun" | "brevo") {
        build_http(&s, &st).map_err(|_| AppError::Validation("error.smtp_invalid"))?;
    }

    settings::set(
        &s.pool,
        KEY,
        serde_json::to_value(&st).map_err(|e| AppError::Internal(e.to_string()))?,
    )
    .await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "settings.mail_http",
        None,
        u.ip.as_deref(),
        json!({ "provider": st.provider, "sandbox": st.sandbox }),
    )
    .await?;
    reload(&s).await?;
    Ok(Json(view(&s, st)))
}

#[utoipa::path(post, path = "/api/v1/admin/settings/mail-http/test", request_body = MailHttpTest, responses((status = 200, body = MailHttpTestResult), (status = 422)))]
pub async fn test_http(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::SettingsManage>,
    Json(t): Json<MailHttpTest>,
) -> ApiResult<Json<MailHttpTestResult>> {
    let to = t.to.trim().to_string();
    if to.parse::<pelty_notifications::mailer::Address>().is_err() {
        return Err(AppError::Validation("error.invalid_email").into());
    }
    let st = load(&s).await?;
    let m = build_http(&s, &st).map_err(|_| AppError::Validation("error.smtp_invalid"))?;
    let locale = s.cfg.default_locale.clone();
    let text = s.i18n.t(&locale, "smtp.test_body").to_string();
    let email = Email {
        to,
        subject: s.i18n.t(&locale, "smtp.test_subject").to_string(),
        html: pelty_notifications::template::text_to_html(&text),
        text,
        list_unsubscribe: None,
    };
    let res = m.send(&email).await;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "settings.mail_http_test",
        None,
        u.ip.as_deref(),
        json!({ "ok": res.is_ok(), "mailer": m.name() }),
    )
    .await?;
    Ok(Json(MailHttpTestResult {
        ok: res.is_ok(),
        error: res.err(),
        mailer: m.name().into(),
    }))
}

fn lower_headers(headers: &HeaderMap) -> HashMap<String, String> {
    headers
        .iter()
        .filter_map(|(k, v)| {
            v.to_str()
                .ok()
                .map(|v| (k.as_str().to_ascii_lowercase(), v.to_string()))
        })
        .collect()
}

#[utoipa::path(post, path = "/api/v1/webhooks/mail/{provider}", request_body(content = String, content_type = "application/json"), responses((status = 200), (status = 400), (status = 401), (status = 404)))]
pub async fn bounce(
    State(s): State<AppState>,
    Path(provider): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult<Response> {
    let st = load(&s).await?;
    let hdrs = lower_headers(&headers);
    let map_err = |e: String| {
        if e.contains("signature") {
            AppError::BadRequest("error.webhook_signature")
        } else {
            AppError::BadRequest("error.bad_request")
        }
    };
    let payload = match provider.as_str() {
        "mailgun" => {
            let key = match &st.mailgun_webhook_key_sealed {
                Some(sealed) => open(&s, sealed)?,
                None => String::new(),
            };
            let ev = mailgun::parse_bounce(&hdrs, &body, &key).map_err(map_err)?;
            json!({
                "mailer": "mailgun",
                "event_id": ev.event_id,
                "event_type": ev.event_type,
                "recipient": ev.recipient,
                "kind": ev.kind,
                "reason": ev.reason,
            })
        }
        "brevo" => {
            let key = match &st.brevo_webhook_secret_sealed {
                Some(sealed) => open(&s, sealed)?,
                None => String::new(),
            };
            let ev = brevo::parse_bounce(&hdrs, &body, &key).map_err(map_err)?;
            json!({
                "mailer": "brevo",
                "event_id": ev.event_id,
                "event_type": ev.event_type,
                "recipient": ev.recipient,
                "kind": ev.kind,
                "reason": ev.reason,
            })
        }
        _ => return Err(AppError::NotFound.into()),
    };
    s.emit(DomainEvent::new("email.bounced", payload.clone()));
    audit::record(
        &s.pool,
        None,
        "mail.bounce",
        None,
        None,
        json!({
            "mailer": payload["mailer"],
            "event_id": payload["event_id"],
            "recipient": payload["recipient"],
            "kind": payload["kind"],
        }),
    )
    .await
    .ok();
    Ok((
        axum::http::StatusCode::OK,
        Json(json!({
            "received": true,
            "kind": payload["kind"],
            "recipient": payload["recipient"],
        })),
    )
        .into_response())
}
