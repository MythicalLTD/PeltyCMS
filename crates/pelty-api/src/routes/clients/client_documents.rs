//! Per-customer documents (WHMCS client files): staff manage under
//! `customers.manage`; clients list/upload/download their non-admin-only files.
//! Raw body uploads, magic-byte sniffing, always served as sandboxed attachments.
use crate::error::ApiResult;
use crate::extract::{perms, CurrentUser, RequirePermission};
use crate::routes::customers::customer_of;
use crate::routes::ticket_attachments::{clean_name, serve};
use crate::AppState;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::routing::get;
use axum::{Json, Router};
use pelty_core::AppError;
use pelty_database::audit;
use super::client_document_scan;
use pelty_database::client_documents::{self as docs, ClientDocument, NewDocument};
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
            "/admin/customers/{id}/documents",
            get(admin_list).post(admin_upload),
        )
        .layer(DefaultBodyLimit::max(hard_max() + 1024))
        .route(
            "/admin/customers/{id}/documents/{doc}",
            get(admin_download).patch(admin_patch).delete(admin_delete),
        )
        .route("/client/documents", get(client_list).post(client_upload))
        .layer(DefaultBodyLimit::max(hard_max() + 1024))
        .route("/client/documents/{id}", get(client_download))
}

/// Same allow-list as product downloads: zip/gzip/pdf/png/jpeg/plain text.
pub fn sniff(data: &[u8]) -> Result<&'static str, &'static str> {
    if data.is_empty() {
        return Err("error.attachment_invalid");
    }
    if data.len() > hard_max() {
        return Err("error.client_document.too_large");
    }
    Ok(if data.starts_with(b"PK\x03\x04") {
        "application/zip"
    } else if data.starts_with(b"\x1f\x8b") {
        "application/gzip"
    } else if data.starts_with(b"%PDF-") {
        "application/pdf"
    } else if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        "image/png"
    } else if data.starts_with(b"\xff\xd8\xff") {
        "image/jpeg"
    } else if !data.contains(&0) && std::str::from_utf8(data).is_ok() {
        "text/plain"
    } else {
        return Err("error.client_document.type");
    })
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct UploadQuery {
    pub title: String,
    pub filename: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub admin_only: bool,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct PatchBody {
    pub admin_only: bool,
}

fn map_sniff(err: &'static str) -> AppError {
    if err == "error.client_document.too_large" {
        AppError::BadRequest(err)
    } else {
        AppError::Validation(err)
    }
}

async fn store(
    s: &AppState,
    customer: Uuid,
    uploader: Uuid,
    q: &UploadQuery,
    body: &Bytes,
    admin_only: bool,
) -> ApiResult<ClientDocument> {
    let ct = sniff(body).map_err(map_sniff)?;
    let name = clean_name(&q.filename);
    let hash = Sha256::digest(body);
    let scan_status =
        client_document_scan::normalize_status(client_document_scan::stub_status(
            &name, ct, body,
        ));
    let d = docs::create(
        &s.pool,
        NewDocument {
            customer_id: customer,
            uploaded_by: Some(uploader),
            title: &q.title,
            description: &q.description,
            filename: &name,
            content_type: ct,
            sha256: hash.as_slice(),
            data: body,
            admin_only,
            scan_status,
        },
    )
    .await?;
    Ok(d)
}

#[utoipa::path(get, path = "/api/v1/admin/customers/{id}/documents", params(("id" = Uuid, Path)), responses((status = 200), (status = 403)))]
pub async fn admin_list(
    State(s): State<AppState>,
    _p: RequirePermission<perms::CustomersManage>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    s.clients().get(id).await?.ok_or(AppError::NotFound)?;
    Ok(Json(
        json!({ "items": docs::list_admin(&s.pool, id).await? }),
    ))
}

#[utoipa::path(post, path = "/api/v1/admin/customers/{id}/documents", params(("id" = Uuid, Path), UploadQuery),
    request_body(content = Vec<u8>, content_type = "application/octet-stream"),
    responses((status = 200, body = ClientDocument), (status = 400), (status = 403), (status = 422)))]
pub async fn admin_upload(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::CustomersManage>,
    Path(id): Path<Uuid>,
    Query(q): Query<UploadQuery>,
    body: Bytes,
) -> ApiResult<Json<ClientDocument>> {
    s.clients().get(id).await?.ok_or(AppError::NotFound)?;
    let d = store(&s, id, u.user_id, &q, &body, q.admin_only).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "client_document.uploaded",
        Some(&d.id.to_string()),
        u.ip.as_deref(),
        json!({ "customer_id": id, "filename": d.filename, "admin_only": d.admin_only }),
    )
    .await?;
    s.emit(pelty_extensions::events::DomainEvent::new(
        "client_document.uploaded",
        json!({ "customer_id": id, "document_id": d.id, "admin_only": d.admin_only }),
    ));
    Ok(Json(d))
}

