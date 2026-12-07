//! OpenStack Nova compute with optional Keystone v3 login.
//!
//! Auth modes:
//! - **Pre-issued token** (default): `api_key` is sent as `X-Auth-Token` and
//!   `base_url` is the Nova endpoint (`…/v2.1`).
//! - **Keystone password**: set server `auth_url` (Identity `/v3`), `username`,
//!   `project_id` (or `project_name` + `project_domain`), optional
//!   `user_domain` (default `Default`). `api_key` is the user password;
//!   each Nova call logs in first and uses `X-Subject-Token`.
//! - **Application credential**: set `auth_url` and `application_credential_id`;
//!   `api_key` is the credential secret.
use pelty_provisioning::http::call_raw;
use pelty_provisioning::http::call_raw_headers;
use pelty_provisioning::http::Method;
use pelty_provisioning::util::{gone_ok, hostname};
use pelty_provisioning::{
    cfg_str, fld, remote_id, BoxFuture, Created, ModuleInfo, ProvisionError, ProvisionResult,
    ProvisioningModule, ServerConn, ServiceCtx,
};
use serde_json::{json, Value};

#[derive(Default)]
pub struct OpenStack;

fn cfg_opt<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

/// Resolve `X-Auth-Token`: Keystone login when `auth_url` is set, else the
/// pre-issued token in `api_key`.
async fn auth_token(server: &ServerConn) -> ProvisionResult<String> {
    let Some(auth_url) = cfg_opt(&server.config, "auth_url") else {
        return Ok(server.api_key.clone());
    };
    let keystone = ServerConn {
        base_url: auth_url.trim_end_matches('/').to_string(),
        api_key: server.api_key.clone(),
        config: server.config.clone(),
    };
    let identity = if let Some(id) = cfg_opt(&server.config, "application_credential_id") {
        json!({
            "methods": ["application_credential"],
            "application_credential": {
                "id": id,
                "secret": server.api_key,
            }
        })
    } else {
        let username = cfg_opt(&server.config, "username").ok_or_else(|| {
            ProvisionError::Config("username required for Keystone password auth".into())
        })?;
        let domain = cfg_opt(&server.config, "user_domain").unwrap_or("Default");
        json!({
            "methods": ["password"],
            "password": {
                "user": {
                    "name": username,
                    "domain": { "name": domain },
                    "password": server.api_key,
                }
            }
        })
    };
    let scope = if let Some(pid) = cfg_opt(&server.config, "project_id") {
        json!({ "project": { "id": pid } })
    } else if let Some(pname) = cfg_opt(&server.config, "project_name") {
        let pdom = cfg_opt(&server.config, "project_domain").unwrap_or("Default");
        json!({ "project": { "name": pname, "domain": { "name": pdom } } })
    } else if cfg_opt(&server.config, "application_credential_id").is_some() {
        // Application credentials carry their own scope.
        Value::Null
    } else {
        return Err(ProvisionError::Config(
            "project_id or project_name required for Keystone auth".into(),
        ));
    };
    let mut auth = json!({ "auth": { "identity": identity } });
    if !scope.is_null() {
        auth["auth"]["scope"] = scope;
    }
    let (_body, headers) = call_raw_headers(
        &keystone,
        Method::POST,
        "/auth/tokens",
        &[("accept", "application/json")],
        Some(("application/json", auth.to_string())),
    )
    .await?;
    header(&headers, "x-subject-token")
        .map(str::to_string)
        .ok_or_else(|| ProvisionError::Rejected {
            status: 401,
            message: "Keystone returned no X-Subject-Token".into(),
        })
}

async fn nova(
    server: &ServerConn,
    method: Method,
    path: &str,
    body: Option<Value>,
) -> ProvisionResult<Value> {
    let token = auth_token(server).await?;
    call_raw(
        server,
        method,
        path,
        &[
            ("accept", "application/json"),
            ("x-auth-token", &token),
            ("openstack-api-version", "compute 2.79"),
        ],
        body.map(|b| ("application/json", b.to_string())),
    )
    .await
}

fn sid(svc: &ServiceCtx) -> ProvisionResult<&str> {
    let id = remote_id(svc)?;
    if id.chars().all(|c| c.is_ascii_hexdigit() || c == '-') && !id.is_empty() {
        Ok(id)
    } else {
        Err(ProvisionError::Config("invalid server id".into()))
    }
}

