//! Softaculous Remote catalog sync and WHMCS-style product allowlists.
pub use pelty_provisioning::installer::{
    kind_enabled, INSTALLER_SOFTACULOUS,
};
use pelty_provisioning::VendorProduct;
use serde_json::{json, Value};

fn text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.trim().to_string()).filter(|s| !s.is_empty()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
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

fn vendor_row(script_sku: String, name: String, description: String) -> Option<VendorProduct> {
    if !sku_ok(&script_sku) {
        return None;
    }
    Some(VendorProduct {
        name: name.chars().take(200).collect(),
        description: description.chars().take(5000).collect(),
        cycle: "one_time".into(),
        product_config: json!({
            "auto_installer": INSTALLER_SOFTACULOUS,
            "installer_script": script_sku.clone(),
        }),
        sku: script_sku,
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
                if let Some(p) = vendor_row(sku, name, description) {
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
                if let Some(p) = vendor_row(sku, name, description) {
                    out.push(p);
                }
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
        .filter(|p| {
            let script = p
                .product_config
                .get("installer_script")
                .and_then(Value::as_str)
                .unwrap_or(&p.sku);
            allowlisted(&list, script) || allowlisted(&list, &p.sku)
        })
        .collect()
}

/// Resolve Softaculous script id (`soft` SID) from product config.
pub fn script_id(cfg: &Value) -> Option<&str> {
    cfg.get("soft")
        .or_else(|| cfg.get("installer_script"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

/// Whether auto-install should run for this product (gates + script + allowlist).
pub fn auto_install_ready(cfg: &Value) -> bool {
    if !kind_enabled(cfg, INSTALLER_SOFTACULOUS) {
        return false;
    }
    let Some(id) = script_id(cfg) else {
        return false;
    };
    allowlisted(&allowlist(cfg), id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_maps_iscripts_and_allowlist() {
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
        assert_eq!(wp.product_config["installer_script"], "wp");
        let filtered = filter_catalog(rows, &json!({"installer_apps": "wp"}));
        assert_eq!(filtered.len(), 1);
    }

    #[test]
    fn auto_install_honors_gates_and_allowlist() {
        let gated_off = json!({
            "auto_installer": "none",
            "soft": "26",
        });
        assert!(!auto_install_ready(&gated_off));
        let gated_on = json!({
            "auto_installer": "softaculous",
            "installer_script": "wp",
        });
        assert!(auto_install_ready(&gated_on));
        let limited = json!({
            "auto_installer": "softaculous",
            "soft": "26",
            "installer_apps": "joomla",
        });
        assert!(!auto_install_ready(&limited));
    }
}