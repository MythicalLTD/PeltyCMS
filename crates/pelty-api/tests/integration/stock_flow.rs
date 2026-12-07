use crate::common;
use axum::http::StatusCode;
use common::*;
use serde_json::json;

#[tokio::test]
async fn product_stock_limits_and_backorders() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let c = sess(&app, &st, "customer").await;
    let (pid, oid, ch) = seed_product(&app, &admin).await;
    let (ah, chh) = (admin.h(), c.h());
    let surl = format!("/api/v1/admin/catalog/products/{pid}/stock");
    let stock = |b: serde_json::Value| call(&app, "PUT", &surl, Some(b), &ah);
    assert_eq!(
        call(
            &app,
            "PUT",
            &format!("/api/v1/admin/catalog/products/{pid}/stock"),
            Some(json!({"stock_enabled": true, "stock_qty": 1, "allow_backorder": false})),
            &c.h()
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        stock(json!({"stock_enabled": true, "stock_qty": 1, "allow_backorder": false}))
            .await
            .status,
        StatusCode::OK
    );

    let order = || {
        call(
            &app,
            "POST",
            "/api/v1/client/orders",
            Some(
                json!({"currency": "EUR", "items": [{"product_id": pid, "cycle": "monthly", "config": {oid.clone(): ch[0].clone()}}]}),
            ),
            &chh,
        )
    };
    let qty = || async {
        let p = call(&app, "GET", "/api/v1/catalog", None, &[]).await;
        let list = p.body.get("products").cloned().unwrap_or(p.body.clone());
        list.as_array()
            .unwrap()
            .iter()
            .find(|x| x["id"] == pid.as_str())
            .unwrap()
            .clone()
    };
    assert_eq!(qty().await["stock_qty"], 1, "public catalog exposes stock");
    let r = order().await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(qty().await["stock_qty"], 0);

    // Sold out: refused, nothing written.
    let r = order().await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        r.body["error"]["code"], "error.out_of_stock",
        "{:?}",
        r.body
    );
    assert_eq!(qty().await["stock_qty"], 0);

    // Backorder keeps selling below zero.
    stock(json!({"stock_enabled": true, "stock_qty": 0, "allow_backorder": true})).await;
    assert_eq!(order().await.status, StatusCode::OK);
    assert_eq!(qty().await["stock_qty"], -1);

    // Two units in one cart with only one left fails atomically.
    stock(json!({"stock_enabled": true, "stock_qty": 1, "allow_backorder": false})).await;
    let line =
        json!({"product_id": pid, "cycle": "monthly", "config": {oid.clone(): ch[0].clone()}});
    let r = call(
        &app,
        "POST",
        "/api/v1/client/orders",
        Some(json!({"currency": "EUR", "items": [line.clone(), line]})),
        &c.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(qty().await["stock_qty"], 1, "rolled back");

    // Tracking off: unlimited.
    stock(json!({"stock_enabled": false, "stock_qty": 0, "allow_backorder": false})).await;
    assert_eq!(order().await.status, StatusCode::OK);
    assert_eq!(
        stock(json!({"stock_enabled": true, "stock_qty": 99_999_999, "allow_backorder": false}))
            .await
            .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
}

#[tokio::test]
async fn product_stock_alerts_once_until_restocked() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let c = sess(&app, &st, "customer").await;
    let (pid, _, _) = seed_product(&app, &admin).await;
    let ah = admin.h();

    assert_eq!(
        call(
            &app,
            "PUT",
            "/api/v1/admin/settings/stock-alerts",
            Some(json!({"enabled": true, "threshold": -1})),
            &ah
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        call(
            &app,
            "PUT",
            "/api/v1/admin/settings/stock-alerts",
            Some(json!({"enabled": true, "threshold": 5})),
            &c.h()
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );
    let r = call(
        &app,
        "PUT",
        "/api/v1/admin/settings/stock-alerts",
        Some(json!({"enabled": true, "threshold": 5})),
        &ah,
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["threshold"], 5);

    let surl = format!("/api/v1/admin/catalog/products/{pid}/stock");
    assert_eq!(
        call(
            &app,
            "PUT",
            &surl,
            Some(json!({"stock_enabled": true, "stock_qty": 3, "allow_backorder": false})),
            &ah
        )
        .await
        .status,
        StatusCode::OK
    );

    let mine = |v: Vec<pelty_database::catalog::LowStockProduct>| {
        v.into_iter()
            .filter(|p| p.product_id.to_string() == pid)
            .collect::<Vec<_>>()
    };
    let first = mine(
        pelty_database::catalog::run_stock_alerts(&st.pool)
            .await
            .unwrap(),
    );
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].stock_qty, 3);
    assert!(
        mine(
            pelty_database::catalog::run_stock_alerts(&st.pool)
                .await
                .unwrap()
        )
        .is_empty(),
        "sent once"
    );

    // Full job path mails staff with catalog.manage exactly once for this product.
    let before: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM jobs WHERE kind = 'email.send' AND payload->>'template' = 'admin_low_stock' AND payload->>'to' = $1",
    )
    .bind(&admin.email)
    .fetch_one(&st.pool)
    .await
    .unwrap();
    let out = pelty_api::stock_alerts::run(&st).await.unwrap();
    assert_eq!(out["sent"], 0, "already claimed by run_stock_alerts");
    sqlx::query("DELETE FROM product_stock_alerts WHERE product_id = $1::uuid")
        .bind(&pid)
        .execute(&st.pool)
        .await
        .unwrap();
    let out = pelty_api::stock_alerts::run(&st).await.unwrap();
    assert!(out["sent"].as_u64().unwrap() >= 1, "{out}");
    let after: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM jobs WHERE kind = 'email.send' AND payload->>'template' = 'admin_low_stock' AND payload->>'to' = $1",
    )
    .bind(&admin.email)
    .fetch_one(&st.pool)
    .await
    .unwrap();
    assert!(after > before, "mailed admin");

    // Restock above threshold clears the claim so a later dip alerts again.
    assert_eq!(
        call(
            &app,
            "PUT",
            &surl,
            Some(json!({"stock_enabled": true, "stock_qty": 20, "allow_backorder": false})),
            &ah
        )
        .await
        .status,
        StatusCode::OK
    );
    assert!(mine(
        pelty_database::catalog::run_stock_alerts(&st.pool)
            .await
            .unwrap()
    )
    .is_empty());
    assert_eq!(
        call(
            &app,
            "PUT",
            &surl,
            Some(json!({"stock_enabled": true, "stock_qty": 2, "allow_backorder": false})),
            &ah
        )
        .await
        .status,
        StatusCode::OK
    );
    assert_eq!(
        mine(
            pelty_database::catalog::run_stock_alerts(&st.pool)
                .await
                .unwrap()
        )
        .len(),
        1
    );

    assert!(pelty_api::stock_alerts::schedule(&st)
        .await
        .unwrap()
        .is_some());
    assert!(
        pelty_api::stock_alerts::schedule(&st)
            .await
            .unwrap()
            .is_none(),
        "deduped per day"
    );

    let off = call(
        &app,
        "PUT",
        "/api/v1/admin/settings/stock-alerts",
        Some(json!({"enabled": false, "threshold": 5})),
        &ah,
    )
    .await;
    assert_eq!(off.status, StatusCode::OK);
    assert!(pelty_database::catalog::run_stock_alerts(&st.pool)
        .await
        .unwrap()
        .is_empty());
}
