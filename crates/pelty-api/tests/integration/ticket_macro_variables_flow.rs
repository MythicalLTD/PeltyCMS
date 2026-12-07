use crate::common;
use axum::http::StatusCode;
use common::*;
use serde_json::json;

#[tokio::test]
async fn department_scoped_variables_expand_on_macro_insert() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let cust = sess(&app, &st, "customer").await;
    let (ah, ch) = (admin.h(), cust.h());
    let mkdep = |n: &str| {
        call(
            &app,
            "POST",
            "/api/v1/admin/ticket-departments",
            Some(json!({"name": format!("{n} {}", uuid::Uuid::new_v4().simple())})),
            &ah,
        )
    };
    let dep = mkdep("Vars").await.body["id"].as_str().unwrap().to_string();
    let other = mkdep("Other").await.body["id"]
        .as_str()
        .unwrap()
        .to_string();
    let vars = "/api/v1/admin/ticket-macro-variables";
    let macros = "/api/v1/admin/ticket-macros";

    assert_eq!(
        call(&app, "GET", vars, None, &ch).await.status,
        StatusCode::FORBIDDEN
    );

    // Reserved / invalid keys.
    for (bad, code) in [
        (
            json!({"key": "client_name", "value": "x"}),
            "error.macro_variable_reserved",
        ),
        (
            json!({"key": "service_domain", "value": "x"}),
            "error.macro_variable_reserved",
        ),
        (
            json!({"key": "1bad", "value": "x"}),
            "error.invalid_macro_variable",
        ),
        (
            json!({"key": "Bad-Key", "value": "x"}),
            "error.invalid_macro_variable",
        ),
    ] {
        let r = call(&app, "POST", vars, Some(bad.clone()), &ah).await;
        assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{bad}");
        assert_eq!(
            r.body["error"]["code"].as_str().or(r.body["code"].as_str()),
            Some(code),
            "{bad} {:?}",
            r.body
        );
    }

    // Global + department override for the same key (unique per run).
    let key = format!("hours_{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
    let r = call(
        &app,
        "POST",
        vars,
        Some(json!({"key": key, "label": "Hours", "value": "9-17 UTC for {{client_name}}"})),
        &ah,
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let global = r.body["id"].as_str().unwrap().to_string();
    let r = call(
        &app,
        "POST",
        vars,
        Some(json!({
            "key": key, "department_id": dep, "label": "Billing hours",
            "value": "Billing desk 10-18 ({{service_domain}})"
        })),
        &ah,
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let scoped = r.body["id"].as_str().unwrap().to_string();
    // Duplicate global key conflicts.
    let r = call(
        &app,
        "POST",
        vars,
        Some(json!({"key": key, "value": "dup"})),
        &ah,
    )
    .await;
    assert_eq!(r.status, StatusCode::CONFLICT, "{:?}", r.body);

    let listed = call(&app, "GET", vars, None, &ah).await;
    assert_eq!(listed.status, StatusCode::OK, "{:?}", listed.body);
    assert!(
        listed.body["builtins"]
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b == "client_name")
            && listed.body["builtins"]
                .as_array()
                .unwrap()
                .iter()
                .any(|b| b == "service_domain")
    );

    // Open a ticket first (creates the customer row), then attach a service
    // with module_data.domain for {{service_domain}}.
    let r = call(
        &app,
        "POST",
        "/api/v1/client/tickets",
        Some(json!({"department_id": dep, "subject": "DNS", "body": "help"})),
        &ch,
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let tid = r.body["ticket"]["id"].as_str().unwrap().to_string();
    let (pid, _, _) = seed_product(&app, &admin).await;
    let sid: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO services (id, customer_id, product_id, status, cycle, currency, recurring_amount, module_data)
         SELECT gen_random_uuid(), t.customer_id, $2::uuid, 'active', 'monthly', 'EUR', 10,
                '{\"domain\":\"shop.example.test\"}'::jsonb
           FROM tickets t WHERE t.id = $1::uuid RETURNING id",
    )
    .bind(&tid)
    .bind(uuid::Uuid::parse_str(&pid).unwrap())
    .fetch_one(&st.pool)
    .await
    .unwrap();
    sqlx::query("UPDATE tickets SET service_id = $2 WHERE id = $1::uuid")
        .bind(&tid)
        .bind(sid)
        .execute(&st.pool)
        .await
        .unwrap();

    let r = call(
        &app,
        "POST",
        macros,
        Some(json!({
            "name": "Domain ack", "department_id": dep,
            "reply_body": format!("Hi {{{{client_name}}}}, checking {{{{service_domain}}}}. Hours: {{{{{key}}}}}.")
        })),
        &ah,
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let mid = r.body["id"].as_str().unwrap().to_string();

    // Offered macro body expands builtins + department-scoped override.
    let r = call(
        &app,
        "GET",
        &format!("/api/v1/admin/tickets/{tid}/macros"),
        None,
        &ah,
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let item = r.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["id"] == mid)
        .unwrap();
    let body = item["rendered_body"].as_str().unwrap();
    assert!(
        body.contains("shop.example.test") && body.contains("Billing desk 10-18"),
        "expected dept override + service_domain, got {body}"
    );
    assert!(
        !body.contains("9-17 UTC"),
        "global hours must not win over department: {body}"
    );
    assert!(
        !body.contains("{{"),
        "placeholders should be expanded: {body}"
    );

    // Apply without edited body keeps the expanded text.
    let r = call(
        &app,
        "POST",
        &format!("/api/v1/admin/tickets/{tid}/macros/{mid}"),
        Some(json!({})),
        &ah,
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let last = r.body["messages"].as_array().unwrap().last().unwrap();
    assert_eq!(last["body"].as_str().unwrap(), body);

    // Other department sees the global hours value.
    let r = call(
        &app,
        "POST",
        "/api/v1/client/tickets",
        Some(json!({"department_id": other, "subject": "Other", "body": "x"})),
        &ch,
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let tid2 = r.body["ticket"]["id"].as_str().unwrap().to_string();
    let r = call(
        &app,
        "POST",
        macros,
        Some(json!({
            "name": "Global hours", "department_id": other,
            "reply_body": format!("{{{{{key}}}}}")
        })),
        &ah,
    )
    .await;
    let mid2 = r.body["id"].as_str().unwrap().to_string();
    let r = call(
        &app,
        "GET",
        &format!("/api/v1/admin/tickets/{tid2}/macros"),
        None,
        &ah,
    )
    .await;
    let item = r.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["id"] == mid2)
        .unwrap();
    assert!(
        item["rendered_body"].as_str().unwrap().contains("9-17 UTC"),
        "{item}"
    );

    // Update + delete.
    let r = call(
        &app,
        "PUT",
        &format!("{vars}/{scoped}"),
        Some(json!({"key": key, "department_id": dep, "value": "closed today", "label": "x"})),
        &ah,
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["value"], "closed today");
    for id in [&scoped, &global] {
        assert_eq!(
            call(&app, "DELETE", &format!("{vars}/{id}"), None, &ah)
                .await
                .status,
            StatusCode::OK
        );
    }
    assert_eq!(
        call(&app, "DELETE", &format!("{vars}/{global}"), None, &ah)
            .await
            .status,
        StatusCode::NOT_FOUND
    );
}
