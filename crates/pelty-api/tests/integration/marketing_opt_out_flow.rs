//! Marketing email opt-in/opt-out: client prefs, admin visibility, campaign exclusion.
use crate::common;
use axum::http::StatusCode;
use common::*;
use serde_json::json;

async fn customer_id(app: &axum::Router, s: &Sess) -> String {
    call(app, "GET", "/api/v1/client/profile", None, &s.h())
        .await
        .body["id"]
        .as_str()
        .unwrap()
        .to_string()
}

#[tokio::test]
async fn email_prefs_and_marketing_endpoint_stay_synced() {
    let (app, st) = app().await;
    let c = sess(&app, &st, "customer").await;
    let id = customer_id(&app, &c).await;

    let prefs = call(
        &app,
        "GET",
        "/api/v1/client/email-preferences",
        None,
        &c.h(),
    )
    .await;
    assert_eq!(prefs.status, StatusCode::OK, "{:?}", prefs.body);
    assert_eq!(prefs.body["marketing"], true);
    assert_eq!(
        call(&app, "GET", "/api/v1/client/marketing", None, &c.h())
            .await
            .body["opt_out"],
        false
    );

    let r = call(
        &app,
        "PUT",
        "/api/v1/client/email-preferences",
        Some(json!({"invoices": true, "services": true, "support": true, "marketing": false})),
        &c.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["marketing"], false);
    assert_eq!(
        call(&app, "GET", "/api/v1/client/marketing", None, &c.h())
            .await
            .body["opt_out"],
        true
    );

    let admin = sess(&app, &st, "admin").await;
    let detail = call(
        &app,
        "GET",
        &format!("/api/v1/admin/customers/{id}"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(detail.status, StatusCode::OK, "{:?}", detail.body);
    assert_eq!(detail.body["customer"]["marketing_opt_out"], true);

    let ws = call(
        &app,
        "GET",
        &format!("/api/v1/admin/customers/{id}/workspace"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(ws.status, StatusCode::OK, "{:?}", ws.body);
    assert_eq!(ws.body["customer"]["marketing_opt_out"], true);

    // Staff opt the client back in.
    let patch = call(
        &app,
        "PATCH",
        &format!("/api/v1/admin/customers/{id}"),
        Some(json!({"marketing_opt_out": false})),
        &admin.h(),
    )
    .await;
    assert_eq!(patch.status, StatusCode::OK, "{:?}", patch.body);
    assert_eq!(patch.body["marketing_opt_out"], false);
    assert_eq!(
        call(&app, "GET", "/api/v1/client/marketing", None, &c.h())
            .await
            .body["opt_out"],
        false
    );
    assert_eq!(
        call(
            &app,
            "GET",
            "/api/v1/client/email-preferences",
            None,
            &c.h()
        )
        .await
        .body["marketing"],
        true
    );

    // Dedicated marketing endpoint keeps email prefs in sync too.
    assert_eq!(
        call(
            &app,
            "PUT",
            "/api/v1/client/marketing",
            Some(json!({"opt_out": true})),
            &c.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    assert_eq!(
        call(
            &app,
            "GET",
            "/api/v1/client/email-preferences",
            None,
            &c.h()
        )
        .await
        .body["marketing"],
        false
    );
}

#[tokio::test]
async fn opted_out_clients_excluded_from_campaign_preview() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let ah = admin.h();
    let a = sess(&app, &st, "customer").await;
    let b = sess(&app, &st, "customer").await;
    let g = call(
        &app,
        "POST",
        "/api/v1/admin/client-groups",
        Some(json!({"name": format!("mkt{}", &uuid::Uuid::new_v4().simple().to_string()[..8])})),
        &ah,
    )
    .await;
    assert_eq!(g.status, StatusCode::OK, "{:?}", g.body);
    let gid = g.body["group"]["id"].as_str().unwrap().to_string();
    for s in [&a, &b] {
        let id = customer_id(&app, s).await;
        assert!(call(
            &app,
            "POST",
            &format!("/api/v1/admin/customers/{id}/group"),
            Some(json!({"group_id": gid})),
            &ah,
        )
        .await
        .status
        .is_success());
    }

    let seg = json!({"client_group_id": gid});
    assert_eq!(
        call(
            &app,
            "POST",
            "/api/v1/admin/campaigns/preview",
            Some(seg.clone()),
            &ah
        )
        .await
        .body["recipients"],
        2
    );

    // Opt out via email preferences (not the dedicated marketing route).
    assert_eq!(
        call(
            &app,
            "PUT",
            "/api/v1/client/email-preferences",
            Some(json!({"invoices": true, "services": true, "support": true, "marketing": false})),
            &b.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    assert_eq!(
        call(
            &app,
            "POST",
            "/api/v1/admin/campaigns/preview",
            Some(seg),
            &ah
        )
        .await
        .body["recipients"],
        1
    );
}
