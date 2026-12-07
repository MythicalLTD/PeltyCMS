//! Sandbox mock HTTP tests for SpamExperts / Mail Assure filtering.
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::response::IntoResponse;
use axum::Router;
use pelty_addon_provisioning_spamexperts::spamexperts::SpamExperts;
use pelty_provisioning::{
    run, run_custom, ProvisionError, ProvisioningModule, ServerConn, ServiceCtx,
};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug)]
struct Hit {
    method: String,
    path: String,
    headers: HeaderMap,
    body: String,
}

#[derive(Clone)]
struct Mock {
    log: Arc<Mutex<Vec<Hit>>>,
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
    m.log.lock().unwrap().push(Hit {
        method: method.to_string(),
        path: path.clone(),
        headers,
        body: String::from_utf8_lossy(&body).into_owned(),
    });
    if method != Method::GET {
        return (
            StatusCode::METHOD_NOT_ALLOWED,
            axum::Json(json!({"messages":{"error":["GET only"]},"result":false})),
        )
            .into_response();
    }
    if path.starts_with("/api/auth/getrole/") {
        return (StatusCode::OK, axum::Json(json!({"result":"admin"}))).into_response();
    }
    if path.contains("/api/domain/add/") {
        return (
            StatusCode::OK,
            axum::Json(json!({"messages":{"success":["Domain added"]},"result":true})),
        )
            .into_response();
    }
    if path.contains("/api/domain/setproducts/") {
        return (
            StatusCode::OK,
            axum::Json(json!({"messages":{"success":["ok"]},"result":true})),
        )
            .into_response();
    }
    if path.contains("/api/domain/getroute/") {
        return (
            StatusCode::OK,
            axum::Json(json!({"result":["mail.alice.example"],"messages":{"success":[]}})),
        )
            .into_response();
    }
    if path.contains("/api/domain/edit/") {
        return (
            StatusCode::OK,
            axum::Json(json!({"messages":{"success":["updated"]},"result":true})),
        )
            .into_response();
    }
    if path.contains("/api/domain/filtering/") {
        return (
            StatusCode::OK,
            axum::Json(json!({"messages":{"success":["filtering updated"]},"result":true})),
        )
            .into_response();
    }
    if path.contains("/api/domain/remove/") {
        return (
            StatusCode::OK,
            axum::Json(json!({"messages":{"success":["removed"]},"result":true})),
        )
            .into_response();
    }
    if path.contains("/api/authticket/create/") {
        return (
            StatusCode::OK,
            axum::Json(
                json!({"result":"ticket40charsabcdefghijklmnopqrstuvwx","messages":{"success":[]}}),
            ),
        )
            .into_response();
    }
    (
        StatusCode::NOT_FOUND,
        axum::Json(json!({"messages":{"error":["no route"]},"result":false})),
    )
        .into_response()
}

async fn start() -> (Arc<Mutex<Vec<Hit>>>, String) {
    let m = Mock {
        log: Arc::default(),
    };
    let app = Router::new().fallback(handler).with_state(m.clone());
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    (m.log, format!("http://{addr}"))
}

fn conn(url: &str) -> ServerConn {
    ServerConn {
        base_url: url.into(),
        api_key: "se-secret".into(),
        config: json!({
            "username": "admin@example.com",
            "panel_url": "https://login.antispamcloud.com"
        }),
    }
}

fn svc(remote: Option<&str>, data: Value) -> ServiceCtx {
    ServiceCtx {
        service_id: "0b7a5f0e-1111-2222-3333-444455556666".into(),
        customer_email: "alice@example.com".into(),
        customer_first_name: "Alice".into(),
        customer_last_name: "Doe".into(),
        product_config: json!({
            "destination": "mail.alice.example",
            "incoming": "1",
            "outgoing": "0"
        }),
        custom_fields: json!({ "domain": "alice.example" }),
        remote_id: remote.map(str::to_string),
        module_data: data,
        suspend_reason: String::new(),
    }
}

fn hits(log: &Arc<Mutex<Vec<Hit>>>) -> Vec<Hit> {
    log.lock().unwrap().clone()
}

