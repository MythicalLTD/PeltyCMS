//! Shared-hosting control panels: cPanel/WHM, Plesk, DirectAdmin,
//! CyberPanel, HestiaCP and ISPConfig. Each one creates an account (and the
//! primary domain from the service's `domain` custom field) on a package /
//! plan named in the product settings.
//!
//! Softaculous / Installatron (WHMCS Extended-style):
//! - Product `auto_installer` (`none`|`softaculous`|`installatron`|`both`) and
//!   `installer_enabled` gate client one-click installer SSO.
//! - Optional Softaculous Remote / Installatron Server credentials on the
//!   server sync installer catalogs via [`ProvisioningModule::catalog`].
//! - Client actions `softaculous` / `installatron` deep-link through WHM
//!   `create_user_session` (`app=Softaculous` / `Installatron`, overridable).
//!
//! Auth per panel (the server "API key" field):
//! * cPanel/WHM, API token; header `Authorization: whm <user>:<token>`
//!   (user from server setting `username`, default `root`).
//! * Plesk, REST API key, header `X-API-Key`.
//! * DirectAdmin, login key; HTTP Basic `<username>:<key>`, `?json=yes`.
//! * CyberPanel, admin password; JSON `adminUser`/`adminPass`.
//! * HestiaCP, `access_key:secret_key` hash, form API with `returncode`.
//! * ISPConfig, remote user password; JSON remote API with session login.
use crate::installer::{
    filter_catalog, installatron_app, kind_enabled, parse_installatron_catalog,
    parse_softaculous_catalog, script_app, softaculous_app, INSTALLER_INSTALLATRON,
    INSTALLER_SOFTACULOUS,
};
use pelty_provisioning::client_area::PASSWORD_FIELD;
use pelty_provisioning::http::call_raw;
use pelty_provisioning::http::Method;
use pelty_provisioning::util::{domain, form, gen_password, new_password, short_username, str_or};
use pelty_provisioning::{
    cfg_str, fld, remote_id, BoxFuture, ClientActionMeta, ClientArea, ClientAreaTab, Created,
    FieldSpec, ModuleInfo, ProvisionError, ProvisionResult, ProvisioningModule, ServerConn,
    ServiceCtx, VendorProduct,
};
use serde_json::{json, Value};

#[derive(Debug, Clone, Copy)]
pub struct Cpanel;

const JSON: &str = "application/json";

fn user(server: &ServerConn, default: &'static str) -> String {
    str_or(&server.config, "username", default).to_string()
}

fn err(msg: impl Into<String>) -> ProvisionError {
    ProvisionError::Rejected {
        status: 422,
        message: msg.into(),
    }
}

async fn whm(server: &ServerConn, func: &str, args: &[(&str, &str)]) -> ProvisionResult<Value> {
    let auth = format!("whm {}:{}", user(server, "root"), server.api_key);
    let mut q = vec![("api.version", "1")];
    q.extend_from_slice(args);
    let r = call_raw(
        server,
        Method::GET,
        &format!("/json-api/{func}?{}", form(&q)),
        &[("accept", JSON), ("authorization", &auth)],
        None,
    )
    .await?;
    if r.pointer("/metadata/result").and_then(Value::as_i64) != Some(1) {
        return Err(err(r
            .pointer("/metadata/reason")
            .and_then(Value::as_str)
            .unwrap_or("WHM call failed")
            .to_string()));
    }
    Ok(r.get("data").cloned().unwrap_or(Value::Null))
}

async fn session_url(
    server: &ServerConn,
    account: &str,
    app: &str,
) -> ProvisionResult<Option<String>> {
    let mut args = vec![("user", account), ("service", "cpaneld")];
    if !app.is_empty() {
        args.push(("app", app));
    }
    let d = whm(server, "create_user_session", &args).await?;
    Ok(d.get("url").and_then(Value::as_str).map(str::to_string))
}

fn softaculous_remote_configured(server: &ServerConn) -> bool {
    let url = server
        .config
        .get("softaculous_url")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let key = server
        .config
        .get("softaculous_api_key")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let pass = server
        .config
        .get("softaculous_api_pass")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    !url.is_empty() && !key.is_empty() && !pass.is_empty()
}

fn installatron_configured(server: &ServerConn) -> bool {
    let url = server
        .config
        .get("installatron_url")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let key = server
        .config
        .get("installatron_key")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    !url.is_empty() && !key.is_empty()
}

