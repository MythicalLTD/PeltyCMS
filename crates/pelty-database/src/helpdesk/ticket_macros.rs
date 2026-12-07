//! Ticket macros: a canned reply or note plus status, priority, assignee,
//! department and tag changes applied in one step.
use crate::db_err;
use pelty_core::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, FromRow, utoipa::ToSchema)]
pub struct Macro {
    pub id: Uuid,
    pub name: String,
    pub description: String,
    pub department_id: Option<Uuid>,
    pub reply_body: String,
    pub reply_internal: bool,
    pub set_status: Option<String>,
    pub set_priority: Option<String>,
    /// `keep` | `self` | `user` | `unassign`.
    pub assign_mode: String,
    pub assign_to: Option<Uuid>,
    pub set_department: Option<Uuid>,
    pub add_tags: Vec<String>,
    pub is_active: bool,
    pub sort_order: i32,
    pub uses: i64,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct MacroInput {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub department_id: Option<Uuid>,
    #[serde(default)]
    pub reply_body: String,
    #[serde(default)]
    pub reply_internal: bool,
    #[serde(default)]
    pub set_status: Option<String>,
    #[serde(default)]
    pub set_priority: Option<String>,
    #[serde(default = "keep")]
    pub assign_mode: String,
    #[serde(default)]
    pub assign_to: Option<Uuid>,
    #[serde(default)]
    pub set_department: Option<Uuid>,
    #[serde(default)]
    pub add_tags: Vec<String>,
    #[serde(default = "yes")]
    pub is_active: bool,
    #[serde(default)]
    pub sort_order: i32,
}

fn keep() -> String {
    "keep".into()
}
fn yes() -> bool {
    true
}

pub const ASSIGN_MODES: [&str; 4] = ["keep", "self", "user", "unassign"];

impl MacroInput {
    /// Trims and validates; tags are normalised like ticket tags. Status
    /// existence and the assignee's permission are checked by the caller.
    pub fn normalize(mut self) -> Result<Self, &'static str> {
        self.name = self.name.trim().to_string();
        self.description = self.description.trim().to_string();
        if self.name.is_empty()
            || self.name.chars().count() > 100
            || self.description.chars().count() > 500
        {
            return Err("error.validation");
        }
        if self.reply_body.chars().count() > 20000 {
            return Err("error.invalid_message");
        }
        if self.reply_body.trim().is_empty() {
            self.reply_body.clear();
            self.reply_internal = false;
        }
        if self
            .set_priority
            .as_deref()
            .is_some_and(|p| !crate::ticket_sla::PRIORITIES.contains(&p))
        {
            return Err("error.validation");
        }
        if !ASSIGN_MODES.contains(&self.assign_mode.as_str()) {
            return Err("error.validation");
        }
        if self.assign_mode == "user" {
            if self.assign_to.is_none() {
                return Err("error.invalid_assignee");
            }
        } else {
            self.assign_to = None;
        }
        if self.add_tags.len() > 10 {
            return Err("error.invalid_tag");
        }
        let mut tags = Vec::new();
        for t in &self.add_tags {
            let t = crate::support::normalize_tag(t).ok_or("error.invalid_tag")?;
            if !tags.contains(&t) {
                tags.push(t);
            }
        }
        self.add_tags = tags;
        let does_something = !self.reply_body.is_empty()
            || self.set_status.is_some()
            || self.set_priority.is_some()
            || self.assign_mode != "keep"
            || self.set_department.is_some()
            || !self.add_tags.is_empty();
        if !does_something {
            return Err("error.macro_empty");
        }
        Ok(self)
    }
}

const COLS: &str = "id, name, description, department_id, reply_body, reply_internal, set_status, set_priority, assign_mode, assign_to, set_department, add_tags, is_active, sort_order, uses, updated_at";

