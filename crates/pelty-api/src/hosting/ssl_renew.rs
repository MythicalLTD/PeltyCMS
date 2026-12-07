//! SSL product certificate auto-renew + upcoming-expiry notices
//! (WHMCS MarketConnect / SSL reseller parity).
//!
//! Daily pass:
//! 1. Mail clients whose certificate `valid_until` hits a reminder threshold.
//! 2. Call the module `renew` action for services still set to auto-renew
//!    within [`RENEW_LEAD_DAYS`] of expiry (once per certificate term).
use crate::{mail, AppState};
use pelty_core::AppResult;
use pelty_database::ssl_services::{self, ExpiringSsl};
use pelty_database::{jobs, overdue};
use pelty_extensions::events::DomainEvent;
use serde::Serialize;
use serde_json::json;
use time::OffsetDateTime;
use uuid::Uuid;

pub const DAILY_JOB: &str = "ssl.daily";
/// Days before certificate expiry to attempt vendor auto-renew.
pub const RENEW_LEAD_DAYS: i64 = 14;
pub const REMINDER_DAYS: &[i64] = &[30, 14, 7, 1];

#[derive(Debug, Default, Serialize, PartialEq, Eq)]
pub struct DailyStats {
    pub reminders: u32,
    pub renewed: u32,
    pub renew_failed: u32,
}

/// Daily pass: expiry reminders + vendor auto-renew for SSL products.
pub async fn daily(s: &AppState, today: time::Date) -> AppResult<DailyStats> {
    let cfg = pelty_database::ssl_renew_settings::get(&s.pool).await?;
    let mut st = DailyStats::default();
    let lead = cfg.renew_lead_days_i64();
    let max = if cfg.reminders_enabled {
        cfg.reminder_horizon_i64()
    } else {
        lead
    };
    let due = ssl_services::expiring(&s.pool, today, max).await?;
    for row in &due {
        let left = (row.valid_until - today).whole_days();
        if cfg.reminders_enabled {
            if let Some(th) = ssl_services::threshold(left, REMINDER_DAYS) {
                if ssl_services::claim_reminder(&s.pool, row.service_id, row.valid_until, th).await?
                {
                    if send_reminder(s, row, left).await? {
                        st.reminders += 1;
                    }
                }
            }
        }
        if cfg.auto_renew_enabled && left <= lead && row.auto_renew_ok {
            match try_renew(s, row).await {
                Ok(true) => st.renewed += 1,
                Ok(false) => {}
                Err(_) => st.renew_failed += 1,
            }
        }
    }
    Ok(st)
}

async fn send_reminder(s: &AppState, row: &ExpiringSsl, days_left: i64) -> AppResult<bool> {
    let Some((to, name, locale)) = overdue::recipient(&s.pool, row.customer_id).await? else {
        return Ok(false);
    };
    let locale = locale
        .filter(|l| s.i18n.has(l))
        .unwrap_or_else(|| s.cfg.default_locale.clone());
    let domain = if row.domain.is_empty() {
        row.product_name.clone()
    } else {
        row.domain.clone()
    };
    let link = format!("{}/services/{}", s.cfg.public_url, row.service_id);
    let (days, exps) = (days_left.to_string(), row.valid_until.to_string());
    mail::enqueue(
        s,
        "ssl_certificate_expiry",
        &locale,
        &to,
        mail::vars(&[
            ("name", &name),
            ("domain", &domain),
            ("service", &row.product_name),
            ("expires_on", &exps),
            ("days", &days),
            ("link", &link),
        ]),
    )
    .await?;
    s.emit(DomainEvent::new(
        "ssl.certificate_expiring",
        json!({
            "service_id": row.service_id,
            "customer_id": row.customer_id,
            "expires_on": exps,
            "days": days_left,
        }),
    ));
    Ok(true)
}

/// Claim + call module renew; returns Ok(true) when a renew was attempted and succeeded.
async fn try_renew(s: &AppState, row: &ExpiringSsl) -> AppResult<bool> {
    if !ssl_services::claim_renewal(&s.pool, row.service_id, row.valid_until).await? {
        return Ok(false);
    }
    match renew_one(s, row.service_id).await {
        Ok(()) => {
            let _ =
                ssl_services::finish_renewal(&s.pool, row.service_id, row.valid_until, true, "")
                    .await;
            s.emit(DomainEvent::new(
                "ssl.certificate_renewed",
                json!({
                    "service_id": row.service_id,
                    "customer_id": row.customer_id,
                    "for_expiry": row.valid_until.to_string(),
                }),
            ));
            Ok(true)
        }
        Err(e) => {
            let msg = e.to_string();
            let _ =
                ssl_services::finish_renewal(&s.pool, row.service_id, row.valid_until, false, &msg)
                    .await;
            tracing::warn!(
                error = %msg,
                service = %row.service_id,
                "ssl auto-renew failed"
            );
            Err(e)
        }
    }
}

