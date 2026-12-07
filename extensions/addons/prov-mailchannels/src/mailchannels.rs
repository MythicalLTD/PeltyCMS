//! MailChannels Inbound Filtering provisioning (REST).
//!
//! Contract (`https://api.mailchannels.net/inbound/v1`, header `X-API-Key`):
//! - `GET /subscriptions` — connection test
//! - `POST /domains` — provision domain
//! - `GET /domains/{domain}` — status
//! - `PUT /domains/{domain}/downstream-address` — set / clear downstream
//! - `GET /domains/{domain}/login-link` — domain-admin SSO
//! - `DELETE /domains/{domain}` — de-provision
//!
//! Mock-tested only — not verified against a live MailChannels account.
use pelty_provisioning::http::call_raw;
use pelty_provisioning::http::Method;
use pelty_provisioning::util::{domain, gone_ok, str_or};
use pelty_provisioning::{
    cfg_str, fld, remote_id, BoxFuture, Created, ModuleInfo, ProvisionError, ProvisionResult,
    ProvisioningModule, ServerConn, ServiceCtx,
};
use serde_json::{json, Value};

const J: &str = "application/json";

#[derive(Default)]
pub struct MailChannels;

fn api_key(server: &ServerConn) -> ProvisionResult<&str> {
    let k = server.api_key.trim();
    if k.is_empty() {
        Err(ProvisionError::Config(
            "missing MailChannels API key".into(),
        ))
    } else {
        Ok(k)
    }
}

fn headers<'a>(key: &'a str) -> [(&'a str, &'a str); 2] {
    [("accept", J), ("x-api-key", key)]
}

fn reject_payload_errors(r: &Value) -> ProvisionResult<()> {
    let Some(errs) = r.get("errors") else {
        return Ok(());
    };
    let message = match errs {
        Value::Array(a) if a.is_empty() => return Ok(()),
        Value::Array(a) => a
            .first()
            .and_then(|e| {
                e.get("detail")
                    .or_else(|| e.get("message"))
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
            .or_else(|| a.first().and_then(Value::as_str).map(str::to_string))
            .unwrap_or_else(|| "MailChannels API rejected the request".into()),
        Value::String(s) if !s.is_empty() => s.clone(),
        _ => return Ok(()),
    };
    Err(ProvisionError::Rejected {
        status: 422,
        message,
    })
}

async fn api(
    server: &ServerConn,
    method: Method,
    path: &str,
    body: Option<&Value>,
) -> ProvisionResult<Value> {
    let key = api_key(server)?;
    let hs = headers(key);
    let raw = body.map(|b| ("application/json", b.to_string()));
    let r = call_raw(server, method, path, &hs, raw).await?;
    reject_payload_errors(&r)?;
    Ok(r)
}

fn subscription(svc: &ServiceCtx) -> ProvisionResult<String> {
    if let Ok(s) = cfg_str(&svc.product_config, "subscription_handle") {
        return Ok(s.to_string());
    }
    let s = str_or(&svc.product_config, "subscription", "");
    if s.is_empty() {
        Err(ProvisionError::Config(
            "product needs subscription_handle".into(),
        ))
    } else {
        Ok(s.to_string())
    }
}

fn downstream_target(svc: &ServiceCtx) -> String {
    svc.custom_fields
        .get("downstream_host")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            str_or(&svc.product_config, "downstream_host", "mail.example.com").to_string()
        })
}

fn downstream_port(svc: &ServiceCtx) -> u64 {
    svc.custom_fields
        .get("downstream_port")
        .and_then(Value::as_u64)
        .or_else(|| {
            svc.product_config
                .get("downstream_port")
                .and_then(Value::as_u64)
        })
        .unwrap_or(25)
}

fn normalize_target(host: &str) -> String {
    let h = host.trim().trim_end_matches('.');
    format!("{h}.")
}

fn downstream_records(host: &str, port: u64) -> Value {
    json!({
        "records": [{
            "priority": 10,
            "weight": 10,
            "port": port,
            "target": normalize_target(host),
        }]
    })
}

fn domain_id(svc: &ServiceCtx) -> ProvisionResult<String> {
    if let Ok(id) = remote_id(svc) {
        return Ok(id.to_string());
    }
    domain(svc)
}

impl ProvisioningModule for MailChannels {
    fn info(&self) -> ModuleInfo {
        ModuleInfo {
            id: "mailchannels",
            name: "MailChannels Inbound Filtering",
            server_fields: vec![],
            product_fields: vec![
                fld!("subscription_handle", "text", true),
                fld!("downstream_host", "text", false, "mail.example.com"),
                fld!("downstream_port", "number", false, 25),
                fld!("abuse_policy", "text", false, "quarantine"),
            ],
            actions: vec![],
        }
    }

