//! Softaculous Remote auto-installer (WHMCS Softaculous parity lite).
//!
//! Server "API key" = Softaculous `api_key`. Server setting `api_pass` is the
//! matching Softaculous API password. Every call hits `/index.php` with
//! `api=json` query auth; Softaculous usually returns HTTP 200 and puts
//! failures in an `error` object.
//!
//! Lifecycle hooks:
//! * **create** — `act=adduser`; optional script install when product `soft`
//!   plus domain/FTP fields are set (`act=adddomain`, `act=software`).
//! * **suspend / unsuspend** — no-ops (Remote has no account suspend API).
//! * **terminate** — remove install if known, then `deluser`.
//! * **change_package** — reinstall when `soft` changes and FTP is configured.
//! * **login / sso_url** — admin `createSession` → `redirect_url` / `?rsid=`.
use pelty_provisioning::http::call_raw;
use pelty_provisioning::http::Method;
use pelty_provisioning::util::{domain, form, short_username, str_or};
use pelty_provisioning::{
    fld, remote_id, BoxFuture, CheckoutField, Created, ModuleInfo, ProvisionError, ProvisionResult,
    ProvisioningModule, ServerConn, ServiceCtx, VendorProduct,
};

use crate::installer::{
    auto_install_ready, filter_catalog, parse_softaculous_catalog, script_id,
};
use serde_json::{json, Value};

#[derive(Debug, Clone, Copy)]
pub struct Softaculous;

const FORM: &str = "application/x-www-form-urlencoded";
const JSON: &str = "application/json";

fn err(msg: impl Into<String>) -> ProvisionError {
    ProvisionError::Rejected {
        status: 422,
        message: msg.into(),
    }
}

fn api_pass(server: &ServerConn) -> ProvisionResult<&str> {
    server
        .config
        .get("api_pass")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| ProvisionError::Config("server setting api_pass is required".into()))
}

fn soft_error(r: &Value) -> Option<String> {
    let e = r.get("error")?;
    if e.is_null() {
        return None;
    }
    if let Some(s) = e.as_str().map(str::trim).filter(|s| !s.is_empty()) {
        return Some(s.to_string());
    }
    if let Some(map) = e.as_object() {
        if map.is_empty() {
            return None;
        }
        let parts: Vec<String> = map
            .values()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect();
        if !parts.is_empty() {
            return Some(parts.join("; "));
        }
        return Some(e.to_string());
    }
    Some(e.to_string())
}

fn check(r: Value) -> ProvisionResult<Value> {
    if let Some(msg) = soft_error(&r) {
        return Err(err(msg));
    }
    Ok(r)
}

fn auth_query(server: &ServerConn, extra: &[(&str, &str)]) -> ProvisionResult<String> {
    let pass = api_pass(server)?;
    let mut q: Vec<(&str, &str)> = vec![
        ("api_key", server.api_key.as_str()),
        ("api_pass", pass),
        ("api", "json"),
    ];
    q.extend_from_slice(extra);
    Ok(form(&q))
}

async fn soft_get(server: &ServerConn, extra: &[(&str, &str)]) -> ProvisionResult<Value> {
    let q = auth_query(server, extra)?;
    let r = call_raw(
        server,
        Method::GET,
        &format!("/index.php?{q}"),
        &[("accept", JSON)],
        None,
    )
    .await?;
    check(r)
}

async fn soft_post(
    server: &ServerConn,
    extra: &[(&str, &str)],
    body: &[(&str, &str)],
) -> ProvisionResult<Value> {
    let q = auth_query(server, extra)?;
    let r = call_raw(
        server,
        Method::POST,
        &format!("/index.php?{q}"),
        &[("accept", JSON)],
        Some((FORM, form(body))),
    )
    .await?;
    check(r)
}

fn account(svc: &ServiceCtx) -> String {
    svc.module_data
        .get("username")
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| short_username(&svc.customer_email, &svc.service_id))
}

fn opt_cfg<'a>(c: &'a Value, key: &str) -> Option<&'a str> {
    c.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn session_login_url(server: &ServerConn, r: &Value) -> ProvisionResult<String> {
    if let Some(u) = r
        .get("redirect_url")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Ok(u.to_string());
    }
    let rsid = r
        .get("rsid")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| ProvisionError::Transient("Softaculous returned no session rsid".into()))?;
    Ok(format!(
        "{}/index.php?rsid={rsid}",
        server.base_url.trim_end_matches('/')
    ))
}

async fn create_session(server: &ServerConn, username: &str) -> ProvisionResult<String> {
    let r = soft_get(server, &[("createSession", username)]).await?;
    session_login_url(server, &r)
}