/// Run the SSL module `renew` custom action and merge `module_data_patch`.
pub async fn renew_one(s: &AppState, sid: Uuid) -> AppResult<()> {
    let l = crate::provision::load(s, sid).await.map_err(|e| {
        pelty_core::AppError::Conflict(match e {
            crate::worker::JobError::Permanent(m) | crate::worker::JobError::Retry(m) => {
                tracing::info!(error = %m, %sid, "ssl renew load failed");
                "error.module_unavailable"
            }
        })
    })?;
    if l.module_id != "ssl_reseller" {
        return Err(pelty_core::AppError::Conflict(
            "error.invalid_module_action",
        ));
    }
    if !l.module.custom_actions().contains(&"renew") {
        return Err(pelty_core::AppError::Conflict(
            "error.invalid_module_action",
        ));
    }
    let started = std::time::Instant::now();
    let res = tokio::time::timeout(
        std::time::Duration::from_secs(25),
        pelty_provisioning::run_custom(l.module.as_ref(), "renew", &l.conn, &l.ctx, &json!({})),
    )
    .await
    .unwrap_or_else(|_| {
        Err(pelty_provisioning::ProvisionError::Transient(
            "timed out".into(),
        ))
    });
    let ms = i32::try_from(started.elapsed().as_millis()).unwrap_or(i32::MAX);
    let (ok, err) = match &res {
        Ok(_) => (true, String::new()),
        Err(e) => (false, e.to_string()),
    };
    let empty = json!({});
    pelty_database::module_ext::log(
        &s.pool,
        pelty_database::module_ext::LogEntry {
            service: Some(sid),
            server: Some(l.server_id),
            module: &l.module_id,
            action: "renew",
            actor: None,
            source: "ssl.daily",
            ok,
            error: &err,
            output: res.as_ref().unwrap_or(&empty),
            duration_ms: ms,
        },
    )
    .await?;
    let mut out = match res {
        Ok(v) => v,
        Err(e) => {
            let code = match e {
                pelty_provisioning::ProvisionError::Config(_) => "error.server_config",
                pelty_provisioning::ProvisionError::Rejected { .. } => {
                    "error.module_action_rejected"
                }
                pelty_provisioning::ProvisionError::Transient(_) => "error.server_unreachable",
            };
            return Err(pelty_core::AppError::Conflict(code));
        }
    };
    if let Some(patch) = out
        .as_object_mut()
        .and_then(|o| o.remove("module_data_patch"))
    {
        pelty_database::module_ext::patch_module_data(
            &s.pool,
            sid,
            &crate::provision::seal_secrets(s, &patch),
        )
        .await?;
    }
    Ok(())
}

/// After a renewal invoice is paid, renew each SSL reseller service once.
pub async fn after_payment(s: &AppState, invoice_id: Uuid) {
    let Ok(ids) = ssl_services::on_invoice(&s.pool, invoice_id).await else {
        return;
    };
    for sid in ids {
        match renew_one(s, sid).await {
            Ok(()) => {
                tracing::info!(%sid, %invoice_id, "ssl renew after payment");
                s.emit(DomainEvent::new(
                    "ssl.certificate_renewed",
                    json!({ "service_id": sid, "invoice_id": invoice_id, "trigger": "payment" }),
                ));
            }
            Err(e) => {
                tracing::warn!(error = %e, %sid, %invoice_id, "ssl renew after payment failed")
            }
        }
    }
}

/// Enqueue `ssl.daily` once per company-time-zone day.
pub async fn schedule(s: &AppState, ok: &(dyn Fn(&str) -> bool + Sync)) -> AppResult<()> {
    if ok(DAILY_JOB) {
        jobs::enqueue(
            &s.pool,
            DAILY_JOB,
            json!({}),
            None,
            Some(&format!(
                "{DAILY_JOB}:{}",
                crate::routes::automation::local_today()
            )),
            3,
        )
        .await?;
    }
    Ok(())
}

#[allow(dead_code)]
fn _now() -> OffsetDateTime {
    OffsetDateTime::now_utc()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lead_and_reminders_cover_two_weeks() {
        assert_eq!(RENEW_LEAD_DAYS, 14);
        assert!(REMINDER_DAYS.contains(&14));
        assert!(REMINDER_DAYS.contains(&1));
    }
}
