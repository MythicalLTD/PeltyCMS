use crate::common;
use axum::http::StatusCode;
use common::*;
use pelty_database::invoices;
use rust_decimal::Decimal;
use serde_json::json;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

// One test: it drives the global daily automation with a synthetic "today".
#[tokio::test]
async fn overdue_reminders_late_fee_suspend_and_unsuspend() {
    let (app, st) = app().await;
    let pool = &st.pool;
    let admin = sess(&app, &st, "admin").await;
    let alice = sess(&app, &st, "customer").await;
    let r = call(
        &app,
        "PUT",
        "/api/v1/client/profile",
        Some(json!({"country": "DE", "first_name": "Alice"})),
        &alice.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);

    // Settings: staff only, validated.
    assert_eq!(
        call(
            &app,
            "GET",
            "/api/v1/admin/settings/overdue",
            None,
            &alice.h()
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );
    let bad = call(
        &app,
        "PUT",
        "/api/v1/admin/settings/overdue",
        Some(json!({"enabled": true, "late_fee_percent": "150"})),
        &admin.h(),
    )
    .await;
    assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY);
    let r = call(&app, "PUT", "/api/v1/admin/settings/overdue", Some(json!({
        "enabled": true, "reminder_days": [7, 1], "late_fee_days": 3, "late_fee_fixed": "5.00", "late_fee_percent": "10",
        "late_fee_minimum": "0", "suspend_days": 10
    })), &admin.h()).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["reminder_days"], json!([1, 7]));
    assert_eq!(r.body["late_fee_minimum"], "0");
    let bad_min = call(
        &app,
        "PUT",
        "/api/v1/admin/settings/overdue",
        Some(json!({"enabled": true, "late_fee_minimum": "-1"})),
        &admin.h(),
    )
    .await;
    assert_eq!(bad_min.status, StatusCode::UNPROCESSABLE_ENTITY);

    // An order: unpaid invoice linked to an (activated) service.
    let (pid, oid, ch) = seed_product(&app, &admin).await;
    let r = call(&app, "POST", "/api/v1/client/orders", Some(json!({"currency": "EUR", "items": [{"product_id": pid, "cycle": "monthly", "config": {oid: ch[0]}}]})), &alice.h()).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let oid_order = r.body["order"]["id"].as_str().unwrap().to_string();
    let order_inv: Uuid = r.body["invoice"]["id"].as_str().unwrap().parse().unwrap();
    let ot = r.body["invoice"]["total"].as_str().unwrap().to_string();
    let p = call(
        &app,
        "POST",
        &format!("/api/v1/admin/invoices/{order_inv}/payments"),
        Some(json!({"amount": ot, "idempotency_key": format!("od-{order_inv}")})),
        &admin.h(),
    )
    .await;
    assert_eq!(p.status, StatusCode::OK, "{:?}", p.body);
    let a = call(
        &app,
        "POST",
        &format!("/api/v1/admin/orders/{}/approve", oid_order),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(a.status, StatusCode::OK, "{:?}", a.body);
    let (sid, cid, st0): (Uuid, Uuid, String) = sqlx::query_as("SELECT s.id, s.customer_id, s.status FROM services s JOIN order_items oi ON oi.id = s.order_item_id JOIN orders o ON o.id = oi.order_id WHERE o.invoice_id = $1")
        .bind(order_inv).fetch_one(pool).await.unwrap();
    if st0 != "active" {
        let a = call(
            &app,
            "POST",
            &format!("/api/v1/admin/services/{sid}/action"),
            Some(json!({"action": "activate"})),
            &admin.h(),
        )
        .await;
        assert_eq!(a.status, StatusCode::OK, "{:?}", a.body);
    }
    // A renewal invoice for the service, left unpaid.
    let mut tx = pool.begin().await.unwrap();
    let inv = invoices::create_draft(&mut tx, cid, "EUR", None)
        .await
        .unwrap();
    let line = invoices::NewItem {
        description: "VPS S renewal".into(),
        quantity: Decimal::ONE,
        unit_price: "12.34".parse().unwrap(),
        tax_rate: Decimal::ZERO,
        service_id: Some(sid),
        period: None,
        auto_tax: false,
    };
    invoices::add_items(&mut tx, inv, "EUR", &[line])
        .await
        .unwrap();
    let total = invoices::finalize(&mut tx, inv, 7).await.unwrap().total;
    tx.commit().await.unwrap();
    let due: time::Date = sqlx::query_scalar("SELECT due_at::date FROM invoices WHERE id = $1")
        .bind(inv)
        .fetch_one(pool)
        .await
        .unwrap();
    let run = |d: i64| pelty_database::overdue::run_overdue(pool, due + Duration::days(d));
    let status = || async {
        sqlx::query_as::<_, (String, String)>(
            "SELECT status, suspend_reason FROM services WHERE id = $1",
        )
        .bind(sid)
        .fetch_one(pool)
        .await
        .unwrap()
    };

    // Not overdue on the due date itself.
    let r = run(0).await.unwrap();
    assert!(!r.reminders.iter().any(|m| m.invoice_id == inv));

    // Day 1: one reminder, exactly once.
    let r = run(1).await.unwrap();
    let m: Vec<_> = r.reminders.iter().filter(|m| m.invoice_id == inv).collect();
    assert_eq!((m.len(), m[0].days_overdue, m[0].balance), (1, 1, total));
    assert!(!run(1)
        .await
        .unwrap()
        .reminders
        .iter()
        .any(|m| m.invoice_id == inv));
    assert!(!run(2)
        .await
        .unwrap()
        .reminders
        .iter()
        .any(|m| m.invoice_id == inv));

    // Day 3: a late-fee debit note of 5.00 + 10%, charged once (WHMCS parity).
    let r = run(3).await.unwrap();
    let f: Vec<_> = r.late_fees.iter().filter(|f| f.invoice_id == inv).collect();
    assert_eq!(f.len(), 1);
    let expect = pelty_billing::math::round(Decimal::from(5) + total / Decimal::from(10), 2);
    assert_eq!(f[0].amount, expect);
    let fee = f[0].fee_invoice_id;
    let (ft, fs, fk, credit_for): (Decimal, String, String, Option<Uuid>) =
        sqlx::query_as("SELECT total, status, kind, credit_for FROM invoices WHERE id = $1")
            .bind(fee)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(
        (ft, fs.as_str(), fk.as_str(), credit_for),
        (expect, "unpaid", "debit_note", Some(inv))
    );
    let orig: Decimal = sqlx::query_scalar("SELECT total FROM invoices WHERE id = $1")
        .bind(inv)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(orig, total, "original invoice untouched");
    assert!(!run(4)
        .await
        .unwrap()
        .late_fees
        .iter()
        .any(|f| f.invoice_id == inv));
    assert_eq!(status().await.0, "active");

    // Client invoice detail exposes the late-fee debit note linkage.
    let detail = call(
        &app,
        "GET",
        &format!("/api/v1/client/invoices/{inv}"),
        None,
        &alice.h(),
    )
    .await;
    assert_eq!(detail.status, StatusCode::OK, "{:?}", detail.body);
    assert_eq!(detail.body["late_fee"]["id"], fee.to_string());
    assert_eq!(detail.body["late_fee"]["kind"], "debit_note");
    let fee_detail = call(
        &app,
        "GET",
        &format!("/api/v1/client/invoices/{fee}"),
        None,
        &alice.h(),
    )
    .await;
    assert_eq!(fee_detail.status, StatusCode::OK, "{:?}", fee_detail.body);
    assert_eq!(fee_detail.body["late_fee_for"]["id"], inv.to_string());
    assert_eq!(fee_detail.body["related"]["id"], inv.to_string());

    // Day 10 (via the job + side effects): 7-day reminder and suspension.
    let res = pelty_api::overdue::run(&st, due + Duration::days(10))
        .await
        .unwrap();
    assert!(res["suspended"].as_u64().unwrap() >= 1);
    assert_eq!(status().await, ("suspended".into(), "overdue".into()));
    // Suspend mail is event-driven (`emit` is async); poll briefly.
    let mut mails = Vec::new();
    for _ in 0..100 {
        mails = mails_to(&st, &alice.email).await;
        if mails
            .iter()
            .any(|m| m.subject.to_lowercase().contains("suspend"))
        {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let reminders = mails
        .iter()
        .filter(|m| m.subject.contains("overdue"))
        .count();
    assert_eq!(reminders, 1, "only the job run mails (the day-7 reminder)");
    assert!(
        mails
            .iter()
            .any(|m| m.subject.to_lowercase().contains("suspend")),
        "{:?}",
        mails.iter().map(|m| &m.subject).collect::<Vec<_>>()
    );
    assert!(
        mails
            .iter()
            .any(|m| m.text.contains("unpaid overdue invoice")),
        "overdue reason should be localized in the body: {:?}",
        mails.iter().map(|m| &m.text).collect::<Vec<_>>()
    );
    // The fee invoice itself is never reminded/fined/suspended for.
    let again = pelty_database::overdue::run_overdue(pool, due + Duration::days(40))
        .await
        .unwrap();
    assert!(!again
        .reminders
        .iter()
        .any(|m| m.invoice_id == fee || m.invoice_id == inv));
    assert!(!again.late_fees.iter().any(|f| f.invoice_id == fee));
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM overdue_actions WHERE invoice_id = $1")
        .bind(inv)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(n, 4, "reminder:1, reminder:7, late_fee, suspend");

    // Paying the overdue invoice reactivates the service.
    let p = call(
        &app,
        "POST",
        &format!("/api/v1/admin/invoices/{inv}/payments"),
        Some(json!({"amount": total.to_string(), "idempotency_key": format!("od-{inv}")})),
        &admin.h(),
    )
    .await;
    assert_eq!(p.status, StatusCode::OK, "{:?}", p.body);
    assert_eq!(status().await, ("active".into(), "".into()));

    // Manual suspension stays even if an invoice is paid.
    let a = call(
        &app,
        "POST",
        &format!("/api/v1/admin/services/{sid}/action"),
        Some(json!({"action": "suspend", "reason": "abuse"})),
        &admin.h(),
    )
    .await;
    assert_eq!(a.status, StatusCode::OK);
    let p = call(
        &app,
        "POST",
        &format!("/api/v1/admin/invoices/{fee}/payments"),
        Some(json!({"amount": expect.to_string(), "idempotency_key": format!("od-{fee}")})),
        &admin.h(),
    )
    .await;
    assert_eq!(p.status, StatusCode::OK, "{:?}", p.body);
    assert_eq!(status().await.0, "suspended");

    // Disabled: nothing happens.
    let r = call(
        &app,
        "PUT",
        "/api/v1/admin/settings/overdue",
        Some(json!({"enabled": false})),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK);
    let r = pelty_database::overdue::run_overdue(
        pool,
        OffsetDateTime::now_utc().date() + Duration::days(400),
    )
    .await
    .unwrap();
    assert!(r.reminders.is_empty() && r.late_fees.is_empty() && r.suspended.is_empty());

    // Daily job is keyed per date.
    assert!(
        pelty_api::overdue::schedule(&st).await.unwrap().is_none()
            || pelty_api::overdue::schedule(&st).await.unwrap().is_none()
    );
}
        "enabled": true, "reminder_days": [7, 1], "late_fee_days": 3, "late_fee_fixed": "5.00", "late_fee_percent": "10", "suspend_days": 10
    assert_eq!(r.body["first_overdue_days"], 1);
    assert_eq!(r.body["second_overdue_days"], 7);
    assert_eq!(r.body["third_overdue_days"], 0);
    // Day 1: first overdue notice, exactly once.
        (
            m.len(),
            m[0].days_overdue,
            m[0].balance,
            m[0].notice,
            m[0].threshold_days
        ),
        (1, 1, total, 1, 1)
    // Day 3: a separate late-fee invoice of 5.00 + 10%, charged once.
    let (ft, fs, fk): (Decimal, String, String) =
        sqlx::query_as("SELECT total, status, kind FROM invoices WHERE id = $1")
        (ft, fs.as_str(), fk.as_str()),
        (expect, "unpaid", "invoice")
    // Day 10 (via the job + side effects): second overdue notice and suspension.
    let mails = mails_to(&st, &alice.email).await;
        reminders, 1,
        "only the job run mails (the day-7 second notice)"
        mails.iter().any(|m| m.subject.contains("Second notice")),
        "second overdue template: {:?}",
use tokio::sync::Mutex;
/// Shared overdue settings key — serialize tests that mutate it.
static OVERDUE_SETTINGS: Mutex<()> = Mutex::const_new(());
    let _guard = OVERDUE_SETTINGS.lock().await;
        "late_fee_minimum": "0", "late_fee_interval_days": 0, "suspend_days": 10
    assert_eq!(r.body["late_fee_interval_days"], 0);
    let bad_interval = call(
        Some(json!({"enabled": true, "late_fee_interval_days": 800})),
    assert_eq!(bad_interval.status, StatusCode::UNPROCESSABLE_ENTITY);
    // Re-apply settings: parallel suites may reset the shared overdue key.
    let set = call(&app, "PUT", "/api/v1/admin/settings/overdue", Some(json!({
        "late_fee_minimum": "0", "late_fee_interval_days": 0, "suspend_days": 10
    assert_eq!(set.status, StatusCode::OK, "{:?}", set.body);
async fn recurring_percentage_interest_on_interval() {
    let _guard = OVERDUE_SETTINGS.lock().await;
            "PUT",
            "/api/v1/client/profile",
            Some(json!({"country": "DE", "first_name": "Alice"})),
            &alice.h(),
        StatusCode::OK
        Some(json!({
            "enabled": true,
            "reminder_days": [1],
            "late_fee_days": 5,
            "late_fee_fixed": "5.00",
            "late_fee_percent": "10",
            "late_fee_minimum": "0",
            "late_fee_interval_days": 30,
            "suspend_days": 0
        })),
    assert_eq!(r.body["late_fee_interval_days"], 30);
    let cid: Uuid = sqlx::query_scalar(
        "SELECT c.id FROM customers c JOIN users u ON u.id = c.owner_user_id WHERE u.email = $1",
    .bind(&alice.email)
    .fetch_one(pool)
        description: "Hosting".into(),
        unit_price: "100.00".parse().unwrap(),
        service_id: None,
    // Day 5: first fee = fixed + percent.
    let r = run(5).await.unwrap();
    let first: Vec<_> = r.late_fees.iter().filter(|f| f.invoice_id == inv).collect();
    assert_eq!(first.len(), 1);
    let first_amt = pelty_billing::math::round(Decimal::from(5) + total / Decimal::from(10), 2);
    assert_eq!(first[0].amount, first_amt);
    assert!(!first[0].interest);
    assert_eq!(first[0].days_overdue, 5);
    let fee1 = first[0].fee_invoice_id;
    // Day 34: still only the first fee scheduled (next at day 35).
    assert!(!run(34)
    // Day 35: recurring interest = percent only on open balance.
    let r = run(35).await.unwrap();
    let second: Vec<_> = r.late_fees.iter().filter(|f| f.invoice_id == inv).collect();
    assert_eq!(second.len(), 1);
    let interest = pelty_billing::math::round(total / Decimal::from(10), 2);
    assert_eq!(second[0].amount, interest);
    assert!(second[0].interest);
    assert_eq!(second[0].days_overdue, 35);
    let fee2 = second[0].fee_invoice_id;
    assert_ne!(fee1, fee2);
    let (kind, credit_for, reason): (String, Option<Uuid>, Option<String>) =
        sqlx::query_as("SELECT kind, credit_for, note_reason FROM invoices WHERE id = $1")
            .bind(fee2)
    assert_eq!(kind, "debit_note");
    assert_eq!(credit_for, Some(inv));
        reason
            .as_deref()
            .unwrap_or("")
            .contains("Late fee interest"),
        "{reason:?}"
    let actions: Vec<String> = sqlx::query_scalar(
        "SELECT action FROM overdue_actions WHERE invoice_id = $1 AND (action = 'late_fee' OR action LIKE 'late_fee:%') ORDER BY action",
    .bind(inv)
    .fetch_all(pool)
        actions,
        vec!["late_fee".to_string(), "late_fee:35".to_string()]
    // Idempotent on the same day.
    assert!(!run(35)
    // Catch-up: a later run charges the next interval without redoing prior ones.
    let r = run(65).await.unwrap();
    let third: Vec<_> = r.late_fees.iter().filter(|f| f.invoice_id == inv).collect();
    assert_eq!(third.len(), 1);
    assert_eq!(third[0].amount, interest);
    let off = call(
    assert_eq!(off.status, StatusCode::OK, "{:?}", off.body);
async fn overdue_reminder_preview_and_client_opt_out() {
            "reminder_days": [1, 7],
            "late_fee_days": 0,
            "late_fee_fixed": "0",
            "late_fee_percent": "0",
    invoices::add_items(
        &mut tx,
        inv,
        "EUR",
        &[invoices::NewItem {
            description: "Preview renewal".into(),
            quantity: Decimal::ONE,
            unit_price: "20.00".parse().unwrap(),
            tax_rate: Decimal::ZERO,
            service_id: None,
            period: None,
            auto_tax: false,
        }],
    invoices::finalize(&mut tx, inv, 7).await.unwrap();
    // Backdate so day-1 notice is due "today" for the HTTP preview (uses wall clock).
    let today = OffsetDateTime::now_utc().date();
    let backdated = today - Duration::days(1);
    sqlx::query("UPDATE invoices SET due_at = $2::date WHERE id = $1")
        .bind(backdated)
        .execute(pool)
    let _ = due;
    let forbidden = call(
        "/api/v1/admin/overdue/reminder-preview?days=7",
    assert_eq!(forbidden.status, StatusCode::FORBIDDEN);
    let preview = call(
        "/api/v1/admin/overdue/reminder-preview?days=14",
    assert_eq!(preview.status, StatusCode::OK, "{:?}", preview.body);
    assert_eq!(preview.body["enabled"], true);
    let items = preview.body["items"].as_array().unwrap();
        items.iter().any(|i| i["invoice_id"] == inv.to_string()
            && i["threshold_days"] == 1
            && i["skipped_opt_out"] == false),
        "{items:?}"
    let patch = call(
        "PATCH",
        &format!("/api/v1/admin/customers/{cid}"),
        Some(json!({"overdue_reminders_opt_out": true})),
    assert_eq!(patch.status, StatusCode::OK, "{:?}", patch.body);
    assert_eq!(patch.body["overdue_reminders_opt_out"], true);
    let preview2 = call(
        "/api/v1/admin/overdue/reminder-preview?days=14",
    assert_eq!(preview2.status, StatusCode::OK, "{:?}", preview2.body);
        preview2.body["items"]
            .as_array()
            .unwrap()
            .any(|i| { i["invoice_id"] == inv.to_string() && i["skipped_opt_out"] == true }),
        preview2.body["items"]
    let ran = pelty_database::overdue::run_overdue(pool, today)
        !ran.reminders.iter().any(|m| m.invoice_id == inv),
        "opted-out client must not be reminded"
    let marks: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM overdue_actions WHERE invoice_id = $1 AND action LIKE 'reminder:%'",
        marks, 0,
        "opt-out skips reminder marks so re-enable can catch up"
    let reenable = call(
        "PATCH",
        &format!("/api/v1/admin/customers/{cid}"),
        Some(json!({"overdue_reminders_opt_out": false})),
    assert_eq!(reenable.status, StatusCode::OK, "{:?}", reenable.body);
    let ran2 = pelty_database::overdue::run_overdue(pool, today)
        ran2.reminders.iter().any(|m| m.invoice_id == inv),
        "re-enabled client receives due reminders"
