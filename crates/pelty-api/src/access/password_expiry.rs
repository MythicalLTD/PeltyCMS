//! Daily `security.password_expiry` job: mail staff/clients whose password
//! is approaching (or at) the configured max age.
use crate::AppState;
use pelty_core::AppResult;
use pelty_database::password_expiry::{self, PasswordExpiryReminderSettings};
use pelty_extensions::events::DomainEvent;
use serde_json::{json, Value};
use time::Date;

pub const JOB_KIND: &str = "security.password_expiry";

pub async fn schedule(s: &AppState) -> AppResult<Option<i64>> {
    let today = crate::routes::automation::local_today();
    pelty_database::jobs::enqueue(
        &s.pool,
        JOB_KIND,
        json!({ "date": today.to_string() }),
        None,
        Some(&format!("password_expiry:{today}")),
        5,
    )
    .await
}

/// Run reminders for `today`. No-op when max age or the schedule is off.
pub async fn run(s: &AppState, today: Date) -> AppResult<Value> {
    let pol = pelty_auth::policy::load(&s.pool).await?;
    let Some(max_age) = pol.password_max_age_days.filter(|d| *d > 0) else {
        return Ok(json!({ "skipped": "no_max_age", "reminded": 0 }));
    };
    let cfg = password_expiry::settings(&s.pool).await?;
    if !cfg.enabled || (!cfg.include_staff && !cfg.include_clients) {
        return Ok(json!({ "skipped": "disabled", "reminded": 0 }));
    }
    let thresholds = cfg.as_thresholds();
    if thresholds.is_empty() {
        return Ok(json!({ "skipped": "no_thresholds", "reminded": 0 }));
    }
    let max_before = thresholds.iter().copied().max().unwrap_or(0);
    let candidates = password_expiry::candidates(
        &s.pool,
        today,
        max_age,
        max_before,
        cfg.include_staff,
        cfg.include_clients,
    )
    .await?;
    let mut reminded = 0usize;
    for c in &candidates {
        let Some(th) = password_expiry::threshold(c.days_left, &thresholds) else {
            continue;
        };
        if !password_expiry::claim(&s.pool, c.user_id, c.password_changed_at, th).await? {
            continue;
        }
        let locale = c
            .locale
            .as_deref()
            .filter(|l| s.i18n.has(l))
            .unwrap_or(&s.cfg.default_locale)
            .to_string();
        let link = format!("{}/sessions", s.cfg.public_url);
        let expires_on = (c.password_changed_at.date() + time::Duration::days(max_age)).to_string();
        let days = c.days_left.max(0).to_string();
        let kind = if c.is_staff { "staff" } else { "client" };
        crate::mail::enqueue(
            s,
            "password_expiry_reminder",
            &locale,
            &c.email,
            crate::mail::vars(&[
                ("name", &c.display_name),
                ("days", &days),
                ("expires_on", &expires_on),
                ("link", &link),
                ("account_kind", kind),
            ]),
        )
        .await?;
        s.emit(DomainEvent::new(
            "user.password_expiring",
            json!({
                "user_id": c.user_id,
                "days_left": c.days_left,
                "days_before": th,
                "staff": c.is_staff,
            }),
        ));
        reminded += 1;
    }
    Ok(json!({
        "reminded": reminded,
        "candidates": candidates.len(),
        "max_age_days": max_age,
        "thresholds": thresholds,
    }))
}

/// Admin GET/PUT payload helper (re-export settings type).
pub type Settings = PasswordExpiryReminderSettings;
