//! Sandbox mock HTTP tests for MailChannels inbound filtering.
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::response::IntoResponse;
use axum::Router;
use pelty_addon_provisioning_mailchannels::mailchannels::MailChannels;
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
    match (method.as_str(), path.as_str()) {
        ("GET", p) if p.starts_with("/subscriptions") => {
            (StatusCode::OK, axum::Json(json!([{"handle": "sub-1"}]))).into_response()
        }
        ("POST", p) if p.starts_with("/domains") => (
            StatusCode::CREATED,
            axum::Json(json!({
                "domain": "alice.example",
                "subscriptionHandle": "sub-1",
                "admins": ["alice@example.com"],
                "aliases": [],
                "downstreamAddresses": [{
                    "priority": 10, "weight": 10, "port": 25, "target": "mail.alice.example."
                }],
                "settings": {"abusePolicy": "quarantine"}
            })),
        )
            .into_response(),
        ("GET", p) if p == "/domains/alice.example" => (
            StatusCode::OK,
            axum::Json(json!({
                "domain": "alice.example",
                "downstreamAddresses": [{
                    "priority": 10, "weight": 10, "port": 25, "target": "mail.alice.example."
                }],
                "settings": {"abusePolicy": "quarantine"}
            })),
        )
            .into_response(),
        ("PUT", p) if p == "/domains/alice.example/downstream-address" => {
            (StatusCode::CREATED, axum::Json(json!({"records": []}))).into_response()
        }
        ("GET", p) if p == "/domains/alice.example/login-link" => (
            StatusCode::OK,
            axum::Json(json!({"loginLink": "https://console.mailchannels.net/login?t=abc"})),
        )
            .into_response(),
        ("DELETE", p) if p == "/domains/alice.example" => StatusCode::NO_CONTENT.into_response(),
        _ => (
            StatusCode::NOT_FOUND,
            axum::Json(json!({"errors": ["no route"]})),
        )
            .into_response(),
    }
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
        api_key: "mc-test-key".into(),
        config: json!({}),
    }
}

fn svc(remote: Option<&str>, data: Value) -> ServiceCtx {
    ServiceCtx {
        service_id: "0b7a5f0e-1111-2222-3333-444455556666".into(),
        customer_email: "alice@example.com".into(),
        customer_first_name: "Alice".into(),
        customer_last_name: "Doe".into(),
        product_config: json!({
            "subscription_handle": "sub-1",
            "downstream_host": "mail.alice.example",
            "abuse_policy": "quarantine"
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

fn find<'a>(h: &'a [Hit], method: &str, prefix: &str) -> &'a Hit {
    h.iter()
        .find(|x| x.method == method && x.path.starts_with(prefix))
        .unwrap_or_else(|| {
            panic!(
                "no {method} {prefix} in {:?}",
                h.iter()
                    .map(|x| format!("{} {}", x.method, x.path))
                    .collect::<Vec<_>>()
            )
        })
}

#[tokio::test]
async fn mailchannels_lifecycle_against_mock() {
    let (log, url) = start().await;
    let m = MailChannels;
    let c = conn(&url);

    m.test_connection(&c).await.unwrap();
    assert_eq!(
        find(&hits(&log), "GET", "/subscriptions").headers["x-api-key"],
        "mc-test-key"
    );

    let made = run(&m, "create", &c, &svc(None, json!({})))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(made.remote_id, "alice.example");
    let body: Value = serde_json::from_str(&find(&hits(&log), "POST", "/domains").body).unwrap();
    assert_eq!(body["subscriptionHandle"], "sub-1");
    assert_eq!(
        body["downstreamAddresses"][0]["target"],
        "mail.alice.example."
    );
    assert_eq!(body["admins"][0], "alice@example.com");

    let s = svc(Some("alice.example"), made.module_data.clone());
    run(&m, "suspend", &c, &s).await.unwrap();
    let sus: Value =
        serde_json::from_str(&find(&hits(&log), "PUT", "/domains/alice.example/downstream").body)
            .unwrap();
    assert_eq!(sus["records"], json!([]));

    run(&m, "unsuspend", &c, &s).await.unwrap();
    let st = run_custom(&m, "status", &c, &s, &json!({})).await.unwrap();
    assert_eq!(st["domain"], "alice.example");

    let link = run_custom(&m, "login_link", &c, &s, &json!({}))
        .await
        .unwrap();
    assert!(link["url"].as_str().unwrap().contains("mailchannels"));

    let sso = m.sso_url(&c, &s, "tok").await.unwrap().unwrap();
    assert!(sso.contains("login"));

    run_custom(
        &m,
        "set_downstream",
        &c,
        &s,
        &json!({"downstream_host": "mx2.alice.example", "downstream_port": 587}),
    )
    .await
    .unwrap();

    run(&m, "terminate", &c, &s).await.unwrap();
    assert!(hits(&log)
        .iter()
        .any(|h| h.method == "DELETE" && h.path == "/domains/alice.example"));
}

#[tokio::test]
async fn missing_api_key_is_config_error() {
    let c = ServerConn {
        base_url: "https://api.mailchannels.test".into(),
        api_key: "   ".into(),
        config: json!({}),
    };
    let m = MailChannels;
    assert!(matches!(
        m.test_connection(&c).await,
        Err(ProvisionError::Config(_))
    ));
}

#[tokio::test]
async fn checkout_downstream_port_is_sent_on_create() {
    let (log, url) = start().await;
    let m = MailChannels;
    let c = conn(&url);
    let mut s = svc(None, json!({}));
    s.custom_fields["downstream_port"] = json!(587);
    let made = run(&m, "create", &c, &s).await.unwrap().unwrap();
    assert_eq!(made.remote_id, "alice.example");
    let body: Value = serde_json::from_str(&find(&hits(&log), "POST", "/domains").body).unwrap();
    assert_eq!(body["downstreamAddresses"][0]["port"], 587);
}

#[test]
fn module_info_and_actions() {
    let m = MailChannels;
    let info = m.info();
    assert_eq!(info.id, "mailchannels");
    assert!(info
        .product_fields
        .iter()
        .any(|f| f.key == "subscription_handle" && f.required));
    assert_eq!(
        m.custom_actions(),
        &["status", "set_downstream", "login_link"]
    );
}
