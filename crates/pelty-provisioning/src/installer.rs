//! Shared Softaculous / Installatron product gates (cPanel Extended parity).
use serde_json::Value;

pub const INSTALLER_NONE: &str = "none";
pub const INSTALLER_SOFTACULOUS: &str = "softaculous";
pub const INSTALLER_INSTALLATRON: &str = "installatron";
pub const INSTALLER_BOTH: &str = "both";

/// Vendor-catalog SKU prefix so Installatron apps do not collide with Softaculous SKUs.
pub const INSTALLATRON_CATALOG_SKU_PREFIX: &str = "itra.";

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

/// SSO deep-link app when a single installer is active, or a preferred one when `both`.
pub fn sso_installer_kind(server_cfg: &Value, product_cfg: &Value) -> Option<&'static str> {
    let soft = kind_enabled(product_cfg, INSTALLER_SOFTACULOUS);
    let inst = kind_enabled(product_cfg, INSTALLER_INSTALLATRON);
    if soft && !inst {
        return Some(INSTALLER_SOFTACULOUS);
    }
    if inst && !soft {
        return Some(INSTALLER_INSTALLATRON);
    }
    if !soft || !inst {
        return None;
    }
    let prefer = product_cfg
        .get("installer_sso_prefer")
        .or_else(|| server_cfg.get("installer_sso_prefer"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    match prefer {
        Some(INSTALLER_INSTALLATRON) => Some(INSTALLER_INSTALLATRON),
        Some(INSTALLER_SOFTACULOUS) => Some(INSTALLER_SOFTACULOUS),
        _ => Some(INSTALLER_SOFTACULOUS),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn gates_match_whmcs_style_values() {
        let off = json!({"auto_installer": "softaculous", "installer_enabled": false});
        assert!(!kind_enabled(&off, INSTALLER_SOFTACULOUS));
        let soft = json!({"auto_installer": "softaculous"});
        assert!(kind_enabled(&soft, INSTALLER_SOFTACULOUS));
        assert!(!kind_enabled(&soft, INSTALLER_INSTALLATRON));
        let both = json!({"auto_installer": "both"});
        assert!(kind_enabled(&both, INSTALLER_SOFTACULOUS));
        assert!(kind_enabled(&both, INSTALLER_INSTALLATRON));
        assert!(!kind_enabled(&json!({}), INSTALLER_SOFTACULOUS));
        let weird = json!({"auto_installer": "softaculous", "installer_enabled": "2"});
        assert!(kind_enabled(&weird, INSTALLER_SOFTACULOUS));
    }

    #[test]
    fn sso_prefers_single_installer_or_server_default() {
        let soft = json!({"auto_installer": "softaculous"});
        assert_eq!(
            sso_installer_kind(&json!({}), &soft),
            Some(INSTALLER_SOFTACULOUS)
        );
        let both = json!({"auto_installer": "both"});
        let srv = json!({"installer_sso_prefer": "installatron"});
        assert_eq!(
            sso_installer_kind(&srv, &both),
            Some(INSTALLER_INSTALLATRON)
        );
    }
}