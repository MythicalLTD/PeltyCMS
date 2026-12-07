//! New provisioning modules against in-process mock servers (never a real
//! panel or cloud). Each test asserts the exact requests sent.
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::response::IntoResponse;
use axum::Router;
use pelty_provisioning::{run, run_custom, ProvisionError, ServerConn, ServiceCtx};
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
            let mut res =
                (StatusCode::from_u16(*st).unwrap(), axum::Json(rb.clone())).into_response();
            // Keystone puts the token only in X-Subject-Token.
            if path.contains("/auth/tokens") {
                res.headers_mut()
                    .insert("x-subject-token", "KS-TOKEN".parse().unwrap());
            }
            return res;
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

fn svc(config: Value, remote: Option<&str>, data: Value) -> ServiceCtx {
    ServiceCtx {
        service_id: "0b7a5f0e-1111-2222-3333-444455556666".into(),
        customer_email: "alice@example.com".into(),
        customer_first_name: "Alice".into(),
        customer_last_name: "Doe".into(),
        product_config: config,
        custom_fields: json!({ "domain": "alice.example" }),
        remote_id: remote.map(str::to_string),
        module_data: data,
        suspend_reason: String::new(),
    }
}

fn reqs(m: &Mock) -> Vec<Req> {
    m.log.lock().unwrap().clone()
}

fn find<'a>(r: &'a [Req], method: &str, prefix: &str) -> &'a Req {
    r.iter()
        .find(|x| x.method == method && x.path.starts_with(prefix))
        .unwrap_or_else(|| {
            panic!(
                "no {method} {prefix} in {:?}",
                r.iter()
                    .map(|x| format!("{} {}", x.method, x.path))
                    .collect::<Vec<_>>()
            )
        })
}

#[test]
fn registry_lists_all_new_modules_with_actions() {
    let reg = pelty_addon_tests_provisioning::builtins();
    let ids: Vec<&str> = reg.list().iter().map(|m| m.id).collect();
    for id in [
        "proxmox",
        "cpanel",
        "plesk",
        "directadmin",
        "cyberpanel",
        "hestia",
        "ispconfig",
        "hetzner_cloud",
        "digitalocean",
        "vultr",
        "linode",
        "virtualizor",
        "solusvm",
        "amp",
        "docker",
        "openstack",
        "ssl_reseller",
        "mailchannels",
        "spamexperts",
        "licensing",
        "pterodactyl",
        "pelican",
        "softaculous",
    ] {
        assert!(ids.contains(&id), "missing {id}");
    }
    let px = reg.list().into_iter().find(|m| m.id == "proxmox").unwrap();
    assert!(px.actions.contains(&"console"));
    for m in reg.list() {
        for f in m.server_fields.iter().chain(m.product_fields.iter()) {
            assert!(
                f.label.starts_with("provisioning.field."),
                "{} {}",
                m.id,
                f.key
            );
        }
    }
}

#[tokio::test]
async fn proxmox_lxc_lifecycle_and_console() {
    let (m, url) = start(vec![
        (
            "GET",
            "/api2/json/version",
            200,
            json!({"data": {"version": "8.2"}}),
        ),
        (
            "GET",
            "/api2/json/cluster/nextid",
            200,
            json!({"data": "105"}),
        ),
        (
            "POST",
            "/api2/json/nodes/pve1/lxc/105/status",
            200,
            json!({"data": "UPID:x"}),
        ),
        (
            "POST",
            "/api2/json/nodes/pve1/lxc/105/vncproxy",
            200,
            json!({"data": {"port": "5900", "ticket": "PVEVNC:abc"}}),
        ),
        (
            "POST",
            "/api2/json/nodes/pve1/lxc",
            200,
            json!({"data": "UPID:create"}),
        ),
        (
            "PUT",
            "/api2/json/nodes/pve1/lxc/105/",
            200,
            json!({"data": null}),
        ),
        (
            "DELETE",
            "/api2/json/nodes/pve1/lxc/105",
            200,
            json!({"data": "UPID:del"}),
        ),
        (
            "GET",
            "/api2/json/nodes/pve1/lxc/105/status/current",
            200,
            json!({"data": {"status": "running", "cpu": 0.1, "mem": 100, "maxmem": 1000}}),
        ),
    ])
    .await;
    let reg = pelty_addon_tests_provisioning::builtins();
    let p = reg.get("proxmox").unwrap();
    let c = conn(&url, "root@pam!pelty=secret-uuid", json!({"node": "pve1"}));
    p.test_connection(&c).await.unwrap();
    let cfg = json!({"type": "lxc", "ostemplate": "local:vztmpl/debian-12.tar.zst", "storage": "local-lvm", "cores": 2, "memory": "2048", "disk": 20});
    let created = run(p.as_ref(), "create", &c, &svc(cfg.clone(), None, json!({})))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(created.remote_id, "105");
    assert_eq!(created.module_data["node"], "pve1");
    assert_eq!(created.module_data["type"], "lxc");
    let r = reqs(&m);
    let mk = find(&r, "POST", "/api2/json/nodes/pve1/lxc");
    assert_eq!(
        mk.headers["authorization"],
        "PVEAPIToken=root@pam!pelty=secret-uuid"
    );
    let b: Value = serde_json::from_str(&mk.body).unwrap();
    assert_eq!(b["vmid"], 105);
    assert_eq!(b["rootfs"], "local-lvm:20");
    assert_eq!(b["memory"], 2048);
    assert_eq!(b["cores"], 2);
    assert_eq!(b["hostname"], "alice.example");
    let s = svc(cfg.clone(), Some("105"), created.module_data.clone());
    run(p.as_ref(), "suspend", &c, &s).await.unwrap();
    run(p.as_ref(), "unsuspend", &c, &s).await.unwrap();
    let out = run_custom(p.as_ref(), "console", &c, &s, &json!({}))
        .await
        .unwrap();
    assert!(
        out["url"].as_str().unwrap().contains("console=lxc")
            && out["url"].as_str().unwrap().contains("vmid=105")
    );
    assert_eq!(
        p.sso_url(&c, &s, "pelty").await.unwrap().unwrap(),
        out["url"].as_str().unwrap()
    );
    let templated = conn(
        &url,
        "root@pam!pelty=secret-uuid",
        json!({
            "node": "pve1",
            "sso_url": "{base_url}/gate?vm={remote_id}&token={token}"
        }),
    );
    assert_eq!(
        p.sso_url(&templated, &s, "SSO").await.unwrap().unwrap(),
        format!("{url}/gate?vm=105&token=SSO")
    );
    let usage = p.usage(&c, &s).await.unwrap().unwrap();
    assert_eq!(usage["status"], "running");
    run(p.as_ref(), "terminate", &c, &s).await.unwrap();
    let r = reqs(&m);
    assert!(r
        .iter()
        .any(|x| x.path == "/api2/json/nodes/pve1/lxc/105/status/stop"));
    assert!(r
        .iter()
        .any(|x| x.path == "/api2/json/nodes/pve1/lxc/105/status/start"));
    assert!(r.iter().any(
        |x| x.method == "DELETE" && x.path.starts_with("/api2/json/nodes/pve1/lxc/105?purge=1")
    ));
    // unknown / undeclared custom action is refused before any request
    let n = reqs(&m).len();
    assert!(matches!(
        run_custom(p.as_ref(), "rm_rf", &c, &s, &json!({})).await,
        Err(ProvisionError::Config(_))
    ));
    assert_eq!(reqs(&m).len(), n);
}

