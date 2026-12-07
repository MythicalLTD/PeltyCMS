//! Configurable cancellation reasons (WHMCS client cancel form parity).
use crate::db_err;
use pelty_core::{AppError, AppResult};
use serde::Serialize;
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Reason {
    pub id: Uuid,
    pub label: String,
    pub requires_note: bool,
    pub sort_order: i32,
    pub enabled: bool,
}

fn label_ok(label: &str) -> bool {
    let t = label.trim();
    !t.is_empty() && t.chars().count() <= 200
}

pub async fn list_enabled(pool: &PgPool) -> AppResult<Vec<Reason>> {
    sqlx::query_as(
        "SELECT id, label, requires_note, sort_order, enabled FROM cancellation_reasons
         WHERE enabled ORDER BY sort_order, created_at, id",
    )
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

pub async fn list_all(pool: &PgPool) -> AppResult<Vec<Reason>> {
    sqlx::query_as(
        "SELECT id, label, requires_note, sort_order, enabled FROM cancellation_reasons
         ORDER BY sort_order, created_at, id",
    )
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

pub async fn create(pool: &PgPool, label: &str, requires_note: bool) -> AppResult<Uuid> {
    if !label_ok(label) {
        return Err(AppError::Validation("error.validation"));
    }
    let id = Uuid::new_v4();
    let ord: i32 =
        sqlx::query_scalar("SELECT COALESCE(max(sort_order), 0) + 10 FROM cancellation_reasons")
            .fetch_one(pool)
            .await
            .map_err(db_err)?;
    sqlx::query(
        "INSERT INTO cancellation_reasons (id, label, requires_note, sort_order) VALUES ($1, $2, $3, $4)",
    )
    .bind(id)
    .bind(label.trim())
    .bind(requires_note)
    .bind(ord)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(id)
}

pub async fn delete(pool: &PgPool, id: Uuid) -> AppResult<()> {
    let r = sqlx::query("DELETE FROM cancellation_reasons WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await
        .map_err(db_err)?;
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    Ok(())
}

pub async fn patch(
    pool: &PgPool,
    id: Uuid,
    label: Option<&str>,
    requires_note: Option<bool>,
    enabled: Option<bool>,
    sort_order: Option<i32>,
) -> AppResult<()> {
    if let Some(l) = label {
        if !label_ok(l) {
            return Err(AppError::Validation("error.validation"));
        }
    }
    let r = sqlx::query(
        "UPDATE cancellation_reasons SET
            label = COALESCE($2, label),
            requires_note = COALESCE($3, requires_note),
            enabled = COALESCE($4, enabled),
            sort_order = COALESCE($5, sort_order)
         WHERE id = $1",
    )
    .bind(id)
    .bind(label.map(str::trim))
    .bind(requires_note)
    .bind(enabled)
    .bind(sort_order)
    .execute(pool)
    .await
    .map_err(db_err)?;
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    Ok(())
}

/// Swap `sort_order` with the neighbor above (`delta = -1`) or below (`delta = 1`).
pub async fn move_by(pool: &PgPool, id: Uuid, delta: i32) -> AppResult<()> {
    if delta != -1 && delta != 1 {
        return Err(AppError::Validation("error.validation"));
    }
    let items = list_all(pool).await?;
    let Some(i) = items.iter().position(|r| r.id == id) else {
        return Err(AppError::NotFound);
    };
    let j = i as isize + delta as isize;
    if j < 0 || j as usize >= items.len() {
        return Ok(());
    }
    let a = &items[i];
    let b = &items[j as usize];
    let mut tx = pool.begin().await.map_err(db_err)?;
    sqlx::query("UPDATE cancellation_reasons SET sort_order = $2 WHERE id = $1")
        .bind(a.id)
        .bind(b.sort_order)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    sqlx::query("UPDATE cancellation_reasons SET sort_order = $2 WHERE id = $1")
        .bind(b.id)
        .bind(a.sort_order)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;
    Ok(())
}

pub struct ResolvedReason {
    pub reason_id: Option<Uuid>,
    pub reason: String,
}

/// Client submission: pick a predefined reason and/or free text per catalog rules.
pub async fn resolve_submission(
    pool: &PgPool,
    reason_id: Option<Uuid>,
    reason: &str,
) -> AppResult<ResolvedReason> {
    let note = reason.trim();
    let enabled = list_enabled(pool).await?;
    if enabled.is_empty() {
        if note.is_empty() {
            return Err(AppError::Validation("error.cancel_reason_required"));
        }
        if note.chars().count() > 2000 {
            return Err(AppError::Validation("error.field_too_long"));
        }
        return Ok(ResolvedReason {
            reason_id: None,
            reason: note.to_string(),
        });
    }
    let id = reason_id.ok_or(AppError::Validation("error.cancel_reason_required"))?;
    let picked = enabled
        .iter()
        .find(|r| r.id == id)
        .ok_or(AppError::Validation("error.validation"))?;
    if picked.requires_note && note.is_empty() {
        return Err(AppError::Validation("error.cancel_reason_note_required"));
    }
    if note.chars().count() > 2000 {
        return Err(AppError::Validation("error.field_too_long"));
    }
    // Snapshot the catalog label when there is no free-text note so deleting the
    // reason later (ON DELETE SET NULL) still leaves a readable reason on the request.
    Ok(ResolvedReason {
        reason_id: Some(id),
        reason: if note.is_empty() {
            picked.label.clone()
        } else {
            note.to_string()
        },
    })
}

#[cfg(test)]
mod tests {
    use super::label_ok;

    #[test]
    fn labels_bounded() {
        assert!(label_ok("x"));
        assert!(!label_ok(" "));
        assert!(!label_ok(&"a".repeat(201)));
    }
}