fn find_path<'a>(h: &'a [Hit], needle: &str) -> &'a Hit {
    h.iter()
        .find(|x| x.path.contains(needle))
        .unwrap_or_else(|| {
            panic!(
                "no path containing {needle} in {:?}",
                h.iter().map(|x| x.path.clone()).collect::<Vec<_>>()
            )
        })
}

#[tokio::test]
async fn spamexperts_lifecycle_against_mock() {
    let (log, url) = start().await;
    let m = SpamExperts;
    let c = conn(&url);

    m.test_connection(&c).await.unwrap();
    {
        let h = hits(&log);
        let auth = &find_path(&h, "/api/auth/getrole/").headers["authorization"];
        // admin@example.com:se-secret
        assert_eq!(
            auth.to_str().unwrap(),
            "Basic YWRtaW5AZXhhbXBsZS5jb206c2Utc2VjcmV0"
        );
    }

    let made = run(&m, "create", &c, &svc(None, json!({})))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(made.remote_id, "alice.example");
    {
        let h = hits(&log);
        let add = find_path(&h, "/api/domain/add/");
        assert!(add.path.contains("alice.example"));
        assert!(add.path.contains("mail.alice.example") || add.path.contains("%22mail"));
    }

    let s = svc(Some("alice.example"), made.module_data.clone());
    run(&m, "suspend", &c, &s).await.unwrap();
    {
        let h = hits(&log);
        assert!(find_path(&h, "/filtering/disable/")
            .path
            .contains("alice.example"));
    }
    run(&m, "unsuspend", &c, &s).await.unwrap();
    {
        let h = hits(&log);
        assert!(find_path(&h, "/filtering/enable/")
            .path
            .contains("alice.example"));
    }

    let st = run_custom(&m, "status", &c, &s, &json!({})).await.unwrap();
    assert_eq!(st["destinations"][0], "mail.alice.example");

    run_custom(
        &m,
        "set_destinations",
        &c,
        &s,
        &json!({"destinations": ["mx1.alice.example", "mx2.alice.example"]}),
    )
    .await
    .unwrap();
    {
        let h = hits(&log);
        assert!(find_path(&h, "/api/domain/edit/")
            .path
            .contains("destinations"));
    }

    let login = run_custom(&m, "login", &c, &s, &json!({})).await.unwrap();
    assert!(login["url"]
        .as_str()
        .unwrap()
        .starts_with("https://login.antispamcloud.com/?authticket="));

    let sso = m.sso_url(&c, &s, "tok").await.unwrap().unwrap();
    assert!(sso.contains("authticket="));

    run(&m, "change_package", &c, &s).await.unwrap();
    run(&m, "terminate", &c, &s).await.unwrap();
    {
        let h = hits(&log);
        assert!(find_path(&h, "/api/domain/remove/")
            .path
            .contains("alice.example"));
    }
}

#[tokio::test]
async fn missing_api_password_is_config_error() {
    let c = ServerConn {
        base_url: "https://api.antispamcloud.test".into(),
        api_key: "".into(),
        config: json!({"username": "admin"}),
    };
    let m = SpamExperts;
    assert!(matches!(
        m.test_connection(&c).await,
        Err(ProvisionError::Config(_))
    ));
}

async fn start_rejecting() -> String {
    async fn handler(
        State(_m): State<Mock>,
        _method: Method,
        _uri: Uri,
        _headers: HeaderMap,
        _body: Bytes,
    ) -> impl IntoResponse {
        (
            StatusCode::OK,
            axum::Json(json!({
                "messages": {"error": ["domain already exists"]},
                "result": false
            })),
        )
            .into_response()
    }
    let m = Mock {
        log: Arc::default(),
    };
    let app = Router::new().fallback(handler).with_state(m);
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    format!("http://{addr}")
}

#[tokio::test]
async fn api_result_false_is_rejected() {
    let url = start_rejecting().await;
    let c = conn(&url);
    let m = SpamExperts;
    assert!(matches!(
        run(&m, "create", &c, &svc(None, json!({}))).await,
        Err(ProvisionError::Rejected { status: 422, .. })
    ));
}

#[test]
fn module_info_and_actions() {
    let m = SpamExperts;
    let info = m.info();
    assert_eq!(info.id, "spamexperts");
    assert!(info.server_fields.iter().any(|f| f.key == "username"));
    assert_eq!(m.custom_actions(), &["status", "set_destinations", "login"]);
}
