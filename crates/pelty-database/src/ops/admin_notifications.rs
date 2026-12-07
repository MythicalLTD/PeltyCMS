//! Admin notification center / activity feed: unread badges for pending
//! orders, tickets awaiting staff, and cancellation requests, plus
//! per-staff mark-read state (WHMCS notification centre parity).
use crate::db_err;
use pelty_core::{AppError, AppResult};
use serde::Serialize;
use sqlx::{FromRow, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

pub const KINDS: &[&str] = &["order", "ticket", "cancellation"];

#[derive(Debug, Clone, Serialize, FromRow, utoipa::ToSchema)]
pub struct FeedItem {
    pub kind: String,
    pub entity_id: Uuid,
    pub title: String,
    pub summary: String,
    pub href: String,
    pub unread: bool,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, FromRow, utoipa::ToSchema)]
pub struct Badges {
    pub orders: i64,
    pub tickets: i64,
    pub cancellations: i64,
    pub total: i64,
}

/// Whether `kind` is one of the supported feed kinds.
pub fn valid_kind(kind: &str) -> bool {
    KINDS.contains(&kind)
}

/// Unread counts per kind (and total) for the signed-in staff member.
pub async fn badges(pool: &PgPool, user: Uuid) -> AppResult<Badges> {
    let (orders, tickets, cancellations): (i64, i64, i64) = sqlx::query_as(
        "SELECT
            (SELECT count(*)::bigint FROM orders o
              WHERE o.status = 'pending'
                AND NOT EXISTS (
                    SELECT 1 FROM admin_notification_reads r
                     WHERE r.user_id = $1 AND r.kind = 'order' AND r.entity_id = o.id)),
            (SELECT count(*)::bigint FROM tickets t
              JOIN ticket_statuses st ON st.slug = t.status
              WHERE st.awaiting_staff
                AND NOT EXISTS (
                    SELECT 1 FROM admin_notification_reads r
                     WHERE r.user_id = $1 AND r.kind = 'ticket' AND r.entity_id = t.id)),
            (SELECT count(*)::bigint FROM cancellation_requests c
              WHERE c.status = 'pending'
                AND NOT EXISTS (
                    SELECT 1 FROM admin_notification_reads r
                     WHERE r.user_id = $1 AND r.kind = 'cancellation' AND r.entity_id = c.id))",
    )
    .bind(user)
    .fetch_one(pool)
    .await
    .map_err(db_err)?;
    Ok(Badges {
        orders,
        tickets,
        cancellations,
        total: orders + tickets + cancellations,
    })
}

/// Recent open items across kinds, newest first, with unread flags.
pub async fn feed(pool: &PgPool, user: Uuid, limit: i64) -> AppResult<Vec<FeedItem>> {
    let limit = limit.clamp(1, 100);
    sqlx::query_as(
        "SELECT * FROM (
            SELECT 'order'::text AS kind, o.id AS entity_id,
                   ('Order #' || o.number::text) AS title,
                   COALESCE(cu.email::text, '') AS summary,
                   ('/admin/orders/' || o.id::text) AS href,
                   (r.entity_id IS NULL) AS unread,
                   o.created_at
              FROM orders o
              JOIN customers cu ON cu.id = o.customer_id
              LEFT JOIN admin_notification_reads r
                ON r.user_id = $1 AND r.kind = 'order' AND r.entity_id = o.id
             WHERE o.status = 'pending'
            UNION ALL
            SELECT 'ticket', t.id,
                   ('#' || t.number::text || ' ' || t.subject),
                   COALESCE(cu.email::text, ''),
                   ('/admin/tickets/' || t.id::text),
                   (r.entity_id IS NULL),
                   t.created_at
              FROM tickets t
              JOIN ticket_statuses st ON st.slug = t.status
              JOIN customers cu ON cu.id = t.customer_id
              LEFT JOIN admin_notification_reads r
                ON r.user_id = $1 AND r.kind = 'ticket' AND r.entity_id = t.id
             WHERE st.awaiting_staff
            UNION ALL
            SELECT 'cancellation', c.id,
                   COALESCE(p.name, 'Cancellation'),
                   COALESCE(cu.email::text, ''),
                   '/admin/cancellations',
                   (r.entity_id IS NULL),
                   c.created_at
              FROM cancellation_requests c
              JOIN services s ON s.id = c.service_id
              JOIN products p ON p.id = s.product_id
              JOIN customers cu ON cu.id = c.customer_id
              LEFT JOIN admin_notification_reads r
                ON r.user_id = $1 AND r.kind = 'cancellation' AND r.entity_id = c.id
             WHERE c.status = 'pending'
         ) feed
         ORDER BY created_at DESC, entity_id
         LIMIT $2",
    )
    .bind(user)
    .bind(limit)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