#[tokio::test]
async fn proxmox_qemu_clone_resize_and_package_change() {
    let (m, url) = start(vec![
        (
            "GET",
            "/api2/json/cluster/nextid",
            200,
            json!({"data": 200}),
        ),
        (
            "POST",
            "/api2/json/nodes/pve/qemu/9000/clone",
            200,
            json!({"data": "UPID"}),
        ),
        (
            "PUT",
            "/api2/json/nodes/pve/qemu/200/",
            200,
            json!({"data": null}),
        ),
        (
            "POST",
            "/api2/json/nodes/pve/qemu/200/status/start",
            200,
            json!({"data": "UPID"}),
        ),
    ])
    .await;
    let reg = pelty_addon_tests_provisioning::builtins();
    let p = reg.get("proxmox").unwrap();
    let c = conn(&url, "t", json!({}));
    let cfg = json!({"type": "qemu", "template_vmid": 9000, "storage": "ceph", "cores": 4, "memory": 4096, "disk": 80});
    let created = run(p.as_ref(), "create", &c, &svc(cfg.clone(), None, json!({})))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(created.remote_id, "200");
    let r = reqs(&m);
    let clone: Value =
        serde_json::from_str(&find(&r, "POST", "/api2/json/nodes/pve/qemu/9000/clone").body)
            .unwrap();
    assert_eq!(clone["newid"], 200);
    let resize: Value =
        serde_json::from_str(&find(&r, "PUT", "/api2/json/nodes/pve/qemu/200/resize").body)
            .unwrap();
    assert_eq!(resize["size"], "80G");
    let mut bigger = cfg.clone();
    bigger["memory"] = json!(8192);
    bigger["disk"] = json!(160);
    run(
        p.as_ref(),
        "change_package",
        &c,
        &svc(bigger, Some("200"), created.module_data),
    )
    .await
    .unwrap();
    let r = reqs(&m);
    let cfgs: Vec<Value> = r
        .iter()
        .filter(|x| x.method == "PUT" && x.path.ends_with("/config"))
        .map(|x| serde_json::from_str(&x.body).unwrap())
        .collect();
    assert_eq!(cfgs.last().unwrap()["memory"], 8192);
    assert!(r
        .iter()
        .filter(|x| x.path.ends_with("/resize"))
        .any(|x| x.body.contains("160G")));
    // a non-numeric vmid is refused (no path injection)
    assert!(matches!(
        run(
            p.as_ref(),
            "suspend",
            &c,
            &svc(cfg, Some("1/../../x"), json!({}))
        )
        .await,
        Err(ProvisionError::Config(_))
    ));
}

#[tokio::test]
async fn cpanel_whm_lifecycle_sso_and_errors() {
    let ok = json!({"metadata": {"result": 1, "reason": "OK"}, "data": {}});
    let (m, url) = start(vec![
        ("GET", "/json-api/version", 200, ok.clone()),
        ("GET", "/json-api/createacct", 200, ok.clone()),
        ("GET", "/json-api/suspendacct", 200, ok.clone()),
        ("GET", "/json-api/unsuspendacct", 200, ok.clone()),
        ("GET", "/json-api/changepackage", 200, json!({"metadata": {"result": 0, "reason": "Package does not exist"}})),
        ("GET", "/json-api/passwd", 200, ok.clone()),
        ("GET", "/json-api/create_user_session", 200, json!({"metadata": {"result": 1}, "data": {"url": "https://h:2083/cpsess1/login/?session=x"}})),
        ("GET", "/json-api/removeacct", 200, ok.clone()),
    ]).await;
    let reg = pelty_addon_tests_provisioning::builtins();
    let p = reg.get("cpanel").unwrap();
    let c = conn(&url, "TOKEN123", json!({"username": "root"}));
    p.test_connection(&c).await.unwrap();
    let cfg = json!({"package": "starter"});
    let created = run(p.as_ref(), "create", &c, &svc(cfg.clone(), None, json!({})))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(created.remote_id, "alic0b7a");
    let r = reqs(&m);
    let ca = find(&r, "GET", "/json-api/createacct");
    assert_eq!(ca.headers["authorization"], "whm root:TOKEN123");
    assert!(
        ca.path.contains("username=alic0b7a")
            && ca.path.contains("domain=alice.example")
            && ca.path.contains("plan=starter")
            && ca.path.contains("contactemail=alice%40example.com"),
        "{}",
        ca.path
    );
    let s = svc(cfg, Some("alic0b7a"), created.module_data);
    run(p.as_ref(), "suspend", &c, &s).await.unwrap();
    run(p.as_ref(), "unsuspend", &c, &s).await.unwrap();
    let e = run(p.as_ref(), "change_package", &c, &s).await.unwrap_err();
    assert!(
        matches!(e, ProvisionError::Rejected { .. })
            && e.to_string().contains("Package does not exist"),
        "{e}"
    );
    let pw = run_custom(
        p.as_ref(),
        "change_password",
        &c,
        &s,
        &json!({"password": "N3w-Passw0rd!"}),
    )
    .await
    .unwrap();
    assert_eq!(pw["password"], "N3w-Passw0rd!");
    assert!(run_custom(
        p.as_ref(),
        "change_password",
        &c,
        &s,
        &json!({"password": "short"})
    )
    .await
    .is_err());
    let sso = p.sso_url(&c, &s, "tok").await.unwrap().unwrap();
    assert!(sso.contains("cpsess1"));
    run(p.as_ref(), "terminate", &c, &s).await.unwrap();
    assert!(reqs(&m)
        .iter()
        .any(|x| x.path.starts_with("/json-api/removeacct") && x.path.contains("user=alic0b7a")));
}

