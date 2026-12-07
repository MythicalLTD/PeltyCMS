//! Daily admin alerts when tracked product stock falls at or below a threshold.
use crate::AppState;
use pelty_core::AppResult;
use pelty_database::catalog::{self, LowStockProduct};
use pelty_extensions::events::DomainEvent;
use serde_json::{json, Value};
use time::OffsetDateTime;

pub const JOB: &str = "catalog.stock_alerts";

pub async fn schedule(s: &AppState) -> AppResult<Option<i64>> {
    let today = OffsetDateTime::now_utc().date();
    pelty_database::jobs::enqueue(
        &s.pool,
        JOB,
        json!({ "date": today.to_string() }),
        None,
        Some(&format!("stock-alerts:{today}")),
        5,
    )
    .await
}

/// Mail one low-stock notice to every staff member with `catalog.manage`.
pub async fn mail(s: &AppState, m: &LowStockProduct) -> AppResult<()> {
    let link = format!("{}/admin/products", s.cfg.public_url);
    let qty = m.stock_qty.to_string();
    let threshold = m.threshold.to_string();
    let recipients =
        pelty_database::affiliates::staff_recipients(&s.pool, "catalog.manage").await?;
    for (to, locale) in recipients {
        let locale = locale
            .filter(|l| s.i18n.has(l))
            .unwrap_or_else(|| s.cfg.default_locale.clone());
        crate::mail::enqueue(
            s,
            "admin_low_stock",
            &locale,
            &to,
            crate::mail::vars(&[
                ("product", &m.name),
                ("slug", &m.slug),
                ("qty", &qty),
                ("threshold", &threshold),
                ("link", &link),
            ]),
        )
        .await?;
    }
    Ok(())
}

pub async fn run(s: &AppState) -> AppResult<Value> {
    let list = catalog::run_stock_alerts(&s.pool).await?;
    for m in &list {
        mail(s, m).await?;
        s.emit(DomainEvent::new(
            "product.low_stock",
            json!({
                "product_id": m.product_id,
                "qty": m.stock_qty,
                "threshold": m.threshold
            }),
        ));
    }
    Ok(json!({ "sent": list.len() }))
}