async fn maybe_install(
    server: &ServerConn,
    svc: &ServiceCtx,
    username: &str,
    data: &mut Value,
) -> ProvisionResult<()> {
    if !auto_install_ready(&svc.product_config) {
        return Ok(());
    }
    let soft = script_id(&svc.product_config)
        .ok_or_else(|| ProvisionError::Config("product soft / installer_script is required".into()))?;
    let dom = domain(svc)?;
    let ftp_user = opt_cfg(&svc.product_config, "ftp_user")
        .or_else(|| svc.field("ftp_user"))
        .ok_or_else(|| {
            ProvisionError::Config(
                "auto-install needs product field ftp_user (or custom field ftp_user)".into(),
            )
        })?;
    let ftp_pass = opt_cfg(&svc.product_config, "ftp_pass")
        .or_else(|| svc.field("ftp_pass"))
        .ok_or_else(|| {
            ProvisionError::Config(
                "auto-install needs product field ftp_pass (or custom field ftp_pass)".into(),
            )
        })?;
    let ftp_host = opt_cfg(&svc.product_config, "ftp_host")
        .or_else(|| svc.field("ftp_host"))
        .unwrap_or(dom.as_str());
    let ftp_path = opt_cfg(&svc.product_config, "ftp_path").unwrap_or("/public_html");
    let directory = opt_cfg(&svc.product_config, "directory").unwrap_or("");
    let protocol = opt_cfg(&svc.product_config, "ftp_protocol").unwrap_or("ftp");
    let port = opt_cfg(&svc.product_config, "ftp_port").unwrap_or(if protocol == "sftp" {
        "22"
    } else {
        "21"
    });

    soft_post(
        server,
        &[("act", "adddomain"), ("useuser", username)],
        &[
            ("add_domain", "1"),
            ("domain", dom.as_str()),
            ("server_host", ftp_host),
            ("ftp_user", ftp_user),
            ("ftp_pass", ftp_pass),
            ("ftp_path", ftp_path),
            ("protocol", protocol),
            ("port", port),
        ],
    )
    .await?;

    let admin_user = opt_cfg(&svc.product_config, "admin_username").unwrap_or("admin");
    let admin_pass = opt_cfg(&svc.product_config, "admin_pass")
        .or_else(|| svc.field("admin_pass"))
        .unwrap_or("ChangeMe1!");
    let site_name = opt_cfg(&svc.product_config, "site_name").unwrap_or("My Site");

    let installed = soft_post(
        server,
        &[("act", "software"), ("soft", soft), ("useuser", username)],
        &[
            ("softsubmit", "1"),
            ("softdomain", dom.as_str()),
            ("softdirectory", directory),
            ("admin_username", admin_user),
            ("admin_pass", admin_pass),
            ("admin_email", svc.customer_email.as_str()),
            ("site_name", site_name),
            ("language", str_or(&svc.product_config, "language", "en")),
        ],
    )
    .await?;

    data["domain"] = json!(dom);
    data["soft"] = json!(soft);
    if let Some(insid) = installed
        .pointer("/done/insid")
        .or_else(|| installed.get("insid"))
        .cloned()
    {
        data["insid"] = insid;
    }
    Ok(())
}

fn insid_str(svc: &ServiceCtx) -> Option<String> {
    let v = svc.module_data.get("insid")?;
    v.as_str()
        .map(str::to_string)
        .or_else(|| v.as_i64().map(|n| n.to_string()))
        .or_else(|| v.as_u64().map(|n| n.to_string()))
}

async fn remove_install(
    server: &ServerConn,
    svc: &ServiceCtx,
    username: &str,
) -> ProvisionResult<()> {
    let Some(insid) = insid_str(svc) else {
        return Ok(());
    };
    let _ = soft_post(
        server,
        &[("act", "remove"), ("useuser", username)],
        &[
            ("removeins", "1"),
            ("insid", insid.as_str()),
            ("remove_dir", "1"),
            ("remove_db", "1"),
            ("remove_dbuser", "1"),
        ],
    )
    .await;
    Ok(())
}

impl Softaculous {
    fn id(&self) -> &'static str {
        "softaculous"
    }
}

impl ProvisioningModule for Softaculous {
    fn info(&self) -> ModuleInfo {
        ModuleInfo {
            id: self.id(),
            name: "Softaculous",
            server_fields: vec![fld!("api_pass", "password", true)],
            product_fields: vec![
                fld!("auto_installer", "text", false, "softaculous"),
                fld!("installer_enabled", "checkbox", false, true),
                fld!("installer_apps", "textarea", false),
                fld!("soft", "text", false),
                fld!("installer_script", "text", false),
                fld!("directory", "text", false),
                fld!("ftp_host", "text", false),
                fld!("ftp_user", "text", false),
                fld!("ftp_pass", "password", false),
                fld!("ftp_path", "text", false, "/public_html"),
                fld!("ftp_protocol", "text", false, "ftp"),
                fld!("ftp_port", "text", false),
                fld!("admin_username", "text", false, "admin"),
                fld!("site_name", "text", false),
                fld!("language", "text", false, "en"),
            ],
            actions: vec![],
        }
    }

