//! Staff sticky notes for the admin home (WHMCS-style personal or shared notes).
use crate::db_err;
use pelty_core::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

pub const COLORS: [&str; 5] = ["yellow", "blue", "green", "pink", "purple"];
const MAX_BODY: usize = 2000;
const MAX_PER_AUTHOR: i64 = 50;

fn v() -> AppError {
    AppError::Validation("error.validation")
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct StickyNote {
    pub id: Uuid,
    pub author_id: Option<Uuid>,
    pub author_name: Option<String>,
    pub body: String,
    pub color: String,
    pub shared: bool,
    pub sort_order: i32,
    pub mine: bool,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct StickyNoteInput {
    pub body: String,
    #[serde(default = "yellow")]
    pub color: String,
    #[serde(default)]
    pub shared: bool,
    #[serde(default)]
    pub sort_order: i32,
}

fn yellow() -> String {
    "yellow".into()
}

pub fn color_ok(color: &str) -> bool {
    COLORS.contains(&color)
}

fn check(input: &StickyNoteInput) -> AppResult<()> {
    let body = input.body.trim();
    if body.is_empty() || body.chars().count() > MAX_BODY || !color_ok(&input.color) {
        return Err(v());
    }
    if !(0..=10_000).contains(&input.sort_order) {
        return Err(v());
    }
    Ok(())
}

/// Notes the viewer authored, plus every shared note from other staff.
pub async fn list(pool: &PgPool, viewer: Uuid) -> AppResult<Vec<StickyNote>> {
    sqlx::query_as(
        "SELECT n.id, n.author_id, NULLIF(u.display_name, '') AS author_name, n.body, n.color,
                n.shared, n.sort_order, (n.author_id = $1) AS mine, n.created_at, n.updated_at
         FROM admin_sticky_notes n
         LEFT JOIN users u ON u.id = n.author_id
         WHERE n.author_id = $1 OR n.shared
         ORDER BY n.shared DESC, n.sort_order, n.updated_at DESC, n.id
         LIMIT 200",
    )
    .bind(viewer)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

pub async fn create(pool: &PgPool, author: Uuid, input: &StickyNoteInput) -> AppResult<Uuid> {
    check(input)?;
    let count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM admin_sticky_notes WHERE author_id = $1")
            .bind(author)
            .fetch_one(pool)
            .await
            .map_err(db_err)?;
    if count >= MAX_PER_AUTHOR {
        return Err(v());
    }
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO admin_sticky_notes (id, author_id, body, color, shared, sort_order)
         VALUES ($1,$2,$3,$4,$5,$6)",
    )
    .bind(id)
    .bind(author)
    .bind(input.body.trim())
    .bind(&input.color)
    .bind(input.shared)
    .bind(input.sort_order)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(id)
}

/// Authors update their own notes; `any` (settings.manage) may update shared notes.
pub async fn update(
    pool: &PgPool,
    id: Uuid,
    user: Uuid,
    any: bool,
    input: &StickyNoteInput,
) -> AppResult<()> {
    check(input)?;
    let r = sqlx::query(
        "UPDATE admin_sticky_notes
         SET body=$3, color=$4, shared=$5, sort_order=$6, updated_at=now()
         WHERE id=$1 AND (author_id=$2 OR ($7 AND shared))",
    )
    .bind(id)
    .bind(user)
    .bind(input.body.trim())
    .bind(&input.color)
    .bind(input.shared)
    .bind(input.sort_order)
    .bind(any)
    .execute(pool)
    .await
    .map_err(db_err)?;
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    Ok(())
}

/// Authors delete their own; `any` may delete shared notes from others.
pub async fn delete(pool: &PgPool, id: Uuid, user: Uuid, any: bool) -> AppResult<()> {
    let r = sqlx::query(
        "DELETE FROM admin_sticky_notes WHERE id=$1 AND (author_id=$2 OR ($3 AND shared))",
    )
    .bind(id)
    .bind(user)
    .bind(any)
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

    #[test]
    fn colors_and_body_rules() {
        assert!(color_ok("yellow"));
        assert!(!color_ok("orange"));
        let ok = StickyNoteInput {
            body: "hello".into(),
            color: "blue".into(),
            shared: true,
            sort_order: 1,
        };
        assert!(check(&ok).is_ok());
        assert!(check(&StickyNoteInput {
            body: "   ".into(),
            color: "yellow".into(),
            shared: false,
            sort_order: 0,
        })
        .is_err());
        assert!(check(&StickyNoteInput {
            body: "x".repeat(MAX_BODY + 1),
            color: "yellow".into(),
            shared: false,
            sort_order: 0,
        })
        .is_err());
        assert!(check(&StickyNoteInput {
            body: "x".into(),
            color: "red".into(),
            shared: false,
            sort_order: 0,
        })
        .is_err());
        assert!(check(&StickyNoteInput {
            body: "x".into(),
            color: "yellow".into(),
            shared: false,
            sort_order: -1,
        })
        .is_err());
    }
}
