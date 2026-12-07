//! SpamExperts / N-able Mail Assure Control Panel API provisioning.
//!
//! Contract (HTTP Basic `username:api_key`, path-style GET, `/format/json/`):
//! - `/api/auth/getrole/` — connection test
//! - `/api/domain/add/domain/{d}/destinations/{json}/format/json/`
//! - `/api/domain/getroute/domain/{d}/format/json/`
//! - `/api/domain/edit/domain/{d}/destinations/{json}/format/json/`
//! - `/api/domain/filtering/domain/{d}/filtering/{enable|disable}/format/json/`
//! - `/api/domain/remove/domain/{d}/format/json/`
//! - `/api/authticket/create/username/{d}/format/json/` — SSO
//!
//! Mock-tested only — not verified against a live SpamExperts tenant.
use base64::Engine;
use pelty_provisioning::http::call_raw;
use pelty_provisioning::http::Method;
use pelty_provisioning::util::{domain, enc, gone_ok, str_or};
use pelty_provisioning::{
    fld, remote_id, BoxFuture, Created, ModuleInfo, ProvisionError, ProvisionResult,
    ProvisioningModule, ServerConn, ServiceCtx,
};
use serde_json::{json, Value};

const J: &str = "application/json";

#[derive(Default)]
pub struct SpamExperts;

fn username(server: &ServerConn) -> String {
    str_or(&server.config, "username", "admin").to_string()
}

fn panel_url(server: &ServerConn) -> String {
    str_or(
        &server.config,
        "panel_url",
        "https://login.antispamcloud.com",
    )
    .trim_end_matches('/')
    .to_string()
}

fn basic(server: &ServerConn) -> ProvisionResult<String> {
    if server.api_key.trim().is_empty() {
        return Err(ProvisionError::Config(
            "missing SpamExperts API password".into(),
        ));
    }
    let token = base64::engine::general_purpose::STANDARD
        .encode(format!("{}:{}", username(server), server.api_key));
    Ok(format!("Basic {token}"))
}

async fn api(server: &ServerConn, path: &str) -> ProvisionResult<Value> {
    let auth = basic(server)?;
    let r = call_raw(
        server,
        Method::GET,
        path,
        &[("accept", J), ("authorization", &auth)],
        None,
    )
    .await?;
    // Control Panel API returns 200 with `messages.error` / `result: false` on failure.
    let failed = match r.get("result") {
        Some(Value::Bool(false)) => true,
        Some(Value::Number(n)) => n.as_i64() == Some(0),
        _ => r
            .pointer("/messages/error")
            .map(|e| match e {
                Value::Array(a) => !a.is_empty(),
                Value::String(s) => !s.is_empty(),
                _ => false,
            })
            .unwrap_or(false),
    };
    if failed {
        let msg = r
            .pointer("/messages/error/0")
            .and_then(Value::as_str)
            .or_else(|| r.pointer("/messages/error").and_then(Value::as_str))
            .unwrap_or("SpamExperts API rejected the request");
        return Err(ProvisionError::Rejected {
            status: 422,
            message: msg.to_string(),
        });
    }
    Ok(r)
}

fn destinations(svc: &ServiceCtx) -> Vec<String> {
    if let Some(arr) = svc
        .custom_fields
        .get("destinations")
        .and_then(Value::as_array)
    {
        let v: Vec<String> = arr
            .iter()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        if !v.is_empty() {
            return v;
        }
    }
    let one = svc
        .custom_fields
        .get("destination")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| str_or(&svc.product_config, "destination", "mail.example.com").into());
    vec![one]
}

fn domain_id(svc: &ServiceCtx) -> ProvisionResult<String> {
    if let Ok(id) = remote_id(svc) {
        return Ok(id.to_string());
    }
    domain(svc)
}

impl ProvisioningModule for SpamExperts {
    fn info(&self) -> ModuleInfo {
        ModuleInfo {
            id: "spamexperts",
            name: "SpamExperts / Mail Assure",
            server_fields: vec![
                fld!("username", "text", true, "admin"),
                fld!(
                    "panel_url",
                    "text",
                    false,
                    "https://login.antispamcloud.com"
                ),
            ],
            product_fields: vec![
                fld!("destination", "text", false, "mail.example.com"),
                fld!("incoming", "text", false, "1"),
                fld!("outgoing", "text", false, "0"),
            ],
            actions: vec![],
        }
    }

    fn checkout_fields(&self) -> Vec<pelty_provisioning::CheckoutField> {
        vec![
            pelty_provisioning::CheckoutField {
                key: "domain",
                name: "Domain",
                description: "Domain to protect with SpamExperts filtering",
                kind: "text",
                choices: &[],
                pattern: r"^([a-zA-Z0-9-]{1,63}\.)+[a-zA-Z]{2,63}$",
                required: true,
            },
            pelty_provisioning::CheckoutField {
                key: "destination",
                name: "Destination mail host (optional)",
                description: "Hostname or IP that receives cleaned mail",
                kind: "text",
                choices: &[],
                pattern: "",
                required: false,
            },
        ]
    }

