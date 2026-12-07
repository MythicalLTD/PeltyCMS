//! Licensing module: issues license keys; the verify primitives (`sign`, `decide`) stay in the host.
//!
//! WHMCS Licensing Addon parity: mint a key on create, reflect suspend/terminate via the
//! service status on the public verify endpoint, and expose **reissue** to clear the
//! domain / IP / directory binding so the next check can re-bind. There is no remote
//! panel, so SSO always returns `None`.
use pelty_provisioning::licensing::*;
use pelty_provisioning::{
    fld, BoxFuture, ClientActionMeta, ClientArea, ClientAreaTab, Created, ModuleInfo,
    ProvisionError, ProvisionResult, ProvisioningModule, ServerConn, ServiceCtx,
};
use serde_json::{json, Value};

#[derive(Default)]
pub struct Licensing;

impl ProvisioningModule for Licensing {
    fn info(&self) -> ModuleInfo {
        ModuleInfo {
            id: "licensing",
            name: "Software licensing",
            server_fields: vec![],
            product_fields: vec![
                fld!("key_prefix", "text", false),
                fld!("bind_domain", "checkbox", false, true),
                fld!("bind_ip", "checkbox", false, true),
                fld!("bind_directory", "checkbox", false, false),
            ],
            actions: vec![],
        }
    }
    fn custom_actions(&self) -> &'static [&'static str] {
        &["reissue", "status"]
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
                    title: "License".into(),
                    kind: "data".into(),
                    view: None,
                },
                ClientAreaTab {
                    id: "usage".into(),
                    title: "Binding".into(),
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
                    id: "status",
                    label: "Refresh binding",
                    description: "Show the current domain / IP / directory binding for this key.",
                    danger: false,
                    fields: &[],
                },
                ClientActionMeta {
                    id: "reissue",
                    label: "Reissue license",
                    description:
                        "Clear the installation binding so the next verify call can re-bind.",
                    danger: true,
                    fields: &[],
                },
            ],
        }
    }
    fn test_connection<'a>(&'a self, server: &'a ServerConn) -> BoxFuture<'a, ProvisionResult<()>> {
        Box::pin(async move {
            if server.api_key.len() < 16 {
                return Err(ProvisionError::Config(
                    "signing secret (API key) must be at least 16 characters".into(),
                ));
            }
            Ok(())
        })
    }
    fn create<'a>(
        &'a self,
        _server: &'a ServerConn,
        svc: &'a ServiceCtx,
    ) -> BoxFuture<'a, ProvisionResult<Created>> {
        Box::pin(async move {
            if let Some(id) = &svc.remote_id {
                return Ok(Created {
                    remote_id: id.clone(),
                    module_data: svc.module_data.clone(),
                });
            }
            let key = generate_key(
                svc.product_config
                    .get("key_prefix")
                    .and_then(Value::as_str)
                    .unwrap_or(""),
            );
            Ok(Created {
                remote_id: key,
                module_data: json!({}),
            })
        })
    }
    fn suspend<'a>(
        &'a self,
        _s: &'a ServerConn,
        _svc: &'a ServiceCtx,
    ) -> BoxFuture<'a, ProvisionResult<()>> {
        Box::pin(async { Ok(()) })
    }
    fn unsuspend<'a>(
        &'a self,
        _s: &'a ServerConn,
        _svc: &'a ServiceCtx,
    ) -> BoxFuture<'a, ProvisionResult<()>> {
        Box::pin(async { Ok(()) })
    }
    fn terminate<'a>(
        &'a self,
        _s: &'a ServerConn,
        _svc: &'a ServiceCtx,
    ) -> BoxFuture<'a, ProvisionResult<()>> {
        Box::pin(async { Ok(()) })
    }
    fn change_package<'a>(
        &'a self,
        _s: &'a ServerConn,
        _svc: &'a ServiceCtx,
    ) -> BoxFuture<'a, ProvisionResult<()>> {
        Box::pin(async { Ok(()) })
    }
    /// No remote panel — licensing is verified via `POST /api/v1/licensing/verify`.
    fn sso_url<'a>(
        &'a self,
        _server: &'a ServerConn,
        _svc: &'a ServiceCtx,
        _token: &'a str,
    ) -> BoxFuture<'a, ProvisionResult<Option<String>>> {
        Box::pin(async move { Ok(None) })
    }
    fn usage<'a>(
        &'a self,
        _server: &'a ServerConn,
        svc: &'a ServiceCtx,
    ) -> BoxFuture<'a, ProvisionResult<Option<Value>>> {
        Box::pin(async move {
            Ok(Some(json!({
                "bound_domain": svc.module_data.get("bound_domain"),
                "bound_ip": svc.module_data.get("bound_ip"),
                "bound_directory": svc.module_data.get("bound_directory"),
            })))
        })
    }
    fn custom<'a>(
        &'a self,
        _s: &'a ServerConn,
        svc: &'a ServiceCtx,
        action: &'a str,
        _p: &'a Value,
    ) -> BoxFuture<'a, ProvisionResult<Value>> {
        Box::pin(async move {
            match action {
                "reissue" => Ok(json!({
                    "ok": true,
                    "module_data_patch": {
                        "bound_domain": null,
                        "bound_ip": null,
                        "bound_directory": null,
                    }
                })),
                "status" => Ok(json!({
                    "bound_domain": svc.module_data.get("bound_domain"),
                    "bound_ip": svc.module_data.get("bound_ip"),
                    "bound_directory": svc.module_data.get("bound_directory"),
                })),
                _ => Err(ProvisionError::Config(format!("unknown action {action}"))),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_area_marks_reissue_danger() {
        let a = Licensing.client_area();
        assert!(a.actions.iter().any(|x| x.id == "reissue" && x.danger));
        assert!(a.actions.iter().any(|x| x.id == "status"));
    }
}
