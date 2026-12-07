//! Staff notes on clients, custom client fields (with per-client values) and
//! the admin to-do list.
use crate::db_err;
use pelty_core::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{FromRow, PgPool};
use std::collections::{HashMap, HashSet};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

fn v() -> AppError {
    AppError::Validation("error.validation")
}

// notes
#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct NoteInput {
    pub body: String,
    /// Create: omit/`null` = unpinned. Update: omit/`null` leaves pin state unchanged.
    #[serde(default)]
    pub sticky: Option<bool>,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct PinNoteInput {
    pub sticky: bool,
}

pub async fn notes(pool: &PgPool, customer: Uuid) -> AppResult<Value> {
    sqlx::query_scalar(
        "SELECT COALESCE(json_agg(json_build_object('id', n.id, 'body', n.body, 'sticky', n.sticky,
                'pinned_at', n.pinned_at, 'created_at', n.created_at, 'updated_at', n.updated_at,
                'author_id', n.author_id, 'author_email', u.email)
                ORDER BY n.sticky DESC, n.pinned_at DESC NULLS LAST, n.created_at DESC, n.id DESC), '[]'::json)::jsonb
         FROM customer_notes n LEFT JOIN users u ON u.id = n.author_id WHERE n.customer_id = $1",
    )
    .bind(customer)
    .fetch_one(pool)
    .await
    .map_err(db_err)
}

fn note_body(b: &NoteInput) -> AppResult<&str> {
    let t = b.body.trim();
    if t.is_empty() || t.chars().count() > 10_000 {
        return Err(v());
    }
    Ok(t)
}

pub async fn add_note(
    pool: &PgPool,
    customer: Uuid,
    author: Uuid,
    b: &NoteInput,
) -> AppResult<Uuid> {
    let body = note_body(b)?;
    let sticky = b.sticky.unwrap_or(false);
    let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM customers WHERE id = $1)")
        .bind(customer)
        .fetch_one(pool)
        .await
        .map_err(db_err)?;
    if !exists {
        return Err(AppError::NotFound);
    }
    sqlx::query_scalar(
        "INSERT INTO customer_notes (customer_id, author_id, body, sticky, pinned_at)
         VALUES ($1,$2,$3,$4, CASE WHEN $4 THEN now() ELSE NULL END) RETURNING id",
    )
    .bind(customer)
    .bind(author)
    .bind(body)
    .bind(sticky)
    .fetch_one(pool)
    .await
    .map_err(db_err)
}

pub async fn update_note(
    pool: &PgPool,
    customer: Uuid,
    note: Uuid,
    b: &NoteInput,
) -> AppResult<()> {
    let body = note_body(b)?;
    let r = match b.sticky {
        Some(sticky) => sqlx::query(
            "UPDATE customer_notes SET body=$3, sticky=$4,
                    pinned_at = CASE
                        WHEN $4 AND NOT sticky THEN now()
                        WHEN $4 THEN COALESCE(pinned_at, now())
                        ELSE NULL
                    END,
                    updated_at=now()
                 WHERE id=$1 AND customer_id=$2",
        )
        .bind(note)
        .bind(customer)
        .bind(body)
        .bind(sticky)
        .execute(pool)
        .await
        .map_err(db_err)?,
        None => sqlx::query(
            "UPDATE customer_notes SET body=$3, updated_at=now() WHERE id=$1 AND customer_id=$2",
        )
        .bind(note)
        .bind(customer)
        .bind(body)
        .execute(pool)
        .await
        .map_err(db_err)?,
    };
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    Ok(())
}

/// Pin or unpin without rewriting the note body (WHMCS sticky toggle).
pub async fn set_note_sticky(
    pool: &PgPool,
    customer: Uuid,
    note: Uuid,
    sticky: bool,
) -> AppResult<()> {
    let r = sqlx::query(
        "UPDATE customer_notes SET sticky=$3,
            pinned_at = CASE
                WHEN $3 AND NOT sticky THEN now()
                WHEN $3 THEN COALESCE(pinned_at, now())
                ELSE NULL
            END,
            updated_at=now()
         WHERE id=$1 AND customer_id=$2",
    )
    .bind(note)
    .bind(customer)
    .bind(sticky)
    .execute(pool)
    .await
    .map_err(db_err)?;
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    Ok(())
}

