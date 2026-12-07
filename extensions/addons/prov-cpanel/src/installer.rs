//! Softaculous / Installatron helpers for WHMCS-style auto-installer parity:
//! catalog sync of available apps, per-product enable flags, and SSO deep-link
//! app keys used with WHM `create_user_session`.
use pelty_provisioning::VendorProduct;
use serde_json::{json, Value};

/// Product `auto_installer` values (text field).
pub const INSTALLER_NONE: &str = "none";
pub const INSTALLER_SOFTACULOUS: &str = "softaculous";
pub const INSTALLER_INSTALLATRON: &str = "installatron";
pub const INSTALLER_BOTH: &str = "both";

fn text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.trim().to_string()).filter(|s| !s.is_empty()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn truthy(v: Option<&Value>) -> Option<bool> {
    match v? {
        Value::Bool(b) => Some(*b),
        Value::Number(n) => Some(n.as_i64().unwrap_or(0) != 0),
        Value::String(s) => {
            let t = s.trim();
            if t.is_empty() {
                None
            } else if matches!(t, "1" | "true" | "yes" | "on") {
                Some(true)
            } else if matches!(t, "0" | "false" | "no" | "off") {
                Some(false)
            } else {
                None
            }
        }
        _ => None,
    }
}

/// `auto_installer` from product config (`none` when missing/empty).
pub fn auto_installer(cfg: &Value) -> &str {
    cfg.get("auto_installer")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(INSTALLER_NONE)
}

/// Admin enable/disable: product `installer_enabled` (default true).
pub fn installer_enabled(cfg: &Value) -> bool {
    truthy(cfg.get("installer_enabled")).unwrap_or(true)
}

/// Whether `kind` (`softaculous` / `installatron`) is enabled on this product.
pub fn kind_enabled(cfg: &Value, kind: &str) -> bool {
    if !installer_enabled(cfg) {
        return false;
    }
    match auto_installer(cfg) {
        INSTALLER_BOTH => kind == INSTALLER_SOFTACULOUS || kind == INSTALLER_INSTALLATRON,
        other => other == kind,
    }
}

/// Optional allowlist from product `installer_apps` (comma/whitespace separated).
pub fn allowlist(cfg: &Value) -> Option<Vec<String>> {
    let raw = cfg
        .get("installer_apps")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if raw.is_empty() {
        return None;
    }
    let ids: Vec<String> = raw
        .split(|c: char| c == ',' || c == ';' || c.is_whitespace())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_lowercase())
        .take(500)
        .collect();
    (!ids.is_empty()).then_some(ids)
}

fn allowlisted(list: &Option<Vec<String>>, id: &str) -> bool {
    list.as_ref()
        .is_none_or(|l| l.iter().any(|x| x == &id.to_ascii_lowercase()))
}

fn sku_ok(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 100
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.:".contains(c))
}

fn vendor_row(sku: String, name: String, description: String, kind: &str) -> Option<VendorProduct> {
    if !sku_ok(&sku) {
        return None;
    }
    Some(VendorProduct {
        name: name.chars().take(200).collect(),
        description: description.chars().take(5000).collect(),
        cycle: "one_time".into(),
        product_config: json!({
            "auto_installer": kind,
            "installer_script": sku,
        }),
        sku,
        cost: "0.00".into(),
        currency: "USD".into(),
    })
}

/// Parse Softaculous `iscripts` (or a top-level scripts object) into vendor rows.
pub fn parse_softaculous_catalog(v: &Value) -> Vec<VendorProduct> {
    let scripts = v
        .get("iscripts")
        .or_else(|| v.get("scripts"))
        .cloned()
        .unwrap_or_else(|| v.clone());
    let mut out = Vec::new();
    match scripts {
        Value::Object(map) => {
            for (k, row) in map {
                let sku = text(&row["softname"])
                    .or_else(|| text(&row["sid"]))
                    .or_else(|| text(&row["id"]))
                    .unwrap_or_else(|| k.clone());
                let name = text(&row["name"])
                    .or_else(|| text(&row["softname"]))
                    .unwrap_or_else(|| sku.clone());
                let description = text(&row["desc"])
                    .or_else(|| text(&row["overview"]))
                    .or_else(|| text(&row["description"]))
                    .unwrap_or_default();
                if let Some(p) = vendor_row(sku, name, description, INSTALLER_SOFTACULOUS) {
                    out.push(p);
                }
            }
        }
        Value::Array(rows) => {
            for row in rows {
                let Some(sku) = text(&row["softname"])
                    .or_else(|| text(&row["sid"]))
                    .or_else(|| text(&row["id"]))
                else {
                    continue;
                };
                let name = text(&row["name"]).unwrap_or_else(|| sku.clone());
                let description = text(&row["desc"])
                    .or_else(|| text(&row["overview"]))
                    .or_else(|| text(&row["description"]))
                    .unwrap_or_default();
                if let Some(p) = vendor_row(sku, name, description, INSTALLER_SOFTACULOUS) {
                    out.push(p);
                }
            }
        }
        _ => {}
    }
    out
}

