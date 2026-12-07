//! Product-attached downloadable files and links (`catalog.manage`). Clients
//! with an active service of that product list/download; links open externally.
use crate::error::ApiResult;
use crate::extract::{perms, CurrentUser, RequirePermission};
use crate::routes::customers::customer_of;
use crate::routes::downloads::sniff;
use crate::routes::ticket_attachments::{clean_name, serve};
use crate::AppState;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::get;
use axum::{Json, Router};
use pelty_core::AppError;
use pelty_database::audit;
use pelty_database::product_downloads::{self as docs, NewFile, NewLink, ProductDownload};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use uuid::Uuid;

fn hard_max() -> usize {
    pelty_core::config::upload_limits().download
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/admin/catalog/products/{id}/downloads",
            get(admin_list).post(admin_upload),
        )
        .layer(DefaultBodyLimit::max(hard_max() + 1024))
        .route(
            "/admin/catalog/products/{id}/downloads/links",
            axum::routing::post(admin_link),
        )
        .route(
            "/admin/catalog/products/{id}/downloads/{dl}",
            get(admin_file).delete(admin_delete),
        )
        .route("/client/product-downloads", get(client_list))
        .route("/client/product-downloads/{id}", get(client_get))
        .route("/client/services/{id}/downloads", get(client_service_list))
}

async fn product_exists(s: &AppState, id: Uuid) -> ApiResult<()> {
    let ok: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM products WHERE id = $1)")
        .bind(id)
        .fetch_one(&s.pool)
        .await
        .map_err(pelty_database::db_err)?;
    if !ok {
        return Err(AppError::NotFound.into());
    }
    Ok(())
}

fn map_sniff(err: &'static str) -> AppError {
    if err == "error.download.too_large" {
        AppError::BadRequest("error.product_download.too_large")
    } else if err == "error.download.type" {
        AppError::Validation("error.product_download.type")
    } else {
        AppError::Validation(err)
    }
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct UploadQuery {
    pub title: String,
    pub filename: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub sort_order: i32,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct LinkBody {
    pub title: String,
    #[serde(default)]
    pub description: String,
    pub url: String,
    #[serde(default)]
    pub sort_order: i32,
}

#[utoipa::path(get, path = "/api/v1/admin/catalog/products/{id}/downloads", params(("id" = Uuid, Path)),
    responses((status = 200), (status = 403), (status = 404)))]
pub async fn admin_list(
    State(s): State<AppState>,
    _p: RequirePermission<perms::CatalogManage>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    product_exists(&s, id).await?;
    Ok(Json(
        json!({ "items": docs::list_for_product(&s.pool, id).await? }),
    ))
}

#[utoipa::path(post, path = "/api/v1/admin/catalog/products/{id}/downloads", params(("id" = Uuid, Path), UploadQuery),
    request_body(content = Vec<u8>, content_type = "application/octet-stream"),
    responses((status = 200, body = ProductDownload), (status = 400), (status = 403), (status = 422)))]
pub async fn admin_upload(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::CatalogManage>,
    Path(id): Path<Uuid>,
    Query(q): Query<UploadQuery>,
    body: Bytes,
) -> ApiResult<Json<ProductDownload>> {
    product_exists(&s, id).await?;
    let ct = sniff(&body).map_err(map_sniff)?;
    let name = clean_name(&q.filename);
    let hash = Sha256::digest(&body);
    let d = docs::create_file(
        &s.pool,
        NewFile {
            product_id: id,
            title: &q.title,
            description: &q.description,
            filename: &name,
            content_type: ct,
            sha256: hash.as_slice(),
            data: &body,
            sort_order: q.sort_order,
        },
    )
    .await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "product_download.created",
        Some(&d.id.to_string()),
        u.ip.as_deref(),
        json!({ "product_id": id, "kind": "file", "filename": d.filename }),
    )
    .await?;
    Ok(Json(d))
}

#[utoipa::path(post, path = "/api/v1/admin/catalog/products/{id}/downloads/links", params(("id" = Uuid, Path)),
    request_body = LinkBody, responses((status = 200, body = ProductDownload), (status = 403), (status = 404), (status = 422)))]