#[tokio::test]
async fn cpanel_softaculous_installatron_parity() {
    use pelty_addon_provisioning_cpanel::installer::{
        kind_enabled, parse_installatron_catalog, parse_softaculous_catalog,
    };

    let soft_home = json!({
        "iscripts": {
            "26": {"name": "WordPress", "softname": "wp", "desc": "Blog"},
            "18": {"name": "Joomla", "softname": "joomla"}
        }
    });
    let inst_browser = json!({
        "data": {
            "wordpress": {"name": "WordPress"},
            "drupal": {"name": "Drupal", "id": "drupal"}
        }
    });
    let sess = json!({
        "metadata": {"result": 1},
        "data": {"url": "https://h:2083/cpsess9/login/?session=x&app=Softaculous"}
    });

    // Softaculous Remote + Installatron Server on separate listeners.
    let (soft_m, soft_url) = start(vec![("GET", "/index.php", 200, soft_home)]).await;
    let (inst_m, inst_url) = start(vec![("POST", "/", 200, inst_browser)]).await;
    let (whm_m, whm_url) = start(vec![
        ("GET", "/json-api/create_user_session", 200, sess),
        (
            "GET",
            "/json-api/version",
            200,
            json!({"metadata": {"result": 1}, "data": {}}),
        ),
    ])
    .await;

    let reg = pelty_addon_tests_provisioning::builtins();
    let p = reg.get("cpanel").unwrap();
    let info = p.info();
    assert!(info
        .product_fields
        .iter()
        .any(|f| f.key == "auto_installer"));
    assert!(info
        .product_fields
        .iter()
        .any(|f| f.key == "installer_enabled"));
    assert!(info
        .server_fields
        .iter()
        .any(|f| f.key == "softaculous_url"));
    assert!(p.custom_actions().contains(&"softaculous"));
    assert!(p.custom_actions().contains(&"installatron"));
    assert!(p
        .client_area()
        .actions
        .iter()
        .any(|a| a.id == "softaculous" && a.label.contains("Softaculous")));

    // Catalog sync merges Softaculous + Installatron when both are configured.
    let catalog_conn = conn(
        &whm_url,
        "TOKEN",
        json!({
            "username": "root",
            "softaculous_url": soft_url,
            "softaculous_api_key": "k",
            "softaculous_api_pass": "p",
            "installatron_url": inst_url,
            "installatron_key": "ik"
        }),
    );
    let catalog = p.catalog(&catalog_conn).await.unwrap().unwrap();
    assert!(catalog.iter().any(|r| r.sku == "wp"));
    assert!(catalog.iter().any(|r| r.sku == "itra.drupal"));
    assert!(reqs(&soft_m).iter().any(|r| r.path.contains("api_key=k")));
    assert!(reqs(&inst_m)
        .iter()
        .any(|r| r.method == "POST" && r.body.contains("cmd=browser")));

    // Unit parsers stay stable.
    assert_eq!(
        parse_softaculous_catalog(&json!({"iscripts":{"1":{"softname":"wp","name":"WP"}}})).len(),
        1
    );
    assert_eq!(
        parse_installatron_catalog(&json!({"data":{"wordpress":{"name":"WP"}}})).len(),
        1
    );

    // Client SSO deep-link + product enable gates.
    let disabled =
        json!({"package": "starter", "auto_installer": "softaculous", "installer_enabled": false});
    assert!(!kind_enabled(&disabled, "softaculous"));
    let svc_off = svc(disabled, Some("alic0b7a"), json!({"username": "alic0b7a"}));
    let whm = conn(&whm_url, "TOKEN", json!({"username": "root"}));
    assert!(
        run_custom(p.as_ref(), "softaculous", &whm, &svc_off, &json!({}))
            .await
            .unwrap_err()
            .to_string()
            .contains("disabled")
    );

    let enabled =
        json!({"package": "starter", "auto_installer": "softaculous", "installer_enabled": true});
    let svc_on = svc(enabled, Some("alic0b7a"), json!({"username": "alic0b7a"}));
    let out = run_custom(p.as_ref(), "softaculous", &whm, &svc_on, &json!({}))
        .await
        .unwrap();
    assert!(out["url"].as_str().unwrap().contains("cpsess9"));
    assert_eq!(out["installer"], "softaculous");
    let whm_reqs = reqs(&whm_m);
    let hit = whm_reqs
        .iter()
        .find(|r| r.path.starts_with("/json-api/create_user_session"))
        .unwrap();
    assert!(
        hit.path.contains("app=Softaculous") && hit.path.contains("user=alic0b7a"),
        "{}",
        hit.path
    );

    // Installatron deep-link uses overridable app key.
    let both = json!({"package": "starter", "auto_installer": "both"});
    let svc_both = svc(both, Some("alic0b7a"), json!({"username": "alic0b7a"}));
    let whm_app = conn(
        &whm_url,
        "TOKEN",
        json!({"username": "root", "installatron_app": "InstallatronPlugin"}),
    );
    let inst = run_custom(p.as_ref(), "installatron", &whm_app, &svc_both, &json!({}))
        .await
        .unwrap();
    assert_eq!(inst["app"], "InstallatronPlugin");
    assert!(reqs(&whm_m)
        .iter()
        .any(|r| r.path.contains("app=InstallatronPlugin")));
}

