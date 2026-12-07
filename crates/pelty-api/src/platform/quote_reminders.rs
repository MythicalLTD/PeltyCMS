//! Daily reminders for quotes nearing `valid_until`.
use crate::AppState;
use pelty_core::AppResult;
use pelty_database::quotes::{self, ExpiringSoon};
use pelty_extensions::events::DomainEvent;
use serde_json::{json, Value};
use time::{Date, OffsetDateTime};

pub const JOB: &str = "billing.quote_expiry_reminders";

pub async fn schedule(s: &AppState) -> AppResult<Option<i64>> {
    let today = OffsetDateTime::now_utc().date();
    pelty_database::jobs::enqueue(
        &s.pool,
        JOB,
        json!({ "date": today.to_string() }),
        None,
        Some(&format!("quote-expiry:{today}")),
        5,
    )
    .await
}

/// Mail one "quote expires soon" reminder.
pub async fn mail(s: &AppState, m: &ExpiringSoon) -> AppResult<()> {
    let Some((to, name, locale)) =
        pelty_database::overdue::recipient(&s.pool, m.customer_id).await?
    else {
        return Ok(());
    };
    let locale = locale
        .filter(|l| s.i18n.has(l))
        .unwrap_or_else(|| s.cfg.default_locale.clone());
    let link = format!("{}/quotes/{}", s.cfg.public_url, m.quote_id);
    let (valid, days) = (m.valid_until.to_string(), m.days_left.to_string());
    let total = match quotes::get(&s.pool, m.quote_id, None).await? {
        Some(q) => format!("{} {}", q.total.normalize(), q.currency),
        None => String::new(),
    };
    let mut v = crate::mail::vars(&[
        ("quote_number", &m.number),
        ("subject", &m.subject),
        ("total", &total),
        ("valid_until", &valid),
        ("days_left", &days),
        ("link", &link),
    ]);
    v.insert("name".into(), name);
    crate::mail::enqueue(s, "quote_expiry_soon", &locale, &to, v).await
}

pub async fn run(s: &AppState, today: Date) -> AppResult<Value> {
    let list = quotes::run_expiry_reminders(&s.pool, today).await?;
    for m in &list {
        mail(s, m).await?;
        s.emit(DomainEvent::new(
            "quote.expiring_soon",
            json!({
                "quote_id": m.quote_id,
                "customer_id": m.customer_id,
                "days_left": m.days_left
            }),
        ));
    }
    Ok(json!({ "sent": list.len() }))
}