/// Mark one feed item as read for this staff member.
pub async fn mark_read(pool: &PgPool, user: Uuid, kind: &str, entity: Uuid) -> AppResult<()> {
    if !valid_kind(kind) {
        return Err(AppError::Validation("error.validation"));
    }
    sqlx::query(
        "INSERT INTO admin_notification_reads (user_id, kind, entity_id)
         VALUES ($1, $2, $3)
         ON CONFLICT (user_id, kind, entity_id) DO UPDATE SET read_at = now()",
    )
    .bind(user)
    .bind(kind)
    .bind(entity)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(())
}

/// Mark every currently open item (optionally filtered by kind) as read.
pub async fn mark_all_read(pool: &PgPool, user: Uuid, kind: Option<&str>) -> AppResult<i64> {
    if let Some(k) = kind {
        if !valid_kind(k) {
            return Err(AppError::Validation("error.validation"));
        }
    }
    let n = sqlx::query(
        "WITH open_items AS (
            SELECT 'order'::text AS kind, id AS entity_id FROM orders WHERE status = 'pending'
            UNION ALL
            SELECT 'ticket', t.id FROM tickets t
              JOIN ticket_statuses st ON st.slug = t.status WHERE st.awaiting_staff
            UNION ALL
            SELECT 'cancellation', id FROM cancellation_requests WHERE status = 'pending'
         )
         INSERT INTO admin_notification_reads (user_id, kind, entity_id)
         SELECT $1, kind, entity_id FROM open_items
          WHERE ($2::text IS NULL OR kind = $2)
         ON CONFLICT (user_id, kind, entity_id) DO UPDATE SET read_at = now()",
    )
    .bind(user)
    .bind(kind)
    .execute(pool)
    .await
    .map_err(db_err)?
    .rows_affected();
    Ok(n as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds() {
        assert!(valid_kind("order"));
        assert!(valid_kind("ticket"));
        assert!(valid_kind("cancellation"));
        assert!(!valid_kind("invoice"));
        assert!(!valid_kind(""));
    }
}
/// Optional kind + unread filters for the activity feed.
#[derive(Debug, Clone, Default)]
pub struct FeedFilter {
    pub kind: Option<String>,
    pub unread_only: bool,
///
/// `filter.kind` restricts to one kind; `filter.unread_only` drops already-read rows.
pub async fn feed(
    pool: &PgPool,
    user: Uuid,
    limit: i64,
    filter: FeedFilter,
) -> AppResult<Vec<FeedItem>> {
    if let Some(ref k) = filter.kind {
    // Customer label: name → organization → email (same expression in each arm).
                   COALESCE(NULLIF(trim(cu.first_name || ' ' || cu.last_name), ''), NULLIF(cu.organization, ''), cu.email::text, '') AS summary,
                   COALESCE(NULLIF(trim(cu.first_name || ' ' || cu.last_name), ''), NULLIF(cu.organization, ''), cu.email::text, ''),
                   COALESCE(NULLIF(trim(cu.first_name || ' ' || cu.last_name), ''), NULLIF(cu.organization, ''), cu.email::text, ''),
         WHERE ($2::text IS NULL OR kind = $2)
           AND (NOT $3::bool OR unread)
         LIMIT $4",
    .bind(filter.kind.as_deref())
    .bind(filter.unread_only)
                   '/admin/cancellations?status=pending',