    fn checkout_fields(&self) -> Vec<pelty_provisioning::CheckoutField> {
        vec![
            pelty_provisioning::CheckoutField {
                key: "domain",
                name: "Domain",
                description: "Domain to protect with MailChannels inbound filtering",
                kind: "text",
                choices: &[],
                pattern: r"^([a-zA-Z0-9-]{1,63}\.)+[a-zA-Z]{2,63}$",
                required: true,
            },
            pelty_provisioning::CheckoutField {
                key: "downstream_host",
                name: "Downstream mail host (optional)",
                description: "Hostname that receives cleaned mail after filtering",
                kind: "text",
                choices: &[],
                pattern: "",
                required: false,
            },
        ]
    }

    fn custom_actions(&self) -> &'static [&'static str] {
        &["status", "set_downstream", "login_link"]
    }

    fn test_connection<'a>(&'a self, server: &'a ServerConn) -> BoxFuture<'a, ProvisionResult<()>> {
        Box::pin(async move {
            api(server, Method::GET, "/subscriptions", None)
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
            let sub = subscription(svc)?;
            let host = downstream_target(svc);
            let port = downstream_port(svc);
            let policy = str_or(&svc.product_config, "abuse_policy", "quarantine");
            let body = json!({
                "domain": d,
                "subscriptionHandle": sub,
                "admins": [svc.customer_email],
                "aliases": [],
                "downstreamAddresses": [{
                    "priority": 10,
                    "weight": 10,
                    "port": port,
                    "target": normalize_target(&host),
                }],
                "settings": { "abusePolicy": policy },
            });
            let r = api(
                server,
                Method::POST,
                "/domains?associate-key=true",
                Some(&body),
            )
            .await?;
            Ok(Created {
                remote_id: d.clone(),
                module_data: json!({
                    "domain": d,
                    "subscription_handle": sub,
                    "downstream_host": host,
                    "status": r.get("domain").cloned().unwrap_or(json!(d)),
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
            let body = json!({ "records": [] });
            api(
                server,
                Method::PUT,
                &format!("/domains/{d}/downstream-address"),
                Some(&body),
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
            let host = svc
                .module_data
                .get("downstream_host")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| downstream_target(svc));
            let port = downstream_port(svc);
            let body = downstream_records(&host, port);
            api(
                server,
                Method::PUT,
                &format!("/domains/{d}/downstream-address"),
                Some(&body),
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
            gone_ok(api(server, Method::DELETE, &format!("/domains/{d}"), None).await)
        })
    }

    fn change_package<'a>(
        &'a self,
        _s: &'a ServerConn,
        _svc: &'a ServiceCtx,
    ) -> BoxFuture<'a, ProvisionResult<()>> {
        Box::pin(async {
            Err(ProvisionError::Config(
                "MailChannels filtering has no package change; edit product settings".into(),
            ))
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
                    let r = api(server, Method::GET, &format!("/domains/{d}"), None).await?;
                    Ok(json!({
                        "domain": r.get("domain"),
                        "downstreamAddresses": r.get("downstreamAddresses"),
                        "settings": r.get("settings"),
                        "module_data_patch": {
                            "status": r.get("domain").cloned().unwrap_or(json!(d)),
                        }
                    }))
                }
                "set_downstream" => {
                    let host = params
                        .get("downstream_host")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .ok_or_else(|| {
                            ProvisionError::Config("downstream_host is required".into())
                        })?;
                    let port = params
                        .get("downstream_port")
                        .and_then(Value::as_u64)
                        .unwrap_or(25);
                    let body = downstream_records(host, port);
                    api(
                        server,
                        Method::PUT,
                        &format!("/domains/{d}/downstream-address"),
                        Some(&body),
                    )
                    .await?;
                    Ok(json!({
                        "ok": true,
                        "module_data_patch": { "downstream_host": host },
                    }))
                }
                "login_link" => {
                    let r = api(
                        server,
                        Method::GET,
                        &format!("/domains/{d}/login-link"),
                        None,
                    )
                    .await?;
                    let url = r.get("loginLink").and_then(Value::as_str).ok_or_else(|| {
                        ProvisionError::Transient("login link missing in response".into())
                    })?;
                    Ok(json!({ "url": url }))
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
                Method::GET,
                &format!("/domains/{d}/login-link"),
                None,
            )
            .await?;
            Ok(r.get("loginLink")
                .and_then(Value::as_str)
                .map(str::to_string))
        })
    }
}