/// All macros, or (with `department`) the active ones offered for that
/// department.
pub async fn list(pool: &PgPool, department: Option<Uuid>) -> AppResult<Vec<Macro>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS} FROM ticket_macros
         WHERE $1::uuid IS NULL OR (is_active AND (department_id IS NULL OR department_id = $1))
         ORDER BY sort_order, name"
    )))
    .bind(department)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

pub async fn get(pool: &PgPool, id: Uuid) -> AppResult<Macro> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS} FROM ticket_macros WHERE id = $1"
    )))
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(db_err)?
    .ok_or(AppError::NotFound)
}

pub async fn create(pool: &PgPool, m: &MacroInput) -> AppResult<Macro> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "INSERT INTO ticket_macros (name, description, department_id, reply_body, reply_internal, set_status, set_priority, assign_mode, assign_to, set_department, add_tags, is_active, sort_order)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13) RETURNING {COLS}"
    )))
    .bind(&m.name).bind(&m.description).bind(m.department_id).bind(&m.reply_body).bind(m.reply_internal).bind(&m.set_status)
    .bind(&m.set_priority).bind(&m.assign_mode).bind(m.assign_to).bind(m.set_department).bind(&m.add_tags).bind(m.is_active).bind(m.sort_order)
    .fetch_one(pool).await.map_err(db_err)
}

pub async fn update(pool: &PgPool, id: Uuid, m: &MacroInput) -> AppResult<Macro> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "UPDATE ticket_macros SET name=$2, description=$3, department_id=$4, reply_body=$5, reply_internal=$6, set_status=$7, set_priority=$8,
            assign_mode=$9, assign_to=$10, set_department=$11, add_tags=$12, is_active=$13, sort_order=$14, updated_at=now()
         WHERE id = $1 RETURNING {COLS}"
    )))
    .bind(id).bind(&m.name).bind(&m.description).bind(m.department_id).bind(&m.reply_body).bind(m.reply_internal).bind(&m.set_status)
    .bind(&m.set_priority).bind(&m.assign_mode).bind(m.assign_to).bind(m.set_department).bind(&m.add_tags).bind(m.is_active).bind(m.sort_order)
    .fetch_optional(pool).await.map_err(db_err)?.ok_or(AppError::NotFound)
}

