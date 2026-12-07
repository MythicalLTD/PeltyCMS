//! WHMCS-parity: suspend / unsuspend client emails (manual + toggle).
use crate::common;
use axum::http::StatusCode;
use common::*;
use serde_json::json;

async fn wait_mail(
    st: &pelty_api::AppState,
    to: &str,
    pred: impl Fn(&pelty_notifications::Email) -> bool,
) -> Vec<pelty_notifications::Email> {
    for _ in 0..100 {
        let m = mails_to(st, to).await;
        if m.iter().any(&pred) {
            return m;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    mails_to(st, to).await
}

async fn active_service(
    app: &axum::Router,
    st: &pelty_api::AppState,
    admin: &Sess,
) -> (Sess, String) {
    let alice = sess(app, st, "customer").await;
    let (pid, oid, ch) = seed_product(app, admin).await;
    let o = call(
        app,
        "POST",
        "/api/v1/client/orders",
        Some(json!({"currency": "EUR", "items": [{"product_id": pid, "cycle": "monthly", "config": {oid: ch[0]}}]})),
        &alice.h(),
    )
    .await;
    assert_eq!(o.status, StatusCode::OK, "{:?}", o.body);
    let order_id = o.body["order"]["id"].as_str().unwrap().to_string();
    let ap = call(
        app,
        "POST",
        &format!("/api/v1/admin/orders/{order_id}/approve"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(ap.status, StatusCode::OK, "{:?}", ap.body);
    let sid = ap.body["services"][0].as_str().unwrap().to_string();
    (alice, sid)
}

#[tokio::test]
async fn manual_suspend_unsuspend_mails_and_admin_toggle() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let (alice, sid) = active_service(&app, &st, &admin).await;

    let before = mails_to(&st, &alice.email).await.len();
    let a = call(
        &app,
        "POST",
        &format!("/api/v1/admin/services/{sid}/action"),
        Some(json!({"action": "suspend", "reason": "abuse report"})),
        &admin.h(),
    )
    .await;
    assert_eq!(a.status, StatusCode::OK, "{:?}", a.body);
    assert_eq!(a.body["status"], "suspended");

    let mails = wait_mail(&st, &alice.email, |m| {
        m.subject.to_lowercase().contains("suspend")
    })
    .await;
    let suspend = mails
        .iter()
        .filter(|m| m.subject.to_lowercase().contains("suspend"))
        .collect::<Vec<_>>();
    assert_eq!(
        suspend.len(),
        1,
        "{:?}",
        mails.iter().map(|m| &m.subject).collect::<Vec<_>>()
    );
    assert!(
        suspend[0].text.contains("abuse report"),
        "{}",
        suspend[0].text
    );
    assert!(
        suspend[0].text.contains(&format!("/client/services/{sid}")),
        "{}",
        suspend[0].text
    );

    let a = call(
        &app,
        "POST",
        &format!("/api/v1/admin/services/{sid}/action"),
        Some(json!({"action": "unsuspend", "reason": "cleared"})),
        &admin.h(),
    )
    .await;
    assert_eq!(a.status, StatusCode::OK, "{:?}", a.body);
    assert_eq!(a.body["status"], "active");

    let mails = wait_mail(&st, &alice.email, |m| {
        m.subject.to_lowercase().contains("reactivated")
    })
    .await;
    assert!(
        mails
            .iter()
            .any(|m| m.subject.to_lowercase().contains("reactivated")),
        "{:?}",
        mails.iter().map(|m| &m.subject).collect::<Vec<_>>()
    );

    // Catalog toggle: disabling service_suspended skips the next suspend mail.
    let on = "/api/v1/admin/email-templates/service_suspended/enabled";
    assert_eq!(
        call(&app, "PUT", on, Some(json!({"enabled": false})), &admin.h())
            .await
            .status,
        StatusCode::OK
    );
    let listed = call(
        &app,
        "GET",
        "/api/v1/admin/email-templates",
        None,
        &admin.h(),
    )
    .await;
    let row = listed.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["name"] == "service_suspended")
        .unwrap();
    assert_eq!(row["enabled"], false);
    assert_eq!(row["category"], "product");

    let mid = mails_to(&st, &alice.email).await.len();
    let a = call(
        &app,
        "POST",
        &format!("/api/v1/admin/services/{sid}/action"),
        Some(json!({"action": "suspend", "reason": "toggle-check"})),
        &admin.h(),
    )
    .await;
    assert_eq!(a.status, StatusCode::OK, "{:?}", a.body);
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let after = mails_to(&st, &alice.email).await;
    assert_eq!(
        after
            .iter()
            .filter(
                |m| m.subject.to_lowercase().contains("suspend") && m.text.contains("toggle-check")
            )
            .count(),
        0,
        "disabled template must not send; subjects={:?} before={before} mid={mid}",
        after.iter().map(|m| &m.subject).collect::<Vec<_>>()
    );

    assert_eq!(
        call(&app, "PUT", on, Some(json!({"enabled": true})), &admin.h())
            .await
            .status,
        StatusCode::OK
    );
}
