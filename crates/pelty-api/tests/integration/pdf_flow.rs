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

/// Extract text with poppler's pdftotext (exercises the ToUnicode map the way
/// real viewers do). Required: tests fail loudly rather than silently skip.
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
async fn invoice_pdf_branding_and_ownership() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let alice = sess(&app, &st, "customer").await;
    let bob = sess(&app, &st, "customer").await;
    let r = call(
        &app,
        "PUT",
        "/api/v1/client/profile",
        Some(json!({"country": "DE", "first_name": "Alice", "city": "Berlin"})),
        &alice.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let aid = r.body["id"].as_str().unwrap().to_string();

    // Branding: staff only, validated.
    let br = "/api/v1/admin/settings/invoice-branding";
    assert_eq!(
        call(&app, "GET", br, None, &alice.h()).await.status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(call(&app, "PUT", br, Some(json!({"company_name": "X", "address": "", "tax_id": "", "footer": "", "accent": "red"})), &admin.h()).await.status, StatusCode::UNPROCESSABLE_ENTITY);
    let r = call(&app, "PUT", br, Some(json!({"company_name": "Pelty Test SRL", "address": "Str. Ștefan cel Mare 1\nBucurești", "tax_id": "RO123", "footer": "Thank you!", "accent": "#1E40AF"})), &admin.h()).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["accent"], "#1e40af");

    let r = call(&app, "POST", "/api/v1/admin/invoices", Some(json!({"customer_id": aid, "currency": "EUR", "finalize": true,
        "items": [{"description": "Hosting plan", "quantity": "2", "unit_price": "12.50", "tax_rate": "19"}]})), &admin.h()).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let id = r.body["invoice"]["id"].as_str().unwrap().to_string();
    let number = r.body["invoice"]["number"].as_str().unwrap().to_string();
    let item_id = r.body["items"][0]["id"].as_str().unwrap().to_string();
    assert_eq!(
        call(
            &app,
            "PATCH",
            &format!("/api/v1/admin/invoices/{id}/items/{item_id}"),
            Some(json!({"description": "Hosting plan", "notes": "Includes daily backup"})),
            &admin.h()
        )
        .await
        .status,
        StatusCode::OK
    );

    let url = format!("/api/v1/client/invoices/{id}/pdf");
    let (s, ct, pdf) = get_raw(&app, &url, &alice.h()).await;
    assert_eq!((s, ct.as_str()), (StatusCode::OK, "application/pdf"));
    assert!(
        pdf.starts_with(b"%PDF-") && pdf.ends_with(b"%%EOF\n")
            || pdf.windows(5).any(|w| w == b"%%EOF")
    );
    let raw = String::from_utf8_lossy(&pdf);
    assert!(raw.contains("/FontFile2") && raw.contains("/ToUnicode"));
    let text = pdf_text(&pdf);
    let r = call(&app, "GET", "/api/v1/client/profile", None, &alice.h()).await;
    let email = r.body["email"].as_str().unwrap_or_default();
    for needle in [
        "Pelty Test SRL",
        "Ștefan cel Mare",
        "București",
        "Hosting plan",
        "Includes daily backup",
        "Alice",
        &number,
        "Thank you!",
        "Balance due",
        "29.75 EUR",
        email,
    ] {
        assert!(text.contains(needle), "missing {needle} in {text}");
    }
    assert_eq!(get_raw(&app, &url, &bob.h()).await.0, StatusCode::NOT_FOUND);
    assert_eq!(get_raw(&app, &url, &[]).await.0, StatusCode::UNAUTHORIZED);
    let (s, _, admin_pdf) = get_raw(
        &app,
        &format!("/api/v1/admin/invoices/{id}/pdf"),
        &admin.h(),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert!(admin_pdf.starts_with(b"%PDF-"));
    assert_eq!(
        get_raw(
            &app,
            &format!("/api/v1/admin/invoices/{id}/pdf"),
            &alice.h()
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    std::fs::write("/tmp/wtax-invoice.pdf", &pdf).ok();

    // Quote PDF shares invoice-branding settings with the invoice path above.
    // Keep both scenarios in one test so parallel workers cannot clobber the
    // shared DB row between PUT branding and PDF download.
    let r = call(
        &app,
        "PUT",
        br,
        Some(json!({
            "company_name": "Pelty Quote SRL",
            "address": "Str. Quote 9\nCluj",
            "tax_id": "RO4242",
            "footer": "Quote footer bank",
            "accent": "#0F766E"
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);

    let q = call(
        &app,
        "POST",
        "/api/v1/admin/quotes",
        Some(json!({
            "customer_id": aid,
            "currency": "EUR",
            "subject": "Dedicated setup",
            "notes": "Includes rack mount",
            "valid_until": "2099-06-01",
            "items": [
                {"description": "Server blade", "quantity": "2", "unit_price": "49.50", "tax_rate": "19"},
                {"description": "Setup fee", "quantity": "1", "unit_price": "25"}
            ]
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(q.status, StatusCode::OK, "{:?}", q.body);
    let qid = q.body["id"].as_str().unwrap().to_string();
    let qnumber = q.body["number"].as_str().unwrap().to_string();
    assert_eq!(
        call(
            &app,
            "POST",
            &format!("/api/v1/admin/quotes/{qid}/send"),
            None,
            &admin.h()
        )
        .await
        .status,
        StatusCode::OK
    );

    let qurl = format!("/api/v1/client/quotes/{qid}/pdf");
    let (s, ct, qpdf) = get_raw(&app, &qurl, &alice.h()).await;
    assert_eq!((s, ct.as_str()), (StatusCode::OK, "application/pdf"));
    assert!(qpdf.starts_with(b"%PDF-"));
    let qraw = String::from_utf8_lossy(&qpdf);
    assert!(
        qraw.contains("/Subtype /Link") && qraw.contains("/S /URI"),
        "accept link annotation missing"
    );
    assert!(
        qraw.contains(&qid) || qraw.contains(&format!("/quotes/{qid}")),
        "quote id missing from URI"
    );
    let qtext = pdf_text(&qpdf);
    for needle in [
        "Pelty Quote SRL",
        "Str. Quote 9",
        "Cluj",
        "RO4242",
        "Dedicated setup",
        "Server blade",
        "Setup fee",
        "Includes rack mount",
        "Quote footer bank",
        &qnumber,
        "Accept quote",
    ] {
        assert!(qtext.contains(needle), "missing {needle} in {qtext}");
    }
    assert!(
        qtext.contains(&format!("/quotes/{qid}")) || qraw.contains(&format!("/quotes/{qid}")),
        "accept URL missing from PDF"
    );
    assert_eq!(
        get_raw(&app, &qurl, &bob.h()).await.0,
        StatusCode::NOT_FOUND
    );
    let (s, _, admin_qpdf) =
        get_raw(&app, &format!("/api/v1/admin/quotes/{qid}/pdf"), &admin.h()).await;
    assert_eq!(s, StatusCode::OK);
    assert!(admin_qpdf.starts_with(b"%PDF-"));
}
/// Diagonal watermarks often come out of pdftotext as one letter per line, and
/// sometimes in reverse reading order. Collapse whitespace and accept either.
fn pdf_has_stamp(text: &str, stamp: &str) -> bool {
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let rev: String = stamp.chars().rev().collect();
    compact.contains(stamp) || compact.contains(&rev)
    assert_eq!(call(&app, "PUT", br, Some(json!({"company_name": "X", "address": "", "tax_id": "", "footer": "", "accent": "red", "watermark": "", "status_watermarks": true})), &admin.h()).await.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(call(&app, "PUT", br, Some(json!({"company_name": "X", "address": "", "tax_id": "", "footer": "", "accent": "#111827", "watermark": "x".repeat(41), "status_watermarks": true})), &admin.h()).await.status, StatusCode::UNPROCESSABLE_ENTITY);
    let r = call(&app, "PUT", br, Some(json!({"company_name": "Pelty Test SRL", "address": "Str. Ștefan cel Mare 1\nBucurești", "tax_id": "RO123", "footer": "Thank you!", "accent": "#1E40AF", "watermark": "COPY", "status_watermarks": true})), &admin.h()).await;
    assert_eq!(r.body["watermark"], "COPY");
    assert_eq!(r.body["status_watermarks"], true);
    let total = r.body["invoice"]["total"].as_str().unwrap().to_string();
        pdf_has_stamp(&text, "COPY"),
        "missing COPY watermark in {text}"
    // Status overlay: clear custom stamp, pay the invoice, expect PAID watermark.
            "company_name": "Pelty Test SRL",
            "address": "Str. Ștefan cel Mare 1\nBucurești",
            "tax_id": "RO123",
            "footer": "Thank you!",
            "accent": "#1E40AF",
            "watermark": "",
            "status_watermarks": true
    assert_eq!(r.body["watermark"], "");
    let unpaid = pdf_text(&get_raw(&app, &url, &alice.h()).await.2);
        !pdf_has_stamp(&unpaid, "PAID"),
        "unpaid invoice must not stamp PAID: {unpaid}"
    let pay = call(
        &format!("/api/v1/admin/invoices/{id}/payments"),
            "amount": total,
            "idempotency_key": uuid::Uuid::new_v4().to_string(),
            "reference": format!("wm-paid-{id}"),
            "gateway": "manual"
    assert_eq!(pay.status, StatusCode::OK, "{:?}", pay.body);
    let (s, _, paid_pdf) = get_raw(&app, &url, &alice.h()).await;
    let paid_text = pdf_text(&paid_pdf);
        pdf_has_stamp(&paid_text, "PAID"),
        "paid invoice PDF missing PAID watermark: {paid_text}"
        String::from_utf8_lossy(&paid_pdf).contains("/ExtGState"),
        "paid watermark should use ExtGState alpha"