/// Parse an Installatron `browser` / applications list body.
pub fn parse_installatron_catalog(v: &Value) -> Vec<VendorProduct> {
    let rows = v
        .get("data")
        .or_else(|| v.get("applications"))
        .or_else(|| v.get("apps"))
        .cloned()
        .unwrap_or_else(|| v.clone());
    let mut out = Vec::new();
    let push_row = |out: &mut Vec<VendorProduct>, row: &Value| {
        let Some(sku) = text(&row["id"])
            .or_else(|| text(&row["appid"]))
            .or_else(|| text(&row["application"]))
        else {
            return;
        };
        let name = text(&row["name"])
            .or_else(|| text(&row["title"]))
            .unwrap_or_else(|| sku.clone());
        let description = text(&row["description"])
            .or_else(|| text(&row["desc"]))
            .unwrap_or_default();
        if let Some(p) = vendor_row(sku, name, description, INSTALLER_INSTALLATRON) {
            out.push(p);
        }
    };
    match rows {
        Value::Object(map) => {
            // Installatron often returns { "wordpress": { ... }, "joomla": { ... } }
            for (k, row) in map {
                if row.is_object() {
                    let mut r = row.clone();
                    if r.get("id").is_none() && r.get("appid").is_none() {
                        r["id"] = json!(k);
                    }
                    push_row(&mut out, &r);
                }
            }
        }
        Value::Array(arr) => {
            for row in arr {
                push_row(&mut out, &row);
            }
        }
        _ => {}
    }
    out
}

/// Filter catalog rows by product allowlist (when set).
pub fn filter_catalog(rows: Vec<VendorProduct>, cfg: &Value) -> Vec<VendorProduct> {
    let list = allowlist(cfg);
    rows.into_iter()
        .filter(|p| allowlisted(&list, &p.sku))
        .collect()
}

/// cPanel `create_user_session` app key for Softaculous (overridable).
pub fn softaculous_app(server_cfg: &Value) -> &str {
    server_cfg
        .get("softaculous_app")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Softaculous")
}

/// cPanel `create_user_session` app key for Installatron (overridable).
pub fn installatron_app(server_cfg: &Value) -> &str {
    server_cfg
        .get("installatron_app")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Installatron")
}

/// Optional deep-link app for a specific Softaculous/Installatron script
/// (`Site_Software_WordPressX`-style), from action params or product default.
pub fn script_app(params: &Value, cfg: &Value) -> Option<String> {
    text(&params["app"])
        .or_else(|| text(&params["script_app"]))
        .or_else(|| text(&cfg["installer_default_app"]))
        .filter(|s| {
            s.len() <= 64
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn product_enable_gates_kinds() {
        let off = json!({"auto_installer": "softaculous", "installer_enabled": false});
        assert!(!kind_enabled(&off, "softaculous"));
        let soft = json!({"auto_installer": "softaculous"});
        assert!(kind_enabled(&soft, "softaculous"));
        assert!(!kind_enabled(&soft, "installatron"));
        let both = json!({"auto_installer": "both", "installer_enabled": true});
        assert!(kind_enabled(&both, "softaculous") && kind_enabled(&both, "installatron"));
        assert!(!kind_enabled(&json!({}), "softaculous"));
    }

    #[test]
    fn softaculous_catalog_maps_iscripts() {
        let v = json!({
            "iscripts": {
                "26": {
                    "sid": "26",
                    "name": "WordPress",
                    "softname": "wp",
                    "desc": "Blog engine"
                },
                "18": {
                    "name": "Joomla",
                    "softname": "joomla"
                }
            }
        });
        let rows = parse_softaculous_catalog(&v);
        assert_eq!(rows.len(), 2);
        let wp = rows.iter().find(|r| r.sku == "wp").unwrap();
        assert_eq!(wp.name, "WordPress");
        assert_eq!(wp.cost, "0.00");
        assert_eq!(wp.product_config["auto_installer"], "softaculous");
        assert_eq!(wp.product_config["installer_script"], "wp");
    }

    #[test]
    fn installatron_catalog_and_allowlist() {
        let v = json!({
            "data": {
                "wordpress": {"name": "WordPress", "description": "CMS"},
                "joomla": {"name": "Joomla!", "id": "joomla"}
            }
        });
        let rows = parse_installatron_catalog(&v);
        assert_eq!(rows.len(), 2);
        let filtered = filter_catalog(rows, &json!({"installer_apps": "wordpress"}));
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].sku, "wordpress");
    }

    #[test]
    fn script_app_sanitizes() {
        assert_eq!(
            script_app(&json!({"app": "Site_Software_WordPressX"}), &json!({})).as_deref(),
            Some("Site_Software_WordPressX")
        );
        assert_eq!(script_app(&json!({"app": "bad app!"}), &json!({})), None);
    }
}
