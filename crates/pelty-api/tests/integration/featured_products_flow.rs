//! Featured product flag: admin toggle + public catalog / order-form order.
use crate::common;
use axum::http::StatusCode;
use common::*;
use serde_json::json;

#[tokio::test]
async fn featured_products_sort_first_on_storefront() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;

    let slug = format!("fg{}", &uuid::Uuid::new_v4().simple().to_string()[..10]);
    let g = call(
        &app,
        "POST",
        "/api/v1/admin/catalog/groups",
        Some(json!({"name": "Featured Group", "slug": slug})),
        &admin.h(),
    )
    .await;
    assert_eq!(g.status, StatusCode::OK, "{:?}", g.body);
    let gid = g.body["id"].as_str().unwrap();

    async fn mk(app: &axum::Router, admin: &Sess, gid: &str, name: &str, featured: bool) -> String {
        let slug = format!(
            "{}-{}",
            name.to_ascii_lowercase().replace(' ', "-"),
            &uuid::Uuid::new_v4().simple().to_string()[..6]
        );
        let p = call(
            app,
            "POST",
            "/api/v1/admin/catalog/products",
            Some(json!({
                "group_id": gid,
                "name": name,
                "slug": slug,
                "featured": featured,
            })),
            &admin.h(),
        )
        .await;
        assert_eq!(p.status, StatusCode::OK, "{:?}", p.body);
        assert_eq!(p.body["featured"], featured, "{:?}", p.body);
        let pid = p.body["id"].as_str().unwrap().to_string();
        let r = call(
            app,
            "PUT",
            &format!("/api/v1/admin/catalog/products/{pid}/prices"),
            Some(json!({"prices":[{"currency":"EUR","cycle":"monthly","amount":"9.00"}]})),
            &admin.h(),
        )
        .await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
        pid
    }

    let plain = mk(&app, &admin, gid, "Plain Pack", false).await;
    let featured = mk(&app, &admin, gid, "Star Pack", true).await;

    let cat = call(&app, "GET", "/api/v1/catalog", None, &[]).await;
    assert_eq!(cat.status, StatusCode::OK, "{:?}", cat.body);
    let items = cat.body["products"].as_array().unwrap();
    let ours: Vec<_> = items
        .iter()
        .filter(|p| p["id"] == plain || p["id"] == featured)
        .collect();
    assert_eq!(ours.len(), 2, "{:?}", items);
    assert_eq!(ours[0]["id"], featured);
    assert_eq!(ours[0]["featured"], true);
    assert_eq!(ours[1]["id"], plain);
    assert_eq!(ours[1]["featured"], false);

    // Toggle off via PATCH; public order returns to name/sort defaults within the pair.
    let r = call(
        &app,
        "PATCH",
        &format!("/api/v1/admin/catalog/products/{featured}"),
        Some(json!({"featured": false})),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["featured"], false);

    let cat = call(&app, "GET", "/api/v1/catalog", None, &[]).await;
    let items = cat.body["products"].as_array().unwrap();
    assert!(!items
        .iter()
        .any(|p| p["id"] == featured && p["featured"] == true));
}