pub async fn delete_note(pool: &PgPool, customer: Uuid, note: Uuid) -> AppResult<()> {
    let r = sqlx::query("DELETE FROM customer_notes WHERE id=$1 AND customer_id=$2")
        .bind(note)
        .bind(customer)
        .execute(pool)
        .await
        .map_err(db_err)?;
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    Ok(())
}

// fields
pub const FIELD_TYPES: [&str; 5] = ["text", "textarea", "dropdown", "checkbox", "link"];

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct ClientField {
    pub id: Uuid,
    pub name: String,
    pub description: String,
    pub field_type: String,
    pub options: Vec<String>,
    pub required: bool,
    pub admin_only: bool,
    pub sort_order: i32,
    /// ISO-3166 alpha-2 countries that unlock visibility (empty = no country gate).
    pub show_countries: Vec<String>,
    pub show_field_id: Option<Uuid>,
    pub show_field_values: Vec<String>,
    /// ISO-3166 alpha-2 countries that force required when matched (empty = no country gate).
    pub require_countries: Vec<String>,
    pub require_field_id: Option<Uuid>,
    pub require_field_values: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct FieldInput {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub field_type: String,
    #[serde(default)]
    pub options: Vec<String>,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub admin_only: bool,
    #[serde(default)]
    pub sort_order: i32,
    #[serde(default)]
    pub show_countries: Vec<String>,
    #[serde(default)]
    pub show_field_id: Option<Uuid>,
    #[serde(default)]
    pub show_field_values: Vec<String>,
    #[serde(default)]
    pub require_countries: Vec<String>,
    #[serde(default)]
    pub require_field_id: Option<Uuid>,
    #[serde(default)]
    pub require_field_values: Vec<String>,
}

fn norm_countries(raw: &[String]) -> AppResult<Vec<String>> {
    let mut out = Vec::new();
    for c in raw {
        let c = c.trim().to_ascii_uppercase();
        if c.is_empty() {
            continue;
        }
        if !(c.len() == 2 && c.bytes().all(|b| b.is_ascii_uppercase())) {
            return Err(v());
        }
        if !out.iter().any(|x| x == &c) {
            out.push(c);
        }
    }
    if out.len() > 100 {
        return Err(v());
    }
    Ok(out)
}

fn norm_match_values(raw: &[String]) -> AppResult<Vec<String>> {
    let mut out = Vec::new();
    for o in raw {
        let o = o.trim().to_string();
        if o.is_empty() {
            continue;
        }
        if o.chars().count() > 120 {
            return Err(v());
        }
        if !out.iter().any(|x| x == &o) {
            out.push(o);
        }
    }
    if out.len() > 100 {
        return Err(v());
    }
    Ok(out)
}

fn check_field(
    f: &FieldInput,
) -> AppResult<(
    Vec<String>,
    Vec<String>,
    Vec<String>,
    Vec<String>,
    Vec<String>,
)> {
    let n = f.name.trim().chars().count();
    if n == 0
        || n > 120
        || f.description.chars().count() > 500
        || !FIELD_TYPES.contains(&f.field_type.as_str())
    {
        return Err(v());
    }
    let opts: Vec<String> = f
        .options
        .iter()
        .map(|o| o.trim().to_string())
        .filter(|o| !o.is_empty())
        .collect();
    if f.field_type == "dropdown"
        && (opts.is_empty() || opts.len() > 100 || opts.iter().any(|o| o.chars().count() > 120))
    {
        return Err(v());
    }
    let show_countries = norm_countries(&f.show_countries)?;
    let require_countries = norm_countries(&f.require_countries)?;
    let show_field_values = norm_match_values(&f.show_field_values)?;
    let require_field_values = norm_match_values(&f.require_field_values)?;
    if f.show_field_id.is_some() != !show_field_values.is_empty() {
        return Err(v());
    }
    if f.require_field_id.is_some() != !require_field_values.is_empty() {
        return Err(v());
    }
    Ok((
        if f.field_type == "dropdown" {
            opts
        } else {
            Vec::new()
        },
        show_countries,
        show_field_values,
        require_countries,
        require_field_values,
    ))
}

fn match_list(hay: &[String], needle: &str) -> bool {
    !hay.is_empty() && hay.iter().any(|x| x == needle)
}

fn peer_matches(peer: Option<Uuid>, allowed: &[String], values: &HashMap<Uuid, String>) -> bool {
    match peer {
        None => true,
        Some(id) => match_list(allowed, values.get(&id).map(String::as_str).unwrap_or("")),
    }
}

/// Whether the field should be shown for this country and peer-field values.
pub fn field_visible(f: &ClientField, country: &str, values: &HashMap<Uuid, String>) -> bool {
    let c = country.trim().to_ascii_uppercase();
    let country_ok = f.show_countries.is_empty() || match_list(&f.show_countries, &c);
    country_ok && peer_matches(f.show_field_id, &f.show_field_values, values)
}

/// Effective required flag when the field is visible.
pub fn field_required(f: &ClientField, country: &str, values: &HashMap<Uuid, String>) -> bool {
    if !field_visible(f, country, values) {
        return false;
    }
    if f.required {
        return true;
    }
    let c = country.trim().to_ascii_uppercase();
    let by_country = match_list(&f.require_countries, &c);
    let by_peer = f.require_field_id.is_some()
        && peer_matches(f.require_field_id, &f.require_field_values, values);
    by_country || by_peer
}

/// Validate and normalise one value (pure; unit-tested). Empty = unset.
pub fn check_value(f: &ClientField, raw: &str) -> AppResult<String> {
    check_value_req(f, raw, f.required)
}

fn check_value_req(f: &ClientField, raw: &str, required: bool) -> AppResult<String> {
    let val = raw.trim();
    if val.chars().count() > 2000 {
        return Err(v());
    }
    if val.is_empty() {
        return if required {
            Err(AppError::Validation("error.field_required"))
        } else {
            Ok(String::new())
        };
    }
    match f.field_type.as_str() {
        "dropdown" if !f.options.iter().any(|o| o == val) => Err(v()),
        "checkbox" if val != "1" && val != "0" => Err(v()),
        "checkbox" if required && val == "0" => Err(AppError::Validation("error.field_required")),
        "link"
            if !(val.starts_with("https://") || val.starts_with("http://"))
                || val.contains(char::is_whitespace) =>
        {
            Err(v())
        }
        "text" | "link" | "dropdown" if val.contains('\n') => Err(v()),
        _ => Ok(val.to_string()),
    }
}

const FCOLS: &str = "id, name, description, field_type, options, required, admin_only, sort_order, \
    show_countries, show_field_id, show_field_values, require_countries, require_field_id, require_field_values";

/// Values the client API may expose (peer rules use the full map).
pub fn client_visible_values(
    fields: &[ClientField],
    country: &str,
    values: &HashMap<Uuid, String>,
) -> HashMap<Uuid, String> {
    values
        .iter()
        .filter(|(id, _)| {
            fields
                .iter()
                .any(|f| f.id == **id && field_visible(f, country, values))
        })
        .map(|(k, v)| (*k, v.clone()))
        .collect()
}

pub async fn fields(pool: &PgPool, include_admin_only: bool) -> AppResult<Vec<ClientField>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {FCOLS} FROM client_fields WHERE ($1 OR NOT admin_only) ORDER BY sort_order, name"
    )))
    .bind(include_admin_only)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

