//! Invoice payment confirmation: WHMCS-parity merge fields + admin resend.
use crate::common;
use axum::http::StatusCode;
use common::*;
use serde_json::json;

async fn wait_payment_mails(
    st: &pelty_api::AppState,
    to: &str,
    invoice_number: &str,
    min: usize,
) -> Vec<pelty_notifications::Email> {
    for _ in 0..100 {
        let m = mails_to(st, to).await;
        let n = m
            .iter()
            .filter(|x| {
                x.subject.contains("Payment received") && x.subject.contains(invoice_number)
            })
            .count();
        if n >= min {
            return m;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    mails_to(st, to).await
}

#[tokio::test]
async fn payment_confirmation_merge_fields_and_admin_resend() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let alice = sess(&app, &st, "customer").await;
    let (pid, oid, ch) = seed_product(&app, &admin).await;
    let item = json!({"product_id": pid, "cycle": "monthly", "config": {oid.clone(): ch[0]}});

    assert_eq!(
        call(
            &app,
            "PUT",
            "/api/v1/admin/email-templates/invoice_payment_confirmation/enabled",
            Some(json!({"enabled": true})),
            &admin.h()
        )
        .await
        .status,
        StatusCode::OK
    );

    let o = call(
        &app,
        "POST",
        "/api/v1/client/orders",
        Some(json!({"currency": "EUR", "items": [item]})),
        &alice.h(),
    )
    .await;
    assert_eq!(o.status, StatusCode::OK, "{:?}", o.body);
    let iid = o.body["invoice"]["id"].as_str().unwrap().to_string();
    let total = o.body["invoice"]["total"].as_str().unwrap().to_string();

    let pay = call(
        &app,
        "POST",
        &format!("/api/v1/admin/invoices/{iid}/payments"),
        Some(json!({
            "amount": total,
            "idempotency_key": "pay-confirm-1",
            "reference": "bank-ref-ABC123",
            "gateway": "banktransfer"
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(pay.status, StatusCode::OK, "{:?}", pay.body);
    assert_eq!(pay.body["invoice"]["status"], "paid");
    let number = pay.body["invoice"]["number"]
        .as_str()
        .unwrap_or("")
        .to_string();
    assert!(!number.is_empty(), "invoice number missing: {:?}", pay.body);

    let mails = wait_payment_mails(&st, &alice.email, &number, 1).await;
    let confirm = mails
        .iter()
        .find(|m| m.subject.contains("Payment received") && m.subject.contains(&number))
        .unwrap_or_else(|| panic!("payment confirmation missing in {mails:?}"));
    assert!(
        confirm.text.contains("banktransfer"),
        "payment_method missing: {}",
        confirm.text
    );
    assert!(
        confirm.text.contains("bank-ref-ABC123"),
        "transaction_id missing: {}",
        confirm.text
    );
    assert!(
        confirm.text.contains("Balance:") && confirm.text.contains("0.00"),
        "amount_due missing: {}",
        confirm.text
    );
    assert!(
        confirm.text.contains("Method:") && confirm.text.contains("Reference:"),
        "receipt labels missing: {}",
        confirm.text
    );

    // Catalog exposes the new merge fields.
    let cat = call(
        &app,
        "GET",
        "/api/v1/admin/email-templates",
        None,
        &admin.h(),
    )
    .await;
    let row = cat.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["name"] == "invoice_payment_confirmation")
        .unwrap();
    assert_eq!(row["category"], "invoice");
    let vars = row["vars"].as_array().unwrap();
    for v in [
        "amount_paid",
        "payment_method",
        "transaction_id",
        "date_paid",
        "invoice_date",
        "amount_due",
    ] {
        assert!(vars.iter().any(|x| x == v), "catalog missing {v}: {vars:?}");
    }
    assert!(
        row["locales"]
            .as_array()
            .unwrap()
            .iter()
            .any(|l| l["locale"] == "en"
                && l["body"].as_str().unwrap().contains("{{payment_method}}")),
        "default body missing payment_method: {:?}",
        row["locales"]
    );

    // Admin resend.
    let resent = call(
        &app,
        "POST",
        &format!("/api/v1/admin/invoices/{iid}/resend-payment-confirmation"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(resent.status, StatusCode::ACCEPTED, "{:?}", resent.body);
    assert_eq!(resent.body["template"], "invoice_payment_confirmation");
    let mails = wait_payment_mails(&st, &alice.email, &number, 2).await;
    assert!(
        mails
            .iter()
            .filter(|m| {
                m.subject.contains("Payment received")
                    && m.text.contains("banktransfer")
                    && m.text.contains("bank-ref-ABC123")
            })
            .count()
            >= 2,
        "resend did not queue another confirmation: {mails:?}"
    );
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_logs WHERE action = 'invoice.payment_confirmation_resent' AND target = $1",
    )
    .bind(&iid)
    .fetch_one(&st.pool)
    .await
    .unwrap();
    assert!(n >= 1, "audit missing");

    // Unpaid invoice cannot resend.
    let o2 = call(
        &app,
        "POST",
        "/api/v1/client/orders",
        Some(json!({
            "currency": "EUR",
            "items": [json!({"product_id": pid, "cycle": "monthly", "config": {oid.clone(): ch[0]}})]
        })),
        &alice.h(),
    )
    .await;
    let unpaid = o2.body["invoice"]["id"].as_str().unwrap();
    let r = call(
        &app,
        "POST",
        &format!("/api/v1/admin/invoices/{unpaid}/resend-payment-confirmation"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{:?}", r.body);
    assert_eq!(r.body["error"]["code"], "error.invoice_not_paid");

    // Disabled template rejects resend.
    assert_eq!(
        call(
            &app,
            "PUT",
            "/api/v1/admin/email-templates/invoice_payment_confirmation/enabled",
            Some(json!({"enabled": false})),
            &admin.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    let r = call(
        &app,
        "POST",
        &format!("/api/v1/admin/invoices/{iid}/resend-payment-confirmation"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{:?}", r.body);
    assert_eq!(r.body["error"]["code"], "error.email_template_disabled");

    // Clients cannot resend.
    assert_eq!(
        call(
            &app,
            "POST",
            &format!("/api/v1/admin/invoices/{iid}/resend-payment-confirmation"),
            None,
            &alice.h()
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );

    call(
        &app,
        "PUT",
        "/api/v1/admin/email-templates/invoice_payment_confirmation/enabled",
        Some(json!({"enabled": true})),
        &admin.h(),
    )
    .await;
}
