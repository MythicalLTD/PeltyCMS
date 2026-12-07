//! WHMCS-style client documents: admin + client list/upload/download, admin_only isolation.
use crate::common;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use common::*;
use serde_json::json;
use tower::ServiceExt;

async fn cust_id(app: &axum::Router, s: &Sess) -> String {
    let p = call(app, "GET", "/api/v1/client/profile", None, &s.h()).await;
    assert_eq!(p.status, StatusCode::OK, "{:?}", p.body);
    p.body["id"].as_str().expect("customer id").to_string()
}

async fn upload(
    app: &axum::Router,
    sess: &Sess,
    uri: &str,
    data: &[u8],
) -> (StatusCode, serde_json::Value) {
    let req = Request::builder()
        .method("POST")
        .uri(uri)
        .header("cookie", &sess.cookie)
        .header("x-csrf-token", &sess.csrf)
        .header("content-type", "application/octet-stream")
        .body(Body::from(data.to_vec()))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let st = res.status();
    let b = http_body_util::BodyExt::collect(res.into_body())
        .await
        .unwrap()
        .to_bytes();
    (
        st,
        serde_json::from_slice(&b).unwrap_or(serde_json::Value::Null),
    )
}

async fn download(
    app: &axum::Router,
    sess: &Sess,
    uri: &str,
) -> (StatusCode, Vec<u8>, Option<String>) {
    let req = Request::builder()
        .uri(uri)
        .header("cookie", &sess.cookie)
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let st = res.status();
    let disp = res
        .headers()
        .get("content-disposition")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let b = http_body_util::BodyExt::collect(res.into_body())
        .await
        .unwrap()
        .to_bytes()
        .to_vec();
    (st, b, disp)
}

#[tokio::test]
async fn admin_and_client_list_upload_download_with_admin_only() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let alice = sess(&app, &st, "customer").await;
    let bob = sess(&app, &st, "customer").await;
    let acid = cust_id(&app, &alice).await;
    let _ = cust_id(&app, &bob).await;

    // Reject binary executables.
    let (s, b) = upload(
        &app,
        &admin,
        &format!("/api/v1/admin/customers/{acid}/documents?title=Bad&filename=x.exe"),
        b"MZ\x90\x00\x03\x00",
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b:?}");
    assert_eq!(b["error"]["code"], "error.client_document.type");

    // Admin uploads a client-visible agreement and an admin-only note.
    let (s, b) = upload(
        &app,
        &admin,
        &format!(
            "/api/v1/admin/customers/{acid}/documents?title=Agreement&filename=../../msa.pdf&description=Signed"
        ),
        b"%PDF-1.7 agreement",
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b:?}");
    let visible = b["id"].as_str().unwrap().to_string();
    assert_eq!(b["filename"], "msa.pdf");
    assert_eq!(b["admin_only"], false);
    assert_eq!(b["scan_status"], "skipped");
    assert!(b.get("data").is_none());

    let (s, b) = upload(
        &app,
        &admin,
        &format!(
            "/api/v1/admin/customers/{acid}/documents?title=Internal&filename=note.txt&admin_only=true"
        ),
        b"staff only",
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b:?}");
    let hidden = b["id"].as_str().unwrap().to_string();
    assert_eq!(b["admin_only"], true);

    // Client uploads their own file (admin_only query ignored).
    let (s, b) = upload(
        &app,
        &alice,
        "/api/v1/client/documents?title=ID+scan&filename=id.png&admin_only=true",
        b"\x89PNG\r\n\x1a\nclient-scan",
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b:?}");
    let client_doc = b["id"].as_str().unwrap().to_string();
    assert_eq!(b["admin_only"], false);

    // Admin lists all three; client lists only non-admin-only.
    let admin_list = call(
        &app,
        "GET",
        &format!("/api/v1/admin/customers/{acid}/documents"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(admin_list.status, StatusCode::OK);
    assert_eq!(admin_list.body["items"].as_array().unwrap().len(), 3);

    let client_list = call(&app, "GET", "/api/v1/client/documents", None, &alice.h()).await;
    assert_eq!(client_list.status, StatusCode::OK);
    let ids: Vec<&str> = client_list.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|d| d["id"].as_str())
        .collect();
    assert!(ids.contains(&visible.as_str()) && ids.contains(&client_doc.as_str()));
    assert!(!ids.contains(&hidden.as_str()));

    // Downloads: client can fetch visible + own; not admin-only; bob cannot.
    let (s, body, disp) =
        download(&app, &alice, &format!("/api/v1/client/documents/{visible}")).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(body, b"%PDF-1.7 agreement");
    assert!(disp.unwrap().starts_with("attachment"));

    assert_eq!(
        download(&app, &alice, &format!("/api/v1/client/documents/{hidden}"))
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        download(&app, &bob, &format!("/api/v1/client/documents/{visible}"))
            .await
            .0,
        StatusCode::NOT_FOUND
    );

    let (s, body, _) = download(
        &app,
        &admin,
        &format!("/api/v1/admin/customers/{acid}/documents/{hidden}"),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(body, b"staff only");

    // Toggle admin_only on the agreement → disappears from client list/download.
    let r = call(
        &app,
        "PATCH",
        &format!("/api/v1/admin/customers/{acid}/documents/{visible}"),
        Some(json!({ "admin_only": true })),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["admin_only"], true);
    assert_eq!(
        download(&app, &alice, &format!("/api/v1/client/documents/{visible}"))
            .await
            .0,
        StatusCode::NOT_FOUND
    );

    // Admin download must match the customer id in the path (no cross-customer ACL leak).
    assert_eq!(
        download(
            &app,
            &admin,
            &format!("/api/v1/admin/customers/{}/documents/{visible}", cust_id(&app, &bob).await),
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );

    // Client downloads are blocked while scan_status is inconclusive.
    sqlx::query("UPDATE client_documents SET scan_status = 'unscanned' WHERE id = $1::uuid")
        .bind(uuid::Uuid::parse_str(&client_doc).unwrap())
        .execute(&st.pool)
        .await
        .unwrap();
    assert_eq!(
        download(&app, &alice, &format!("/api/v1/client/documents/{client_doc}"))
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    let (s, _, _) = download(
        &app,
        &admin,
        &format!("/api/v1/admin/customers/{acid}/documents/{client_doc}"),
    )
    .await;
    assert_eq!(s, StatusCode::OK);

    // Customer cannot delete; admin can.
    assert_eq!(
        call(
            &app,
            "DELETE",
            &format!("/api/v1/admin/customers/{acid}/documents/{client_doc}"),
            None,
            &alice.h()
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(
            &app,
            "DELETE",
            &format!("/api/v1/admin/customers/{acid}/documents/{client_doc}"),
            None,
            &admin.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    let left = call(
        &app,
        "GET",
        &format!("/api/v1/admin/customers/{acid}/documents"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(left.body["items"].as_array().unwrap().len(), 2);
}
