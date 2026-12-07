use crate::common;
use axum::http::StatusCode;
use common::*;
use serde_json::{json, Value};

async fn pay(app: &axum::Router, admin: &Sess, iid: &str, amount: &Value) {
    let r = call(
        app,
        "POST",
        &format!("/api/v1/admin/invoices/{iid}/payments"),
        Some(json!({
            "amount": amount,
            "idempotency_key": format!("k-{iid}"),
            "reference": format!("nst-{iid}")
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
}

#[tokio::test]
async fn ns_templates_crud_and_apply() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let cust = sess(&app, &st, "customer").await;
    let other = sess(&app, &st, "customer").await;

    assert_eq!(
        call(
            &app,
            "GET",
            "/api/v1/admin/domain-ns-templates",
            None,
            &cust.h()
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(
            &app,
            "POST",
            "/api/v1/admin/domain-ns-templates",
            Some(json!({"name": "Bad", "nameservers": ["ns1.only.test"]})),
            &admin.h()
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        call(
            &app,
            "POST",
            "/api/v1/admin/domain-ns-templates",
            Some(json!({"name": "x", "nameservers": ["ns1.a.test", "ns2.a.test"], "extra": 1})),
            &admin.h()
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );

    let tag = &uuid::Uuid::new_v4().simple().to_string()[..8];
    let tmpl_name = format!("Cloudflare-{tag}");
    let created = call(
        &app,
        "POST",
        "/api/v1/admin/domain-ns-templates",
        Some(json!({
            "name": format!("  {tmpl_name}  "),
            "description": "Public DNS",
            "nameservers": ["NS1.Cloudflare.test", "ns2.cloudflare.test", "ns3.cloudflare.test"],
            "sort_order": 2
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{:?}", created.body);
    let tid = created.body["id"].as_str().unwrap().to_string();
    assert_eq!(created.body["name"], tmpl_name);
    assert_eq!(
        created.body["nameservers"],
        json!([
            "ns1.cloudflare.test",
            "ns2.cloudflare.test",
            "ns3.cloudflare.test"
        ])
    );

    assert_eq!(
        call(
            &app,
            "POST",
            "/api/v1/admin/domain-ns-templates",
            Some(json!({
                "name": tmpl_name.to_ascii_lowercase(),
                "nameservers": ["ns1.x.test", "ns2.x.test"]
            })),
            &admin.h()
        )
        .await
        .status,
        StatusCode::CONFLICT
    );

    let inactive = call(
        &app,
        "POST",
        "/api/v1/admin/domain-ns-templates",
        Some(json!({
            "name": format!("Legacy-{tag}"),
            "nameservers": ["ns1.legacy.test", "ns2.legacy.test"],
            "active": false
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(inactive.status, StatusCode::OK, "{:?}", inactive.body);
    let inactive_id = inactive.body["id"].as_str().unwrap().to_string();

    let admin_list = call(
        &app,
        "GET",
        "/api/v1/admin/domain-ns-templates",
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(admin_list.status, StatusCode::OK);
    let items = admin_list.body["items"].as_array().unwrap();
    assert!(items.iter().any(|t| t["id"] == tid));
    assert!(items.iter().any(|t| t["id"] == inactive_id));

    let client_list = call(
        &app,
        "GET",
        "/api/v1/client/domain-ns-templates",
        None,
        &cust.h(),
    )
    .await;
    assert_eq!(client_list.status, StatusCode::OK, "{:?}", client_list.body);
    let client_items = client_list.body["items"].as_array().unwrap();
    assert!(client_items.iter().any(|t| t["id"] == tid));
    assert!(
        client_items.iter().all(|t| t["id"] != inactive_id),
        "inactive templates stay admin-only"
    );

    let upd = call(
        &app,
        "PUT",
        &format!("/api/v1/admin/domain-ns-templates/{tid}"),
        Some(json!({
            "name": tmpl_name,
            "description": "Anycast",
            "nameservers": ["ns1.cf.test", "ns2.cf.test"],
            "sort_order": 1,
            "active": true
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(upd.status, StatusCode::OK, "{:?}", upd.body);
    assert_eq!(
        upd.body["nameservers"],
        json!(["ns1.cf.test", "ns2.cf.test"])
    );

    let tld = format!("n{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
    let r = call(
        &app,
        "PUT",
        "/api/v1/admin/tlds",
        Some(json!({
            "tld": tld,
            "currency": "EUR",
            "register_price": "10.00",
            "renew_price": "10.00",
            "transfer_price": "10.00",
            "min_years": 1,
            "max_years": 5,
            "registrar": "mock",
            "active": true
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);

    let contact = json!({"name": "Ana Pop", "email": "ana@example.test", "country": "RO"});
    let name = format!(
        "tmpl{}.{tld}",
        &uuid::Uuid::new_v4().simple().to_string()[..6]
    );
    let ordered = call(
        &app,
        "POST",
        "/api/v1/client/domains",
        Some(json!({
            "name": name,
            "kind": "register",
            "nameservers": ["ns1.old.test", "ns2.old.test"],
            "contact": contact
        })),
        &cust.h(),
    )
    .await;
    assert_eq!(ordered.status, StatusCode::OK, "{:?}", ordered.body);
    let did = ordered.body["domain"]["id"].as_str().unwrap().to_string();
    let iid = ordered.body["invoice_id"].as_str().unwrap().to_string();
    let inv = call(
        &app,
        "GET",
        &format!("/api/v1/admin/invoices/{iid}"),
        None,
        &admin.h(),
    )
    .await;
    let total = if inv.body["invoice"]["total"].is_null() {
        inv.body["total"].clone()
    } else {
        inv.body["invoice"]["total"].clone()
    };
    pay(&app, &admin, &iid, &total).await;
    pelty_api::domains::process(&st).await.unwrap();

    assert_eq!(
        call(
            &app,
            "POST",
            &format!("/api/v1/client/domains/{did}/apply-ns-template"),
            Some(json!({ "template_id": inactive_id })),
            &cust.h()
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(
            &app,
            "POST",
            &format!("/api/v1/client/domains/{did}/apply-ns-template"),
            Some(json!({ "template_id": tid })),
            &other.h()
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );

    let applied = call(
        &app,
        "POST",
        &format!("/api/v1/client/domains/{did}/apply-ns-template"),
        Some(json!({ "template_id": tid })),
        &cust.h(),
    )
    .await;
    assert_eq!(applied.status, StatusCode::OK, "{:?}", applied.body);
    assert_eq!(
        applied.body["domain"]["nameservers"],
        json!(["ns1.cf.test", "ns2.cf.test"])
    );

    let admin_apply = call(
        &app,
        "POST",
        &format!("/api/v1/admin/domains/{did}/apply-ns-template"),
        Some(json!({ "template_id": tid })),
        &admin.h(),
    )
    .await;
    assert_eq!(admin_apply.status, StatusCode::OK, "{:?}", admin_apply.body);

    let admin_set = call(
        &app,
        "PUT",
        &format!("/api/v1/admin/domains/{did}/nameservers"),
        Some(json!({ "nameservers": ["NS1.Staff.test", "ns2.staff.test"] })),
        &admin.h(),
    )
    .await;
    assert_eq!(admin_set.status, StatusCode::OK, "{:?}", admin_set.body);
    assert_eq!(
        admin_set.body["domain"]["nameservers"],
        json!(["ns1.staff.test", "ns2.staff.test"])
    );

    assert_eq!(
        call(
            &app,
            "DELETE",
            &format!("/api/v1/admin/domain-ns-templates/{tid}"),
            None,
            &admin.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    assert_eq!(
        call(
            &app,
            "DELETE",
            &format!("/api/v1/admin/domain-ns-templates/{tid}"),
            None,
            &admin.h()
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(
            &app,
            "DELETE",
            &format!("/api/v1/admin/domain-ns-templates/{inactive_id}"),
            None,
            &admin.h()
        )
        .await
        .status,
        StatusCode::OK
    );
}