async fn field_by_id(pool: &PgPool, id: Uuid) -> AppResult<ClientField> {
    sqlx::query_as::<_, ClientField>(sqlx::AssertSqlSafe(format!(
        "SELECT {FCOLS} FROM client_fields WHERE id=$1"
    )))
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(db_err)?
    .ok_or(v())
}

fn peer_match_values_ok(peer: &ClientField, allowed: &[String]) -> bool {
    match peer.field_type.as_str() {
        "dropdown" => allowed.iter().all(|x| peer.options.iter().any(|o| o == x)),
        "checkbox" => allowed.iter().all(|x| x == "0" || x == "1"),
        _ => true,
    }
}

async fn peer_dep_reaches(pool: &PgPool, start: Uuid, target: Uuid) -> AppResult<bool> {
    let mut stack = vec![start];
    let mut seen = HashSet::new();
    while let Some(id) = stack.pop() {
        if id == target {
            return Ok(true);
        }
        if !seen.insert(id) {
            continue;
        }
        let f = field_by_id(pool, id).await?;
        if let Some(p) = f.show_field_id {
            stack.push(p);
        }
        if let Some(p) = f.require_field_id {
            stack.push(p);
        }
    }
    Ok(false)
}

async fn peer_field_ok(
    pool: &PgPool,
    peer: Option<Uuid>,
    self_id: Option<Uuid>,
    match_values: &[String],
) -> AppResult<()> {
    let Some(peer) = peer else {
        return Ok(());
    };
    if self_id == Some(peer) {
        return Err(v());
    }
    let pf = field_by_id(pool, peer).await?;
    if self_id.is_some_and(|id| pf.show_field_id == Some(id) || pf.require_field_id == Some(id)) {
        return Err(v());
    }
    if let Some(id) = self_id {
        if peer_dep_reaches(pool, peer, id).await? {
            return Err(v());
        }
    }
    if !peer_match_values_ok(&pf, match_values) {
        return Err(v());
    }
    Ok(())
}

