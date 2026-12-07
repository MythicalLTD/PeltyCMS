//! Network / service status issues and their timeline updates.
use crate::db_err;
use pelty_core::{AppError, AppResult};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::PgPool;
use std::collections::HashSet;
use time::OffsetDateTime;
use uuid::Uuid;

pub const KINDS: [&str; 3] = ["outage", "degraded", "maintenance"];
pub const PRIORITIES: [&str; 4] = ["low", "medium", "high", "critical"];
pub const STATUSES: [&str; 5] = [
    "scheduled",
    "investigating",
    "identified",
    "monitoring",
    "resolved",
];

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct IssueBody {
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub component: String,
    pub kind: String,
    pub priority: String,
    pub status: String,
    #[serde(default, with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>)]
    pub starts_at: Option<OffsetDateTime>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>)]
    pub ends_at: Option<OffsetDateTime>,
    /// Optional provisioning server this incident affects.
    #[serde(default)]
    pub server_id: Option<Uuid>,
    /// Optional catalog product this incident affects.
    #[serde(default)]
    pub product_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct UpdateBody {
    pub status: String,
    pub message: String,
}

/// Validate an issue body (pure; unit-tested).
pub fn validate(b: &IssueBody) -> Result<(), AppError> {
    let t = b.title.trim().chars().count();
    if t == 0
        || t > 200
        || b.description.chars().count() > 20_000
        || b.component.chars().count() > 120
    {
        return Err(AppError::Validation("error.validation"));
    }
    if !KINDS.contains(&b.kind.as_str())
        || !PRIORITIES.contains(&b.priority.as_str())
        || !STATUSES.contains(&b.status.as_str())
    {
        return Err(AppError::Validation("error.validation"));
    }
    if let (Some(s), Some(e)) = (b.starts_at, b.ends_at) {
        if e < s {
            return Err(AppError::Validation("error.validation"));
        }
    }
    Ok(())
}

/// Whether an issue counts as actively affecting the public page (matches UI grouping).
pub fn issue_is_publicly_active(i: &serde_json::Value, now: OffsetDateTime) -> bool {
    let status = i.get("status").and_then(|v| v.as_str()).unwrap_or("");
    if status == "resolved" {
        return false;
    }
    if status == "scheduled" {
        let starts = i
            .get("starts_at")
            .and_then(|v| v.as_str())
            .and_then(|s| {
                OffsetDateTime::parse(s, &time::format_description::well_known::Rfc3339).ok()
            });
        return starts.is_some_and(|s| s <= now);
    }
    true
}

/// True when no listed issue is actively affecting customers.
pub fn public_operational(items: &Value, now: OffsetDateTime) -> bool {
    items
        .as_array()
        .map(|a| !a.iter().any(|i| issue_is_publicly_active(i, now)))
        .unwrap_or(true)
}

/// Whether a linked issue should highlight for this customer's services.
pub fn affects_customer(
    server_id: Option<Uuid>,
    product_id: Option<Uuid>,
    customer_servers: &HashSet<Uuid>,
    customer_products: &HashSet<Uuid>,
) -> bool {
    match (server_id, product_id) {
        (Some(s), _) if customer_servers.contains(&s) => true,
        (_, Some(p)) if customer_products.contains(&p) => true,
        _ => false,
    }
}

async fn assert_links(
    pool: &PgPool,
    server_id: Option<Uuid>,
    product_id: Option<Uuid>,
) -> AppResult<()> {
    if let Some(id) = server_id {
        let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM servers WHERE id = $1)")
            .bind(id)
            .fetch_one(pool)
            .await
            .map_err(db_err)?;
        if !ok {
            return Err(AppError::Validation("error.validation"));
        }
    }
    if let Some(id) = product_id {
        let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM products WHERE id = $1)")
            .bind(id)
            .fetch_one(pool)
            .await
            .map_err(db_err)?;
        if !ok {
            return Err(AppError::Validation("error.validation"));
        }
    }
    Ok(())
}