    fn custom_actions(&self) -> &'static [&'static str] {
        &["status", "set_destinations", "login"]
    }

    fn test_connection<'a>(&'a self, server: &'a ServerConn) -> BoxFuture<'a, ProvisionResult<()>> {
        Box::pin(async move {
            api(server, "/api/auth/getrole/format/json/")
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
            let d = domain(svc)?;
            let dest = destinations(svc);
            let dest_json = serde_json::to_string(&dest).unwrap_or_else(|_| "[]".into());
            let path = format!(
                "/api/domain/add/domain/{}/destinations/{}/format/json/",
                enc(&d),
                enc(&dest_json)
            );
            api(server, &path).await?;
            // Optional product toggles for incoming/outgoing (best-effort).
            let incoming = str_or(&svc.product_config, "incoming", "1");
            let outgoing = str_or(&svc.product_config, "outgoing", "0");
            let _ = api(
                server,
                &format!(
                    "/api/domain/setproducts/domain/{}/incoming/{}/outgoing/{}/archiving/0/format/json/",
                    enc(&d),
                    enc(incoming),
                    enc(outgoing)
                ),
            )
            .await;
            Ok(Created {
                remote_id: d.clone(),
                module_data: json!({
                    "domain": d,
                    "destinations": dest,
                    "filtering": "enable",
                }),
            })
        })
    }

    fn suspend<'a>(
        &'a self,
        server: &'a ServerConn,
        svc: &'a ServiceCtx,
    ) -> BoxFuture<'a, ProvisionResult<()>> {
        Box::pin(async move {
            let d = domain_id(svc)?;
            api(
                server,
                &format!(
                    "/api/domain/filtering/domain/{}/filtering/disable/format/json/",
                    enc(&d)
                ),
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
            let d = domain_id(svc)?;
            api(
                server,
                &format!(
                    "/api/domain/filtering/domain/{}/filtering/enable/format/json/",
                    enc(&d)
                ),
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
            let d = domain_id(svc)?;
            gone_ok(
                api(
                    server,
                    &format!("/api/domain/remove/domain/{}/format/json/", enc(&d)),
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
            let d = domain_id(svc)?;
            let incoming = str_or(&svc.product_config, "incoming", "1");
            let outgoing = str_or(&svc.product_config, "outgoing", "0");
            api(
                server,
                &format!(
                    "/api/domain/setproducts/domain/{}/incoming/{}/outgoing/{}/archiving/0/format/json/",
                    enc(&d),
                    enc(incoming),
                    enc(outgoing)
                ),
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
        params: &'a Value,
    ) -> BoxFuture<'a, ProvisionResult<Value>> {
        Box::pin(async move {
            let d = domain_id(svc)?;
            match action {
                "status" => {
                    let r = api(
                        server,
                        &format!(
                            "/api/domain/getroute/domain/{}/format/json/",
                            enc(&d)
                        ),
                    )
                    .await?;
                    Ok(json!({
                        "destinations": r.get("result").cloned().unwrap_or(r.clone()),
                        "module_data_patch": { "domain": d },
                    }))
                }
                "set_destinations" => {
                    let dest = params
                        .get("destinations")
                        .cloned()
                        .or_else(|| {
                            params
                                .get("destination")
                                .and_then(Value::as_str)
                                .map(|s| json!([s]))
                        })
                        .ok_or_else(|| {
                            ProvisionError::Config("destinations array is required".into())
                        })?;
                    let dest_json = serde_json::to_string(&dest).unwrap_or_else(|_| "[]".into());
                    api(
                        server,
                        &format!(
                            "/api/domain/edit/domain/{}/destinations/{}/format/json/",
                            enc(&d),
                            enc(&dest_json)
                        ),
                    )
                    .await?;
                    Ok(json!({
                        "ok": true,
                        "module_data_patch": { "destinations": dest },
                    }))
                }
                "login" => {
                    let r = api(
                        server,
                        &format!(
                            "/api/authticket/create/username/{}/format/json/",
                            enc(&d)
                        ),
                    )
                    .await?;
                    let ticket = r
                        .get("result")
                        .and_then(Value::as_str)
                        .or_else(|| r.as_str())
                        .ok_or_else(|| {
                            ProvisionError::Transient("authticket missing in response".into())
                        })?;
                    let url = format!("{}/?authticket={ticket}", panel_url(server));
                    Ok(json!({ "url": url, "ticket": ticket }))
                }
                _ => Err(ProvisionError::Config(format!("unknown action {action}"))),
            }
        })
    }

    fn sso_url<'a>(
        &'a self,
        server: &'a ServerConn,
        svc: &'a ServiceCtx,
        _token: &'a str,
    ) -> BoxFuture<'a, ProvisionResult<Option<String>>> {
        Box::pin(async move {
            let d = domain_id(svc)?;
            let r = api(
                server,
                &format!(
                    "/api/authticket/create/username/{}/format/json/",
                    enc(&d)
                ),
            )
            .await?;
            let ticket = r
                .get("result")
                .and_then(Value::as_str)
                .or_else(|| r.as_str());
            Ok(ticket.map(|t| format!("{}/?authticket={t}", panel_url(server))))
        })
    }
}
