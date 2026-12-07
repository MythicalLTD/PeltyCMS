//! WHMCS-parity product addon parent dependency + min/max quantities.
use crate::common;
use axum::http::StatusCode;
use common::*;
use serde_json::json;

#[tokio::test]
async fn addon_parent_and_qty_rules_at_cart_and_order() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let (pid, oid, ch) = seed_product(&app, &admin).await;
    let alice = sess(&app, &st, "customer").await;

    // Bad qty range rejected on create.
    let bad = call(
        &app,
        "POST",
        "/api/v1/admin/catalog/addons",
        Some(json!({
            "name": "Bad",
            "qty_min": 5,
            "qty_max": 2,
            "prices": [{"currency": "EUR", "cycle": "monthly", "amount": "1"}],
            "product_ids": [pid]
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(bad.body["error"]["code"], "error.addon_qty");

    // Multi-qty optional addon (0–3) and a required addon (min 1).
    let multi = call(
        &app,
        "POST",
        "/api/v1/admin/catalog/addons",
        Some(json!({
            "name": "Extra IPs",
            "qty_min": 0,
            "qty_max": 3,
            "prices": [{"currency": "EUR", "cycle": "monthly", "amount": "2.00"}],
            "product_ids": [pid]
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(multi.status, StatusCode::OK, "{:?}", multi.body);
    assert_eq!(multi.body["qty_max"], 3);
    let multi_id = multi.body["id"].as_str().unwrap().to_string();

    let reqd = call(
        &app,
        "POST",
        "/api/v1/admin/catalog/addons",
        Some(json!({
            "name": "Managed Support",
            "qty_min": 1,
            "qty_max": 1,
            "prices": [{"currency": "EUR", "cycle": "monthly", "amount": "5.00"}],
            "product_ids": [pid]
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(reqd.status, StatusCode::OK, "{:?}", reqd.body);
    let req_id = reqd.body["id"].as_str().unwrap().to_string();

    // Unlinked addon cannot be ordered with this product (parent dependency).
    let orphan = call(
        &app,
        "POST",
        "/api/v1/admin/catalog/addons",
        Some(json!({
            "name": "Orphan",
            "status": "hidden",
            "prices": [{"currency": "EUR", "cycle": "monthly", "amount": "1"}],
            "product_ids": []
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(orphan.status, StatusCode::OK, "{:?}", orphan.body);
    let orphan_id = orphan.body["id"].as_str().unwrap().to_string();
    let act = call(
        &app,
        "PUT",
        &format!("/api/v1/admin/catalog/addons/{orphan_id}"),
        Some(json!({
            "name": "Orphan",
            "status": "active",
            "prices": [{"currency": "EUR", "cycle": "monthly", "amount": "1"}],
            "product_ids": []
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(act.status, StatusCode::OK, "{:?}", act.body);

    let ch0 = ch[0].clone();
    let code = |r: Resp| r.body["error"]["code"].as_str().unwrap_or("").to_string();
    macro_rules! place {
        ($addons:expr) => {
            call(
                &app,
                "POST",
                "/api/v1/client/orders",
                Some(json!({
                    "currency": "EUR",
                    "items": [{
                        "product_id": pid,
                        "cycle": "monthly",
                        "config": {oid.clone(): ch0.clone()},
                        "addons": $addons
                    }]
                })),
                &alice.h(),
            )
        };
    }

    // Missing required addon.
    assert_eq!(code(place!(json!([])).await), "error.addon_required");
    // Parent missing for orphan.
    assert_eq!(
        code(place!(json!([req_id.clone(), orphan_id.clone()])).await),
        "error.invalid_addon"
    );
    // Quantity above max.
    assert_eq!(
        code(
            place!(json!([
                req_id.clone(),
                {"addon_id": multi_id.clone(), "quantity": 9}
            ]))
            .await
        ),
        "error.addon_qty"
    );

    // 10 product + 5 setup + 5 required + 2×2 multi = 24.
    let r = place!(json!([
        req_id.clone(),
        {"addon_id": multi_id.clone(), "quantity": 2}
    ]))
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["invoice"]["total"], "24.0000");

    let order = r.body["order"]["id"].as_str().unwrap().to_string();
    let ap = call(
        &app,
        "POST",
        &format!("/api/v1/admin/orders/{order}/approve"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(ap.status, StatusCode::OK, "{:?}", ap.body);
    let sid = ap.body["services"][0]
        .as_str()
        .or(ap.body["service_ids"][0].as_str())
        .expect("sid")
        .to_string();
    let svc = call(
        &app,
        "GET",
        &format!("/api/v1/client/services/{sid}"),
        None,
        &alice.h(),
    )
    .await;
    assert_eq!(svc.status, StatusCode::OK, "{:?}", svc.body);
    // Base 10 + required 5 + multi 4 = 19 recurring.
    assert_eq!(svc.body["recurring_amount"], "19.0000");
    let addons = svc.body["addons"].as_array().unwrap();
    assert_eq!(addons.len(), 2);
    let multi_sa = addons
        .iter()
        .find(|a| a["addon_id"] == multi_id)
        .expect("multi");
    assert_eq!(multi_sa["quantity"], 2);
    assert_eq!(multi_sa["recurring_amount"], "4.0000");

    // Public extras expose qty bounds.
    let ex = call(
        &app,
        "GET",
        &format!("/api/v1/catalog/products/{pid}/extras"),
        None,
        &[],
    )
    .await;
    assert_eq!(ex.status, StatusCode::OK);
    let items = ex.body["addons"].as_array().unwrap();
    let m = items.iter().find(|a| a["id"] == multi_id).unwrap();
    assert_eq!(m["qty_min"], 0);
    assert_eq!(m["qty_max"], 3);
}