const ISSUE_JSON: &str = "json_build_object('id', i.id, 'title', i.title, 'description', i.description, 'component', i.component,
    'kind', i.kind, 'priority', i.priority, 'status', i.status, 'starts_at', i.starts_at, 'ends_at', i.ends_at,
    'server_id', i.server_id, 'product_id', i.product_id,
    'server_name', srv.name, 'product_name', prod.name,
    'affects_me', false,
    'created_at', i.created_at, 'updated_at', i.updated_at,
    'updates', COALESCE((SELECT json_agg(json_build_object('id', u.id, 'status', u.status, 'message', u.message, 'created_at', u.created_at) ORDER BY u.created_at DESC)
                         FROM network_issue_updates u WHERE u.issue_id = i.id), '[]'::json))";

/// Issues as JSON (with timeline), open first. `public` limits to open
/// issues plus those resolved in the last 14 days.
pub async fn list(pool: &PgPool, public: bool, limit: i64) -> AppResult<Value> {
    let filter = if public {
        "i.status <> 'resolved' OR i.updated_at > now() - interval '14 days'"
    } else {
        "TRUE"
    };
    let q = format!(
        "SELECT COALESCE(json_agg(x.j), '[]'::json)::jsonb FROM (
            SELECT {ISSUE_JSON} AS j FROM network_issues i
            LEFT JOIN servers srv ON srv.id = i.server_id
            LEFT JOIN products prod ON prod.id = i.product_id
            WHERE {filter}
            ORDER BY (i.status = 'resolved'), i.starts_at DESC LIMIT $1) x"
    );
    sqlx::query_scalar(sqlx::AssertSqlSafe(q))
        .bind(limit)
        .fetch_one(pool)
        .await
        .map_err(db_err)
}

/// Load the customer's active service servers/products and mark matching issues.
pub async fn annotate_affects_me(
    pool: &PgPool,
    items: &mut Value,
    customer_id: Uuid,
) -> AppResult<()> {
    let rows: Vec<(Option<Uuid>, Uuid)> = sqlx::query_as(
        "SELECT server_id, product_id FROM services
         WHERE customer_id = $1 AND status IN ('active', 'suspended', 'pending')",
    )
    .bind(customer_id)
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    let mut servers = HashSet::new();
    let mut products = HashSet::new();
    for (server_id, product_id) in rows {
        if let Some(s) = server_id {
            servers.insert(s);
        }
        products.insert(product_id);
    }
    let Some(arr) = items.as_array_mut() else {
        return Ok(());
    };
    for item in arr {
        let server_id = item
            .get("server_id")
            .and_then(|v| v.as_str())
            .and_then(|s| Uuid::parse_str(s).ok());
        let product_id = item
            .get("product_id")
            .and_then(|v| v.as_str())
            .and_then(|s| Uuid::parse_str(s).ok());
        item["affects_me"] = json!(affects_customer(server_id, product_id, &servers, &products));
    }
    Ok(())
}

pub async fn create(pool: &PgPool, b: &IssueBody, by: Uuid) -> AppResult<Uuid> {
    validate(b)?;
    assert_links(pool, b.server_id, b.product_id).await?;
    sqlx::query_scalar(
        "INSERT INTO network_issues (title, description, component, kind, priority, status, starts_at, ends_at, server_id, product_id, created_by)
         VALUES ($1,$2,$3,$4,$5,$6,COALESCE($7, now()),$8,$9,$10,$11) RETURNING id",
    )
    .bind(b.title.trim())
    .bind(&b.description)
    .bind(b.component.trim())
    .bind(&b.kind)
    .bind(&b.priority)
    .bind(&b.status)
    .bind(b.starts_at)
    .bind(b.ends_at)
    .bind(b.server_id)
    .bind(b.product_id)
    .bind(by)
    .fetch_one(pool)
    .await
    .map_err(db_err)
}

pub async fn update(pool: &PgPool, id: Uuid, b: &IssueBody) -> AppResult<()> {
    validate(b)?;
    assert_links(pool, b.server_id, b.product_id).await?;
    let r = sqlx::query(
        "UPDATE network_issues SET title=$2, description=$3, component=$4, kind=$5, priority=$6, status=$7,
             starts_at=COALESCE($8, starts_at), ends_at=CASE WHEN $7 = 'resolved' THEN COALESCE($9, ends_at, now()) ELSE $9 END,
             server_id=$10, product_id=$11, updated_at=now()
         WHERE id=$1",
    )
    .bind(id)
    .bind(b.title.trim())
    .bind(&b.description)
    .bind(b.component.trim())
    .bind(&b.kind)
    .bind(&b.priority)
    .bind(&b.status)
    .bind(b.starts_at)
    .bind(b.ends_at)
    .bind(b.server_id)
    .bind(b.product_id)
    .execute(pool)
    .await
    .map_err(db_err)?;
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    Ok(())
}

