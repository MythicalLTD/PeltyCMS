//! WHMCS-parity invoice generation settings: days before due, auto-renewal
//! toggles for services/domains, and continuous invoice generation.
use crate::error::ApiResult;
use crate::extract::{perms, RequirePermission};
use crate::AppState;
use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use pelty_core::AppError;
use pelty_database::audit;
use serde::{Deserialize, Serialize};
use serde_json::json;

/// Days before due/expiry, renewal toggles, and continuous generation (WHMCS parity).
pub const KEY: &str = "billing.invoice_generation";

/// Default service/billable lead time (matches historic `RENEW_AHEAD_DAYS`).
pub const DEFAULT_DAYS_BEFORE: i64 = 7;
/// Default domain auto-renew lead time (matches historic `RENEW_LEAD_DAYS`).
pub const DEFAULT_DOMAIN_DAYS_BEFORE: i64 = 14;

pub fn router() -> Router<AppState> {
    Router::new().route(
        "/admin/settings/invoice-generation",
        get(get_cfg).put(put_cfg),
    )
}

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct InvoiceGenSettings {
    /// Days before next due date to generate service and billable renewals.
    pub days_before: i64,
    /// Days before domain expiry to raise auto-renew invoices.
    pub domain_days_before: i64,
    /// Daily job generates service renewal invoices.
    pub generate_services: bool,
    /// Daily job generates domain auto-renew invoices.
    pub generate_domains: bool,
    /// Keep generating renewals even when a prior invoice is unpaid
    /// (WHMCS Continuous Invoice Generation).
    pub continuous: bool,
}

impl Default for InvoiceGenSettings {
    fn default() -> Self {
        Self {
            days_before: DEFAULT_DAYS_BEFORE,
            domain_days_before: DEFAULT_DOMAIN_DAYS_BEFORE,
            generate_services: true,
            generate_domains: true,
            // Preserve historic Pelty behaviour (always generate next period).
            continuous: true,
        }
    }
}

impl InvoiceGenSettings {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !(0..=365).contains(&self.days_before) || !(0..=365).contains(&self.domain_days_before) {
            return Err("error.validation");
        }
        Ok(())
    }
}

/// Load settings (defaults when unset or malformed).
pub async fn load(s: &AppState) -> ApiResult<InvoiceGenSettings> {
    Ok(pelty_database::settings::get(&s.pool, KEY)
        .await?
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default())
}

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct InvoiceGenGet {
    #[serde(flatten)]
    pub settings: InvoiceGenSettings,
    /// Built-in defaults for the reset-to-defaults control in admin UI.
    pub defaults: InvoiceGenSettings,
}

impl InvoiceGenGet {
    fn from_settings(settings: InvoiceGenSettings) -> Self {
        Self {
            settings,
            defaults: InvoiceGenSettings::default(),
        }
    }
}

#[utoipa::path(get, path = "/api/v1/admin/settings/invoice-generation", responses((status = 200, body = InvoiceGenGet), (status = 403)))]
pub async fn get_cfg(
    State(s): State<AppState>,
    _p: RequirePermission<perms::SettingsManage>,
) -> ApiResult<Json<InvoiceGenGet>> {
    Ok(Json(InvoiceGenGet::from_settings(load(&s).await?)))
}

#[utoipa::path(put, path = "/api/v1/admin/settings/invoice-generation", request_body = InvoiceGenSettings, responses((status = 200, body = InvoiceGenSettings), (status = 422)))]
pub async fn put_cfg(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::SettingsManage>,
    Json(b): Json<InvoiceGenSettings>,
) -> ApiResult<Json<InvoiceGenSettings>> {
    b.validate().map_err(AppError::Validation)?;
    pelty_database::settings::set(&s.pool, KEY, json!(b)).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "settings.invoice_generation",
        None,
        u.ip.as_deref(),
        json!(b),
    )
    .await?;
    Ok(Json(b))
}
