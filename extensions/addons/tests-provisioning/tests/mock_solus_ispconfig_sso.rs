//! SolusVM, SolusIO (SolusVM 2), and ISPConfig client SSO login URLs.
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::response::IntoResponse;
use axum::Router;
use pelty_provisioning::{run_custom, ProvisionError, ServerConn, ServiceCtx};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug)]
struct Req {
    method: String,
    path: String,
    body: String,
    headers: HeaderMap,
}

#[derive(Clone, Default)]
struct Mock {
    log: Arc<Mutex<Vec<Req>>>,
    routes: Arc<Vec<(String, String, u16, Value)>>,
}

async fn handler(
    State(m): State<Mock>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    let path = uri
        .path_and_query()
        .map(|p| p.as_str().to_string())
        .unwrap_or_default();
    m.log.lock().unwrap().push(Req {
        method: method.to_string(),
        path: path.clone(),
        body: String::from_utf8_lossy(&body).into_owned(),
        headers,
    });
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

fn conn(url: &str, key: &str, config: Value) -> ServerConn {
    ServerConn {
        base_url: url.into(),
        api_key: key.into(),
        config,
    }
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

fn reqs(m: &Mock) -> Vec<Req> {
    m.log.lock().unwrap().clone()
}

#[tokio::test]
async fn solusvm_sso_client_key_login_and_template() {
    let (m, url) = start(vec![(
        "POST",
        "/api/admin/command.php",
        200,
        json!({
            "status": "success",
            "hasha": "aaa111",
            "hashb": "bbb222",
            "statusmsg": ""
        }),
    )])
    .await;
    let reg = pelty_addon_tests_provisioning::builtins();
    let mo = reg.get("solusvm").unwrap();
    let sv = svc(Some("17"), json!({ "username": "alice1" }));
    let plain = conn(&url, "apiid:apikey", json!({}));
    let login = mo.sso_url(&plain, &sv, "ignored").await.unwrap().unwrap();
    assert_eq!(login, format!("{url}/auth.php?_a=aaa111&_b=bbb222"));
    let hit = reqs(&m)
        .into_iter()
        .find(|r| r.path == "/api/admin/command.php")
        .expect("client-key-login");
    assert!(
        hit.body.contains("action=client-key-login")
            && hit.body.contains("vserverid=17")
            && hit.body.contains("forward=1")
            && hit.body.contains("username=alice1")
            && hit.body.contains("rdtype=json"),
        "{}",
        hit.body
    );
    let staff = run_custom(mo.as_ref(), "login", &plain, &sv, &json!({}))
        .await
        .unwrap();
    assert_eq!(staff["url"], format!("{url}/auth.php?_a=aaa111&_b=bbb222"));
    let templated = conn(
        &url,
        "apiid:apikey",
        json!({ "sso_url": "{base_url}/consume?rid={remote_id}&t={token}" }),
    );
    assert_eq!(
        mo.sso_url(&templated, &sv, "PELTOK")
            .await
            .unwrap()
            .unwrap(),
        format!("{url}/consume?rid=17&t=PELTOK")
    );
    assert_eq!(
        reqs(&m)
            .iter()
            .filter(|r| r.body.contains("action=client-key-login"))
            .count(),
        2,
        "template short-circuits API"
    );
}

#[tokio::test]
async fn solusio_sso_one_time_token_and_template() {
    let (m, url) = start(vec![(
        "POST",
        "/api/v1/users/7/tokens",
        201,
        json!({ "data": { "access_token": "ot-tok-xyz", "token_type": "Bearer" } }),
    )])
    .await;
    let reg = pelty_addon_tests_provisioning::builtins();
    let mo = reg.get("solusio").unwrap();
    let sv = svc(Some("88"), json!({ "user_id": 7 }));
    let plain = conn(&url, "tok", json!({}));
    let login = mo.sso_url(&plain, &sv, "ignored").await.unwrap().unwrap();
    assert_eq!(login, format!("{url}/auth/by_token/ot-tok-xyz"));
    let hit = reqs(&m)
        .into_iter()
        .find(|r| r.method == "POST" && r.path == "/api/v1/users/7/tokens")
        .expect("create user token");
    assert_eq!(hit.headers["authorization"], "Bearer tok");
    let body: Value = serde_json::from_str(&hit.body).unwrap();
    assert_eq!(body, json!({ "is_one_time": true }));
    let staff = run_custom(mo.as_ref(), "login", &plain, &sv, &json!({}))
        .await
        .unwrap();
    assert_eq!(staff["url"], format!("{url}/auth/by_token/ot-tok-xyz"));
    let templated = conn(
        &url,
        "tok",
        json!({ "sso_url": "{base_url}/ext?t={token}&rid={remote_id}" }),
    );
    assert_eq!(
        mo.sso_url(&templated, &sv, "T").await.unwrap().unwrap(),
        format!("{url}/ext?t=T&rid=88")
    );
    assert!(matches!(
        mo.sso_url(&plain, &svc(Some("88"), json!({})), "x").await,
        Err(ProvisionError::Config(_))
    ));
}

#[tokio::test]
async fn ispconfig_sso_template_and_login_fallback() {
    let (_m, url) = start(vec![]).await;
    let reg = pelty_addon_tests_provisioning::builtins();
    let mo = reg.get("ispconfig").unwrap();
    let sv = svc(
        Some("alice1"),
        json!({ "client_id": "7", "domain_id": "9" }),
    );
    let plain = conn(&url, "rpw", json!({ "username": "remote" }));
    assert_eq!(
        mo.sso_url(&plain, &sv, "ignored").await.unwrap().unwrap(),
        format!("{url}/login/")
    );
    let staff = run_custom(mo.as_ref(), "login", &plain, &sv, &json!({}))
        .await
        .unwrap();
    assert_eq!(staff["url"], format!("{url}/login/"));
    let templated = conn(
        &url,
        "rpw",
        json!({
            "username": "remote",
            "sso_url": "{base_url}/pelty-sso?u={remote_id}&t={token}"
        }),
    );
    assert_eq!(
        mo.sso_url(&templated, &sv, "ISP").await.unwrap().unwrap(),
        format!("{url}/pelty-sso?u=alice1&t=ISP")
    );
}
