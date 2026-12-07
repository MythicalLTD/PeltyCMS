//! Bundles and upsell / cross-sell: public catalog reads, admin management
//! (`catalog.manage`), and the order-time bundle check.
use crate::error::ApiResult;
use crate::extract::{perms, RequirePermission};
use crate::AppState;
use axum::extract::{Path, State};
use axum::routing::{get, put};
use axum::{Json, Router};
use pelty_core::AppError;
use pelty_database::audit;
use pelty_database::bundles::{self, BundleInput, Recommendations};
use pelty_database::orders::{BundleDiscount, CartItem};
use serde_json::{json, Value};
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/catalog/bundles", get(public_bundles))
        .route("/public/bundle-ownership", get(public_ownership))
        .route("/catalog/products/{id}/recommendations", get(public_recs))
        .route("/catalog/recommendations", get(public_cart_recs))
        .route("/admin/bundles", get(admin_list).post(admin_create))
        .route(
            "/admin/bundles/{id}",
            put(admin_update).delete(admin_delete),
        )
        .route(
            "/admin/catalog/recommendation-counts",
            get(admin_rec_counts),
        )
        .route(
            "/admin/catalog/products/{id}/recommendations",
            get(admin_recs).put(admin_set_recs),
        )
}

/// Discount for an order claiming `bundle`; 422 unless the cart has it all
/// (or, with module `bundle_ownership`, the rest is owned by `customer`).
pub async fn discount_for(
    s: &AppState,
    bundle: Uuid,
    cart: &[CartItem],
    customer: Uuid,
    currency: &str,
) -> ApiResult<BundleDiscount> {
    let b = bundles::get(&s.pool, bundle, true)
        .await?
        .ok_or(AppError::Validation("error.bundle_unavailable"))?;
    if bundles::ownership(&s.pool).await?.is_some() {
        // Same rules as the store cart, limited to this bundle.
        let found =
            pelty_database::storefront::best_bundle(&s.pool, cart, Some(customer), currency)
                .await?
                .filter(|d| d.bundle_id == b.id);
        if let Some(d) = found {
            return Ok(d);
        }
    }
    let items =
        bundles::match_cart(&b, cart).ok_or(AppError::Validation("error.bundle_incomplete"))?;
    Ok(BundleDiscount {
        bundle_id: b.id,
        name: b.name,
        percent: b.discount_percent,
        size: b.items.len(),
        owned: 0,
        items,
    })
}

#[utoipa::path(get, path = "/api/v1/catalog/bundles", responses((status = 200)))]
pub async fn public_bundles(State(s): State<AppState>) -> ApiResult<Json<Value>> {
    Ok(Json(
        json!({ "items": bundles::list(&s.pool, true).await? }),
    ))
}

/// Module `bundle_ownership`: its settings and, for a signed-in customer,
/// which bundle items they already own (`owned` product ids).
#[utoipa::path(get, path = "/api/v1/public/bundle-ownership", responses((status = 200), (status = 404)))]
pub async fn public_ownership(
    State(s): State<AppState>,
    headers: axum::http::HeaderMap,
) -> ApiResult<Json<Value>> {
    let settings = bundles::ownership(&s.pool)
        .await?
        .ok_or(AppError::NotFound)?;
    let owned: Vec<Uuid> = match crate::routes::store::maybe_customer(&s, &headers).await {
        Some(c) => {
            let mut ids: Vec<Uuid> = bundles::list(&s.pool, true)
                .await?
                .iter()
                .flat_map(|b| b.items.iter().map(|i| i.product_id))
                .collect();
            ids.sort();
            ids.dedup();
            let mut v: Vec<Uuid> = bundles::owned_products(&s.pool, c, &ids)
                .await?
                .into_iter()
                .collect();
            v.sort();
            v
        }
        None => vec![],
    };
    Ok(Json(
        json!({ "mode": settings.mode, "min_percent": settings.min_percent, "owned": owned }),
    ))
}

/// Apply ordering toggles and (optionally) drop products the viewer already owns.
async fn public_recs_for(
    s: &AppState,
    headers: &axum::http::HeaderMap,
    products: &[Uuid],
) -> ApiResult<Recommendations> {
    let ordering = pelty_database::general_settings::load(&s.pool)
        .await?
        .ordering;
    if !ordering.product_cross_selling {
        return Ok(Recommendations::default());
    }
    let mut recs = bundles::recommendations_for(&s.pool, products, true).await?;
    if ordering.hide_owned_recommendations {
        if let Some(cid) = crate::routes::store::maybe_customer(s, headers).await {
            let targets: Vec<Uuid> = recs
                .upsell
                .iter()
                .chain(recs.cross_sell.iter())
                .copied()
                .collect();
            let owned = bundles::owned_products(&s.pool, cid, &targets).await?;
            recs = bundles::exclude_owned(recs, &owned);
        }
    }
    Ok(bundles::truncate_recs(
        recs,
        ordering.cross_sell_max as usize,
    ))
}

