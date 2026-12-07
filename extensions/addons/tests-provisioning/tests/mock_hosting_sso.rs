//! HestiaCP and Enhance client SSO login URL resolution (template, plugin, API).
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::response::IntoResponse;
use axum::Router;
use pelty_provisioning::{ProvisionError, ServerConn, ServiceCtx};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
struct Mock {
    log: Arc<Mutex<Vec<(String, String, Value, String)>>>,
    routes: Arc<Vec<(String, String, u16, Value)>>,
}

async fn handler(
    State(m): State<Mock>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    let auth = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let path = uri
        .path_and_query()
        .map(|p| p.as_str().to_string())
        .unwrap_or_default();
    let b: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    m.log
        .lock()
        .unwrap()
        .push((method.to_string(), path.clone(), b, auth));
    for (rm, rp, st, rb) in m.routes.iter() {
        if rm == method.as_str() && path.starts_with(rp.as_str()) {
            return (StatusCode::from_u16(*st).unwrap(), axum::Json(rb.clone())).into_response();
        }
    }
    (
        StatusCode::NOT_FOUND,
        axum::Json(json!({"message": "no route"})),
    )
        .into_response()
}

async fn start(routes: Vec<(&str, &str, u16, Value)>) -> (Mock, String) {
    let m = Mock {
        log: Default::default(),
        routes: Arc::new(
            routes
                .into_iter()
                .map(|(a, b, c, d)| (a.to_string(), b.to_string(), c, d))
                .collect(),
        ),
    };
    let app = Router::new().fallback(handler).with_state(m.clone());
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    (m, format!("http://{addr}"))
}

fn svc(remote: Option<&str>, data: Value) -> ServiceCtx {
    ServiceCtx {
        service_id: "0b7a5f0e-1111-2222-3333-444455556666".into(),
        customer_email: "alice@example.com".into(),
        customer_first_name: "Alice".into(),
        customer_last_name: "Doe".into(),
        product_config: json!({}),
        custom_fields: json!({}),
        remote_id: remote.map(str::to_string),
        module_data: data,
        suspend_reason: String::new(),
    }
}

#[tokio::test]
async fn hestia_sso_login_template_plugin_and_fallback() {
    let (m, url) = start(vec![
        ("GET", "/sso?", 200, json!({"token": "hestia-tok"})),
        (
            "GET",
            "/custom-sso?",
            200,
            json!({"redirect": "https://panel.example/hestia-sso/xyz"}),
        ),
    ])
    .await;
    let reg = pelty_addon_tests_provisioning::builtins();
    let h = reg.get("hestia").unwrap();
    let with_user = svc(Some("alice1"), json!({ "username": "alice1" }));
    let base = ServerConn {
        base_url: url.clone(),
        api_key: "access:secret".into(),
        config: json!({}),
    };
    assert_eq!(
        h.sso_url(&base, &with_user, "ignored")
            .await
            .unwrap()
            .unwrap(),
        format!("{url}/login/")
    );
    let plugin = ServerConn {
        base_url: url.clone(),
        api_key: "access:secret".into(),
        config: json!({ "sso_secret": "shared-secret" }),
    };
    assert_eq!(
        h.sso_url(&plugin, &with_user, "x").await.unwrap().unwrap(),
        format!("{url}/sso-login?token=hestia-tok")
    );
    let hit = m
        .log
        .lock()
        .unwrap()
        .iter()
        .find(|(me, path, _, _)| me == "GET" && path.starts_with("/sso?"))
        .cloned()
        .expect("plugin SSO GET");
    assert!(hit.1.contains("sso_secret=shared-secret"));
    assert!(hit.1.contains("user=alice1"));
    let custom = ServerConn {
        base_url: url.clone(),
        api_key: "k".into(),
        config: json!({ "sso_secret": "s", "sso_path": "/custom-sso" }),
    };
    assert_eq!(
        h.sso_url(&custom, &with_user, "x").await.unwrap().unwrap(),
        "https://panel.example/hestia-sso/xyz"
    );
    let templated = ServerConn {
        base_url: url,
        api_key: "k".into(),
        config: json!({
            "sso_secret": "ignored",
            "sso_url": "{base_url}/consume?t={token}&u={remote_id}"
        }),
    };
    assert_eq!(
        h.sso_url(&templated, &with_user, "TOK")
            .await
            .unwrap()
            .unwrap(),
        format!(
            "{}/consume?t=TOK&u=alice1",
            templated.base_url.trim_end_matches('/')
        )
    );
    assert!(matches!(
        h.sso_url(&plugin, &svc(None, json!({})), "x").await,
        Err(ProvisionError::Config(_))
    ));
}

#[tokio::test]
async fn enhance_sso_api_template_plugin_and_fallback() {
    let (m, url) = start(vec![
        (
            "GET",
            "/api/orgs/c1/members/m1/sso",
            200,
            json!("https://panel/sso/enhance"),
        ),
        ("GET", "/sso?", 200, json!({"token": "plug"})),
    ])
    .await;
    let reg = pelty_addon_tests_provisioning::builtins();
    let e = reg.get("enhance").unwrap();
    let s = svc(
        Some("c1"),
        json!({ "member_id": "m1", "subscription_id": "44" }),
    );
    let base = ServerConn {
        base_url: url.clone(),
        api_key: "k".into(),
        config: json!({ "org_id": "master" }),
    };
    assert_eq!(
        e.sso_url(&base, &s, "ignored").await.unwrap().unwrap(),
        "https://panel/sso/enhance"
    );
    let hit = m
        .log
        .lock()
        .unwrap()
        .iter()
        .find(|(me, path, _, _)| me == "GET" && path.contains("/members/m1/sso"))
        .cloned()
        .expect("Enhance SSO API");
    assert_eq!(hit.3, "Bearer k");
    let templated = ServerConn {
        base_url: url.clone(),
        api_key: "k".into(),
        config: json!({
            "org_id": "master",
            "sso_url": "{base_url}/pelty?t={token}"
        }),
    };
    assert_eq!(
        e.sso_url(&templated, &s, "TPL")
            .await
            .unwrap()
            .unwrap(),
        format!("{url}/pelty?t=TPL")
    );
    let (m2, url2) = start(vec![
        ("GET", "/api/orgs/c1/members/m1/sso", 200, json!(null)),
        ("GET", "/sso?", 200, json!({"token": "plug"})),
    ])
    .await;
    let plugin_srv = ServerConn {
        base_url: url2.clone(),
        api_key: "k".into(),
        config: json!({ "org_id": "master", "sso_secret": "sec" }),
    };
    assert_eq!(
        e.sso_url(&plugin_srv, &s, "x").await.unwrap().unwrap(),
        format!("{url2}/sso-login?token=plug")
    );
    drop(m2);
    let (m3, url3) = start(vec![(
        "GET",
        "/api/orgs/c1/members/m1/sso",
        200,
        json!(null),
    )])
    .await;
    let fallback_srv = ServerConn {
        base_url: url3.clone(),
        api_key: "k".into(),
        config: json!({ "org_id": "master" }),
    };
    assert_eq!(
        e.sso_url(&fallback_srv, &s, "x").await.unwrap().unwrap(),
        format!("{url3}/login")
    );
    drop(m3);
}