pub async fn delete(pool: &PgPool, id: Uuid) -> AppResult<()> {
    let n = sqlx::query("DELETE FROM ticket_macros WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await
        .map_err(db_err)?
        .rows_affected();
    if n == 0 {
        return Err(AppError::NotFound);
    }
    Ok(())
}

pub async fn count_use(pool: &PgPool, id: Uuid) -> AppResult<()> {
    sqlx::query("UPDATE ticket_macros SET uses = uses + 1 WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(())
}

pub async fn add_tags(pool: &PgPool, ticket: Uuid, tags: &[String]) -> AppResult<()> {
    if !tags.is_empty() {
        sqlx::query("INSERT INTO ticket_tags (ticket_id, tag) SELECT $1, unnest($2::text[]) ON CONFLICT DO NOTHING")
            .bind(ticket).bind(tags).execute(pool).await.map_err(db_err)?;
        crate::ticket_tags::ensure(pool, tags).await?;
    }
    Ok(())
}

/// Values a ticket reply / macro / canned body can reference.
pub struct Vars<'a> {
    pub customer_name: &'a str,
    pub customer_email: &'a str,
    pub ticket_number: i64,
    pub ticket_subject: &'a str,
    pub department: &'a str,
    pub staff_name: &'a str,
    /// Ticket priority slug (`low` / `medium` / `high` / `critical`); empty when unknown.
    pub priority: &'a str,
    /// Ticket status slug; empty when unknown.
    pub status: &'a str,
}

/// Canonical Pelty placeholders (brace form without `$`).
pub const PLACEHOLDERS: &[&str] = &[
    "customer_name",
    "customer_first_name",
    "customer_email",
    "ticket_number",
    "ticket_subject",
    "department",
    "staff_name",
];

/// Fill merge fields in a staff reply template.
///
/// Supported forms (unknown tokens are left as they are):
/// - Pelty: `{customer_name}`, `{customer_first_name}`, `{customer_email}`,
///   `{ticket_number}`, `{ticket_subject}`, `{department}`, `{staff_name}`
/// - Client aliases: `{client_name}`, `{client_first_name}`, `{client_last_name}`,
///   `{client_email}`, `{ticket_id}`, `{ticket_department}`, `{ticket_priority}`,
///   `{ticket_status}`
/// - WHMCS Smarty: `{$client_name}`, `{$client_first_name}`, `{$client_last_name}`,
///   `{$client_email}`, `{$ticket_id}`, `{$ticket_subject}`, `{$ticket_department}`,
///   `{$ticket_priority}`, `{$ticket_status}`, `{$staff_name}`
/// - WHMCS predefined replies: `[NAME]`, `[FIRSTNAME]`, `[EMAIL]`
pub fn render(body: &str, v: &Vars) -> String {
    if body.is_empty() {
        return String::new();
    }
    let name = if v.customer_name.trim().is_empty() {
        v.customer_email
    } else {
        v.customer_name.trim()
    };
    let first = name.split_whitespace().next().unwrap_or(name);
    let last = {
        let mut parts = name.split_whitespace();
        let _ = parts.next();
        parts.collect::<Vec<_>>().join(" ")
    };
    let number = v.ticket_number.to_string();
    let pairs: [(&str, &str); 30] = [
        ("{customer_name}", name),
        ("{customer_first_name}", first),
        ("{customer_email}", v.customer_email),
        ("{ticket_number}", &number),
        ("{ticket_subject}", v.ticket_subject),
        ("{department}", v.department),
        ("{staff_name}", v.staff_name),
        ("{client_name}", name),
        ("{client_first_name}", first),
        ("{client_last_name}", &last),
        ("{client_email}", v.customer_email),
        ("{ticket_id}", &number),
        ("{ticket_department}", v.department),
        ("{ticket_priority}", v.priority),
        ("{ticket_status}", v.status),
        ("{$client_name}", name),
        ("{$client_first_name}", first),
        ("{$client_last_name}", &last),
        ("{$client_email}", v.customer_email),
        ("{$ticket_id}", &number),
        ("{$ticket_subject}", v.ticket_subject),
        ("{$ticket_department}", v.department),
        ("{$ticket_priority}", v.priority),
        ("{$ticket_status}", v.status),
        ("{$staff_name}", v.staff_name),
        ("{$ticket_number}", &number),
        ("{$department}", v.department),
        ("[NAME]", name),
        ("[FIRSTNAME]", first),
        ("[EMAIL]", v.customer_email),
    ];
    let mut out = body.to_string();
    for (token, value) in pairs {
        if out.contains(token) {
            out = out.replace(token, value);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> MacroInput {
        serde_json::from_value(
            serde_json::json!({ "name": " Close as solved ", "set_status": "closed" }),
        )
        .unwrap()
    }

    fn sample() -> Vars<'static> {
        Vars {
            customer_name: "Ana Pop",
            customer_email: "ana@x.test",
            ticket_number: 42,
            ticket_subject: "Disk",
            department: "Billing",
            staff_name: "Ion",
            priority: "high",
            status: "open",
        }
    }

    #[test]
    fn normalize_rules() {
        let m = input().normalize().unwrap();
        assert_eq!(m.name, "Close as solved");
        assert_eq!(m.assign_mode, "keep");
        assert!(m.is_active);
        let empty: MacroInput =
            serde_json::from_value(serde_json::json!({ "name": "x", "reply_body": "   " }))
                .unwrap();
        assert_eq!(empty.normalize().unwrap_err(), "error.macro_empty");
        assert_eq!(
            MacroInput {
                set_priority: Some("asap".into()),
                ..input()
            }
            .normalize()
            .unwrap_err(),
            "error.validation"
        );
        assert_eq!(
            MacroInput {
                assign_mode: "user".into(),
                ..input()
            }
            .normalize()
            .unwrap_err(),
            "error.invalid_assignee"
        );
        assert_eq!(
            MacroInput {
                assign_mode: "boss".into(),
                ..input()
            }
            .normalize()
            .unwrap_err(),
            "error.validation"
        );
        assert_eq!(
            MacroInput {
                add_tags: vec!["!bad".into()],
                ..input()
            }
            .normalize()
            .unwrap_err(),
            "error.invalid_tag"
        );
        let m = MacroInput {
            add_tags: vec!["Needs Info".into(), "needs-info".into()],
            assign_mode: "self".into(),
            assign_to: Some(Uuid::nil()),
            ..input()
        }
        .normalize()
        .unwrap();
        assert_eq!(m.add_tags, vec!["needs-info"]);
        assert_eq!(m.assign_to, None, "only `user` keeps an assignee");
        assert_eq!(
            MacroInput {
                name: "  ".into(),
                ..input()
            }
            .normalize()
            .unwrap_err(),
            "error.validation"
        );
        let note = MacroInput {
            reply_body: " ".into(),
            reply_internal: true,
            ..input()
        }
        .normalize()
        .unwrap();
        assert!(!note.reply_internal);
    }

    #[test]
    fn render_placeholders() {
        let v = sample();
        assert_eq!(
            render(
                "Hi {customer_first_name}, #{ticket_number} ({ticket_subject}) {department}. {staff_name} {unknown}",
                &v
            ),
            "Hi Ana, #42 (Disk) Billing. Ion {unknown}"
        );
        let v = Vars {
            customer_name: " ",
            ..v
        };
        assert_eq!(
            render("{customer_name}/{customer_first_name}", &v),
            "ana@x.test/ana@x.test"
        );
    }

    #[test]
    fn render_whmcs_merge_fields() {
        let v = sample();
        assert_eq!(
            render(
                "Hi {$client_first_name} {$client_last_name} ({$client_email}), ticket {$ticket_id} [{$ticket_priority}/{$ticket_status}] {$ticket_department}: {$ticket_subject}. - {$staff_name}",
                &v
            ),
            "Hi Ana Pop (ana@x.test), ticket 42 [high/open] Billing: Disk. - Ion"
        );
        assert_eq!(
            render("Hello [FIRSTNAME] / [NAME] <[EMAIL]>", &v),
            "Hello Ana / Ana Pop <ana@x.test>"
        );
        assert_eq!(
            render("{client_name} #{ticket_id} {ticket_department}", &v),
            "Ana Pop #42 Billing"
        );
        assert_eq!(render("", &v), "");
        assert_eq!(
            render("plain text with no fields", &v),
            "plain text with no fields"
        );
    }
}
// ---- Department-scoped macro variables ------------------------------------
/// Keys reserved for built-in ticket/macro placeholders (cannot be redefined).
pub const BUILTIN_KEYS: &[&str] = &[
    "client_name",
    "client_first_name",
    "client_email",
    "service_domain",
    "service_product",
/// Canonical double-brace placeholders staff see in the macro editor.
pub const DOUBLE_BRACE_PLACEHOLDERS: &[&str] = &[
    "client_name",
    "service_domain",
const VAR_COLS: &str = "id, department_id, key, label, value, is_active, sort_order, updated_at";
pub struct MacroVariable {
    pub key: String,
    pub label: String,
    pub value: String,
pub struct MacroVariableInput {
    pub key: String,
    pub label: String,
    pub value: String,
impl MacroVariableInput {
        self.key = self.key.trim().to_ascii_lowercase();
        self.label = self.label.trim().to_string();
        if self.key.is_empty()
            || self.key.len() > 64
            || !self
                .key
                .chars()
                .enumerate()
                .all(|(i, c)| matches!(c, 'a'..='z') || (i > 0 && matches!(c, '0'..='9' | '_')))
            return Err("error.invalid_macro_variable");
        if BUILTIN_KEYS.contains(&self.key.as_str()) {
            return Err("error.macro_variable_reserved");
        if self.label.chars().count() > 100 || self.value.chars().count() > 2000 {
        if !(-1_000_000..=1_000_000).contains(&self.sort_order) {
/// All variables (admin list), or active ones offered for a department.
pub async fn list_variables(
    pool: &PgPool,
    department: Option<Uuid>,
) -> AppResult<Vec<MacroVariable>> {
        "SELECT {VAR_COLS} FROM ticket_macro_variables
         WHERE $1::uuid IS NULL
            OR (is_active AND (department_id IS NULL OR department_id = $1))
         ORDER BY sort_order, key"
/// Active variables for a department: department-specific keys override globals.
pub async fn variables_for_department(
    pool: &PgPool,
    department: Uuid,
) -> AppResult<Vec<(String, String)>> {
    let rows: Vec<MacroVariable> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT DISTINCT ON (key) {VAR_COLS} FROM ticket_macro_variables
         WHERE is_active AND (department_id IS NULL OR department_id = $1)
         ORDER BY key, (department_id IS NULL), sort_order"
    .map_err(db_err)?;
    Ok(rows.into_iter().map(|r| (r.key, r.value)).collect())
pub async fn create_variable(pool: &PgPool, v: &MacroVariableInput) -> AppResult<MacroVariable> {
        "INSERT INTO ticket_macro_variables (department_id, key, label, value, is_active, sort_order)
         VALUES ($1,$2,$3,$4,$5,$6) RETURNING {VAR_COLS}"
    .bind(v.department_id)
    .bind(&v.key)
    .bind(&v.label)
    .bind(&v.value)
    .bind(v.is_active)
    .bind(v.sort_order)
    .fetch_one(pool)
    .map_err(|e| match &e {
        sqlx::Error::Database(d) if d.is_unique_violation() => {
            AppError::Conflict("error.macro_variable_exists")
        _ => db_err(e),
    })
pub async fn update_variable(
    pool: &PgPool,
    id: Uuid,
    v: &MacroVariableInput,
) -> AppResult<MacroVariable> {
        "UPDATE ticket_macro_variables SET department_id=$2, key=$3, label=$4, value=$5,
            is_active=$6, sort_order=$7, updated_at=now()
         WHERE id = $1 RETURNING {VAR_COLS}"
    .bind(v.department_id)
    .bind(&v.key)
    .bind(&v.label)
    .bind(&v.value)
    .bind(v.is_active)
    .bind(v.sort_order)
    .map_err(|e| match &e {
        sqlx::Error::Database(d) if d.is_unique_violation() => {
            AppError::Conflict("error.macro_variable_exists")
        _ => db_err(e),
    })?
pub async fn delete_variable(pool: &PgPool, id: Uuid) -> AppResult<()> {
    let n = sqlx::query("DELETE FROM ticket_macro_variables WHERE id = $1")
/// Domain / hostname for the ticket's linked service (WHMCS `$service_domain`).
/// Prefers `module_data.domain` / `hostname` / `bound_domain`, then a domain
/// record tied via `free_with_service`, then a custom field whose key looks
/// like a domain.
pub async fn service_domain(pool: &PgPool, service_id: Option<Uuid>) -> AppResult<String> {
    let Some(sid) = service_id else {
        return Ok(String::new());
    #[derive(FromRow)]
    struct Row {
        module_data: serde_json::Value,
        custom_fields: serde_json::Value,
        domain_name: Option<String>,
    let row: Option<Row> = sqlx::query_as(
        "SELECT s.module_data, s.custom_fields,
            (SELECT d.name FROM domains d
              WHERE d.free_with_service = s.id AND d.status NOT IN ('cancelled','failed')
              ORDER BY d.created_at LIMIT 1) AS domain_name
         FROM services s WHERE s.id = $1",
    )
    .bind(sid)
    .map_err(db_err)?;
    let Some(r) = row else {
        return Ok(String::new());
    for key in ["domain", "hostname", "bound_domain"] {
        if let Some(v) = r.module_data.get(key).and_then(|x| x.as_str()) {
            let v = v.trim();
            if !v.is_empty() {
                return Ok(v.to_string());
    if let Some(d) = r
        .domain_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Ok(d.to_string());
    if let Some(obj) = r.custom_fields.as_object() {
        for (k, v) in obj {
            let kl = k.to_ascii_lowercase();
            if !(kl.contains("domain") || kl.contains("hostname")) {
                continue;
            if let Some(s) = v.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                return Ok(s.to_string());
    Ok(String::new())
/// Values a macro's reply can reference.
    /// Domain/hostname of the ticket's linked service; empty when none.
    pub service_domain: &'a str,
/// Fill built-in single-brace and double-brace placeholders.
/// Unknown placeholders are left as they are.
    render_with(body, v, &[])
/// Like [`render`], then expands department-scoped `{{key}}` / `{key}` extras.
/// Custom values are themselves run through built-in expansion first.
pub fn render_with(body: &str, v: &Vars, extras: &[(String, String)]) -> String {
    let builtins: [(&str, &str); 9] = [
        ("customer_name", name),
        ("customer_first_name", first),
        ("customer_email", v.customer_email),
        ("client_name", name),
        ("client_first_name", first),
        ("client_email", v.customer_email),
        ("ticket_number", &number),
        ("ticket_subject", v.ticket_subject),
        ("department", v.department),
    let more: [(&str, &str); 2] = [
        ("staff_name", v.staff_name),
        ("service_domain", v.service_domain),
    for (key, value) in builtins.iter().chain(more.iter()) {
        let single = format!("{{{key}}}");
        let double = format!("{{{{{key}}}}}");
        if out.contains(&double) {
            out = out.replace(&double, value);
        if out.contains(&single) {
            out = out.replace(&single, value);
    for (key, raw) in extras {
        // Expand built-ins inside the custom value, then substitute.
        let value = render(raw, v);
        let single = format!("{{{key}}}");
        let double = format!("{{{{{key}}}}}");
        if out.contains(&double) {
            out = out.replace(&double, &value);
        if out.contains(&single) {
            out = out.replace(&single, &value);
            service_domain: "shop.example.test",
    fn render_double_brace_and_service_domain() {
                "Hello {{client_name}}, domain {{service_domain}} / {service_domain}",
            "Hello Ana Pop, domain shop.example.test / shop.example.test"
        assert_eq!(render("{{unknown}} stays", &v), "{{unknown}} stays");
        let extras = vec![
            ("hours".into(), "9-17 for {{client_name}}".into()),
            ("sig".into(), "— {{department}}".into()),
        ];
            render_with("Hours: {{hours}}. {{sig}}", &v, &extras),
            "Hours: 9-17 for Ana Pop. — Billing"
    fn variable_input_rejects_reserved_and_bad_keys() {
        let ok = MacroVariableInput {
            department_id: None,
            key: " Support_Hours ".into(),
            label: " Hours ".into(),
            value: "9-17".into(),
            is_active: true,
            sort_order: 0,
        assert_eq!(ok.key, "support_hours");
        assert_eq!(ok.label, "Hours");
            MacroVariableInput {
                key: "client_name".into(),
                ..ok.clone()
            "error.macro_variable_reserved"
            MacroVariableInput {
                key: "1bad".into(),
                ..ok.clone()
            "error.invalid_macro_variable"
            MacroVariableInput {
                key: "Bad-Key".into(),
                ..ok
            "error.invalid_macro_variable"