    fn checkout_fields(&self) -> Vec<CheckoutField> {
        vec![CheckoutField {
            key: "domain",
            name: "Domain",
            description:
                "Primary domain for Softaculous installs (required when auto-install soft is set).",
            kind: "text",
            choices: &[],
            pattern: r"^([a-zA-Z0-9-]{1,63}\.)+[a-zA-Z]{2,63}$",
            required: false,
        }]
    }

    fn custom_actions(&self) -> &'static [&'static str] {
        &["login", "install"]
    }

    fn test_connection<'a>(&'a self, server: &'a ServerConn) -> BoxFuture<'a, ProvisionResult<()>> {
        Box::pin(async move {
            // Admin auth with no act: Softaculous returns user/session info or empty done.
            soft_get(server, &[]).await.map(|_| ())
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
            let u = account(svc);
            let email = svc.customer_email.as_str();
            soft_post(
                server,
                &[("act", "adduser")],
                &[
                    ("saveuser", "1"),
                    ("username", u.as_str()),
                    ("user_email", email),
                    ("num_users", "0"),
                ],
            )
            .await?;
            let mut data = json!({ "username": u });
            maybe_install(server, svc, &u, &mut data).await?;
            Ok(Created {
                remote_id: u,
                module_data: data,
            })
        })
    }

    fn suspend<'a>(
        &'a self,
        _server: &'a ServerConn,
        _svc: &'a ServiceCtx,
    ) -> BoxFuture<'a, ProvisionResult<()>> {
        // Softaculous Remote has no account suspend API (WHMCS Softaculous parity lite).
        Box::pin(async { Ok(()) })
    }

    fn unsuspend<'a>(
        &'a self,
        _server: &'a ServerConn,
        _svc: &'a ServiceCtx,
    ) -> BoxFuture<'a, ProvisionResult<()>> {
        Box::pin(async { Ok(()) })
    }

    fn terminate<'a>(
        &'a self,
        server: &'a ServerConn,
        svc: &'a ServiceCtx,
    ) -> BoxFuture<'a, ProvisionResult<()>> {
        Box::pin(async move {
            let u = remote_id(svc)?;
            remove_install(server, svc, u).await?;
            let owner = str_or(&server.config, "owner", "root");
            soft_get(
                server,
                &[("act", "listuser"), ("deluser", u), ("delowner", owner)],
            )
            .await
            .map(|_| ())
        })
    }

    fn change_package<'a>(
        &'a self,
        server: &'a ServerConn,
        svc: &'a ServiceCtx,
    ) -> BoxFuture<'a, ProvisionResult<()>> {
        Box::pin(async move {
            let u = remote_id(svc)?;
            if !auto_install_ready(&svc.product_config) {
                return Ok(());
            }
            let new_soft = script_id(&svc.product_config);
            let old_soft = svc.module_data.get("soft").and_then(Value::as_str);
            if new_soft.is_none() || new_soft == old_soft {
                return Ok(());
            }
            remove_install(server, svc, u).await?;
            let mut data = svc.module_data.clone();
            if let Some(obj) = data.as_object_mut() {
                obj.remove("insid");
            }
            maybe_install(server, svc, u, &mut data).await?;
            // change_package cannot persist module_data; install id is best-effort
            // until a later custom install / recreate. Softaculous still has the install.
            let _ = data;
            Ok(())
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
            let u = remote_id(svc)?;
            match action {
                "login" => {
                    let url = create_session(server, u).await?;
                    Ok(json!({ "url": url }))
                }
                "install" => {
                    let mut data = svc.module_data.clone();
                    maybe_install(server, svc, u, &mut data).await?;
                    Ok(json!({ "ok": true, "module_data_patch": data }))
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
            let url = create_session(server, remote_id(svc)?).await?;
            Ok(Some(url))
        })
    }

    fn catalog<'a>(
        &'a self,
        server: &'a ServerConn,
    ) -> BoxFuture<'a, ProvisionResult<Option<Vec<VendorProduct>>>> {
        Box::pin(async move {
            let home = soft_get(server, &[("act", "home")]).await?;
            let rows = parse_softaculous_catalog(&home);
            if rows.is_empty() {
                return Ok(None);
            }
            Ok(Some(filter_catalog(rows, &json!({}))))
        })
    }
}