#[utoipa::path(get, path = "/api/v1/admin/customers/{id}/documents/{doc}", params(("id" = Uuid, Path), ("doc" = Uuid, Path)),
    responses((status = 200), (status = 403), (status = 404)))]
pub async fn admin_download(
    State(s): State<AppState>,
    _p: RequirePermission<perms::CustomersManage>,
    Path((id, doc)): Path<(Uuid, Uuid)>,
) -> ApiResult<axum::response::Response> {
    let (n, ct, data) = docs::fetch(&s.pool, id, doc, false)
        .await?
        .ok_or(AppError::NotFound)?;
    serve(n, ct, data)
}

#[utoipa::path(patch, path = "/api/v1/admin/customers/{id}/documents/{doc}", params(("id" = Uuid, Path), ("doc" = Uuid, Path)),
    request_body = PatchBody, responses((status = 200, body = ClientDocument), (status = 403), (status = 404)))]
pub async fn admin_patch(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::CustomersManage>,
    Path((id, doc)): Path<(Uuid, Uuid)>,
    Json(b): Json<PatchBody>,
) -> ApiResult<Json<ClientDocument>> {
    let d = docs::set_admin_only(&s.pool, id, doc, b.admin_only).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "client_document.updated",
        Some(&doc.to_string()),
        u.ip.as_deref(),
        json!({ "admin_only": d.admin_only }),
    )
    .await?;
    Ok(Json(d))
}

#[utoipa::path(delete, path = "/api/v1/admin/customers/{id}/documents/{doc}", params(("id" = Uuid, Path), ("doc" = Uuid, Path)),
    responses((status = 200), (status = 403), (status = 404)))]
pub async fn admin_delete(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::CustomersManage>,
    Path((id, doc)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Value>> {
    docs::delete(&s.pool, id, doc).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "client_document.deleted",
        Some(&doc.to_string()),
        u.ip.as_deref(),
        json!({ "customer_id": id }),
    )
    .await?;
    Ok(Json(json!({ "ok": true })))
}

#[utoipa::path(get, path = "/api/v1/client/documents", responses((status = 200), (status = 401)))]
pub async fn client_list(State(s): State<AppState>, u: CurrentUser) -> ApiResult<Json<Value>> {
    let c = customer_of(&s, &u).await?;
    Ok(Json(
        json!({ "items": docs::list_client(&s.pool, c).await? }),
    ))
}

#[utoipa::path(post, path = "/api/v1/client/documents", params(UploadQuery),
    request_body(content = Vec<u8>, content_type = "application/octet-stream"),
    responses((status = 200, body = ClientDocument), (status = 400), (status = 401), (status = 422)))]
pub async fn client_upload(
    State(s): State<AppState>,
    u: CurrentUser,
    Query(q): Query<UploadQuery>,
    body: Bytes,
) -> ApiResult<Json<ClientDocument>> {
    let c = customer_of(&s, &u).await?;
    // Clients never create admin-only files.
    let d = store(&s, c, u.user_id, &q, &body, false).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "client_document.uploaded",
        Some(&d.id.to_string()),
        u.ip.as_deref(),
        json!({ "customer_id": c, "filename": d.filename, "by": "client" }),
    )
    .await?;
    s.emit(pelty_extensions::events::DomainEvent::new(
        "client_document.uploaded",
        json!({ "customer_id": c, "document_id": d.id, "admin_only": false }),
    ));
    Ok(Json(d))
}

#[utoipa::path(get, path = "/api/v1/client/documents/{id}", params(("id" = Uuid, Path)),
    responses((status = 200), (status = 401), (status = 404)))]
pub async fn client_download(
    State(s): State<AppState>,
    u: CurrentUser,
    Path(id): Path<Uuid>,
) -> ApiResult<axum::response::Response> {
    let c = customer_of(&s, &u).await?;
    let (n, ct, data) = docs::fetch(&s.pool, c, id, true)
        .await?
        .ok_or(AppError::NotFound)?;
    serve(n, ct, data)
}

#[cfg(test)]
mod tests {
    #[test]
    fn sniffs_by_content() {
        assert_eq!(super::sniff(b"PK\x03\x04rest"), Ok("application/zip"));
        assert_eq!(super::sniff(b"%PDF-1.7"), Ok("application/pdf"));
        assert_eq!(super::sniff(b"hello"), Ok("text/plain"));
        assert_eq!(
            super::sniff(b"MZ\x90\x00\x03"),
            Err("error.client_document.type")
        );
        assert!(super::sniff(b"").is_err());
    }
}