pub async fn add_update(pool: &PgPool, id: Uuid, b: &UpdateBody, by: Uuid) -> AppResult<()> {
    let n = b.message.trim().chars().count();
    if n == 0 || n > 5000 || !STATUSES.contains(&b.status.as_str()) {
        return Err(AppError::Validation("error.validation"));
    }
    let mut tx = pool.begin().await.map_err(db_err)?;
    let r = sqlx::query(
        "UPDATE network_issues SET status=$2, updated_at=now(),
             ends_at = CASE WHEN $2 = 'resolved' THEN COALESCE(ends_at, now()) ELSE ends_at END WHERE id=$1",
    )
    .bind(id)
    .bind(&b.status)
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    sqlx::query(
        "INSERT INTO network_issue_updates (issue_id, status, message, created_by) VALUES ($1,$2,$3,$4)",
    )
    .bind(id)
    .bind(&b.status)
    .bind(b.message.trim())
    .bind(by)
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;
    tx.commit().await.map_err(db_err)
}

pub async fn delete(pool: &PgPool, id: Uuid) -> AppResult<()> {
    let r = sqlx::query("DELETE FROM network_issues WHERE id=$1")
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
    fn body() -> IssueBody {
        IssueBody {
            title: "EU-1 down".into(),
            description: String::new(),
            component: "EU-1".into(),
            kind: "outage".into(),
            priority: "high".into(),
            status: "investigating".into(),
            starts_at: None,
            ends_at: None,
            server_id: None,
            product_id: None,
        }
    }
    #[test]
    fn validates() {
        assert!(validate(&body()).is_ok());
        assert!(validate(&IssueBody {
            title: "  ".into(),
            ..body()
        })
        .is_err());
        assert!(validate(&IssueBody {
            kind: "boom".into(),
            ..body()
        })
        .is_err());
        assert!(validate(&IssueBody {
            status: "done".into(),
            ..body()
        })
        .is_err());
        let now = OffsetDateTime::now_utc();
        assert!(validate(&IssueBody {
            starts_at: Some(now),
            ends_at: Some(now - time::Duration::hours(1)),
            ..body()
        })
        .is_err());
    }

    #[test]
    fn operational_matches_public_grouping() {
        let now = OffsetDateTime::from_unix_timestamp(1_780_876_800).unwrap(); // 2026-06-01
        let items = json!([
            {"status": "resolved", "starts_at": "2026-01-01T00:00:00Z"},
            {"status": "scheduled", "starts_at": "2026-07-01T00:00:00Z"},
            {"status": "scheduled", "starts_at": "2026-05-01T00:00:00Z"},
        ]);
        assert!(!public_operational(&items, now)); // in-progress scheduled (May) is active
        let calm = json!([
            {"status": "resolved", "starts_at": "2026-01-01T00:00:00Z"},
            {"status": "scheduled", "starts_at": "2026-07-01T00:00:00Z"},
        ]);
        assert!(public_operational(&calm, now));
        let items = json!([{"status": "investigating", "starts_at": "2026-01-01T00:00:00Z"}]);
        assert!(!public_operational(&items, now));
    }

    #[test]
    fn affects_by_server_or_product() {
        let srv = Uuid::new_v4();
        let prod = Uuid::new_v4();
        let other = Uuid::new_v4();
        let servers = HashSet::from([srv]);
        let products = HashSet::from([prod]);
        assert!(affects_customer(Some(srv), None, &servers, &products));
        assert!(affects_customer(None, Some(prod), &servers, &products));
        assert!(affects_customer(
            Some(other),
            Some(prod),
            &servers,
            &products
        ));
        assert!(!affects_customer(
            Some(other),
            Some(other),
            &servers,
            &products
        ));
        assert!(!affects_customer(None, None, &servers, &products));
    }
}