/// Drop stored values for fields the client cannot see (country / peer rules).
pub async fn prune_hidden_values(pool: &PgPool, customer: Uuid) -> AppResult<()> {
    let fs = fields(pool, false).await?;
    let country = customer_country(pool, customer).await?;
    let vals = values(pool, customer).await?;
    let mut tx = pool.begin().await.map_err(db_err)?;
    for f in &fs {
        if field_visible(f, &country, &vals) {
            continue;
        }
        if vals.contains_key(&f.id) {
            sqlx::query("DELETE FROM customer_field_values WHERE customer_id=$1 AND field_id=$2")
                .bind(customer)
                .bind(f.id)
                .execute(&mut *tx)
                .await
                .map_err(db_err)?;
        }
    }
    tx.commit().await.map_err(db_err)
}

pub async fn create_field(pool: &PgPool, f: &FieldInput) -> AppResult<Uuid> {
    let (opts, show_countries, show_field_values, require_countries, require_field_values) =
        check_field(f)?;
    peer_field_ok(pool, f.show_field_id, None, &show_field_values).await?;
    peer_field_ok(pool, f.require_field_id, None, &require_field_values).await?;
    sqlx::query_scalar(
        "INSERT INTO client_fields (
            name, description, field_type, options, required, admin_only, sort_order,
            show_countries, show_field_id, show_field_values,
            require_countries, require_field_id, require_field_values
         ) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13) RETURNING id",
    )
    .bind(f.name.trim())
    .bind(f.description.trim())
    .bind(&f.field_type)
    .bind(&opts)
    .bind(f.required)
    .bind(f.admin_only)
    .bind(f.sort_order)
    .bind(&show_countries)
    .bind(f.show_field_id)
    .bind(&show_field_values)
    .bind(&require_countries)
    .bind(f.require_field_id)
    .bind(&require_field_values)
    .fetch_one(pool)
    .await
    .map_err(db_err)
}