#[tokio::test]
async fn plesk_creates_client_and_subscription() {
    let (m, url) = start(vec![
        ("GET", "/api/v2/server", 200, json!({"platform": "Unix"})),
        (
            "POST",
            "/api/v2/clients",
            201,
            json!({"id": 12, "guid": "g"}),
        ),
        (
            "POST",
            "/api/v2/domains",
            201,
            json!({"id": 34, "guid": "d"}),
        ),
        (
            "POST",
            "/api/v2/cli/subscription/call",
            200,
            json!({"code": 0, "stdout": "ok", "stderr": ""}),
        ),
        ("POST", "/api/v2/cli/customer/call", 200, json!({"code": 0})),
        (
            "POST",
            "/api/v2/server/session",
            201,
            json!({"id": "mock-plesk-sess"}),
        ),
        ("DELETE", "/api/v2/domains/34", 200, json!({})),
        (
            "DELETE",
            "/api/v2/clients/12",
            404,
            json!({"message": "gone"}),
        ),
    ])
    .await;
    let reg = pelty_addon_tests_provisioning::builtins();
    let p = reg.get("plesk").unwrap();
    let c = conn(&url, "plesk-key", json!({}));
    p.test_connection(&c).await.unwrap();
    let created = run(
        p.as_ref(),
        "create",
        &c,
        &svc(json!({"plan": "Unlimited"}), None, json!({})),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(created.module_data["client_id"], 12);
    assert_eq!(created.module_data["domain_id"], 34);
    let r = reqs(&m);
    assert_eq!(
        find(&r, "POST", "/api/v2/clients").headers["x-api-key"],
        "plesk-key"
    );
    let d: Value = serde_json::from_str(&find(&r, "POST", "/api/v2/domains").body).unwrap();
    assert_eq!(d["owner_client"]["id"], 12);
    assert_eq!(d["plan"]["name"], "Unlimited");
    let s = svc(
        json!({"plan": "Pro"}),
        Some(&created.remote_id),
        created.module_data,
    );
    run(p.as_ref(), "suspend", &c, &s).await.unwrap();
    run(p.as_ref(), "unsuspend", &c, &s).await.unwrap();
    run(p.as_ref(), "change_package", &c, &s).await.unwrap();
    run_custom(
        p.as_ref(),
        "change_password",
        &c,
        &s,
        &json!({"password": "NewP@ss1"}),
    )
    .await
    .unwrap();
    let sso = p.sso_url(&c, &s, "tok").await.unwrap().unwrap();
    assert!(
        sso.contains("/enterprise/rsession_init.php?PLESKSESSID=mock-plesk-sess"),
        "{sso}"
    );
    let sess: Value =
        serde_json::from_str(&find(&reqs(&m), "POST", "/api/v2/server/session").body).unwrap();
    assert_eq!(sess["login"], created.remote_id);
    let staff = run_custom(p.as_ref(), "login", &c, &s, &json!({}))
        .await
        .unwrap();
    assert_eq!(staff["url"], sso);
    let templated = conn(
        &url,
        "plesk-key",
        json!({ "sso_url": "{base_url}/consume?t={token}&u={remote_id}" }),
    );
    assert_eq!(
        p.sso_url(&templated, &s, "TOK").await.unwrap().unwrap(),
        format!("{url}/consume?t=TOK&u={}", created.remote_id)
    );
    assert!(p.usage(&c, &s).await.unwrap().is_none());
    let r = reqs(&m);
    let cli: Vec<&Req> = r
        .iter()
        .filter(|x| x.path == "/api/v2/cli/subscription/call")
        .collect();
    assert!(cli[0].body.contains("--webspace-off") && cli[0].body.contains("alice.example"));
    assert!(cli.iter().any(|x| x.body.contains("--webspace-on")));
    assert!(cli
        .iter()
        .any(|x| x.body.contains("--switch-subscription") && x.body.contains("Pro")));
    // client already deleted (404) still counts as terminated
    run(p.as_ref(), "terminate", &c, &s).await.unwrap();
    let bare = svc(json!({"plan": "Pro"}), Some("x"), json!({}));
    assert!(
        run(p.as_ref(), "terminate", &c, &bare)
            .await
            .unwrap_err()
            .to_string()
            .contains("domain_id or client_id"),
        "terminate without ids must fail"
    );
}

#[tokio::test]
async fn directadmin_cyberpanel_hestia_ispconfig() {
    let (m, url) = start(vec![
        (
            "POST",
            "/CMD_API_ACCOUNT_USER",
            200,
            json!({"error": "0", "text": "User created"}),
        ),
        ("POST", "/CMD_API_SELECT_USERS", 200, json!({"error": "0"})),
        (
            "POST",
            "/CMD_API_MODIFY_USER",
            200,
            json!({"error": "1", "text": "bad package", "details": "Package xl does not exist"}),
        ),
        (
            "POST",
            "/CMD_API_USER_PASSWD",
            200,
            json!({"error": "0", "text": "Password Changed"}),
        ),
        (
            "POST",
            "/CMD_API_LOGIN_KEYS",
            200,
            json!({
                "error": "0",
                "text": "One-Time Login URL Created",
                "details": "https://da.test:2222/CMD_LOGIN_URL?hash=mock-sso-hash"
            }),
        ),
        ("POST", "/CMD_API_SELECT_USERS", 200, json!({"error": "0"})),
        (
            "POST",
            "/api/createWebsite",
            200,
            json!({"createWebSiteStatus": 1}),
        ),
        (
            "POST",
            "/api/submitWebsiteStatus",
            200,
            json!({"websiteStatus": 1}),
        ),
        (
            "POST",
            "/api/deleteWebsite",
            200,
            json!({"websiteDeleteStatus": 0, "error_message": "nope"}),
        ),
        ("POST", "/api/index.php", 200, json!(0)),
        (
            "POST",
            "/remote/json.php?login",
            200,
            json!({"code": "ok", "response": "sess-1"}),
        ),
        (
            "POST",
            "/remote/json.php?client_add",
            200,
            json!({"code": "ok", "response": 7}),
        ),
        (
            "POST",
            "/remote/json.php?sites_web_domain_add",
            200,
            json!({"code": "ok", "response": 9}),
        ),
        (
            "POST",
            "/remote/json.php?sites_web_domain_get",
            200,
            json!({"code": "ok", "response": {"domain": "alice.example", "active": "y"}}),
        ),
        (
            "POST",
            "/remote/json.php?sites_web_domain_update",
            200,
            json!({"code": "ok", "response": 1}),
        ),
    ])
    .await;
    let reg = pelty_addon_tests_provisioning::builtins();
    // DirectAdmin (basic auth, form body)
    let da = reg.get("directadmin").unwrap();
    let c = conn(&url, "loginkey", json!({"username": "admin"}));
    let cfg = json!({"package": "basic", "ip": "10.0.0.5"});
    let created = run(
        da.as_ref(),
        "create",
        &c,
        &svc(cfg.clone(), None, json!({})),
    )
    .await
    .unwrap()
    .unwrap();
    let r = reqs(&m);
    let a = find(&r, "POST", "/CMD_API_ACCOUNT_USER");
    assert_eq!(a.headers["authorization"], "Basic YWRtaW46bG9naW5rZXk=");
    assert!(
        a.body.contains("action=create")
            && a.body.contains("package=basic")
            && a.body.contains("ip=10.0.0.5")
    );
    let s = svc(
        json!({"package": "xl"}),
        Some(&created.remote_id),
        created.module_data,
    );
    run(da.as_ref(), "suspend", &c, &s).await.unwrap();
    assert!(reqs(&m)
        .iter()
        .any(|x| x.path.starts_with("/CMD_API_SELECT_USERS") && x.body.contains("dosuspend=yes")));
    run(da.as_ref(), "unsuspend", &c, &s).await.unwrap();
    assert!(reqs(&m).iter().any(|x| {
        x.path.starts_with("/CMD_API_SELECT_USERS") && x.body.contains("dounsuspend=yes")
    }));
    run_custom(
        da.as_ref(),
        "change_password",
        &c,
        &s,
        &json!({"password": "NewP@ss1"}),
    )
    .await
    .unwrap();
    let sso = da.sso_url(&c, &s, "tok").await.unwrap().unwrap();
    assert!(sso.contains("CMD_LOGIN_URL?hash="), "{sso}");
    let r_sso = reqs(&m);
    let lk = find(&r_sso, "POST", "/CMD_API_LOGIN_KEYS");
    assert!(
        lk.body.contains("type=one_time_url")
            && lk.body.contains("action=create")
            && lk.body.contains("user=admin%7C"),
        "{}",
        lk.body
    );
    assert!(da.usage(&c, &s).await.unwrap().is_none());
    let e = run(da.as_ref(), "change_package", &c, &s)
        .await
        .unwrap_err();
    assert!(e.to_string().contains("Package xl does not exist"), "{e}");
    // CyberPanel
    let cp = reg.get("cyberpanel").unwrap();
    let cc = conn(&url, "adminpw", json!({}));
    let made = run(cp.as_ref(), "create", &cc, &svc(json!({}), None, json!({})))
        .await
        .unwrap()
        .unwrap();
    let b: Value =
        serde_json::from_str(&find(&reqs(&m), "POST", "/api/createWebsite").body).unwrap();
    assert_eq!(b["adminPass"], "adminpw");
    assert_eq!(b["domainName"], "alice.example");
    let s = svc(json!({}), Some(&made.remote_id), made.module_data);
    run(cp.as_ref(), "suspend", &cc, &s).await.unwrap();
    assert_eq!(
        cp.sso_url(&cc, &s, "tok").await.unwrap().unwrap(),
        format!("{url}/")
    );
    let cp_tpl = conn(
        &url,
        "adminpw",
        json!({ "sso_url": "{base_url}/bridge?t={token}&u={remote_id}" }),
    );
    assert_eq!(
        cp.sso_url(&cp_tpl, &s, "TOK").await.unwrap().unwrap(),
        format!("{url}/bridge?t=TOK&u={}", made.remote_id)
    );
    let staff = run_custom(cp.as_ref(), "login", &cc, &s, &json!({}))
        .await
        .unwrap();
    assert_eq!(staff["url"], format!("{url}/"));
    assert!(run(cp.as_ref(), "terminate", &cc, &s)
        .await
        .unwrap_err()
        .to_string()
        .contains("nope"));
    // Hestia
    let h = reg.get("hestia").unwrap();
    let hc = conn(&url, "access:secret", json!({}));
    run(
        h.as_ref(),
        "create",
        &hc,
        &svc(json!({"package": "default"}), None, json!({})),
    )
    .await
    .unwrap();
    let hb: Vec<String> = reqs(&m)
        .iter()
        .filter(|x| x.path == "/api/index.php")
        .map(|x| x.body.clone())
        .collect();
    assert!(
        hb[0].contains("cmd=v-add-user")
            && hb[0].contains("hash=access%3Asecret")
            && hb[0].contains("returncode=yes")
    );
    assert!(hb[1].contains("cmd=v-add-domain") && hb[1].contains("arg2=alice.example"));
    // ISPConfig
    let i = reg.get("ispconfig").unwrap();
    let ic = conn(&url, "rpw", json!({"username": "remote"}));
    let made = run(
        i.as_ref(),
        "create",
        &ic,
        &svc(json!({"server_id": 1}), None, json!({})),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(made.module_data["client_id"], "7");
    assert_eq!(made.module_data["domain_id"], "9");
    let s = svc(
        json!({"server_id": 1}),
        Some(&made.remote_id),
        made.module_data,
    );
    run(i.as_ref(), "suspend", &ic, &s).await.unwrap();
    let up: Value = serde_json::from_str(
        &find(
            &reqs(&m),
            "POST",
            "/remote/json.php?sites_web_domain_update",
        )
        .body,
    )
    .unwrap();
    assert_eq!(up["params"]["active"], "n");
    assert_eq!(up["session_id"], "sess-1");
}

#[tokio::test]
async fn cloud_providers_full_lifecycle() {
    let (m, url) = start(vec![
        // Hetzner
        (
            "POST",
            "/v1/servers/41/actions/request_console",
            201,
            json!({"wss_url": "wss://console", "password": "vnc"}),
        ),
        (
            "POST",
            "/v1/servers/41/actions/reset_password",
            201,
            json!({"root_password": "newroot"}),
        ),
        (
            "POST",
            "/v1/servers/41/actions",
            201,
            json!({"action": {"id": 1}}),
        ),
        (
            "POST",
            "/v1/servers",
            201,
            json!({"server": {"id": 41}, "root_password": "r00t"}),
        ),
        ("DELETE", "/v1/servers/41", 200, json!({})),
        (
            "GET",
            "/v1/servers/41",
            200,
            json!({"server": {"status": "running", "public_net": {"ipv4": {"ip": "1.2.3.4"}}}}),
        ),
        // DigitalOcean
        (
            "POST",
            "/v2/droplets/52/actions",
            201,
            json!({"action": {"id": 2}}),
        ),
        ("POST", "/v2/droplets", 202, json!({"droplet": {"id": 52}})),
        (
            "DELETE",
            "/v2/droplets/52",
            404,
            json!({"message": "not found"}),
        ),
        // Vultr
        (
            "POST",
            "/v2/instances",
            202,
            json!({"instance": {"id": "ab-cd", "default_password": "vp"}}),
        ),
        ("PATCH", "/v2/instances/ab-cd", 202, json!({})),
        // Linode
        ("POST", "/v4/linode/instances/63/", 200, json!({})),
        ("POST", "/v4/linode/instances", 200, json!({"id": 63})),
    ])
    .await;
    let reg = pelty_addon_tests_provisioning::builtins();
    let c = conn(&url, "cloudtoken", json!({}));
    let cfg = json!({"plan": "cx22", "region": "fsn1", "image": "debian-12"});
    // Hetzner
    let h = reg.get("hetzner_cloud").unwrap();
    let made = run(h.as_ref(), "create", &c, &svc(cfg.clone(), None, json!({})))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(made.remote_id, "41");
    assert_eq!(made.module_data["initial_password"], "r00t");
    let r = reqs(&m);
    let cr = find(&r, "POST", "/v1/servers");
    assert_eq!(cr.headers["authorization"], "Bearer cloudtoken");
    let b: Value = serde_json::from_str(&cr.body).unwrap();
    assert_eq!(
        (
            b["server_type"].as_str(),
            b["location"].as_str(),
            b["image"].as_str()
        ),
        (Some("cx22"), Some("fsn1"), Some("debian-12"))
    );
    let s = svc(
        json!({"plan": "cx32", "region": "fsn1", "image": "debian-12"}),
        Some("41"),
        made.module_data,
    );
    run(h.as_ref(), "suspend", &c, &s).await.unwrap();
    run(h.as_ref(), "change_package", &c, &s).await.unwrap();
    let paths: Vec<String> = reqs(&m).iter().map(|x| x.path.clone()).collect();
    assert!(paths.contains(&"/v1/servers/41/actions/poweroff".to_string()));
    assert!(paths.contains(&"/v1/servers/41/actions/change_type".to_string()));
    assert!(paths.contains(&"/v1/servers/41/actions/poweron".to_string()));
    assert_eq!(
        run_custom(h.as_ref(), "console", &c, &s, &json!({}))
            .await
            .unwrap()["url"],
        "wss://console"
    );
    assert_eq!(
        run_custom(h.as_ref(), "reset_password", &c, &s, &json!({}))
            .await
            .unwrap()["password"],
        "newroot"
    );
    assert_eq!(h.usage(&c, &s).await.unwrap().unwrap()["ipv4"], "1.2.3.4");
    run(h.as_ref(), "terminate", &c, &s).await.unwrap();
    // DigitalOcean
    let d = reg.get("digitalocean").unwrap();
    let made = run(d.as_ref(), "create", &c, &svc(cfg.clone(), None, json!({})))
        .await
        .unwrap()
        .unwrap();
    let s = svc(cfg.clone(), Some(&made.remote_id), made.module_data);
    run(d.as_ref(), "suspend", &c, &s).await.unwrap();
    run_custom(d.as_ref(), "reboot", &c, &s, &json!({}))
        .await
        .unwrap();
    let acts: Vec<Value> = reqs(&m)
        .iter()
        .filter(|x| x.path == "/v2/droplets/52/actions")
        .map(|x| serde_json::from_str(&x.body).unwrap())
        .collect();
    assert_eq!(acts[0]["type"], "power_off");
    assert_eq!(acts[1]["type"], "reboot");
    run(d.as_ref(), "terminate", &c, &s).await.unwrap(); // 404 = already gone
                                                         // Vultr: numeric image → os_id
    let v = reg.get("vultr").unwrap();
    let made = run(
        v.as_ref(),
        "create",
        &c,
        &svc(
            json!({"plan": "vc2-1c-1gb", "region": "fra", "image": "2136"}),
            None,
            json!({}),
        ),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(made.remote_id, "ab-cd");
    let vb: Value = serde_json::from_str(&find(&reqs(&m), "POST", "/v2/instances").body).unwrap();
    assert_eq!(vb["os_id"], 2136);
    run(
        v.as_ref(),
        "change_package",
        &c,
        &svc(json!({"plan": "vc2-2c-4gb"}), Some("ab-cd"), json!({})),
    )
    .await
    .unwrap();
    assert!(find(&reqs(&m), "PATCH", "/v2/instances/ab-cd")
        .body
        .contains("vc2-2c-4gb"));
    // Linode
    let l = reg.get("linode").unwrap();
    let made = run(l.as_ref(), "create", &c, &svc(cfg.clone(), None, json!({})))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(made.remote_id, "63");
    assert!(made.module_data["initial_password"].as_str().unwrap().len() >= 24);
    let s = svc(cfg, Some("63"), made.module_data);
    run(l.as_ref(), "suspend", &c, &s).await.unwrap();
    run(l.as_ref(), "change_package", &c, &s).await.unwrap();
    let paths: Vec<String> = reqs(&m).iter().map(|x| x.path.clone()).collect();
    assert!(paths.contains(&"/v4/linode/instances/63/shutdown".to_string()));
    assert!(paths.contains(&"/v4/linode/instances/63/resize".to_string()));
    // a remote id with a slash is refused
    assert!(matches!(
        run(
            l.as_ref(),
            "terminate",
            &c,
            &svc(json!({}), Some("63/../x"), json!({}))
        )
        .await,
        Err(ProvisionError::Config(_))
    ));
}

#[tokio::test]
async fn virtualizor_and_solusvm() {
    let (m, url) = start(vec![
        (
            "POST",
            "/index.php?act=addvs",
            200,
            json!({"done": {"vpsid": 88}, "vs_info": {"vpsid": 88, "ips": ["5.6.7.8"]}}),
        ),
        ("POST", "/index.php?act=vs", 200, json!({"done": 1})),
        ("POST", "/index.php?act=editvs", 200, json!({"done": 1})),
        (
            "POST",
            "/index.php?act=vnc",
            200,
            json!({"info": {"novnc_url": "https://vnc", "password": "p"}}),
        ),
        (
            "POST",
            "/index.php?act=sso",
            200,
            json!({"token_key": "tokABC", "sid": "sidXYZ"}),
        ),
        (
            "POST",
            "/api/admin/command.php",
            200,
            json!({"status": "success", "vserverid": "17", "mainipaddress": "9.9.9.9"}),
        ),
    ])
    .await;
    let reg = pelty_addon_tests_provisioning::builtins();
    let v = reg.get("virtualizor").unwrap();
    let c = conn(&url, "akey:apass", json!({}));
    let cfg = json!({"virt": "kvm", "osid": 100, "ram": 2048, "space": 40, "cores": 2});
    let made = run(v.as_ref(), "create", &c, &svc(cfg.clone(), None, json!({})))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(made.remote_id, "88");
    let r = reqs(&m);
    let a = find(&r, "POST", "/index.php?act=addvs");
    assert!(a.path.contains("adminapikey=akey") && a.path.contains("adminapipass=apass"));
    assert!(
        a.body.contains("ram=2048")
            && a.body.contains("osid=100")
            && a.body.contains("user_email=alice%40example.com")
    );
    let s = svc(cfg, Some("88"), made.module_data);
    run(v.as_ref(), "suspend", &c, &s).await.unwrap();
    run(v.as_ref(), "change_package", &c, &s).await.unwrap();
    assert_eq!(
        run_custom(v.as_ref(), "console", &c, &s, &json!({}))
            .await
            .unwrap()["url"],
        "https://vnc"
    );
    assert!(reqs(&m).iter().any(|x| x.path.contains("suspend=88")));
    let sso = v.sso_url(&c, &s, "pelty").await.unwrap().unwrap();
    assert_eq!(sso, format!("{url}/tokABC/?as=sidXYZ&svs=88"));
    let after_sso = reqs(&m);
    let sso_req = find(&after_sso, "POST", "/index.php?act=sso");
    assert!(sso_req.path.contains("svs=88"));
    assert_eq!(
        run_custom(v.as_ref(), "login", &c, &s, &json!({}))
            .await
            .unwrap()["url"],
        format!("{url}/tokABC/?as=sidXYZ&svs=88")
    );
    let enduser = conn(
        &url,
        "akey:apass",
        json!({ "enduser_url": "https://vz.panel:4083/" }),
    );
    assert_eq!(
        v.sso_url(&enduser, &s, "x").await.unwrap().unwrap(),
        "https://vz.panel:4083/tokABC/?as=sidXYZ&svs=88"
    );
    let templated = conn(
        &url,
        "akey:apass",
        json!({ "sso_url": "{base_url}/gate?vm={remote_id}&t={token}" }),
    );
    assert_eq!(
        v.sso_url(&templated, &s, "SSO").await.unwrap().unwrap(),
        format!("{url}/gate?vm=88&t=SSO")
    );
    // SolusVM
    let sv = reg.get("solusvm").unwrap();
    let sc = conn(&url, "apiid:apikey", json!({}));
    let made = run(
        sv.as_ref(),
        "create",
        &sc,
        &svc(
            json!({"plan": "vps1", "template": "debian-12"}),
            None,
            json!({}),
        ),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(made.remote_id, "17");
    let bodies: Vec<String> = reqs(&m)
        .iter()
        .filter(|x| x.path == "/api/admin/command.php")
        .map(|x| x.body.clone())
        .collect();
    assert!(bodies[0].contains("action=client-create"));
    assert!(
        bodies[1].contains("action=vserver-create")
            && bodies[1].contains("plan=vps1")
            && bodies[1].contains("id=apiid")
            && bodies[1].contains("rdtype=json")
    );
    run(
        sv.as_ref(),
        "terminate",
        &sc,
        &svc(json!({}), Some("17"), json!({})),
    )
    .await
    .unwrap();
    assert!(reqs(&m)
        .iter()
        .any(|x| x.body.contains("action=vserver-terminate") && x.body.contains("vserverid=17")));
    // bad key format
    assert!(matches!(
        v.test_connection(&conn(&url, "nocolon", json!({}))).await,
        Err(ProvisionError::Config(_))
    ));
}

#[tokio::test]
async fn amp_docker_openstack_ssl() {
    let (m, url) = start(vec![
        (
            "POST",
            "/API/Core/Login",
            200,
            json!({"success": true, "sessionID": "S1"}),
        ),
        (
            "POST",
            "/API/ADSModule/DeployTemplate",
            200,
            json!({"Status": true, "Result": {"InstanceName": "Minecraft01"}}),
        ),
        (
            "POST",
            "/API/ADSModule/StopInstance",
            200,
            json!({"Status": true}),
        ),
        (
            "POST",
            "/API/ADSModule/StartInstance",
            200,
            json!({"Status": false, "Reason": "Instance missing"}),
        ),
        (
            "POST",
            "/v1.43/containers/create",
            201,
            json!({"Id": "abc123def"}),
        ),
        ("POST", "/v1.43/containers/abc123def/", 204, Value::Null),
        ("DELETE", "/v1.43/containers/abc123def", 204, Value::Null),
        ("POST", "/servers/1b2c-3d/action", 202, Value::Null),
        (
            "POST",
            "/servers/1b2c-3d/remote-consoles",
            200,
            json!({"remote_console": {"url": "https://nova/vnc"}}),
        ),
        (
            "POST",
            "/servers",
            202,
            json!({"server": {"id": "1b2c-3d", "adminPass": "ap"}}),
        ),
        // Specific /orders/{id}/… routes before POST /orders (prefix match).
        ("POST", "/api/v1/orders/77/resend", 200, json!({})),
        ("POST", "/api/v1/orders/77/cancel", 200, json!({})),
        (
            "POST",
            "/api/v1/orders/77/renew",
            200,
            json!({"status": "active", "valid_until": "2028-01-01"}),
        ),
        (
            "POST",
            "/api/v1/orders/77/login",
            200,
            json!({"url": "https://reseller.example/portal/77"}),
        ),
        (
            "POST",
            "/api/v1/orders/77/reissue",
            200,
            json!({"ok": true}),
        ),
        (
            "GET",
            "/api/v1/orders/77",
            200,
            json!({"status": "pending_validation", "dcv": {"method": "email"}, "valid_until": "2027-01-01"}),
        ),
        (
            "POST",
            "/api/v1/orders",
            201,
            json!({"id": 77, "status": "pending_validation"}),
        ),
        (
            "GET",
            "/api/v1/catalog",
            200,
            json!({"products": [
                {"sku": "ssl-dv", "name": "DV", "cost": "4.50", "currency": "usd", "cycle": "annual",
                 "config": {"product": "positivessl", "validity_months": 12}}
            ]}),
        ),
    ])
    .await;
    let reg = pelty_addon_tests_provisioning::builtins();
    let c = conn(&url, "k", json!({}));
    // AMP
    let a = reg.get("amp").unwrap();
    let made = run(
        a.as_ref(),
        "create",
        &c,
        &svc(json!({"template_id": 3}), None, json!({})),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(made.remote_id, "Minecraft01");
    let dep: Value =
        serde_json::from_str(&find(&reqs(&m), "POST", "/API/ADSModule/DeployTemplate").body)
            .unwrap();
    assert_eq!(dep["SESSIONID"], "S1");
    assert_eq!(dep["TemplateID"], 3);
    let s = svc(json!({}), Some("Minecraft01"), json!({}));
    run(a.as_ref(), "suspend", &c, &s).await.unwrap();
    assert!(run(a.as_ref(), "unsuspend", &c, &s)
        .await
        .unwrap_err()
        .to_string()
        .contains("Instance missing"));
    // Docker
    let d = reg.get("docker").unwrap();
    let made = run(d.as_ref(), "create", &c, &svc(json!({"image": "nginx:1.27", "memory": 256, "cpu": 50, "port": 80, "environment": {"A": "1"}}), None, json!({}))).await.unwrap().unwrap();
    assert_eq!(made.remote_id, "abc123def");
    let cb: Value =
        serde_json::from_str(&find(&reqs(&m), "POST", "/v1.43/containers/create").body).unwrap();
    assert_eq!(cb["HostConfig"]["Memory"], 256u64 * 1024 * 1024);
    assert_eq!(cb["HostConfig"]["NanoCpus"], 500_000_000u64);
    assert_eq!(cb["Env"][0], "A=1");
    let s = svc(
        json!({"image": "nginx", "memory": 512}),
        Some("abc123def"),
        json!({}),
    );
    assert!(d.sso_url(&c, &s, "tok").await.unwrap().is_none());
    let ui = conn(
        &url,
        "k",
        json!({ "ui_url": "{base_url}/#!/containers/{remote_id}" }),
    );
    assert_eq!(
        d.sso_url(&ui, &s, "tok").await.unwrap().unwrap(),
        format!("{url}/#!/containers/abc123def")
    );
    assert_eq!(
        run_custom(d.as_ref(), "login", &ui, &s, &json!({}))
            .await
            .unwrap()["url"],
        format!("{url}/#!/containers/abc123def")
    );
    let templated = conn(
        &url,
        "k",
        json!({
            "sso_url": "{base_url}/sso?c={remote_id}&t={token}",
            "ui_url": "{base_url}/#!/containers/{remote_id}"
        }),
    );
    assert_eq!(
        d.sso_url(&templated, &s, "PEL").await.unwrap().unwrap(),
        format!("{url}/sso?c=abc123def&t=PEL")
    );
    run(d.as_ref(), "change_package", &c, &s).await.unwrap();
    run(d.as_ref(), "terminate", &c, &s).await.unwrap();
    assert!(reqs(&m)
        .iter()
        .any(|x| x.path == "/v1.43/containers/abc123def/start"));
    // OpenStack
    let o = reg.get("openstack").unwrap();
    let made = run(
        o.as_ref(),
        "create",
        &c,
        &svc(
            json!({"flavor": "m1.small", "image": "img-1"}),
            None,
            json!({}),
        ),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(made.remote_id, "1b2c-3d");
    assert_eq!(
        find(&reqs(&m), "POST", "/servers").headers["x-auth-token"],
        "k"
    );
    let s = svc(json!({"flavor": "m1.large"}), Some("1b2c-3d"), json!({}));
    run(o.as_ref(), "suspend", &c, &s).await.unwrap();
    run(o.as_ref(), "change_package", &c, &s).await.unwrap();
    let acts: Vec<String> = reqs(&m)
        .iter()
        .filter(|x| x.path == "/servers/1b2c-3d/action")
        .map(|x| x.body.clone())
        .collect();
    assert!(acts[0].contains("suspend") && acts[1].contains("m1.large"));
    assert_eq!(
        run_custom(o.as_ref(), "console", &c, &s, &json!({}))
            .await
            .unwrap()["url"],
        "https://nova/vnc"
    );
    // OpenStack Keystone password login → X-Subject-Token as Nova auth
    let (mk, urlk) = start(vec![
        (
            "POST",
            "/auth/tokens",
            201,
            json!({"token": {"expires_at": "2099-01-01T00:00:00.000000Z"}}),
        ),
        (
            "POST",
            "/servers",
            202,
            json!({"server": {"id": "ks-1", "adminPass": "x"}}),
        ),
    ])
    .await;
    let ck = conn(
        &urlk,
        "s3cret",
        json!({
            "auth_url": urlk,
            "username": "admin",
            "project_id": "proj-1",
        }),
    );
    let made = run(
        o.as_ref(),
        "create",
        &ck,
        &svc(
            json!({"flavor": "m1.tiny", "image": "img"}),
            None,
            json!({}),
        ),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(made.remote_id, "ks-1");
    assert!(reqs(&mk).iter().any(|x| x.path.starts_with("/auth/tokens")));
    assert_eq!(
        find(&reqs(&mk), "POST", "/servers").headers["x-auth-token"],
        "KS-TOKEN"
    );
    // SSL reseller
    let ssl = reg.get("ssl_reseller").unwrap();
    assert!(ssl.custom_actions().contains(&"renew"));
    assert!(ssl
        .client_area()
        .actions
        .iter()
        .any(|a| a.id == "reissue" && a.fields.iter().any(|f| f.key == "csr")));
    let made = run(
        ssl.as_ref(),
        "create",
        &c,
        &svc(json!({"ssl_product": "positivessl"}), None, json!({})),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(made.remote_id, "77");
    let ob: Value = serde_json::from_str(&find(&reqs(&m), "POST", "/api/v1/orders").body).unwrap();
    assert_eq!(ob["approver_email"], "admin@alice.example");
    let s = svc(json!({}), Some("77"), made.module_data);
    run(ssl.as_ref(), "suspend", &c, &s).await.unwrap(); // no-op, no request
    let st = run_custom(ssl.as_ref(), "status", &c, &s, &json!({}))
        .await
        .unwrap();
    assert_eq!(st["module_data_patch"]["status"], "pending_validation");
    run_custom(ssl.as_ref(), "resend_validation", &c, &s, &json!({}))
        .await
        .unwrap();
    assert!(
        run_custom(ssl.as_ref(), "reissue", &c, &s, &json!({"csr": "nope"}))
            .await
            .is_err()
    );
    let pem = "-----BEGIN CERTIFICATE REQUEST-----\nMIIBnTCCAQYCAQAwXjELMAkGA1UEBhMCVVMx\n-----END CERTIFICATE REQUEST-----";
    run_custom(ssl.as_ref(), "reissue", &c, &s, &json!({ "csr": pem }))
        .await
        .unwrap();
    let renewed = run_custom(ssl.as_ref(), "renew", &c, &s, &json!({}))
        .await
        .unwrap();
    assert_eq!(renewed["module_data_patch"]["valid_until"], "2028-01-01");
    assert_eq!(
        ssl.sso_url(&c, &s, "tok").await.unwrap().unwrap(),
        "https://reseller.example/portal/77"
    );
    let catalog = ssl.catalog(&c).await.unwrap().unwrap();
    assert_eq!(catalog[0].sku, "ssl-dv");
    assert_eq!(catalog[0].product_config["ssl_product"], "positivessl");
    let usage = ssl.usage(&c, &s).await.unwrap().unwrap();
    assert_eq!(usage["status"], "pending_validation");
    run(ssl.as_ref(), "terminate", &c, &s).await.unwrap();
    let mut csvc = svc(json!({"ssl_product": "x"}), None, json!({}));
    csvc.custom_fields["csr"] = json!("not a csr");
    assert!(matches!(
        run(ssl.as_ref(), "create", &c, &csvc).await,
        Err(ProvisionError::Config(_))
    ));
}

#[tokio::test]
async fn licensing_mints_key_and_reissue_clears_binding() {
    let reg = pelty_addon_tests_provisioning::builtins();
    let l = reg.get("licensing").unwrap();
    let c = conn(
        "http://127.0.0.1:1",
        "a-very-long-signing-secret",
        json!({}),
    );
    l.test_connection(&c).await.unwrap();
    assert!(l
        .test_connection(&conn("http://127.0.0.1:1", "short", json!({})))
        .await
        .is_err());
    assert!(l
        .sso_url(&c, &svc(json!({}), Some("K"), json!({})), "t")
        .await
        .unwrap()
        .is_none());
    assert!(l.custom_actions().contains(&"status"));
    let made = run(
        l.as_ref(),
        "create",
        &c,
        &svc(json!({"key_prefix": "app"}), None, json!({})),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(made.remote_id.starts_with("APP-"));
    let bound = svc(
        json!({}),
        Some(&made.remote_id),
        json!({"bound_domain": "a.com", "bound_ip": "1.2.3.4"}),
    );
    let status = run_custom(l.as_ref(), "status", &c, &bound, &json!({}))
        .await
        .unwrap();
    assert_eq!(status["bound_domain"], "a.com");
    let usage = l.usage(&c, &bound).await.unwrap().unwrap();
    assert_eq!(usage["bound_ip"], "1.2.3.4");
    let out = run_custom(l.as_ref(), "reissue", &c, &bound, &json!({}))
        .await
        .unwrap();
    assert!(out["module_data_patch"]["bound_domain"].is_null());
    assert!(l
        .client_area()
        .actions
        .iter()
        .any(|a| a.id == "reissue" && a.danger && a.fields.is_empty()));
}

#[tokio::test]
async fn softaculous_remote_user_install_sso_and_terminate() {
    // Softaculous always hits `/index.php`; one GET/POST stub must satisfy
    // auth, createSession, deluser, adduser, adddomain and software install.
    let (m, url) = start(vec![
        (
            "GET",
            "/index.php",
            200,
            json!({
                "done": true,
                "rsid": "sess-soft-1",
                "redirect_url": "https://soft.test/index.php?rsid=sess-soft-1"
            }),
        ),
        (
            "POST",
            "/index.php",
            200,
            json!({"done": true, "insid": "26_1001"}),
        ),
    ])
    .await;
    let reg = pelty_addon_tests_provisioning::builtins();
    let p = reg.get("softaculous").unwrap();
    let c = conn(
        &url,
        "TESTAPIKEYREMOTE",
        json!({"api_pass": "PASSPASSPASSPASSPASSPASSPASSPASS"}),
    );
    p.test_connection(&c).await.unwrap();
    assert!(
        p.test_connection(&conn(&url, "TESTAPIKEYREMOTE", json!({})))
            .await
            .is_err(),
        "api_pass required"
    );

    let cfg = json!({
        "soft": "26",
        "ftp_host": "ftp.alice.example",
        "ftp_user": "alice",
        "ftp_pass": "FtpSecret1!",
        "directory": "blog",
        "site_name": "Alice Blog"
    });
    let created = run(p.as_ref(), "create", &c, &svc(cfg.clone(), None, json!({})))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(created.remote_id, "alic0b7a");
    assert_eq!(created.module_data["soft"], "26");
    assert_eq!(created.module_data["insid"], "26_1001");

    let r = reqs(&m);
    let adduser = find(&r, "POST", "/index.php");
    assert!(
        adduser.path.contains("api_key=TESTAPIKEYREMOTE")
            && adduser
                .path
                .contains("api_pass=PASSPASSPASSPASSPASSPASSPASSPASS")
            && adduser.path.contains("api=json")
            && adduser.path.contains("act=adduser"),
        "{}",
        adduser.path
    );
    assert!(
        adduser.body.contains("saveuser=1")
            && adduser.body.contains("username=alic0b7a")
            && adduser.body.contains("user_email=alice%40example.com"),
        "{}",
        adduser.body
    );
    let domain_req = r
        .iter()
        .find(|x| x.method == "POST" && x.path.contains("act=adddomain"))
        .expect("adddomain");
    assert!(
        domain_req.path.contains("useuser=alic0b7a")
            && domain_req.body.contains("domain=alice.example")
            && domain_req.body.contains("ftp_user=alice"),
        "{} {}",
        domain_req.path,
        domain_req.body
    );
    let install = r
        .iter()
        .find(|x| {
            x.method == "POST" && x.path.contains("act=software") && x.path.contains("soft=26")
        })
        .expect("software install");
    assert!(
        install.body.contains("softsubmit=1")
            && install.body.contains("softdomain=alice.example")
            && install.body.contains("softdirectory=blog"),
        "{}",
        install.body
    );

    let s = svc(cfg, Some("alic0b7a"), created.module_data.clone());
    run(p.as_ref(), "suspend", &c, &s).await.unwrap();
    run(p.as_ref(), "unsuspend", &c, &s).await.unwrap();
    let before = reqs(&m).len();
    run(p.as_ref(), "suspend", &c, &s).await.unwrap();
    assert_eq!(reqs(&m).len(), before, "suspend is a no-op");

    let login = run_custom(p.as_ref(), "login", &c, &s, &json!({}))
        .await
        .unwrap();
    assert_eq!(login["url"], "https://soft.test/index.php?rsid=sess-soft-1");
    let sso = p.sso_url(&c, &s, "tok").await.unwrap().unwrap();
    assert!(sso.contains("rsid=sess-soft-1"), "{sso}");

    run(p.as_ref(), "terminate", &c, &s).await.unwrap();
    let after = reqs(&m);
    assert!(
        after.iter().any(|x| {
            x.method == "POST" && x.path.contains("act=remove") && x.body.contains("insid=26_1001")
        }),
        "expected remove install"
    );
    assert!(
        after.iter().any(|x| {
            x.method == "GET"
                && x.path.contains("act=listuser")
                && x.path.contains("deluser=alic0b7a")
        }),
        "expected deluser"
    );

    // Softaculous error object on HTTP 200 must surface as Rejected.
    let (m2, url2) = start(vec![(
        "POST",
        "/index.php",
        200,
        json!({"error": {"username": "user already exists"}}),
    )])
    .await;
    let c2 = conn(&url2, "KEY", json!({"api_pass": "PASS"}));
    let e = run(p.as_ref(), "create", &c2, &svc(json!({}), None, json!({})))
        .await
        .unwrap_err();
    assert!(
        matches!(e, ProvisionError::Rejected { .. }) && e.to_string().contains("already exists"),
        "{e}"
    );
    let _ = m2;
}
            return (StatusCode::from_u16(*st).unwrap(), axum::Json(rb.clone())).into_response();
        p.sso_url(&c, &s, "tok").await.unwrap().is_none(),
        "Plesk SSO needs sso_url with {{token}}"
        da.sso_url(&c, &s, "tok").await.unwrap().is_none(),
        "DirectAdmin SSO needs sso_url with {{token}}"
    let out = run_custom(
        "reissue",
            Some(&made.remote_id),
            json!({"bound_domain": "a.com"}),
        &json!({}),
            json!({"status": "pending_validation", "dcv": {"method": "email"}}),
        "auto_installer": "softaculous",
async fn softaculous_installer_gates_and_vendor_catalog() {
    let (m, url) = start(vec![(
        "GET",
            "iscripts": {
                "26": {"softname": "wp", "name": "WordPress", "desc": "CMS"}
        "KEY",
    let catalog = p.catalog(&c).await.unwrap().expect("catalog rows");
    assert_eq!(catalog.len(), 1);
    assert_eq!(catalog[0].sku, "wp");
    assert_eq!(catalog[0].product_config["auto_installer"], "softaculous");
        json!({"done": true}),
    let c2 = conn(
        &url2,
        "KEY",
        "auto_installer": "none",
        "ftp_user": "u",
        "ftp_pass": "p"
    let created = run(p.as_ref(), "create", &c2, &svc(cfg, None, json!({})))
    assert!(created.module_data.get("soft").is_none());
    let logged = reqs(&m2);
        !logged
            .iter()
            .any(|x| x.method == "POST" && x.path.contains("act=software")),
        "install skipped when auto_installer is none"
    let _ = m;