/// Softaculous Remote: `GET {softaculous_url}/?api_key&api_pass&act=home&api=json`
async fn softaculous_remote_home(server: &ServerConn) -> ProvisionResult<Value> {
    let base = server
        .config
        .get("softaculous_url")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .trim_end_matches('/');
    let key = server
        .config
        .get("softaculous_api_key")
        .and_then(Value::as_str)
        .unwrap_or("");
    let pass = server
        .config
        .get("softaculous_api_pass")
        .and_then(Value::as_str)
        .unwrap_or("");
    if base.is_empty() || key.is_empty() || pass.is_empty() {
        return Err(ProvisionError::Config(
            "softaculous_url, softaculous_api_key and softaculous_api_pass are required".into(),
        ));
    }
    // Softaculous Remote is a separate host; call it with an absolute path by
    // temporarily pointing ServerConn at that base (api_key unused for auth).
    let remote = ServerConn {
        base_url: base.to_string(),
        api_key: server.api_key.clone(),
        config: server.config.clone(),
    };
    let path = format!(
        "/index.php?{}&act=home&api=json",
        form(&[("api_key", key), ("api_pass", pass)])
    );
    call_raw(&remote, Method::GET, &path, &[("accept", JSON)], None).await
}

/// Installatron Server browser list (`cmd=browser`).
async fn installatron_browser(server: &ServerConn) -> ProvisionResult<Value> {
    let base = server
        .config
        .get("installatron_url")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .trim_end_matches('/');
    let key = server
        .config
        .get("installatron_key")
        .and_then(Value::as_str)
        .unwrap_or("");
    if base.is_empty() || key.is_empty() {
        return Err(ProvisionError::Config(
            "installatron_url and installatron_key are required".into(),
        ));
    }
    let remote = ServerConn {
        base_url: base.to_string(),
        api_key: server.api_key.clone(),
        config: server.config.clone(),
    };
    let body = form(&[("cmd", "browser")]);
    call_raw(
        &remote,
        Method::POST,
        "/",
        &[("accept", JSON), ("x-api-key", key)],
        Some(("application/x-www-form-urlencoded", body)),
    )
    .await
}

impl Cpanel {
    fn id(&self) -> &'static str {
        "cpanel"
    }
    fn account(&self, svc: &ServiceCtx) -> String {
        svc.module_data
            .get("username")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| short_username(&svc.customer_email, &svc.service_id))
    }
}

impl ProvisioningModule for Cpanel {
    fn info(&self) -> ModuleInfo {
        let (name, server_fields, product_fields): (&'static str, Vec<FieldSpec>, Vec<FieldSpec>) = (
            "cPanel / WHM",
            vec![
                fld!("username", "text", true, "root"),
                fld!("softaculous_url", "text", false),
                fld!("softaculous_api_key", "password", false),
                fld!("softaculous_api_pass", "password", false),
                fld!("softaculous_app", "text", false, "Softaculous"),
                fld!("installatron_url", "text", false),
                fld!("installatron_key", "password", false),
                fld!("installatron_app", "text", false, "Installatron"),
            ],
            vec![
                fld!("package", "text", true),
                fld!("ip", "text", false),
                fld!("cgi", "text", false),
                // WHMCS Extended: enable Softaculous / Installatron per product.
                fld!("auto_installer", "text", false, "none"),
                fld!("installer_enabled", "checkbox", false, true),
                fld!("installer_apps", "textarea", false),
                fld!("installer_default_app", "text", false),
            ],
        );
        ModuleInfo {
            id: self.id(),
            name,
            server_fields,
            product_fields,
            actions: vec![],
        }
    }

