//! WHMCS-parity product downloads: admin attach file/link; clients with an
//! active service of that product may list/download; others get 404.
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

async fn upload_file(
    app: &axum::Router,
    admin: &Sess,
    product: &str,
    q: &str,
    data: &[u8],
) -> (StatusCode, serde_json::Value) {
    let req = Request::builder()
        .method("POST")
        .uri(format!(
            "/api/v1/admin/catalog/products/{product}/downloads?{q}"
        ))
        .header("cookie", &admin.cookie)
        .header("x-csrf-token", &admin.csrf)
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
    let loc = res
        .headers()
        .get("location")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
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
    (st, b, loc.or(disp))
}

#[tokio::test]
async fn product_downloads_gated_by_active_service() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let (pid, oid, ch) = seed_product(&app, &admin).await;
    let alice = sess(&app, &st, "customer").await;
    let bob = sess(&app, &st, "customer").await;
    let acid = cust_id(&app, &alice).await;
    let _ = cust_id(&app, &bob).await;

    // Reject executables.
    let (s, b) = upload_file(
        &app,
        &admin,
        &pid,
        "title=Bad&filename=x.exe",
        b"MZ\x90\x00\x03\x00",
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b:?}");
    assert_eq!(b["error"]["code"], "error.product_download.type");

    // Reject bad link schemes.
    let bad = call(
        &app,
        "POST",
        &format!("/api/v1/admin/catalog/products/{pid}/downloads/links"),
        Some(json!({"title": "Hack", "url": "javascript:alert(1)"})),
        &admin.h(),
    )
    .await;
    assert_eq!(
        bad.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{:?}",
        bad.body
    );
    assert_eq!(bad.body["error"]["code"], "error.product_download.url");

    // File + link attached to the product.
    let (s, b) = upload_file(
        &app,
        &admin,
        &pid,
        "title=Agent&filename=../../agent.zip&description=Installer",
        b"PK\x03\x04zipdata",
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b:?}");
    let file_id = b["id"].as_str().unwrap().to_string();
    assert_eq!(b["filename"], "agent.zip");
    assert_eq!(b["kind"], "file");
    assert!(b.get("data").is_none());

    let link = call(
        &app,
        "POST",
        &format!("/api/v1/admin/catalog/products/{pid}/downloads/links"),
        Some(json!({
            "title": "Docs",
            "description": "Online guide",
            "url": "https://example.com/docs"
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(link.status, StatusCode::OK, "{:?}", link.body);
    let link_id = link.body["id"].as_str().unwrap().to_string();
    assert_eq!(link.body["kind"], "link");
    assert_eq!(link.body["url"], "https://example.com/docs");

    let admin_list = call(
        &app,
        "GET",
        &format!("/api/v1/admin/catalog/products/{pid}/downloads"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(admin_list.status, StatusCode::OK);
    assert_eq!(admin_list.body["items"].as_array().unwrap().len(), 2);

    // Without an active service, clients see nothing and cannot download.
    let empty = call(
        &app,
        "GET",
        "/api/v1/client/product-downloads",
        None,
        &alice.h(),
    )
    .await;
    assert_eq!(empty.status, StatusCode::OK);
    assert!(empty.body["items"].as_array().unwrap().is_empty());
    assert_eq!(
        download(
            &app,
            &alice,
            &format!("/api/v1/client/product-downloads/{file_id}")
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        download(
            &app,
            &bob,
            &format!("/api/v1/client/product-downloads/{file_id}")
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );

    // Alice orders and staff activates the service.
    let o = call(
        &app,
        "POST",
        "/api/v1/client/orders",
        Some(json!({"currency": "EUR", "items": [{"product_id": pid, "cycle": "monthly", "config": {oid: ch[0]}}]})),
        &alice.h(),
    )
    .await;
    assert_eq!(o.status, StatusCode::OK, "{:?}", o.body);
    let order_id = o.body["order"]["id"].as_str().unwrap();
    call(
        &app,
        "POST",
        &format!("/api/v1/admin/orders/{order_id}/approve"),
        None,
        &admin.h(),
    )
    .await;
    sqlx::query("UPDATE services SET status = 'active' WHERE customer_id = $1::uuid")
        .bind(&acid)
        .execute(&st.pool)
        .await
        .unwrap();

    let sid: String =
        sqlx::query_scalar("SELECT id::text FROM services WHERE customer_id = $1::uuid LIMIT 1")
            .bind(&acid)
            .fetch_one(&st.pool)
            .await
            .unwrap();

    let entitled = call(
        &app,
        "GET",
        "/api/v1/client/product-downloads",
        None,
        &alice.h(),
    )
    .await;
    assert_eq!(entitled.status, StatusCode::OK, "{:?}", entitled.body);
    let ids: Vec<&str> = entitled.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|d| d["id"].as_str())
        .collect();
    assert!(ids.contains(&file_id.as_str()) && ids.contains(&link_id.as_str()));

    let svc = call(
        &app,
        "GET",
        &format!("/api/v1/client/services/{sid}/downloads"),
        None,
        &alice.h(),
    )
    .await;
    assert_eq!(svc.status, StatusCode::OK, "{:?}", svc.body);
    assert_eq!(svc.body["items"].as_array().unwrap().len(), 2);

    // Bob still blocked (no ownership).
    assert_eq!(
        call(
            &app,
            "GET",
            &format!("/api/v1/client/services/{sid}/downloads"),
            None,
            &bob.h()
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        download(
            &app,
            &bob,
            &format!("/api/v1/client/product-downloads/{file_id}")
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );

    let (s, body, disp) = download(
        &app,
        &alice,
        &format!("/api/v1/client/product-downloads/{file_id}"),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(body, b"PK\x03\x04zipdata");
    assert!(disp.unwrap().starts_with("attachment"));

    let (s, _, loc) = download(
        &app,
        &alice,
        &format!("/api/v1/client/product-downloads/{link_id}"),
    )
    .await;
    assert_eq!(s, StatusCode::TEMPORARY_REDIRECT);
    assert_eq!(loc.as_deref(), Some("https://example.com/docs"));

    // Suspended service loses access.
    sqlx::query("UPDATE services SET status = 'suspended' WHERE id = $1::uuid")
        .bind(&sid)
        .execute(&st.pool)
        .await
        .unwrap();
    assert_eq!(
        download(
            &app,
            &alice,
            &format!("/api/v1/client/product-downloads/{file_id}")
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(
            &app,
            "GET",
            &format!("/api/v1/client/services/{sid}/downloads"),
            None,
            &alice.h()
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );

    // Customer cannot delete; admin can.
    assert_eq!(
        call(
            &app,
            "DELETE",
            &format!("/api/v1/admin/catalog/products/{pid}/downloads/{file_id}"),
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
            &format!("/api/v1/admin/catalog/products/{pid}/downloads/{file_id}"),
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
        &format!("/api/v1/admin/catalog/products/{pid}/downloads"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(left.body["items"].as_array().unwrap().len(), 1);
}
