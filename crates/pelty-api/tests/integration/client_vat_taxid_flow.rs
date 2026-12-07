//! Client VAT / Tax ID polish: customers and staff can set both; invoice
//! snapshots and PDFs keep them when present.
use crate::common;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use common::*;
use http_body_util::BodyExt;
use serde_json::json;
use tower::ServiceExt;

async fn get_raw(
    app: &axum::Router,
    uri: &str,
    h: &[(&str, &str)],
) -> (StatusCode, String, Vec<u8>) {
    let mut b = Request::builder().uri(uri);
    for (k, v) in h {
        b = b.header(*k, *v);
    }
    let res = app
        .clone()
        .oneshot(b.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let ct = res
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_string();
    (
        res.status(),
        ct,
        res.into_body().collect().await.unwrap().to_bytes().to_vec(),
    )
}

fn pdf_text(pdf: &[u8]) -> String {
    let path = std::env::temp_dir().join(format!("pelty-{}.pdf", uuid::Uuid::new_v4()));
    std::fs::write(&path, pdf).unwrap();
    let out = std::process::Command::new("pdftotext")
        .arg(&path)
        .arg("-")
        .output()
        .expect("pdftotext (poppler-utils) must be installed");
    let _ = std::fs::remove_file(&path);
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap()
}

#[tokio::test]
async fn client_and_admin_set_tax_ids_on_snapshot_and_pdf() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let client = sess(&app, &st, "customer").await;

    // Invalid VAT format is rejected; tax_id stays free-form (trimmed).
    let bad = call(
        &app,
        "PUT",
        "/api/v1/client/profile",
        Some(json!({"country": "DE", "vat_number": "DE12", "tax_id": "  US-99  "})),
        &client.h(),
    )
    .await;
    assert_eq!(
        bad.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{:?}",
        bad.body
    );

    let r = call(
        &app,
        "PUT",
        "/api/v1/client/profile",
        Some(json!({
            "country": "DE",
            "first_name": "Ada",
            "organization": "Ada GmbH",
            "tax_id": "  HRB 12345\u{0007} ",
            "vat_number": "de 123.456-789",
        })),
        &client.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["tax_id"], "HRB 12345");
    assert_eq!(r.body["vat_number"], "DE123456789");
    let cid = r.body["id"].as_str().unwrap().to_string();

    // Workspace projection exposes both for staff.
    let ws = call(
        &app,
        "GET",
        &format!("/api/v1/admin/customers/{cid}/workspace"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(ws.status, StatusCode::OK, "{:?}", ws.body);
    assert_eq!(ws.body["customer"]["tax_id"], "HRB 12345");
    assert_eq!(ws.body["customer"]["vat_number"], "DE123456789");

    // Staff can overwrite tax IDs (WHMCS-style client Tax ID edit).
    let patch = call(
        &app,
        "PATCH",
        &format!("/api/v1/admin/customers/{cid}"),
        Some(json!({
            "tax_id": "DE-TAX-42",
            "vat_number": "DE136695976",
            "country": "DE",
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(patch.status, StatusCode::OK, "{:?}", patch.body);
    assert_eq!(patch.body["tax_id"], "DE-TAX-42");
    assert_eq!(patch.body["vat_number"], "DE136695976");

    let inv = call(
        &app,
        "POST",
        "/api/v1/admin/invoices",
        Some(json!({
            "customer_id": cid,
            "currency": "EUR",
            "finalize": true,
            "items": [{"description": "Hosting", "quantity": "1", "unit_price": "10.00", "tax_rate": "0"}]
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(inv.status, StatusCode::OK, "{:?}", inv.body);
    let snap = &inv.body["invoice"]["customer_snapshot"];
    assert_eq!(snap["tax_id"], "DE-TAX-42");
    assert_eq!(snap["vat_number"], "DE136695976");
    let iid = inv.body["invoice"]["id"].as_str().unwrap();

    let (s, ct, pdf) = get_raw(
        &app,
        &format!("/api/v1/client/invoices/{iid}/pdf"),
        &client.h(),
    )
    .await;
    assert_eq!((s, ct.as_str()), (StatusCode::OK, "application/pdf"));
    let text = pdf_text(&pdf);
    assert!(text.contains("DE136695976"), "missing VAT in {text}");
    assert!(text.contains("DE-TAX-42"), "missing tax id in {text}");
}