impl ProvisioningModule for OpenStack {
    fn info(&self) -> ModuleInfo {
        ModuleInfo {
            id: "openstack",
            name: "OpenStack (Nova + Keystone)",
            server_fields: vec![
                fld!("auth_url", "url", false),
                fld!("username", "text", false),
                fld!("user_domain", "text", false, "Default"),
                fld!("project_id", "text", false),
                fld!("project_name", "text", false),
                fld!("project_domain", "text", false, "Default"),
                fld!("application_credential_id", "text", false),
            ],
            product_fields: vec![
                fld!("flavor", "text", true),
                fld!("image", "text", true),
                fld!("network", "text", false),
                fld!("key_name", "text", false),
            ],
            actions: vec![],
        }
    }
    fn custom_actions(&self) -> &'static [&'static str] {
        &["start", "stop", "reboot", "console"]
    }
    fn test_connection<'a>(&'a self, server: &'a ServerConn) -> BoxFuture<'a, ProvisionResult<()>> {
        Box::pin(async move {
            nova(server, Method::GET, "/flavors?limit=1", None)
                .await
                .map(|_| ())
        })
    }
    fn create<'a>(
        &'a self,
        server: &'a ServerConn,
        svc: &'a ServiceCtx,
    ) -> BoxFuture<'a, ProvisionResult<Created>> {
        Box::pin(async move {
            if let Some(id) = &svc.remote_id {
                return Ok(Created {
                    remote_id: id.clone(),
                    module_data: svc.module_data.clone(),
                });
            }
            let c = &svc.product_config;
            let mut s = json!({ "name": hostname(svc), "flavorRef": cfg_str(c, "flavor")?, "imageRef": cfg_str(c, "image")?, "metadata": { "pelty_service": svc.service_id } });
            s["networks"] = match c
                .get("network")
                .and_then(Value::as_str)
                .filter(|n| !n.is_empty())
            {
                Some(n) => json!([{ "uuid": n }]),
                None => json!("auto"),
            };
            if let Some(k) = c
                .get("key_name")
                .and_then(Value::as_str)
                .filter(|n| !n.is_empty())
            {
                s["key_name"] = json!(k);
            }
            let r = nova(
                server,
                Method::POST,
                "/servers",
                Some(json!({ "server": s })),
            )
            .await?;
            let id = r
                .pointer("/server/id")
                .and_then(Value::as_str)
                .ok_or_else(|| ProvisionError::Transient("nova returned no server id".into()))?;
            Ok(Created {
                remote_id: id.to_string(),
                module_data: json!({ "initial_password": r.pointer("/server/adminPass") }),
            })
        })
    }
    fn suspend<'a>(
        &'a self,
        server: &'a ServerConn,
        svc: &'a ServiceCtx,
    ) -> BoxFuture<'a, ProvisionResult<()>> {
        Box::pin(async move {
            nova(
                server,
                Method::POST,
                &format!("/servers/{}/action", sid(svc)?),
                Some(json!({ "suspend": null })),
            )
            .await
            .map(|_| ())
        })
    }
    fn unsuspend<'a>(
        &'a self,
        server: &'a ServerConn,
        svc: &'a ServiceCtx,
    ) -> BoxFuture<'a, ProvisionResult<()>> {
        Box::pin(async move {
            nova(
                server,
                Method::POST,
                &format!("/servers/{}/action", sid(svc)?),
                Some(json!({ "resume": null })),
            )
            .await
            .map(|_| ())
        })
    }
    fn terminate<'a>(
        &'a self,
        server: &'a ServerConn,
        svc: &'a ServiceCtx,
    ) -> BoxFuture<'a, ProvisionResult<()>> {
        Box::pin(async move {
            gone_ok(
                nova(
                    server,
                    Method::DELETE,
                    &format!("/servers/{}", sid(svc)?),
                    None,
                )
                .await,
            )
        })
    }
    fn change_package<'a>(
        &'a self,
        server: &'a ServerConn,
        svc: &'a ServiceCtx,
    ) -> BoxFuture<'a, ProvisionResult<()>> {
        Box::pin(async move {
            nova(
                server,
                Method::POST,
                &format!("/servers/{}/action", sid(svc)?),
                Some(json!({ "resize": { "flavorRef": cfg_str(&svc.product_config, "flavor")? } })),
            )
            .await
            .map(|_| ())
        })
    }
    fn custom<'a>(
        &'a self,
        server: &'a ServerConn,
        svc: &'a ServiceCtx,
        action: &'a str,
        _params: &'a Value,
    ) -> BoxFuture<'a, ProvisionResult<Value>> {
        Box::pin(async move {
            let p = format!("/servers/{}", sid(svc)?);
            let body = match action {
                "start" => json!({ "os-start": null }),
                "stop" => json!({ "os-stop": null }),
                "reboot" => json!({ "reboot": { "type": "SOFT" } }),
                "console" => {
                    let r = nova(
                        server,
                        Method::POST,
                        &format!("{p}/remote-consoles"),
                        Some(json!({ "remote_console": { "protocol": "vnc", "type": "novnc" } })),
                    )
                    .await?;
                    return Ok(json!({ "url": r.pointer("/remote_console/url") }));
                }
                _ => return Err(ProvisionError::Config(format!("unknown action {action}"))),
            };
            nova(server, Method::POST, &format!("{p}/action"), Some(body))
                .await
                .map(|_| json!({ "ok": true }))
        })
    }
}
