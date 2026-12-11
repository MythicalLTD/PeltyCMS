//! Tebex + CraftingStore exports imported end-to-end into a real PeltyCMS
//! Postgres (TEST_DATABASE_URL): dry run, store extras (one-time prices,
//! images, delivery commands, hashed gift cards, game accounts), idempotency.
use serde_json::Value;

async fn pool() -> sqlx::PgPool {
    let url = std::env::var("TEST_DATABASE_URL").expect("TEST_DATABASE_URL");
    let pool = pelty_database::connect(&url, 4).await.expect("connect");
    pelty_database::migrate(&pool).await.expect("migrate");
    pool
}

async fn fresh(pool: &sqlx::PgPool, source: &str) {
    sqlx::query("DELETE FROM import_map WHERE source=$1")
        .bind(source)
        .execute(pool)
        .await
        .unwrap();
}

fn tag() -> String {
    uuid::Uuid::new_v4().simple().to_string()[..8].to_string()
}

/// Makes names, emails, codes and payment ids unique per run so the test
/// can share a database with earlier runs.
fn tagged(json: &str, t: &str, codes: &[&str]) -> Value {
    let mut s = json
        .replace("\"name\": \"", &format!("\"name\": \"T{t} "))
        .replace("example.com", &format!("{t}.example.com"))
        .replace("Example.com", &format!("{t}.Example.com"));
    for c in codes {
        s = s.replace(c, &format!("{c}{t}"));
    }
    let mut v: Value = serde_json::from_str(&s).unwrap();
    let off = i64::from_str_radix(t, 16).unwrap() % 1_000_000_000 * 1000;
    let pay = v.get_mut("payments").unwrap();
    let list = match pay {
        Value::Array(a) => a,
        Value::Object(o) => o.get_mut("data").unwrap().as_array_mut().unwrap(),
        _ => unreachable!(),
    };
    for p in list {
        let id = p["id"].as_i64().unwrap();
        p["id"] = Value::from(id + off);
    }
    v
}

#[tokio::test]
async fn tebex_export_imports_with_store_extras() {
    let pool = pool().await;
    let t = tag();
    fresh(&pool, "tebex").await;
    let v = tagged(
        include_str!("fixtures/tebex.json"),
        &t,
        &["SUMMER20", "FIVEOFF", "165261930219"],
    );
    let x = pelty_import::store::from_value("tebex", &v).unwrap();
    assert_eq!(x.found().customers, 2);

    let dry = pelty_import::store::run(&pool, &x, true).await.unwrap();
    assert!(dry.dry_run);
    assert_eq!(dry.entities["products"].created, 4);
    assert_eq!(dry.entities["game_commands"].created, 4);
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM products WHERE name LIKE $1")
        .bind(format!("T{t} %"))
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(n, 0, "dry run writes nothing");

    let rep = pelty_import::store::run(&pool, &x, false).await.unwrap();
    assert!(
        rep.warnings.iter().all(|w| !w.contains("skipped")),
        "{:?}",
        rep.warnings
    );
    for (k, n) in [
        ("product_groups", 3),
        ("products", 4),
        ("customers", 2),
        ("invoices", 3),
        ("payments", 3),
        ("coupons", 2),
        ("gift_cards", 1),
        ("game_commands", 4),
        ("custom_fields", 1),
        ("product_images", 1),
        ("game_accounts", 4),
    ] {
        assert_eq!(rep.entities[k].created, n, "{k}: {rep:?}");
    }
    // One-time packages keep a one_time price; the subscription is monthly.
    let cycles: Vec<(String, String)> = sqlx::query_as(
        "SELECT p.name, pp.cycle FROM product_prices pp JOIN products p ON p.id=pp.product_id WHERE p.name LIKE $1 ORDER BY p.name",
    )
    .bind(format!("T{t} %"))
    .fetch_all(&pool)
    .await
    .unwrap();
    assert!(
        cycles.contains(&(format!("T{t} VIP"), "one_time".into())),
        "{cycles:?}"
    );
    assert!(
        cycles.contains(&(format!("T{t} MVP"), "monthly".into())),
        "{cycles:?}"
    );
    let (img, store): (String, Value) =
        sqlx::query_as("SELECT image_url, module_config->'store' FROM products WHERE name=$1")
            .bind(format!("T{t} VIP"))
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(img, format!("https://cdn.{t}.example.com/vip.png"));
    assert_eq!(store["source"], "tebex");
    assert_eq!(store["user_limit"], 1);
    // Gift card: hashed code, balance kept.
    let norm = format!("165261930219{t}").to_ascii_uppercase();
    let (bal, status): (rust_decimal::Decimal, String) =
        sqlx::query_as("SELECT balance, status FROM gift_cards WHERE code_last4=$1 AND currency='EUR' ORDER BY created_at DESC LIMIT 1")
            .bind(&norm[norm.len() - 4..])
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        (bal.to_string().as_str(), status.as_str()),
        ("12.6000", "active")
    );
    // Refunded order: invoice refunded, net paid zero.
    let (status, paid): (String, rust_decimal::Decimal) =
        sqlx::query_as("SELECT status, amount_paid FROM invoices WHERE number=$1")
            .bind(format!("TBX-{}", v["payments"][1]["id"]))
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!((status.as_str(), paid.is_zero()), ("refunded", true));

    // Second run: everything already imported.
    let again = pelty_import::store::run(&pool, &x, false).await.unwrap();
    for k in [
        "products",
        "customers",
        "invoices",
        "gift_cards",
        "game_commands",
        "coupons",
    ] {
        let c = &again.entities[k];
        assert_eq!(c.created, 0, "{k}");
        assert!(c.skipped_existing > 0, "{k}");
    }
}

#[tokio::test]
async fn craftingstore_export_imports() {
    let pool = pool().await;
    let t = tag();
    fresh(&pool, "craftingstore").await;
    let v = tagged(
        include_str!("fixtures/craftingstore.json"),
        &t,
        &["WELCOME5", "CS-GIFT-ABCD-1234", "CS-GIFT-WXYZ-9876"],
    );
    let x = pelty_import::store::from_value("craftingstore", &v).unwrap();
    let rep = pelty_import::store::run(&pool, &x, false).await.unwrap();
    assert!(
        rep.warnings
            .iter()
            .all(|w| w.contains("imported without login")),
        "{:?}",
        rep.warnings
    );
    for (k, n) in [
        ("products", 3),
        ("customers", 2),
        ("invoices", 2),
        ("invoice_items", 3),
        ("payments", 2),
        ("coupons", 1),
        ("gift_cards", 2),
        ("game_commands", 3),
    ] {
        assert_eq!(rep.entities[k].created, n, "{k}: {rep:?}");
    }
    let hidden: bool = sqlx::query_scalar("SELECT hidden FROM product_groups WHERE name=$1")
        .bind(format!("T{t} Old stuff"))
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(hidden);
    let disabled: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM gift_cards WHERE status='disabled' AND note='' AND code_last4=$1",
    )
    .bind(format!("9876{t}").to_ascii_uppercase()[format!("9876{t}").len() - 4..].to_string())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(disabled, 1);
}