pub async fn update_field(pool: &PgPool, id: Uuid, f: &FieldInput) -> AppResult<()> {
    let (opts, show_countries, show_field_values, require_countries, require_field_values) =
        check_field(f)?;
    peer_field_ok(pool, f.show_field_id, Some(id), &show_field_values).await?;
    peer_field_ok(pool, f.require_field_id, Some(id), &require_field_values).await?;
    let r = sqlx::query(
        "UPDATE client_fields SET
            name=$2, description=$3, field_type=$4, options=$5, required=$6, admin_only=$7, sort_order=$8,
            show_countries=$9, show_field_id=$10, show_field_values=$11,
            require_countries=$12, require_field_id=$13, require_field_values=$14
         WHERE id=$1",
    )
    .bind(id)
    .bind(f.name.trim())
    .bind(f.description.trim())
    .bind(&f.field_type)
    .bind(&opts)
    .bind(f.required)
    .bind(f.admin_only)
    .bind(f.sort_order)
    .bind(&show_countries)
    .bind(f.show_field_id)
    .bind(&show_field_values)
    .bind(&require_countries)
    .bind(f.require_field_id)
    .bind(&require_field_values)
    .execute(pool)
    .await
    .map_err(db_err)?;
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    Ok(())
}

pub async fn delete_field(pool: &PgPool, id: Uuid) -> AppResult<()> {
    let r = sqlx::query("DELETE FROM client_fields WHERE id=$1")
        .bind(id)
        .execute(pool)
        .await
        .map_err(db_err)?;
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    Ok(())
}

pub async fn values(pool: &PgPool, customer: Uuid) -> AppResult<HashMap<Uuid, String>> {
    let rows: Vec<(Uuid, String)> =
        sqlx::query_as("SELECT field_id, value FROM customer_field_values WHERE customer_id=$1")
            .bind(customer)
            .fetch_all(pool)
            .await
            .map_err(db_err)?;
    Ok(rows.into_iter().collect())
}

pub async fn customer_country(pool: &PgPool, customer: Uuid) -> AppResult<String> {
    sqlx::query_scalar("SELECT country FROM customers WHERE id=$1")
        .bind(customer)
        .fetch_optional(pool)
        .await
        .map_err(db_err)?
        .ok_or(AppError::NotFound)
}

/// Save values for the fields visible to the caller (`staff` = all fields).
/// Fields not in `input` keep their value, but required visible fields must
/// end up non-empty. Unknown / conditionally hidden (for clients) field ids
/// are rejected.
pub async fn set_values(
    pool: &PgPool,
    customer: Uuid,
    staff: bool,
    input: &HashMap<Uuid, String>,
) -> AppResult<()> {
    let fs = fields(pool, staff).await?;
    if input.keys().any(|k| !fs.iter().any(|f| f.id == *k)) {
        return Err(v());
    }
    let country = customer_country(pool, customer).await?;
    let current = values(pool, customer).await?;
    let mut merged = current.clone();
    for (k, v) in input {
        merged.insert(*k, v.clone());
    }
    let mut tx = pool.begin().await.map_err(db_err)?;
    for f in &fs {
        let visible = field_visible(f, &country, &merged);
        if !visible {
            if input.contains_key(&f.id) && !staff {
                return Err(v());
            }
            if !input.contains_key(&f.id) {
                continue;
            }
            // Staff may still write a value on a currently hidden field.
            let raw = input.get(&f.id).map(String::as_str).unwrap_or("");
            let val = check_value_req(f, raw, false)?;
            if val.is_empty() {
                sqlx::query(
                    "DELETE FROM customer_field_values WHERE customer_id=$1 AND field_id=$2",
                )
                .bind(customer)
                .bind(f.id)
                .execute(&mut *tx)
                .await
                .map_err(db_err)?;
            } else {
                sqlx::query(
                    "INSERT INTO customer_field_values (customer_id, field_id, value) VALUES ($1,$2,$3)
                             ON CONFLICT (customer_id, field_id) DO UPDATE SET value = EXCLUDED.value",
                )
                .bind(customer)
                .bind(f.id)
                .bind(&val)
                .execute(&mut *tx)
                .await
                .map_err(db_err)?;
            }
            continue;
        }
        let required = field_required(f, &country, &merged);
        let raw = match input.get(&f.id) {
            Some(x) => x.as_str(),
            None => current.get(&f.id).map(String::as_str).unwrap_or(""),
        };
        let val = check_value_req(f, raw, required)?;
        if !input.contains_key(&f.id) {
            continue;
        }
        if val.is_empty() {
            sqlx::query("DELETE FROM customer_field_values WHERE customer_id=$1 AND field_id=$2")
                .bind(customer)
                .bind(f.id)
                .execute(&mut *tx)
                .await
                .map_err(db_err)?;
        } else {
            sqlx::query(
                "INSERT INTO customer_field_values (customer_id, field_id, value) VALUES ($1,$2,$3)
                         ON CONFLICT (customer_id, field_id) DO UPDATE SET value = EXCLUDED.value",
            )
            .bind(customer)
            .bind(f.id)
            .bind(&val)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
        }
    }
    if !staff {
        for f in &fs {
            if field_visible(f, &country, &merged) {
                continue;
            }
            sqlx::query("DELETE FROM customer_field_values WHERE customer_id=$1 AND field_id=$2")
                .bind(customer)
                .bind(f.id)
                .execute(&mut *tx)
                .await
                .map_err(db_err)?;
        }
    }
    tx.commit().await.map_err(db_err)
}

