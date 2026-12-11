use crate::common;
use axum::http::StatusCode;
use common::*;
use serde_json::json;

/// Tebex/CraftingStore migration over HTTP: permission, validation codes,
/// preview (dry run, nothing written), import, re-run skips, audit entry.
#[tokio::test]
async fn store_import_preview_then_run() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let c = sess(&app, &st, "customer").await;
    let t = &uuid::Uuid::new_v4().simple().to_string()[..8];
    let n = i64::from_str_radix(t, 16).unwrap() % 1_000_000_000;
    let export = json!({
        "information": {"data": {"store": {"currency": "EUR"}}},
        "categories": {"success": true, "data": [{"id": n, "name": format!("Ranks {t}"), "order": 1}]},
        "packages": {"success": true, "data": [
            {"id": n, "categoryId": n, "name": format!("Knight {t}"), "price": "15.00", "enabled": true,
             "image": "https://cdn.example.com/knight.png",
             "commands": [{"command": "lp user {player} parent add knight", "executeOn": "purchase"}]}
        ]},
        "coupons": {"data": [{"id": n, "code": format!("K{t}"), "type": "percentage", "amount": 10}]},
        "gift_cards": {"data": [{"id": n, "code": format!("GIFT{t}"), "amount": "20.00", "balance": "5.00", "currency": "EUR"}]},
        "payments": {"data": [
            {"id": n, "transactionId": format!("pi_{t}"), "price": "15.00", "timestamp": 1730000000,
             "uuid": "069a79f4-44e9-4726-a5be-fca90e38aaf5", "inGameName": "Notch", "packageId": n,
             "packageName": "Knight", "email": format!("s{t}@store.test"), "status": "paid", "currency": "EUR"}
        ]}
    })
    .to_string();
    let ah = admin.h();
    let post = |p: &'static str, b: serde_json::Value| call(&app, "POST", p, Some(b), &ah);
    let body = json!({"source": "craftingstore", "json": export});

    let r = call(
        &app,
        "POST",
        "/api/v1/admin/import/store/preview",
        Some(body.clone()),
        &c.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);

    for (b, code) in [
        (
            json!({"source": "shopify", "json": "{}"}),
            "error.import_kind",
        ),
        (
            json!({"source": "tebex", "json": "not json"}),
            "error.store_import_json",
        ),
        (json!({"source": "tebex"}), "error.store_import_key"),
        (
            json!({"source": "craftingstore", "token": "   "}),
            "error.store_import_key",
        ),
        (
            json!({"source": "tebex", "json": "{}"}),
            "error.import_empty",
        ),
    ] {
        let r = post("/api/v1/admin/import/store/preview", b).await;
        assert_eq!(
            (r.status, r.body["error"]["code"].as_str()),
            (StatusCode::UNPROCESSABLE_ENTITY, Some(code)),
            "{:?}",
            r.body
        );
    }

    let r = post("/api/v1/admin/import/store/preview", body.clone()).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["found"]["packages"], 1);
    assert_eq!(r.body["found"]["customers"], 1);
    assert_eq!(r.body["report"]["dry_run"], true);
    assert_eq!(r.body["report"]["entities"]["products"]["created"], 1);
    assert_eq!(r.body["report"]["entities"]["game_commands"]["created"], 1);
    let products = || async {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM products WHERE name = $1")
            .bind(format!("Knight {t}"))
            .fetch_one(&st.pool)
            .await
            .unwrap()
    };
    assert_eq!(products().await, 0, "preview writes nothing");

    let r = post("/api/v1/admin/import/store/run", body.clone()).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["report"]["dry_run"], false);
    for k in [
        "products",
        "customers",
        "invoices",
        "payments",
        "coupons",
        "gift_cards",
        "game_commands",
    ] {
        assert_eq!(
            r.body["report"]["entities"][k]["created"], 1,
            "{k}: {:?}",
            r.body
        );
    }
    assert_eq!(products().await, 1);
    let cycle: String = sqlx::query_scalar(
        "SELECT pp.cycle FROM product_prices pp JOIN products p ON p.id = pp.product_id WHERE p.name = $1",
    )
    .bind(format!("Knight {t}"))
    .fetch_one(&st.pool)
    .await
    .unwrap();
    assert_eq!(cycle, "one_time");
    let audited: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_logs WHERE action = 'import.store' AND target = 'craftingstore'",
    )
    .fetch_one(&st.pool)
    .await
    .unwrap();
    assert!(audited >= 1);

    // Re-running imports nothing new.
    let r = post("/api/v1/admin/import/store/run", body).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["report"]["entities"]["products"]["created"], 0);
    assert_eq!(
        r.body["report"]["entities"]["products"]["skipped_existing"],
        1
    );
    assert_eq!(products().await, 1);
}