pub async fn admin_link(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::CatalogManage>,
    Path(id): Path<Uuid>,
    Json(b): Json<LinkBody>,
) -> ApiResult<Json<ProductDownload>> {
    product_exists(&s, id).await?;
    let d = docs::create_link(
        &s.pool,
        NewLink {
            product_id: id,
            title: &b.title,
            description: &b.description,
            url: &b.url,
            sort_order: b.sort_order,
        },
    )
    .await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "product_download.created",
        Some(&d.id.to_string()),
        u.ip.as_deref(),
        json!({ "product_id": id, "kind": "link" }),
    )
    .await?;
    Ok(Json(d))
}

#[utoipa::path(get, path = "/api/v1/admin/catalog/products/{id}/downloads/{dl}", params(("id" = Uuid, Path), ("dl" = Uuid, Path)),
    responses((status = 200), (status = 403), (status = 404)))]
pub async fn admin_file(
    State(s): State<AppState>,
    _p: RequirePermission<perms::CatalogManage>,
    Path((id, dl)): Path<(Uuid, Uuid)>,
) -> ApiResult<Response> {
    product_exists(&s, id).await?;
    if let Some((n, ct, data)) = docs::fetch_file(&s.pool, dl, None).await? {
        // Ensure the file belongs to this product.
        let belongs: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM product_downloads WHERE id = $1 AND product_id = $2)",
        )
        .bind(dl)
        .bind(id)
        .fetch_one(&s.pool)
        .await
        .map_err(pelty_database::db_err)?;
        if !belongs {
            return Err(AppError::NotFound.into());
        }
        return serve(n, ct, data);
    }
    if let Some(url) = docs::fetch_link(&s.pool, dl, None).await? {
        let belongs: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM product_downloads WHERE id = $1 AND product_id = $2)",
        )
        .bind(dl)
        .bind(id)
        .fetch_one(&s.pool)
        .await
        .map_err(pelty_database::db_err)?;
        if !belongs {
            return Err(AppError::NotFound.into());
        }
        return Ok(Redirect::temporary(&url).into_response());
    }
    Err(AppError::NotFound.into())
}

#[utoipa::path(delete, path = "/api/v1/admin/catalog/products/{id}/downloads/{dl}", params(("id" = Uuid, Path), ("dl" = Uuid, Path)),
    responses((status = 200), (status = 403), (status = 404)))]
pub async fn admin_delete(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::CatalogManage>,
    Path((id, dl)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Value>> {
    docs::delete(&s.pool, id, dl).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "product_download.deleted",
        Some(&dl.to_string()),
        u.ip.as_deref(),
        json!({ "product_id": id }),
    )
    .await?;
    Ok(Json(json!({ "ok": true })))
}

#[utoipa::path(get, path = "/api/v1/client/product-downloads", responses((status = 200), (status = 401)))]
pub async fn client_list(State(s): State<AppState>, u: CurrentUser) -> ApiResult<Json<Value>> {
    let c = customer_of(&s, &u).await?;
    Ok(Json(
        json!({ "items": docs::list_for_customer(&s.pool, c).await? }),
    ))
}

#[utoipa::path(get, path = "/api/v1/client/services/{id}/downloads", params(("id" = Uuid, Path)),
    responses((status = 200), (status = 401), (status = 404)))]
pub async fn client_service_list(
    State(s): State<AppState>,
    u: CurrentUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let c = customer_of(&s, &u).await?;
    let items = docs::list_for_service(&s.pool, c, id)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(Json(json!({ "items": items })))
}

#[utoipa::path(get, path = "/api/v1/client/product-downloads/{id}", params(("id" = Uuid, Path)),
    responses((status = 200), (status = 401), (status = 404)))]
pub async fn client_get(
    State(s): State<AppState>,
    u: CurrentUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Response> {
    let c = customer_of(&s, &u).await?;
    if let Some((n, ct, data)) = docs::fetch_file(&s.pool, id, Some(c)).await? {
        return serve(n, ct, data);
    }
    if let Some(url) = docs::fetch_link(&s.pool, id, Some(c)).await? {
        return Ok(Redirect::temporary(&url).into_response());
    }
    Err(AppError::NotFound.into())
}