// todos
pub const TODO_STATUSES: [&str; 3] = ["pending", "in_progress", "done"];

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct Todo {
    pub id: Uuid,
    pub title: String,
    pub description: String,
    pub status: String,
    pub due_date: Option<Date>,
    pub assigned_to: Option<Uuid>,
    pub assigned_email: Option<String>,
    pub created_by: Option<Uuid>,
    pub customer_id: Option<Uuid>,
    pub customer_email: Option<String>,
    pub ticket_id: Option<Uuid>,
    pub ticket_number: Option<i64>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct TodoInput {
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "pending")]
    pub status: String,
    /// YYYY-MM-DD
    #[serde(default)]
    #[schema(value_type = Option<String>)]
    pub due_date: Option<Date>,
    #[serde(default)]
    pub assigned_to: Option<Uuid>,
    /// Optional client this follow-up belongs to (WHMCS-style).
    #[serde(default)]
    pub customer_id: Option<Uuid>,
    /// Optional ticket this follow-up belongs to; implies that ticket's client.
    #[serde(default)]
    pub ticket_id: Option<Uuid>,
}

#[derive(Debug, Clone, Default)]
pub struct TodoFilter {
    pub status: Option<String>,
    pub customer_id: Option<Uuid>,
    pub ticket_id: Option<Uuid>,
}

fn pending() -> String {
    "pending".into()
}

fn check_todo(t: &TodoInput) -> AppResult<()> {
    let n = t.title.trim().chars().count();
    if n == 0
        || n > 200
        || t.description.chars().count() > 5000
        || !TODO_STATUSES.contains(&t.status.as_str())
    {
        return Err(v());
    }
    Ok(())
}

async fn check_assignee(pool: &PgPool, id: Option<Uuid>) -> AppResult<()> {
    if let Some(id) = id {
        let staff: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM user_roles ur JOIN role_permissions rp ON rp.role_id = ur.role_id
             JOIN permissions p ON p.id = rp.permission_id WHERE ur.user_id = $1 AND p.name = 'admin.access')",
        )
        .bind(id).fetch_one(pool).await.map_err(db_err)?;
        if !staff {
            return Err(v());
        }
    }
    Ok(())
}