#[utoipa::path(get, path = "/api/v1/catalog/products/{id}/recommendations", responses((status = 200)))]
pub async fn public_recs(
    State(s): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Recommendations>> {
    Ok(Json(public_recs_for(&s, &headers, &[id]).await?))
}

/// Cart / order-form / checkout recommendations: `products` is a comma-separated
/// list of product ids (first id is the configured product for upsells). Empty
/// when product cross-selling is disabled in general ordering settings.
#[utoipa::path(
    get,
    path = "/api/v1/catalog/recommendations",
    params(("products" = Option<String>, Query, description = "Comma-separated product UUIDs")),
    responses((status = 200))
)]
pub async fn public_cart_recs(
    State(s): State<AppState>,
    headers: axum::http::HeaderMap,
    axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> ApiResult<Json<Recommendations>> {
    let mut ids: Vec<Uuid> = q
        .get("products")
        .map(|s| s.as_str())
        .unwrap_or("")
        .split(',')
        .filter_map(|p| Uuid::parse_str(p.trim()).ok())
        .collect();
    ids.dedup();
    if ids.len() > 20 {
        ids.truncate(20);
    }
    Ok(Json(public_recs_for(&s, &headers, &ids).await?))
}

/// Cart / order-form recommendations: `products` is a comma-separated list of
/// product ids (first id is the configured product for upsells). Empty when
/// product cross-selling is disabled in general ordering settings.
#[utoipa::path(
    get,
    path = "/api/v1/catalog/recommendations",
    params(("products" = Option<String>, Query, description = "Comma-separated product UUIDs")),
    responses((status = 200))
)]
pub async fn public_cart_recs(
    State(s): State<AppState>,
    axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> ApiResult<Json<Recommendations>> {
    let ordering = pelty_database::general_settings::load(&s.pool)
        .await?
        .ordering;
    if !ordering.product_cross_selling {
        return Ok(Json(Recommendations::default()));
    }
    let mut ids: Vec<Uuid> = q
        .get("products")
        .map(|s| s.as_str())
        .unwrap_or("")
        .split(',')
        .filter_map(|p| Uuid::parse_str(p.trim()).ok())
        .collect();
    ids.dedup();
    if ids.len() > 20 {
        ids.truncate(20);
    }
    let mut recs = bundles::recommendations_for(&s.pool, &ids, true).await?;
    let max = ordering.cross_sell_max as usize;
    if recs.cross_sell.len() > max {
        recs.cross_sell.truncate(max);
    }
    if recs.upsell.len() > max.min(2) {
        recs.upsell.truncate(max.min(2));
    }
    Ok(Json(recs))
}

#[utoipa::path(get, path = "/api/v1/admin/bundles", responses((status = 200), (status = 403)))]
pub async fn admin_list(
    State(s): State<AppState>,
    _p: RequirePermission<perms::CatalogManage>,
) -> ApiResult<Json<Value>> {
    Ok(Json(
        json!({ "items": bundles::list(&s.pool, false).await? }),
    ))
}

#[utoipa::path(post, path = "/api/v1/admin/bundles", request_body = BundleInput, responses((status = 200), (status = 422)))]
pub async fn admin_create(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::CatalogManage>,
    Json(b): Json<BundleInput>,
) -> ApiResult<Json<Value>> {
    let id = bundles::create(&s.pool, &b).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "bundle.created",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({ "name": b.name }),
    )
    .await?;
    Ok(Json(json!({ "id": id })))
}

#[utoipa::path(put, path = "/api/v1/admin/bundles/{id}", request_body = BundleInput, responses((status = 200), (status = 404), (status = 422)))]
pub async fn admin_update(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::CatalogManage>,
    Path(id): Path<Uuid>,
    Json(b): Json<BundleInput>,
) -> ApiResult<Json<Value>> {
    bundles::update(&s.pool, id, &b).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "bundle.updated",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({}),
    )
    .await?;
    Ok(Json(json!({ "id": id })))
}

#[utoipa::path(delete, path = "/api/v1/admin/bundles/{id}", responses((status = 200), (status = 404)))]
pub async fn admin_delete(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::CatalogManage>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    bundles::delete(&s.pool, id).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "bundle.deleted",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({}),
    )
    .await?;
    Ok(Json(json!({ "ok": true })))
}

#[utoipa::path(get, path = "/api/v1/admin/catalog/recommendation-counts", responses((status = 200), (status = 403)))]
pub async fn admin_rec_counts(
    State(s): State<AppState>,
    _p: RequirePermission<perms::CatalogManage>,
) -> ApiResult<Json<Value>> {
    Ok(Json(
        json!({ "items": bundles::recommendation_counts(&s.pool).await? }),
    ))
}

#[utoipa::path(get, path = "/api/v1/admin/catalog/products/{id}/recommendations", responses((status = 200)))]
pub async fn admin_recs(
    State(s): State<AppState>,
    _p: RequirePermission<perms::CatalogManage>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Recommendations>> {
    Ok(Json(bundles::recommendations(&s.pool, id, false).await?))
}

#[utoipa::path(put, path = "/api/v1/admin/catalog/products/{id}/recommendations", request_body = Recommendations, responses((status = 200), (status = 422)))]
pub async fn admin_set_recs(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::CatalogManage>,
    Path(id): Path<Uuid>,
    Json(r): Json<Recommendations>,
) -> ApiResult<Json<Recommendations>> {
    bundles::set_recommendations(&s.pool, id, &r).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "product.recommendations_set",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!(r),
    )
    .await?;
    Ok(Json(bundles::recommendations(&s.pool, id, false).await?))
}
