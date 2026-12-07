//! WHMCS-style client-area contributions from a provisioning module:
//! tabs (overview / data / usage / actions / custom view) and rich action
//! metadata (labels, danger, input fields). Modules override
//! [`ProvisioningModule::client_area`]; the default builds a sensible panel
//! from `custom_actions` + usage support.
use serde::Serialize;
use serde_json::{json, Value};

/// One input field on a client module action form.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ClientActionField {
    pub key: &'static str,
    pub label: &'static str,
    /// text | password | number | textarea | select
    pub kind: &'static str,
    pub required: bool,
    pub choices: &'static [&'static str],
}

/// Declared client action button (beyond a bare action id).
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ClientActionMeta {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub danger: bool,
    pub fields: &'static [ClientActionField],
}

/// One tab in the client service module panel.
#[derive(Debug, Clone, Serialize)]
pub struct ClientAreaTab {
    pub id: String,
    pub title: String,
    /// overview | data | usage | actions | view
    pub kind: String,
    /// Declarative UI node tree when `kind == "view"` (same shape as plugin UI).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub view: Option<Value>,
}

/// Full client-area contribution for one module.
#[derive(Debug, Clone, Serialize)]
pub struct ClientArea {
    pub tabs: Vec<ClientAreaTab>,
    pub actions: Vec<ClientActionMeta>,
}

const DANGER: &[&str] = &[
    "stop",
    "shutdown",
    "reboot",
    "restart",
    "reissue",
    "reset_password",
    "terminate",
];

/// Built-in field for password-changing actions.
pub const PASSWORD_FIELD: ClientActionField = ClientActionField {
    key: "password",
    label: "New password",
    kind: "password",
    required: false,
    choices: &[],
};

/// Built-in CSR field for SSL reissue (WHMCS MarketConnect parity).
pub const CSR_FIELD: ClientActionField = ClientActionField {
    key: "csr",
    label: "Certificate signing request (PEM)",
    kind: "textarea",
    required: true,
    choices: &[],
};