/// Resolve customer/ticket FKs: ticket wins for customer when both are set;
/// unknown ids and mismatches are validation errors.
async fn resolve_links(
    pool: &PgPool,
    customer_id: Option<Uuid>,
    ticket_id: Option<Uuid>,
) -> AppResult<(Option<Uuid>, Option<Uuid>)> {
    if let Some(tid) = ticket_id {
        let row: Option<(Uuid,)> = sqlx::query_as("SELECT customer_id FROM tickets WHERE id = $1")
            .bind(tid)
            .fetch_optional(pool)
            .await
            .map_err(db_err)?;
        let Some((ticket_customer,)) = row else {
            return Err(v());
        };
        if let Some(cid) = customer_id {
            if cid != ticket_customer {
                return Err(v());
            }
        }
        return Ok((Some(ticket_customer), Some(tid)));
    }
    if let Some(cid) = customer_id {
        let ok: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM customers WHERE id = $1)")
            .bind(cid)
            .fetch_one(pool)
            .await
            .map_err(db_err)?;
        if !ok {
            return Err(v());
        }
        return Ok((Some(cid), None));
    }
    Ok((None, None))
}

/// `status`: "open" (not done), a concrete status, or None for all. Optional
/// customer/ticket filters narrow the list for client/ticket follow-up panels.
pub async fn todos(pool: &PgPool, filter: &TodoFilter) -> AppResult<Vec<Todo>> {
    let status = filter.status.as_deref().filter(|s| !s.is_empty());
    sqlx::query_as(
        "SELECT t.id, t.title, t.description, t.status, t.due_date, t.assigned_to,
            u.email::text AS assigned_email, t.created_by, t.customer_id, c.email::text AS customer_email,
            t.ticket_id, tk.number AS ticket_number, t.created_at, t.updated_at
         FROM admin_todos t
         LEFT JOIN users u ON u.id = t.assigned_to
         LEFT JOIN customers c ON c.id = t.customer_id
         LEFT JOIN tickets tk ON tk.id = t.ticket_id
         WHERE ($1::text IS NULL OR ($1 = 'open' AND t.status <> 'done') OR t.status = $1)
           AND ($2::uuid IS NULL OR t.customer_id = $2)
           AND ($3::uuid IS NULL OR t.ticket_id = $3)
         ORDER BY (t.status = 'done'), t.due_date NULLS LAST, t.created_at DESC LIMIT 500",
    )
    .bind(status)
    .bind(filter.customer_id)
    .bind(filter.ticket_id)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

pub async fn create_todo(pool: &PgPool, by: Uuid, t: &TodoInput) -> AppResult<Uuid> {
    check_todo(t)?;
    check_assignee(pool, t.assigned_to).await?;
    let (customer_id, ticket_id) = resolve_links(pool, t.customer_id, t.ticket_id).await?;
    sqlx::query_scalar(
        "INSERT INTO admin_todos (title, description, status, due_date, assigned_to, created_by, customer_id, ticket_id)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8) RETURNING id",
    )
    .bind(t.title.trim())
    .bind(t.description.trim())
    .bind(&t.status)
    .bind(t.due_date)
    .bind(t.assigned_to)
    .bind(by)
    .bind(customer_id)
    .bind(ticket_id)
    .fetch_one(pool)
    .await
    .map_err(db_err)
}

pub async fn update_todo(pool: &PgPool, id: Uuid, t: &TodoInput) -> AppResult<()> {
    check_todo(t)?;
    check_assignee(pool, t.assigned_to).await?;
    let (customer_id, ticket_id) = resolve_links(pool, t.customer_id, t.ticket_id).await?;
    let r = sqlx::query(
        "UPDATE admin_todos SET title=$2, description=$3, status=$4, due_date=$5, assigned_to=$6,
         customer_id=$7, ticket_id=$8, updated_at=now() WHERE id=$1",
    )
    .bind(id)
    .bind(t.title.trim())
    .bind(t.description.trim())
    .bind(&t.status)
    .bind(t.due_date)
    .bind(t.assigned_to)
    .bind(customer_id)
    .bind(ticket_id)
    .execute(pool)
    .await
    .map_err(db_err)?;
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    Ok(())
}

pub async fn delete_todo(pool: &PgPool, id: Uuid) -> AppResult<()> {
    let r = sqlx::query("DELETE FROM admin_todos WHERE id=$1")
        .bind(id)
        .execute(pool)
        .await
        .map_err(db_err)?;
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn f(t: &str, required: bool) -> ClientField {
        ClientField {
            id: Uuid::new_v4(),
            name: "F".into(),
            description: String::new(),
            field_type: t.into(),
            options: vec!["A".into(), "B".into()],
            required,
            admin_only: false,
            sort_order: 0,
            show_countries: vec![],
            show_field_id: None,
            show_field_values: vec![],
            require_countries: vec![],
            require_field_id: None,
            require_field_values: vec![],
        }
    }
    #[test]
    fn values_are_validated_per_type() {
        assert_eq!(check_value(&f("text", false), "  hi ").unwrap(), "hi");
        assert!(check_value(&f("text", false), "a\nb").is_err());
        assert_eq!(check_value(&f("textarea", false), "a\nb").unwrap(), "a\nb");
        assert!(check_value(&f("text", true), " ").is_err());
        assert_eq!(check_value(&f("text", false), "").unwrap(), "");
        assert!(check_value(&f("dropdown", false), "C").is_err());
        assert_eq!(check_value(&f("dropdown", false), "B").unwrap(), "B");
        assert!(check_value(&f("checkbox", false), "yes").is_err());
        assert!(check_value(&f("checkbox", true), "0").is_err());
        assert!(check_value(&f("link", false), "javascript:alert(1)").is_err());
        assert!(check_value(&f("link", false), "https://ok.example/x").is_ok());
        assert!(check_value(&f("text", false), &"x".repeat(2001)).is_err());
    }
    #[test]
    fn field_definitions() {
        let base = FieldInput {
            name: "VAT".into(),
            description: String::new(),
            field_type: "dropdown".into(),
            options: vec![" ".into()],
            required: false,
            admin_only: false,
            sort_order: 0,
            show_countries: vec![],
            show_field_id: None,
            show_field_values: vec![],
            require_countries: vec![],
            require_field_id: None,
            require_field_values: vec![],
        };
        assert!(check_field(&base).is_err());
        let (opts, ..) = check_field(&FieldInput {
            options: vec![" a ".into(), "".into()],
            ..base.clone()
        })
        .unwrap();
        assert_eq!(opts, vec!["a".to_string()]);
        assert!(check_field(&FieldInput {
            options: vec!["a".into()],
            show_countries: vec!["ROU".into()],
            ..base.clone()
        })
        .is_err());
        assert!(check_field(&FieldInput {
            options: vec!["a".into()],
            show_field_id: Some(Uuid::new_v4()),
            show_field_values: vec![],
            ..base
        })
        .is_err());
    }
    #[test]
    fn peer_match_values_for_dropdown_and_checkbox() {
        let mut peer = f("dropdown", false);
        assert!(peer_match_values_ok(&peer, &["A".into()]));
        assert!(!peer_match_values_ok(&peer, &["Z".into()]));
        peer.field_type = "checkbox".into();
        assert!(peer_match_values_ok(&peer, &["1".into()]));
        assert!(!peer_match_values_ok(&peer, &["yes".into()]));
    }

    #[test]
    fn conditional_show_and_require() {
        let peer = Uuid::new_v4();
        let mut field = f("text", false);
        field.show_countries = vec!["RO".into(), "DE".into()];
        field.require_countries = vec!["RO".into()];
        let empty = HashMap::new();
        assert!(!field_visible(&field, "US", &empty));
        assert!(field_visible(&field, "ro", &empty));
        assert!(field_required(&field, "RO", &empty));
        assert!(!field_required(&field, "DE", &empty));

        field.show_countries.clear();
        field.require_countries.clear();
        field.show_field_id = Some(peer);
        field.show_field_values = vec!["Business".into()];
        field.require_field_id = Some(peer);
        field.require_field_values = vec!["Business".into()];
        let mut vals = HashMap::new();
        assert!(!field_visible(&field, "US", &vals));
        vals.insert(peer, "Personal".into());
        assert!(!field_visible(&field, "US", &vals));
        vals.insert(peer, "Business".into());
        assert!(field_visible(&field, "US", &vals));
        assert!(field_required(&field, "US", &vals));
    }
}
