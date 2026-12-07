//! SSL certificate ordering through a reseller REST API (Sectigo/GoGetSSL /
//! MarketConnect style): create = place an order (CSR + DCV method),
//! suspend/unsuspend are no-ops (certificates cannot be paused),
//! terminate = cancel/revoke.
//!
//! Custom buttons: status, resend validation email, download, reissue, renew.
//! Optional catalog sync (`GET /catalog`) and vendor portal SSO
//! (`POST /orders/{id}/login`) match the MarketConnect reseller contract.
//!
//! Contract (`/api/v1`):
//! - `GET /account`, `GET /catalog`
//! - `POST /orders`, `GET /orders/{id}`
//! - `POST /orders/{id}/{cancel|resend|reissue|renew|login}`
//! - `GET /orders/{id}/certificate`
//!
//! A direct RFC 8555 ACME client is not included.
use pelty_provisioning::http::call;
use pelty_provisioning::http::Method;
use pelty_provisioning::util::domain;
use pelty_provisioning::{
    cfg_str, cfg_u64_or, fld, remote_id, BoxFuture, ClientActionField, ClientActionMeta,
    ClientArea, ClientAreaTab, Created, ModuleInfo, ProvisionError, ProvisionResult,
    ProvisioningModule, ServerConn, ServiceCtx, VendorProduct,
};
use serde_json::{json, Value};

const J: &str = "application/json";

const CSR_FIELD: ClientActionField = ClientActionField {
    key: "csr",
    label: "Certificate signing request (PEM)",
    kind: "textarea",
    required: true,
    choices: &[],
};

#[derive(Default)]
pub struct SslReseller;

fn oid(svc: &ServiceCtx) -> ProvisionResult<&str> {
    let id = remote_id(svc)?;
    if !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        Ok(id)
    } else {
        Err(ProvisionError::Config("invalid order id".into()))
    }
}

fn sku_ok(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 100
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.:".contains(c))
}

