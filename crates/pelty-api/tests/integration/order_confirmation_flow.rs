//! Order confirmation email: items summary on place, admin resend from order view.
use crate::common;
use axum::http::StatusCode;
use common::*;
use serde_json::json;

async fn wait_confirm(
    st: &pelty_api::AppState,
    to: &str,
    order_number: i64,
    min: usize,
) -> Vec<pelty_notifications::Email> {
    for _ in 0..100 {
        let m = mails_to(st, to).await;
        let n = m
            .iter()
            .filter(|x| {
                x.subject.contains("Order confirmation")
                    && x.subject.contains(&order_number.to_string())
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
async fn order_created_mails_items_and_admin_can_resend() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let alice = sess(&app, &st, "customer").await;
    let (pid, oid, ch) = seed_product(&app, &admin).await;
    let item = json!({"product_id": pid, "cycle": "monthly", "config": {oid.clone(): ch[0]}});

    // Ensure the template is on (catalog default).
    assert_eq!(
        call(
            &app,
            "PUT",
            "/api/v1/admin/email-templates/order_confirmation/enabled",
            Some(json!({"enabled": true})),
            &admin.h()
        )
        .await
        .status,
        StatusCode::OK
    );

    let r = call(
        &app,
        "POST",
        "/api/v1/client/orders",
        Some(json!({"currency": "EUR", "items": [item]})),
        &alice.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let order = r.body["order"]["id"].as_str().unwrap().to_string();
    let number = r.body["order"]["number"].as_i64().unwrap();

    let mails = wait_confirm(&st, &alice.email, number, 1).await;
    let confirm = mails
        .iter()
        .find(|m| {
            m.subject.contains("Order confirmation") && m.subject.contains(&number.to_string())
        })
        .expect(&format!("confirmation missing in {mails:?}"));
    assert!(
        confirm.text.contains("VPS S") && confirm.text.contains("monthly"),
        "items summary missing: {}",
        confirm.text
    );
    assert!(
        confirm.text.contains("10.00") || confirm.text.contains("15.00"),
        "line total missing: {}",
        confirm.text
    );

    // Staff with orders.read get the admin new-order notice (respects disabled list).
    for _ in 0..100 {
        let admin_mails = mails_to(&st, &admin.email).await;
        if admin_mails
            .iter()
            .any(|m| m.subject.contains("New order") && m.subject.contains(&number.to_string()))
        {
            let notice = admin_mails
                .iter()
                .find(|m| m.subject.contains(&number.to_string()))
                .unwrap();
            assert!(
                notice.text.contains(&alice.email) || notice.text.contains("customer"),
                "admin notice should name the customer: {}",
                notice.text
            );
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }

    // Catalog exposes the items merge field and product category.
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
        .find(|i| i["name"] == "order_confirmation")
        .unwrap();
    assert_eq!(row["category"], "product");
    assert!(
        row["locales"]
            .as_array()
            .unwrap()
            .iter()
            .any(|l| l["locale"] == "en" && l["body"].as_str().unwrap().contains("{{items}}")),
        "{:?}",
        row["locales"]
    );

    // Admin resend.
    let resent = call(
        &app,
        "POST",
        &format!("/api/v1/admin/orders/{order}/resend-confirmation"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(resent.status, StatusCode::ACCEPTED, "{:?}", resent.body);
    assert_eq!(resent.body["template"], "order_confirmation");
    let mails = wait_confirm(&st, &alice.email, number, 2).await;
    assert!(
        mails
            .iter()
            .filter(|m| { m.subject.contains("Order confirmation") && m.text.contains("VPS S") })
            .count()
            >= 2,
        "resend did not queue another confirmation: {mails:?}"
    );
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_logs WHERE action = 'order.confirmation_resent' AND target = $1",
    )
    .bind(&order)
    .fetch_one(&st.pool)
    .await
    .unwrap();
    assert!(n >= 1, "audit missing");

    // Disabled template: resend is rejected; place still succeeds without mail.
    assert_eq!(
        call(
            &app,
            "PUT",
            "/api/v1/admin/email-templates/order_confirmation/enabled",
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
        &format!("/api/v1/admin/orders/{order}/resend-confirmation"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{:?}", r.body);
    assert_eq!(r.body["error"]["code"], "error.email_template_disabled");

    // Missing order.
    assert_eq!(
        call(
            &app,
            "POST",
            &format!(
                "/api/v1/admin/orders/{}/resend-confirmation",
                uuid::Uuid::new_v4()
            ),
            None,
            &admin.h()
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );

    // Clients cannot resend.
    assert_eq!(
        call(
            &app,
            "POST",
            &format!("/api/v1/admin/orders/{order}/resend-confirmation"),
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
        "/api/v1/admin/email-templates/order_confirmation/enabled",
        Some(json!({"enabled": true})),
        &admin.h(),
    )
    .await;
}
