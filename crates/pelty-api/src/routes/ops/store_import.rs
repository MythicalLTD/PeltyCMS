//! Store migration (Tebex, CraftingStore): pull from the store's API or read
//! an uploaded JSON export, preview every write with a dry run, then import
//! in one transaction. Re-running is safe: already-imported records are
//! skipped via `import_map`. API keys are used for this request only and
//! never stored or logged.
use crate::error::ApiResult;
use crate::extract::{perms, RequirePermission};
use crate::AppState;
use axum::extract::{DefaultBodyLimit, State};
use axum::routing::post;
use axum::{Json, Router};
use pelty_core::AppError;
use pelty_database::audit;
use pelty_import::store::{self, StoreExport};
use pelty_import::store_fetch::{self, Endpoints, FetchError, TebexAuth};
use serde::Deserialize;
use serde_json::{json, Value};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/admin/import/store/preview", post(preview))
        .route("/admin/import/store/run", post(run))
        .layer(DefaultBodyLimit::max(
            pelty_core::config::upload_limits().import + 64 * 1024,
        ))
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct StoreImport {
    /// tebex | craftingstore
    pub source: String,
    /// A JSON export or a saved API pull. When set, no API call is made.
    #[serde(default)]
    pub json: Option<String>,
    /// Tebex Plugin API secret key (coupons, gift cards, payments).
    #[serde(default)]
    pub secret: Option<String>,
    /// Tebex Headless API public webstore token (categories, packages).
    #[serde(default)]
    pub public_token: Option<String>,
    /// CraftingStore API token.
    #[serde(default)]
    pub token: Option<String>,
    /// Also import payment history and the customers in it (default true).
    #[serde(default = "yes")]
    pub include_payments: bool,
}

fn yes() -> bool {
    true
}

fn some(v: &Option<String>) -> Option<String> {
    v.as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
}

async fn load(b: &StoreImport) -> ApiResult<StoreExport> {
    if !store::SOURCES.contains(&b.source.as_str()) {
        return Err(AppError::Validation("error.import_kind").into());
    }
    let x = if let Some(json) = some(&b.json) {
        if json.len() > pelty_core::config::upload_limits().import {
            return Err(AppError::Validation("error.import_too_large").into());
        }
        store::parse(&b.source, &json)
            .map_err(|_| AppError::Validation("error.store_import_json"))?
    } else {
        let ep = Endpoints::default();
        let pulled = if b.source == "tebex" {
            let auth = TebexAuth {
                secret: some(&b.secret),
                public_token: some(&b.public_token),
            };
            if auth.secret.is_none() && auth.public_token.is_none() {
                return Err(AppError::Validation("error.store_import_key").into());
            }
            store_fetch::fetch_tebex(&auth, b.include_payments, &ep).await
        } else {
            let Some(token) = some(&b.token) else {
                return Err(AppError::Validation("error.store_import_key").into());
            };
            store_fetch::fetch_craftingstore(&token, b.include_payments, &ep).await
        };
        let doc = pulled.map_err(|e| {
            tracing::warn!(source = %b.source, error = %e, "store import: API pull failed");
            match e {
                FetchError::Auth(_) => AppError::Validation("error.store_import_auth"),
                FetchError::Invalid(_) => AppError::Validation("error.store_import_key"),
                FetchError::Http(..) | FetchError::Network(_) => {
                    AppError::BadRequest("error.store_import_upstream")
                }
            }
        })?;
        store::from_value(&b.source, &doc).map_err(|_| AppError::Validation("error.import_kind"))?
    };
    let x = if b.include_payments {
        x
    } else {
        x.without_payments()
    };
    let f = x.found();
    if f.categories + f.packages + f.coupons + f.gift_cards + f.payments == 0 {
        return Err(AppError::Validation("error.import_empty").into());
    }
    Ok(x)
}

async fn go(s: &AppState, b: &StoreImport, dry_run: bool) -> ApiResult<(Value, Value)> {
    let x = load(b).await?;
    let rep = store::run(&s.pool, &x, dry_run)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let found = serde_json::to_value(x.found()).unwrap_or_default();
    let report = serde_json::to_value(&rep).unwrap_or_default();
    Ok((found, report))
}

/// What the source holds and exactly what an import would write (the
/// import runs and is rolled back).
#[utoipa::path(post, path = "/api/v1/admin/import/store/preview", request_body = StoreImport, responses((status = 200), (status = 400), (status = 422)))]
pub async fn preview(
    State(s): State<AppState>,
    _p: RequirePermission<perms::SettingsManage>,
    Json(b): Json<StoreImport>,
) -> ApiResult<Json<Value>> {
    let (found, report) = go(&s, &b, true).await?;
    Ok(Json(json!({ "found": found, "report": report })))
}

/// Import for real, all or nothing. Safe to repeat (skips what exists).
#[utoipa::path(post, path = "/api/v1/admin/import/store/run", request_body = StoreImport, responses((status = 200), (status = 400), (status = 422)))]
pub async fn run(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::SettingsManage>,
    Json(b): Json<StoreImport>,
) -> ApiResult<Json<Value>> {
    let (found, report) = go(&s, &b, false).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "import.store",
        Some(&b.source),
        u.ip.as_deref(),
        json!({ "found": found, "entities": report["entities"], "warnings": report["warnings"].as_array().map(Vec::len).unwrap_or(0) }),
    )
    .await?;
    Ok(Json(json!({ "found": found, "report": report })))
}