fn text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.trim().to_string()).filter(|s| !s.is_empty()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// Parse a reseller catalog body (pure; unit-tested). Invalid rows are skipped.
pub fn parse_catalog(v: &Value) -> Vec<VendorProduct> {
    let rows = v
        .get("products")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    rows.iter()
        .filter_map(|r| {
            let sku = text(&r["sku"])?;
            let cost = text(&r["cost"])?;
            let currency = text(&r["currency"])?.to_ascii_uppercase();
            if !sku_ok(&sku)
                || currency.len() != 3
                || !currency.chars().all(|c| c.is_ascii_uppercase())
            {
                return None;
            }
            if cost.is_empty()
                || cost.matches('.').count() > 1
                || !cost.chars().all(|c| c.is_ascii_digit() || c == '.')
            {
                return None;
            }
            let product = text(&r["product"])
                .or_else(|| r.pointer("/config/product").and_then(text))
                .unwrap_or_else(|| sku.clone());
            let months = r
                .get("validity_months")
                .or_else(|| r.pointer("/config/validity_months"))
                .and_then(Value::as_u64)
                .unwrap_or(12);
            Some(VendorProduct {
                name: text(&r["name"])
                    .unwrap_or_else(|| sku.clone())
                    .chars()
                    .take(200)
                    .collect(),
                description: text(&r["description"])
                    .unwrap_or_default()
                    .chars()
                    .take(5000)
                    .collect(),
                cycle: text(&r["cycle"]).unwrap_or_else(|| "annual".into()),
                product_config: json!({
                    "ssl_product": product,
                    "validity_months": months,
                }),
                sku,
                cost,
                currency,
            })
        })
        .collect()
}

fn pem_csr(params: &Value) -> ProvisionResult<&str> {
    params
        .get("csr")
        .and_then(Value::as_str)
        .filter(|c| c.contains("BEGIN CERTIFICATE REQUEST"))
        .ok_or_else(|| ProvisionError::Config("a PEM CSR is required".into()))
}

impl ProvisioningModule for SslReseller {
    fn info(&self) -> ModuleInfo {
        ModuleInfo {
            id: "ssl_reseller",
            name: "SSL certificates (reseller API)",
            server_fields: vec![],
            product_fields: vec![
                fld!("ssl_product", "text", true),
                fld!("validity_months", "number", false, 12),
                fld!("dcv_method", "text", false, "email"),
                fld!("san_count", "number", false, 0),
            ],
            actions: vec![],
        }
    }
    fn checkout_fields(&self) -> Vec<pelty_provisioning::CheckoutField> {
        vec![
            pelty_provisioning::CheckoutField {
                key: "common_name",
                name: "Domain (common name)",
                description: "The domain the certificate is issued for, e.g. example.com",
                kind: "text",
                choices: &[],
                pattern: r"^(\*\.)?([a-zA-Z0-9-]{1,63}\.)+[a-zA-Z]{2,63}$",
                required: true,
            },
            pelty_provisioning::CheckoutField {
                key: "approver_email",
                name: "Approver email",
                description: "Domain-control validation contact. Leave empty to use admin@domain.",
                kind: "email",
                choices: &[],
                pattern: "",
                required: false,
            },
            pelty_provisioning::CheckoutField {
                key: "csr",
                name: "CSR (optional)",
                description:
                    "Paste a PEM certificate signing request, or leave empty to generate one later.",
                kind: "textarea",
                choices: &[],
                pattern: "",
                required: false,
            },
        ]
    }
    fn custom_actions(&self) -> &'static [&'static str] {
        &[
            "status",
            "resend_validation",
            "download",
            "reissue",
            "renew",
        ]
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
                    title: "Certificate".into(),
                    kind: "data".into(),
                    view: None,
                },
                ClientAreaTab {
                    id: "usage".into(),
                    title: "Status".into(),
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
                    label: "Refresh status",
                    description: "Pull the latest order status and expiry from the reseller.",
                    danger: false,
                    fields: &[],
                },
                ClientActionMeta {
                    id: "resend_validation",
                    label: "Resend validation",
                    description: "Resend the domain-control validation email (DCV).",
                    danger: false,
                    fields: &[],
                },
                ClientActionMeta {
                    id: "download",
                    label: "Download certificate",
                    description: "Fetch the issued certificate and CA bundle as PEM.",
                    danger: false,
                    fields: &[],
                },
                ClientActionMeta {
                    id: "reissue",
                    label: "Reissue",
                    description: "Replace the certificate with a new CSR (same order).",
                    danger: true,
                    fields: &[CSR_FIELD],
                },
                ClientActionMeta {
                    id: "renew",
                    label: "Renew",
                    description: "Ask the reseller to renew this certificate for another period.",
                    danger: false,
                    fields: &[],
                },
            ],
        }
    }
    fn test_connection<'a>(&'a self, server: &'a ServerConn) -> BoxFuture<'a, ProvisionResult<()>> {
        Box::pin(async move {
            call(server, Method::GET, "/api/v1/account", J, None)
                .await
                .map(|_| ())
        })
    }
    fn catalog<'a>(
        &'a self,
        server: &'a ServerConn,
    ) -> BoxFuture<'a, ProvisionResult<Option<Vec<VendorProduct>>>> {
        Box::pin(async move {
            Ok(Some(parse_catalog(
                &call(server, Method::GET, "/api/v1/catalog", J, None).await?,
            )))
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
            let d = domain(svc)?;
            let csr = svc
                .custom_fields
                .get("csr")
                .and_then(Value::as_str)
                .unwrap_or("");
            if !csr.is_empty() && !csr.contains("BEGIN CERTIFICATE REQUEST") {
                return Err(ProvisionError::Config(
                    "custom field csr is not a PEM certificate request".into(),
                ));
            }
            let approver = svc
                .custom_fields
                .get("approver_email")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("admin@{d}"));
            let body = json!({
                "product": cfg_str(c, "ssl_product")?,
                "period": cfg_u64_or(c, "validity_months", 12)?,
                "domain": d,
                "csr": csr,
                "dcv_method": c.get("dcv_method").and_then(Value::as_str).unwrap_or("email"),
                "approver_email": approver,
                "san_count": cfg_u64_or(c, "san_count", 0)?,
                "contact_email": svc.customer_email,
                "external_id": format!("pelty-{}", svc.service_id),
            });
            let r = call(server, Method::POST, "/api/v1/orders", J, Some(&body)).await?;
            let id = r
                .get("id")
                .map(|v| v.to_string().trim_matches('"').to_string())
                .filter(|s| !s.is_empty() && s != "null")
                .ok_or_else(|| ProvisionError::Transient("reseller returned no order id".into()))?;
            Ok(Created {
                remote_id: id,
                module_data: json!({
                    "domain": d,
                    "status": r.get("status"),
                    "dcv": r.get("dcv"),
                    "valid_until": r.get("valid_until"),
                }),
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
        server: &'a ServerConn,
        svc: &'a ServiceCtx,
    ) -> BoxFuture<'a, ProvisionResult<()>> {
        Box::pin(async move {
            pelty_provisioning::util::gone_ok(
                call(
                    server,
                    Method::POST,
                    &format!("/api/v1/orders/{}/cancel", oid(svc)?),
                    J,
                    None,
                )
                .await,
            )
        })
    }
    fn change_package<'a>(
        &'a self,
        _s: &'a ServerConn,
        _svc: &'a ServiceCtx,
    ) -> BoxFuture<'a, ProvisionResult<()>> {
        Box::pin(async {
            Err(ProvisionError::Config(
                "certificates cannot change product; order a new one".into(),
            ))
        })
    }
    fn sso_url<'a>(
        &'a self,
        server: &'a ServerConn,
        svc: &'a ServiceCtx,
        _token: &'a str,
    ) -> BoxFuture<'a, ProvisionResult<Option<String>>> {
        Box::pin(async move {
            // MarketConnect-style vendor portal login. Soft-fail to None when
            // the reseller has no login endpoint (404 / unsupported).
            match call(
                server,
                Method::POST,
                &format!("/api/v1/orders/{}/login", oid(svc)?),
                J,
                None,
            )
            .await
            {
                Ok(r) => Ok(r["url"]
                    .as_str()
                    .filter(|u| u.starts_with("https://"))
                    .map(str::to_string)),
                Err(ProvisionError::Rejected { status, .. }) if (400..500).contains(&status) => {
                    Ok(None)
                }
                Err(e) => Err(e),
            }
        })
    }
    fn usage<'a>(
        &'a self,
        server: &'a ServerConn,
        svc: &'a ServiceCtx,
    ) -> BoxFuture<'a, ProvisionResult<Option<Value>>> {
        Box::pin(async move {
            let r = call(
                server,
                Method::GET,
                &format!("/api/v1/orders/{}", oid(svc)?),
                J,
                None,
            )
            .await?;
            Ok(Some(json!({
                "status": r.get("status"),
                "valid_until": r.get("valid_until"),
                "dcv": r.get("dcv"),
            })))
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
            let id = oid(svc)?;
            match action {
                "status" => {
                    let r = call(
                        server,
                        Method::GET,
                        &format!("/api/v1/orders/{id}"),
                        J,
                        None,
                    )
                    .await?;
                    Ok(json!({
                        "status": r.get("status"),
                        "valid_until": r.get("valid_until"),
                        "dcv": r.get("dcv"),
                        "module_data_patch": {
                            "status": r.get("status"),
                            "valid_until": r.get("valid_until"),
                        }
                    }))
                }
                "resend_validation" => call(
                    server,
                    Method::POST,
                    &format!("/api/v1/orders/{id}/resend"),
                    J,
                    None,
                )
                .await
                .map(|_| json!({ "ok": true })),
                "download" => {
                    let r = call(
                        server,
                        Method::GET,
                        &format!("/api/v1/orders/{id}/certificate"),
                        J,
                        None,
                    )
                    .await?;
                    Ok(json!({
                        "certificate": r.get("certificate"),
                        "ca_bundle": r.get("ca_bundle"),
                    }))
                }
                "reissue" => {
                    let csr = pem_csr(params)?;
                    call(
                        server,
                        Method::POST,
                        &format!("/api/v1/orders/{id}/reissue"),
                        J,
                        Some(&json!({ "csr": csr })),
                    )
                    .await
                    .map(|_| json!({ "ok": true }))
                }
                "renew" => {
                    let r = call(
                        server,
                        Method::POST,
                        &format!("/api/v1/orders/{id}/renew"),
                        J,
                        None,
                    )
                    .await?;
                    Ok(json!({
                        "ok": true,
                        "status": r.get("status"),
                        "valid_until": r.get("valid_until"),
                        "module_data_patch": {
                            "status": r.get("status"),
                            "valid_until": r.get("valid_until"),
                        }
                    }))
                }
                _ => Err(ProvisionError::Config(format!("unknown action {action}"))),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_maps_ssl_product_config() {
        let v = json!({"products": [
            {"sku": "ssl-dv", "name": "DV SSL", "cost": "4.50", "currency": "usd", "cycle": "annual",
             "config": {"product": "positivessl", "validity_months": 12}},
            {"sku": "bad sku", "cost": "1", "currency": "EUR"},
            {"sku": "neg", "cost": "-1", "currency": "EUR"},
        ]});
        let rows = parse_catalog(&v);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].sku, "ssl-dv");
        assert_eq!(rows[0].currency, "USD");
        assert_eq!(rows[0].product_config["ssl_product"], "positivessl");
        assert_eq!(rows[0].product_config["validity_months"], 12);
    }

    #[test]
    fn client_area_exposes_csr_on_reissue() {
        let a = SslReseller.client_area();
        let reissue = a.actions.iter().find(|x| x.id == "reissue").unwrap();
        assert!(reissue.danger);
        assert_eq!(reissue.fields[0].key, "csr");
        assert!(a.actions.iter().any(|x| x.id == "renew"));
    }
}
