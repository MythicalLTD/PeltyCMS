//! Gift cards sold as catalog products: admin face-value settings, buyer
//! reveal of sealed codes, and purchase/refund hooks that issue or void them.
use crate::error::ApiResult;
use crate::extract::{perms, CurrentUser, RequirePermission};
use crate::routes::customers::customer_of;
use crate::AppState;
use axum::extract::{Path, State};
use axum::routing::get;
use axum::{Json, Router};
use pelty_database::audit;
use pelty_database::gift_cards::{self as gc, Settings};
use pelty_extensions::events::DomainEvent;
use serde_json::{json, Value};
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/admin/gift-card-products", get(admin_products))
        .route(
            "/admin/gift-card-products/{id}",
            get(admin_settings)
                .put(put_settings)
                .delete(delete_settings),
        )
        .route("/client/gift-cards/purchased", get(my_purchased))
}

fn reveal(s: &AppState, sealed: &[u8]) -> Option<String> {
    let sb = s.secret_box.as_ref()?;
    String::from_utf8(sb.open(sealed)?).ok()
}

#[utoipa::path(get, path = "/api/v1/admin/gift-card-products", responses((status = 200), (status = 403)))]
pub async fn admin_products(
    State(s): State<AppState>,
    _p: RequirePermission<perms::CatalogManage>,
) -> ApiResult<Json<Value>> {
    Ok(Json(json!({ "items": gc::products(&s.pool).await? })))
}

#[utoipa::path(get, path = "/api/v1/admin/gift-card-products/{id}", responses((status = 200), (status = 403)))]
pub async fn admin_settings(
    State(s): State<AppState>,
    _p: RequirePermission<perms::CatalogManage>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let cur = gc::settings(&s.pool, id).await?;
    let enabled = cur.is_some();
    let mut v = cur.unwrap_or_default();
    v.product_id = id;
    Ok(Json(json!({ "enabled": enabled, "settings": v })))
}

#[utoipa::path(put, path = "/api/v1/admin/gift-card-products/{id}", request_body = Settings, responses((status = 200, body = Settings), (status = 404), (status = 422)))]
pub async fn put_settings(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::CatalogManage>,
    Path(id): Path<Uuid>,
    Json(b): Json<Settings>,
) -> ApiResult<Json<Settings>> {
    let r = gc::save_settings(&s.pool, id, &b).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "gift_card_product.updated",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({ "currency": r.currency, "face_value": r.face_value.to_string() }),
    )
    .await?;
    Ok(Json(r))
}

#[utoipa::path(delete, path = "/api/v1/admin/gift-card-products/{id}", responses((status = 200), (status = 403)))]
pub async fn delete_settings(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::CatalogManage>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    gc::delete_settings(&s.pool, id).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "gift_card_product.removed",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({}),
    )
    .await?;
    Ok(Json(json!({ "ok": true })))
}

/// Gift cards the customer bought on the store (code when encryption can open it).
#[utoipa::path(get, path = "/api/v1/client/gift-cards/purchased", responses((status = 200)))]
pub async fn my_purchased(State(s): State<AppState>, u: CurrentUser) -> ApiResult<Json<Value>> {
    let c = customer_of(&s, &u).await?;
    let mut items = vec![];
    for p in gc::for_customer(&s.pool, c).await? {
        let code = p
            .code_sealed
            .as_deref()
            .and_then(|sealed| reveal(&s, sealed));
        items.push(json!({
            "card": p.card,
            "product": p.product_name,
            "code": code,
        }));
    }
    Ok(Json(json!({ "items": items })))
}

/// Issue on purchase; void unused / claw back credit on refund and chargeback.
pub async fn on_event(s: &AppState, e: &DomainEvent) {
    if !matches!(
        e.name,
        "service.created" | "order.refunded" | "invoice.refunded" | "payment.disputed"
    ) {
        return;
    }
    if let Err(err) = handle_event(s, e).await {
        tracing::warn!(event = e.name, error = %err, "gift card product hook failed");
    }
}

async fn handle_event(s: &AppState, e: &DomainEvent) -> pelty_core::AppResult<()> {
    use pelty_database::game_delivery as gd;
    let id = |k: &str| e.payload[k].as_str().and_then(|v| v.parse::<Uuid>().ok());
    let services = match e.name {
        "order.refunded" => match id("order_id") {
            Some(o) => gd::services_for(&s.pool, "order", o).await?,
            None => vec![],
        },
        "invoice.refunded" => match id("invoice_id") {
            Some(i) => gd::services_for(&s.pool, "invoice", i).await?,
            None => vec![],
        },
        "payment.disputed" => match id("payment_id") {
            Some(p) => gd::services_for(&s.pool, "payment", p).await?,
            None => vec![],
        },
        _ => id("service_id").into_iter().collect(),
    };
    for sid in services {
        match e.name {
            "service.created" => issue_for_service(s, sid).await?,
            _ => match gc::refund_for_service(&s.pool, sid).await? {
                gc::RefundAction::None => {}
                action => {
                    s.emit(DomainEvent::new(
                        "gift_card.voided",
                        json!({
                            "service_id": sid,
                            "reason": e.name,
                            "clawed": action == gc::RefundAction::Clawed,
                        }),
                    ));
                }
            },
        }
    }
    Ok(())
}

async fn issue_for_service(s: &AppState, sid: Uuid) -> pelty_core::AppResult<()> {
    let Some(ctx) = pelty_database::game_delivery::service_ctx(&s.pool, sid).await? else {
        return Ok(());
    };
    let Some(set) = gc::settings(&s.pool, ctx.product_id).await? else {
        return Ok(());
    };
    let Some(sb) = s.secret_box.as_ref() else {
        tracing::warn!(service = %sid, "gift card not issued: encryption key missing");
        return Ok(());
    };
    let code = gc::generate();
    let sealed = sb.seal(code.as_bytes());
    if let Some(card) = gc::issue_for_service(
        &s.pool,
        ctx.product_id,
        sid,
        ctx.customer_id,
        &set,
        &code,
        &sealed,
    )
    .await?
    {
        s.emit(DomainEvent::new(
            "gift_card.issued",
            json!({
                "gift_card_id": card.id,
                "product_id": ctx.product_id,
                "customer_id": ctx.customer_id,
                "service_id": sid,
                "currency": card.currency,
                "amount": card.amount.to_string(),
            }),
        ));
    }
    Ok(())
}