fn meta_for(id: &'static str) -> ClientActionMeta {
    // CSR for SSL reissue is declared by the ssl_reseller client_area override;
    // default reissue is the licensing-style "clear binding" (no fields).
    let (label, description, fields): (&'static str, &'static str, &'static [ClientActionField]) =
        match id {
            "change_password" | "reset_password" => (id, "", &[PASSWORD_FIELD]),
            "reissue" => (
                "Reissue",
                "Clear the installation binding so the next check can re-bind.",
                &[],
            ),
            "renew" => (
                "Renew",
                "Renew this certificate / order for another period.",
                &[],
            ),
            "resend_validation" => (
                "Resend validation",
                "Resend the domain-control validation email.",
                &[],
            ),
            "download" => ("Download", "Download the issued certificate (PEM).", &[]),
            "status" => (
                "Refresh status",
                "Pull the latest status from the provider.",
                &[],
            ),
            _ => (id, "", &[]),
        };
    ClientActionMeta {
        id,
        label,
        description,
        danger: DANGER.contains(&id),
        fields,
    }
}

/// Default panel: Overview + Data + Usage (if claimed) + Actions.
pub fn default_area(actions: &[&'static str], has_usage: bool) -> ClientArea {
    let mut tabs = vec![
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
    ];
    if has_usage {
        tabs.push(ClientAreaTab {
            id: "usage".into(),
            title: "Usage".into(),
            kind: "usage".into(),
            view: None,
        });
    }
    if !actions.is_empty() {
        tabs.push(ClientAreaTab {
            id: "actions".into(),
            title: "Actions".into(),
            kind: "actions".into(),
            view: None,
        });
    }
    ClientArea {
        tabs,
        actions: actions.iter().copied().map(meta_for).collect(),
    }
}

/// Parse an optional `client_area` object from a module `describe()` / product
/// config override. Unknown shapes are ignored (safe fallback).
pub fn parse_override(v: &Value, fallback: ClientArea) -> ClientArea {
    let Some(obj) = v.as_object() else {
        return fallback;
    };
    let mut area = fallback;
    if let Some(tabs) = obj.get("tabs").and_then(|t| t.as_array()) {
        let parsed: Vec<ClientAreaTab> = tabs
            .iter()
            .filter_map(|t| {
                let id = t.get("id")?.as_str()?.chars().take(40).collect::<String>();
                if id.is_empty() {
                    return None;
                }
                let title = t
                    .get("title")
                    .and_then(|x| x.as_str())
                    .unwrap_or(&id)
                    .chars()
                    .take(80)
                    .collect();
                let kind = t
                    .get("kind")
                    .and_then(|x| x.as_str())
                    .unwrap_or("view")
                    .chars()
                    .take(20)
                    .collect::<String>();
                if !["overview", "data", "usage", "actions", "view"].contains(&kind.as_str()) {
                    return None;
                }
                let view = t.get("view").cloned().filter(|n| n.is_object());
                Some(ClientAreaTab {
                    id,
                    title,
                    kind,
                    view,
                })
            })
            .take(12)
            .collect();
        if !parsed.is_empty() {
            area.tabs = parsed;
        }
    }
    if let Some(actions) = obj.get("actions").and_then(|a| a.as_array()) {
        // Enrich labels/descriptions for known action ids only.
        for a in actions {
            let Some(id) = a.get("id").and_then(|x| x.as_str()) else {
                continue;
            };
            if let Some(m) = area.actions.iter_mut().find(|m| m.id == id) {
                if let Some(l) = a.get("label").and_then(|x| x.as_str()) {
                    // Can't mutate &'static str easily — encode in JSON at API layer instead.
                    let _ = (m, l);
                }
            }
        }
        let _ = json!({});
    }
    area
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_includes_usage_and_actions() {
        let a = default_area(&["start", "stop", "change_password"], true);
        assert_eq!(a.tabs.len(), 4);
        assert!(a
            .actions
            .iter()
            .any(|x| x.id == "change_password" && !x.fields.is_empty()));
        assert!(a.actions.iter().any(|x| x.id == "stop" && x.danger));
    }

    #[test]
    fn ssl_style_actions_get_labels() {
        let a = default_area(&["renew", "reissue", "download"], false);
        assert_eq!(
            a.actions.iter().find(|x| x.id == "renew").unwrap().label,
            "Renew"
        );
        assert!(a.actions.iter().any(|x| x.id == "reissue" && x.danger));
        assert!(a
            .actions
            .iter()
            .find(|x| x.id == "download")
            .unwrap()
            .description
            .contains("PEM"));
        assert_eq!(CSR_FIELD.key, "csr");
        assert_eq!(CSR_FIELD.kind, "textarea");
    }

    #[test]
    fn override_tabs() {
        let fb = default_area(&["start"], false);
        let v = json!({"tabs":[
            {"id":"info","title":"Info","kind":"data"},
            {"id":"custom","title":"Custom","kind":"view","view":{"type":"text","text":"Hello"}}
        ]});
        let a = parse_override(&v, fb);
        assert_eq!(a.tabs.len(), 2);
        assert_eq!(a.tabs[1].kind, "view");
        assert!(a.tabs[1].view.is_some());
    }
}
//!
//! Product config may override tabs and action chrome under `client_area`
//! (`tabs`, `actions`, `action_labels`, `action_descriptions`). Action ids
//! themselves stay module-declared — overrides only enrich presentation and
//! declared input fields for allowed actions.
use serde_json::Value;
    pub key: String,
    pub label: String,
    pub choices: Vec<String>,
    pub label: String,
    pub description: String,
    pub fields: Vec<ClientActionField>,
#[derive(Debug, Clone, Serialize, PartialEq)]
#[derive(Debug, Clone, Serialize, PartialEq)]
    "reinstall",
    "rebuild",
const TAB_KINDS: &[&str] = &["overview", "data", "usage", "actions", "view"];
const FIELD_KINDS: &[&str] = &["text", "password", "number", "textarea", "select"];
pub fn password_field() -> ClientActionField {
    ClientActionField {
        key: "password".into(),
        label: "New password".into(),
        kind: "password".into(),
        required: false,
        choices: vec![],
pub fn csr_field() -> ClientActionField {
    ClientActionField {
        key: "csr".into(),
        label: "Certificate signing request (PEM)".into(),
        kind: "textarea".into(),
        required: true,
        choices: vec![],
fn meta_for(id: &str) -> ClientActionMeta {
    let (label, description, fields): (&str, &str, Vec<ClientActionField>) = match id {
        "change_password" | "reset_password" => (id, "", vec![password_field()]),
        "reissue" => (
            "Reissue",
            "Clear the installation binding so the next check can re-bind.",
            vec![],
        ),
        "renew" => (
            "Renew",
            "Renew this certificate / order for another period.",
            vec![],
        ),
        "resend_validation" => (
            "Resend validation",
            "Resend the domain-control validation email.",
            vec![],
        ),
        "download" => ("Download", "Download the issued certificate (PEM).", vec![]),
        "status" => (
            "Refresh status",
            "Pull the latest status from the provider.",
            vec![],
        ),
        "start" => ("Start", "Power on the service.", vec![]),
        "stop" => ("Stop", "Power off the service.", vec![]),
        "shutdown" => ("Shut down", "Gracefully shut down the service.", vec![]),
        "reboot" | "restart" => ("Reboot", "Restart the service.", vec![]),
        "console" => ("Console", "Open a remote console session.", vec![]),
        "login" => (
            "Log in to panel",
            "Open a single sign-on session to the panel.",
            vec![],
        ),
        "reinstall" => (
            "Reinstall",
            "Wipe and reinstall the operating system.",
            vec![],
        ),
        "rebuild" => (
            "Rebuild",
            "Rebuild the instance from a fresh image.",
            vec![],
        ),
        _ => (id, "", vec![]),
        id: id.into(),
        label: if label == id {
            // Title-case snake_case for unknown ids so the UI is never a raw slug
            // when locales are missing.
            id.split('_')
                .map(|w| {
                    let mut c = w.chars();
                    match c.next() {
                        None => String::new(),
                        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                    }
                .collect::<Vec<_>>()
                .join(" ")
        } else {
            label.into()
        description: description.into(),
/// Keep only actions the caller is allowed to run (client allow-list ∩ module).
pub fn filter_actions(mut area: ClientArea, allowed: &[&str]) -> ClientArea {
    area.actions
        .retain(|a| allowed.iter().any(|x| *x == a.id.as_str()));
    // Drop the Actions tab when nothing remains (WHMCS hides empty module buttons).
    if area.actions.is_empty() {
        area.tabs.retain(|t| t.kind != "actions");
/// Declared input keys for one action (after overrides). Empty when unknown.
pub fn action_field_keys(area: &ClientArea, action: &str) -> Vec<String> {
    area.actions
        .iter()
        .find(|a| a.id == action)
        .map(|a| a.fields.iter().map(|f| f.key.clone()).collect())
        .unwrap_or_default()
/// Max accepted string length for a declared field kind.
pub fn field_max_len(kind: &str) -> usize {
    match kind {
        "textarea" => 16_384,
        _ => 512,
fn parse_field(v: &Value) -> Option<ClientActionField> {
    let key = v.get("key")?.as_str()?.chars().take(40).collect::<String>();
    if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return None;
    let kind = v
        .get("kind")
        .and_then(|x| x.as_str())
        .unwrap_or("text")
        .chars()
        .take(20)
        .collect::<String>();
    if !FIELD_KINDS.contains(&kind.as_str()) {
        return None;
    let label = v
        .get("label")
        .and_then(|x| x.as_str())
        .unwrap_or(&key)
        .chars()
        .take(80)
        .collect();
    let required = v.get("required").and_then(|x| x.as_bool()).unwrap_or(false);
    let choices: Vec<String> = v
        .get("choices")
        .and_then(|c| c.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str())
                .map(|s| s.chars().take(80).collect())
                .take(32)
                .collect()
        })
        .unwrap_or_default();
    if kind == "select" && choices.is_empty() {
        return None;
    Some(ClientActionField {
        key,
        kind,
        required,
        choices,
    })
fn apply_action_maps(area: &mut ClientArea, obj: &serde_json::Map<String, Value>) {
    if let Some(labels) = obj.get("action_labels").and_then(|v| v.as_object()) {
        for (id, lab) in labels {
            if let Some(l) = lab.as_str() {
                if let Some(m) = area.actions.iter_mut().find(|m| m.id == *id) {
                    m.label = l.chars().take(80).collect();
    if let Some(descs) = obj.get("action_descriptions").and_then(|v| v.as_object()) {
        for (id, d) in descs {
            if let Some(t) = d.as_str() {
                if let Some(m) = area.actions.iter_mut().find(|m| m.id == *id) {
                    m.description = t.chars().take(240).collect();
                if !TAB_KINDS.contains(&kind.as_str()) {
        // Enrich known action ids only — never invent new client-callable actions.
            let Some(m) = area.actions.iter_mut().find(|m| m.id == id) else {
            if let Some(l) = a.get("label").and_then(|x| x.as_str()) {
                m.label = l.chars().take(80).collect();
            if let Some(d) = a.get("description").and_then(|x| x.as_str()) {
                m.description = d.chars().take(240).collect();
            if let Some(danger) = a.get("danger").and_then(|x| x.as_bool()) {
                m.danger = danger;
            if let Some(fields) = a.get("fields").and_then(|f| f.as_array()) {
                let parsed: Vec<ClientActionField> =
                    fields.iter().filter_map(parse_field).take(8).collect();
                // Empty array explicitly clears fields; partial/invalid entries keep prior.
                if fields.is_empty() || !parsed.is_empty() {
                    m.fields = parsed;
    apply_action_maps(&mut area, obj);
    // Ensure an Actions tab exists when actions remain after enrichment.
    if !area.actions.is_empty() && !area.tabs.iter().any(|t| t.kind == "actions") {
        area.tabs.push(ClientAreaTab {
/// Module default → product override → filter to the caller allow-list.
pub fn resolve_area(
    base: ClientArea,
    product_client_area: Option<&Value>,
    allowed: &[&str],
) -> ClientArea {
    let mut area = filter_actions(base, allowed);
    if let Some(over) = product_client_area {
        area = parse_override(over, area);
        area = filter_actions(area, allowed);
    use serde_json::json;
            a.actions.iter().find(|x| x.id == "start").unwrap().label,
            "Start"
        let csr = csr_field();
        assert_eq!(csr.key, "csr");
        assert_eq!(csr.kind, "textarea");
        assert!(csr.required);
        // Missing Actions tab is appended when actions remain (WHMCS button strip).
        assert_eq!(a.tabs.len(), 3);
        assert_eq!(a.tabs[2].kind, "actions");
    fn override_enriches_action_meta_and_fields() {
        let fb = default_area(&["reissue", "start"], false);
        let v = json!({
            "actions": [{
                "id": "reissue",
                "label": "Reissue key",
                "description": "Wipes domain binding.",
                "danger": true,
                "fields": [
                    {"key": "reason", "label": "Reason", "kind": "select", "required": true, "choices": ["lost", "moved"]},
                    {"key": "note", "label": "Note", "kind": "textarea", "required": false}
                ]
            }],
            "action_labels": {"start": "Power on"},
            "action_descriptions": {"start": "Boot the VM."}
        let ri = a.actions.iter().find(|x| x.id == "reissue").unwrap();
        assert_eq!(ri.label, "Reissue key");
        assert!(ri.description.contains("binding"));
        assert!(ri.danger);
        assert_eq!(ri.fields.len(), 2);
        assert_eq!(ri.fields[0].kind, "select");
        assert_eq!(ri.fields[0].choices, vec!["lost", "moved"]);
        let st = a.actions.iter().find(|x| x.id == "start").unwrap();
        assert_eq!(st.label, "Power on");
        assert_eq!(st.description, "Boot the VM.");
        // Unknown action ids in override are ignored (cannot invent buttons).
        let v2 = json!({"actions":[{"id":"rm_rf","label":"Nope"}]});
        let b = parse_override(&v2, default_area(&["start"], false));
        assert!(b.actions.iter().all(|x| x.id != "rm_rf"));
    fn resolve_filters_and_drops_empty_actions_tab() {
        let base = default_area(&["reissue", "start"], true);
        let area = resolve_area(base, None, &["reissue"]);
        assert_eq!(area.actions.len(), 1);
        assert_eq!(area.actions[0].id, "reissue");
        let empty = resolve_area(default_area(&["start"], false), None, &[]);
        assert!(empty.actions.is_empty());
        assert!(!empty.tabs.iter().any(|t| t.kind == "actions"));
    fn action_field_keys_and_max_len() {
        let a = default_area(&["change_password", "status"], false);
        assert_eq!(action_field_keys(&a, "change_password"), vec!["password"]);
        assert!(action_field_keys(&a, "status").is_empty());
        assert_eq!(field_max_len("textarea"), 16_384);
        assert_eq!(field_max_len("password"), 512);
    fn select_without_choices_is_rejected() {
        let v = json!({"actions":[{"id":"start","fields":[
            {"key":"mode","kind":"select","choices":[]}
        ]}]});
        // Invalid field ignored → prior fields (none) kept via empty parsed + non-empty source?
        // fields array non-empty but all invalid → keep prior (empty).
        assert!(a.actions[0].fields.is_empty());
/// Validate optional product `client_actions` against the module declare list and
/// [`crate::CLIENT_MODULE_ACTIONS`].
pub fn validate_client_actions(
    config: &Value,
    module_actions: &[&str],
) -> Result<(), &'static str> {
    let Some(arr) = config.get("client_actions").and_then(|a| a.as_array()) else {
        return Ok(());
    if arr.len() > 32 {
        return Err("error.invalid_module_action");
    for x in arr {
        let Some(a) = x.as_str() else {
            return Err("error.invalid_module_action");
        if a.is_empty() || a.len() > 64 {
            return Err("error.invalid_module_action");
        if !crate::CLIENT_MODULE_ACTIONS.contains(&a) || !module_actions.contains(&a) {
            return Err("error.invalid_module_action");
    Ok(())
    fn validate_client_actions_allowlist() {
        let cfg = json!({"client_actions": ["reissue", "start"]});
        assert!(validate_client_actions(&cfg, &["reissue", "start", "terminate"]).is_ok());
        assert!(validate_client_actions(&json!({"client_actions": ["terminate"]}), &["terminate"]).is_err());
        assert!(validate_client_actions(&json!({"client_actions": ["reissue"]}), &["start"]).is_err());
        assert!(validate_client_actions(&json!({}), &["reissue"]).is_ok());
