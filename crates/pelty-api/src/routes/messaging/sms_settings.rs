//! Admin SMS settings. Stored in `system_settings` under `sms.provider`;
//! secrets are sealed with the app SecretBox. When enabled, Twilio or a
//! generic HTTP gateway delivers customer invoice/suspend alerts.
use axum::{extract::State, routing::get, routing::post, Json, Router};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use pelty_core::{AppError, AppResult};
use pelty_database::{audit, settings};
use pelty_notifications::{HttpSms, SmsHttp, SmsSender, TwilioSms};
use pelty_payments::http::{HttpRequestSpec, HttpTransport};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

use crate::{
    error::ApiResult,
    extract::{perms, RequirePermission},
    AppState,
};

pub const KEY: &str = "sms.provider";

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/admin/settings/sms", get(get_sms).put(put_sms))
        .route("/admin/settings/sms/test", post(test_sms))
}

/// Adapts the shared payments HTTP transport to [`SmsHttp`].
struct SmsHttpAdapter(Arc<dyn HttpTransport>);

impl SmsHttp for SmsHttpAdapter {
    fn send(
        &self,
        method: &'static str,
        url: String,
        headers: Vec<(String, String)>,
        body: String,
    ) -> pelty_notifications::sms::BoxFuture<'_, Result<(u16, String), String>> {
        let t = self.0.clone();
        Box::pin(async move {
            t.send(HttpRequestSpec {
                method,
                url,
                headers,
                body,
            })
            .await
        })
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Stored {
    enabled: bool,
    /// `twilio` | `http`
    provider: String,
    twilio_account_sid: String,
    twilio_from: String,
    twilio_api_base: String,
    twilio_auth_token_sealed: Option<String>,
    http_url: String,
    http_auth_sealed: Option<String>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct SmsView {
    pub enabled: bool,
    pub provider: String,
    pub twilio_account_sid: String,
    pub twilio_from: String,
    pub twilio_api_base: String,
    pub twilio_auth_token_set: bool,
    pub http_url: String,
    pub http_auth_set: bool,
    /// Live transport: `twilio` | `http` | `log` | `memory`.
    pub source: String,
    pub encryption_available: bool,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SmsInput {
    pub enabled: bool,
    pub provider: String,
    #[serde(default)]
    pub twilio_account_sid: String,
    #[serde(default)]
    pub twilio_from: String,
    #[serde(default)]
    pub twilio_api_base: String,
    #[serde(default)]
    pub twilio_auth_token: Option<String>,
    #[serde(default)]
    pub clear_twilio_auth_token: bool,
    #[serde(default)]
    pub http_url: String,
    #[serde(default)]
    pub http_auth: Option<String>,
    #[serde(default)]
    pub clear_http_auth: bool,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct SmsTest {
    pub to: String,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct SmsTestResult {
    pub ok: bool,
    pub error: Option<String>,
    pub provider: String,
}

async fn load(s: &AppState) -> AppResult<Stored> {
    Ok(settings::get(&s.pool, KEY)
        .await?
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_else(|| Stored {
            provider: "twilio".into(),
            ..Default::default()
        }))
}

fn open(s: &AppState, sealed: &str) -> AppResult<String> {
    let sb = s
        .secret_box
        .as_ref()
        .ok_or(AppError::BadRequest("error.encryption_unavailable"))?;
    let raw = STANDARD
        .decode(sealed)
        .map_err(|_| AppError::Validation("error.sms_invalid"))?;
    String::from_utf8(
        sb.open(&raw)
            .ok_or(AppError::Validation("error.sms_invalid"))?,
    )
    .map_err(|_| AppError::Validation("error.sms_invalid"))
}

fn seal(s: &AppState, plain: &str) -> AppResult<String> {
    let sb = s
        .secret_box
        .as_ref()
        .ok_or(AppError::BadRequest("error.encryption_unavailable"))?;
    Ok(STANDARD.encode(sb.seal(plain.as_bytes())))
}

fn https_url(u: &str) -> bool {
    let u = u.trim();
    u.starts_with("https://") && u.len() <= 500
}

fn e164_ish(p: &str) -> bool {
    let p = p.trim();
    p.len() >= 6
        && p.len() <= 20
        && p
            .chars()
            .enumerate()
            .all(|(i, c)| c.is_ascii_digit() || (i == 0 && c == '+'))
}

fn build(s: &AppState, st: &Stored) -> Result<Arc<dyn SmsSender>, String> {
    let http: Arc<dyn SmsHttp> = Arc::new(SmsHttpAdapter(s.http()));
    match st.provider.as_str() {
        "twilio" => {
            let token = st
                .twilio_auth_token_sealed
                .as_deref()
                .ok_or("twilio auth token required")?;
            let token = open(s, token).map_err(|e| e.to_string())?;
            if st.twilio_account_sid.trim().is_empty() || !e164_ish(&st.twilio_from) {
                return Err("twilio account sid / from required".into());
            }
            let mut m = TwilioSms::new(
                st.twilio_account_sid.trim(),
                token,
                st.twilio_from.trim(),
                http,
            );
            if !st.twilio_api_base.trim().is_empty() {
                if !https_url(&st.twilio_api_base) {
                    return Err("twilio api base must be https".into());
                }
                m = m.with_base(st.twilio_api_base.trim());
            }
            Ok(Arc::new(m))
        }
        "http" => {
            if !https_url(&st.http_url) {
                return Err("http url must be https".into());
            }
            let auth = match &st.http_auth_sealed {
                Some(x) => Some(open(s, x).map_err(|e| e.to_string())?),
                None => None,
            };
            Ok(Arc::new(HttpSms::new(st.http_url.trim(), auth, http)))
        }
        _ => Err("unknown sms provider".into()),
    }
}

/// Rebuild the runtime SMS sender from stored settings.
pub async fn reload(s: &AppState) -> AppResult<()> {
    let st = load(s).await?;
    let m: Option<Arc<dyn SmsSender>> = if st.enabled {
        match build(s, &st) {
            Ok(m) => Some(m),
            Err(e) => {
                tracing::error!(error = %e, "stored SMS settings unusable; falling back");
                None
            }
        }
    } else {
        None
    };
    if let Ok(mut g) = s.sms_runtime.write() {
        *g = m;
    }
    Ok(())
}

fn view(s: &AppState, st: Stored) -> SmsView {
    SmsView {
        enabled: st.enabled,
        provider: if st.provider.is_empty() {
            "twilio".into()
        } else {
            st.provider
        },
        twilio_account_sid: st.twilio_account_sid,
        twilio_from: st.twilio_from,
        twilio_api_base: st.twilio_api_base,
        twilio_auth_token_set: st.twilio_auth_token_sealed.is_some(),
        http_url: st.http_url,
        http_auth_set: st.http_auth_sealed.is_some(),
        source: s.active_sms().name().to_string(),
        encryption_available: s.secret_box.is_some(),
    }
}

#[utoipa::path(get, path = "/api/v1/admin/settings/sms", responses((status = 200, body = SmsView), (status = 403)))]
pub async fn get_sms(
    State(s): State<AppState>,
    _p: RequirePermission<perms::SettingsManage>,
) -> ApiResult<Json<SmsView>> {
    let st = load(&s).await?;
    Ok(Json(view(&s, st)))
}

#[utoipa::path(put, path = "/api/v1/admin/settings/sms", request_body = SmsInput, responses((status = 200, body = SmsView), (status = 422)))]
pub async fn put_sms(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::SettingsManage>,
    Json(i): Json<SmsInput>,
) -> ApiResult<Json<SmsView>> {
    let mut st = load(&s).await?;
    let provider = i.provider.trim().to_string();
    if provider != "twilio" && provider != "http" {
        return Err(AppError::Validation("error.sms_invalid").into());
    }
    if i.clear_twilio_auth_token {
        st.twilio_auth_token_sealed = None;
    }
    if let Some(tok) = i.twilio_auth_token.filter(|p| !p.is_empty()) {
        st.twilio_auth_token_sealed = Some(seal(&s, &tok)?);
    }
    if i.clear_http_auth {
        st.http_auth_sealed = None;
    }
    if let Some(a) = i.http_auth.filter(|p| !p.is_empty()) {
        st.http_auth_sealed = Some(seal(&s, &a)?);
    }
    st.enabled = i.enabled;
    st.provider = provider;
    st.twilio_account_sid = i.twilio_account_sid.trim().to_string();
    st.twilio_from = i.twilio_from.trim().to_string();
    st.twilio_api_base = i.twilio_api_base.trim().to_string();
    st.http_url = i.http_url.trim().to_string();
    if st.twilio_account_sid.len() > 64
        || st.twilio_from.len() > 20
        || st.twilio_api_base.len() > 200
        || st.http_url.len() > 500
    {
        return Err(AppError::Validation("error.sms_invalid").into());
    }
    if st.enabled {
        build(&s, &st).map_err(|_| AppError::Validation("error.sms_invalid"))?;
    } else if st.provider == "twilio"
        && (!st.twilio_from.is_empty() && !e164_ish(&st.twilio_from))
    {
        return Err(AppError::Validation("error.sms_invalid").into());
    } else if st.provider == "http" && !st.http_url.is_empty() && !https_url(&st.http_url) {
        return Err(AppError::Validation("error.sms_invalid").into());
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
        "settings.sms",
        None,
        u.ip.as_deref(),
        serde_json::json!({ "enabled": st.enabled, "provider": st.provider }),
    )
    .await?;
    reload(&s).await?;
    Ok(Json(view(&s, st)))
}

#[utoipa::path(post, path = "/api/v1/admin/settings/sms/test", request_body = SmsTest, responses((status = 200, body = SmsTestResult), (status = 422)))]
pub async fn test_sms(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::SettingsManage>,
    Json(t): Json<SmsTest>,
) -> ApiResult<Json<SmsTestResult>> {
    let to = t.to.trim().to_string();
    if !e164_ish(&to) {
        return Err(AppError::Validation("error.sms_invalid").into());
    }
    let st = load(&s).await?;
    let sender = build(&s, &st).map_err(|_| AppError::Validation("error.sms_invalid"))?;
    let locale = s.cfg.default_locale.clone();
    let body = s.i18n.t(&locale, "sms.test_body").to_string();
    let res = crate::sms::send_now(sender.clone(), &to, &body).await;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "settings.sms_test",
        None,
        u.ip.as_deref(),
        serde_json::json!({ "ok": res.is_ok(), "provider": sender.name() }),
    )
    .await?;
    Ok(Json(SmsTestResult {
        ok: res.is_ok(),
        error: res.err(),
        provider: sender.name().into(),
    }))
}