    fn custom_actions(&self) -> &'static [&'static str] {
        &["change_password", "login", "softaculous", "installatron"]
    }

    fn client_area(&self) -> ClientArea {
        ClientArea {
            tabs: vec![
                ClientAreaTab {
                    id: "overview".into(),
                    title: "Overview".into(),
                    kind: "overview".into(),
                    view: None,
                },
                ClientAreaTab {
                    id: "details".into(),
                    title: "Details".into(),
                    kind: "data".into(),
                    view: None,
                },
                ClientAreaTab {
                    id: "usage".into(),
                    title: "Usage".into(),
                    kind: "usage".into(),
                    view: None,
                },
                ClientAreaTab {
                    id: "actions".into(),
                    title: "Actions".into(),
                    kind: "actions".into(),
                    view: None,
                },
            ],
            actions: vec![
                ClientActionMeta {
                    id: "change_password",
                    label: "Change password",
                    description: "Set a new cPanel account password.",
                    danger: false,
                    fields: &[PASSWORD_FIELD],
                },
                ClientActionMeta {
                    id: "login",
                    label: "Log in to cPanel",
                    description: "Open a one-click cPanel session for this account.",
                    danger: false,
                    fields: &[],
                },
                ClientActionMeta {
                    id: "softaculous",
                    label: "Softaculous",
                    description: "One-click Softaculous installer (SSO deep-link).",
                    danger: false,
                    fields: &[],
                },
                ClientActionMeta {
                    id: "installatron",
                    label: "Installatron",
                    description: "One-click Installatron installer (SSO deep-link).",
                    danger: false,
                    fields: &[],
                },
            ],
        }
    }

    fn test_connection<'a>(&'a self, server: &'a ServerConn) -> BoxFuture<'a, ProvisionResult<()>> {
        Box::pin(async move { whm(server, "version", &[]).await.map(|_| ()) })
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
            let dom = domain(svc)?;
            let u = self.account(svc);
            let pw = gen_password(16);
            let email = svc.customer_email.as_str();
            let data = json!({ "username": u, "domain": dom, "initial_password": pw });
            {
                let pkg = cfg_str(c, "package")?;
                let mut args = vec![
                    ("username", u.as_str()),
                    ("domain", dom.as_str()),
                    ("plan", pkg),
                    ("password", pw.as_str()),
                    ("contactemail", email),
                ];
                if let Some(ip) = c
                    .get("ip")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                {
                    args.push(("ip", ip));
                }
                whm(server, "createacct", &args).await?;
            }
            Ok(Created {
                remote_id: u,
                module_data: data,
            })
        })
    }

    fn suspend<'a>(
        &'a self,
        server: &'a ServerConn,
        svc: &'a ServiceCtx,
    ) -> BoxFuture<'a, ProvisionResult<()>> {
        Box::pin(async move {
            let u = remote_id(svc)?;
            whm(
                server,
                "suspendacct",
                &[("user", u), ("reason", "Suspended by billing")],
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
            let u = remote_id(svc)?;
            whm(server, "unsuspendacct", &[("user", u)])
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
            let u = remote_id(svc)?;
            whm(server, "removeacct", &[("user", u)]).await.map(|_| ())
        })
    }

    fn change_package<'a>(
        &'a self,
        server: &'a ServerConn,
        svc: &'a ServiceCtx,
    ) -> BoxFuture<'a, ProvisionResult<()>> {
        Box::pin(async move {
            let u = remote_id(svc)?;
            let c = &svc.product_config;
            whm(
                server,
                "changepackage",
                &[("user", u), ("pkg", cfg_str(c, "package")?)],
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
            let u = remote_id(svc)?;
            match action {
                "change_password" => {
                    let pw = new_password(params)?;
                    whm(server, "passwd", &[("user", u), ("password", &pw)])
                        .await
                        .map(|_| ())?;
                    Ok(json!({ "password": pw }))
                }
                "login" => {
                    let d = whm(
                        server,
                        "create_user_session",
                        &[("user", u), ("service", "cpaneld")],
                    )
                    .await?;
                    Ok(json!({ "url": d.get("url") }))
                }
                "softaculous" => {
                    if !kind_enabled(&svc.product_config, INSTALLER_SOFTACULOUS) {
                        return Err(ProvisionError::Config(
                            "Softaculous is disabled for this product".into(),
                        ));
                    }
                    let app = script_app(params, &svc.product_config)
                        .unwrap_or_else(|| softaculous_app(&server.config).to_string());
                    let url = session_url(server, u, &app).await?;
                    Ok(json!({ "url": url, "installer": INSTALLER_SOFTACULOUS, "app": app }))
                }
                "installatron" => {
                    if !kind_enabled(&svc.product_config, INSTALLER_INSTALLATRON) {
                        return Err(ProvisionError::Config(
                            "Installatron is disabled for this product".into(),
                        ));
                    }
                    let app = script_app(params, &svc.product_config)
                        .unwrap_or_else(|| installatron_app(&server.config).to_string());
                    let url = session_url(server, u, &app).await?;
                    Ok(json!({ "url": url, "installer": INSTALLER_INSTALLATRON, "app": app }))
                }
                _ => Err(ProvisionError::Config(format!("unknown action {action}"))),
            }
        })
    }

    fn sso_url<'a>(
        &'a self,
        server: &'a ServerConn,
        svc: &'a ServiceCtx,
        token: &'a str,
    ) -> BoxFuture<'a, ProvisionResult<Option<String>>> {
        Box::pin(async move {
            let _ = token;
            // Prefer Softaculous / Installatron deep-link when the product enables it.
            let app = if kind_enabled(&svc.product_config, INSTALLER_SOFTACULOUS)
                && !kind_enabled(&svc.product_config, INSTALLER_INSTALLATRON)
            {
                softaculous_app(&server.config)
            } else if kind_enabled(&svc.product_config, INSTALLER_INSTALLATRON)
                && !kind_enabled(&svc.product_config, INSTALLER_SOFTACULOUS)
            {
                installatron_app(&server.config)
            } else {
                ""
            };
            session_url(server, remote_id(svc)?, app).await
        })
    }

    fn catalog<'a>(
        &'a self,
        server: &'a ServerConn,
    ) -> BoxFuture<'a, ProvisionResult<Option<Vec<VendorProduct>>>> {
        Box::pin(async move {
            let mut rows = Vec::new();
            if softaculous_remote_configured(server) {
                rows.extend(parse_softaculous_catalog(
                    &softaculous_remote_home(server).await?,
                ));
            }
            if installatron_configured(server) {
                rows.extend(parse_installatron_catalog(
                    &installatron_browser(server).await?,
                ));
            }
            if rows.is_empty() {
                return Ok(None);
            }
            // Deduplicate by sku (Softaculous wins on collision).
            let mut seen = std::collections::BTreeSet::new();
            rows.retain(|p| seen.insert(p.sku.to_ascii_lowercase()));
            Ok(Some(filter_catalog(rows, &json!({}))))
        })
    }
}
