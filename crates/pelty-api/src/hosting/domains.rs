//! Domain lifecycle driven by the job queue: register/transfer paid orders,
//! apply paid renewals, raise auto-renew invoices, expire lapsed domains and
//! send expiry reminders. Registrar calls go through `RegistrarModule`.
use crate::{mail, AppState};
use pelty_core::AppResult;
use pelty_database::domains::{self as db, Domain};
use pelty_database::{customers, jobs, users};
use pelty_provisioning::registrar::{Contact, RegistrarError};
use serde::Serialize;
use serde_json::json;
use time::OffsetDateTime;

pub const PROCESS_JOB: &str = "domains.process";
pub const DAILY_JOB: &str = "domains.daily";
/// Default days before expiry an auto-renew invoice is raised.
/// Overridden by Admin → Invoice generation settings.
pub const RENEW_LEAD_DAYS: i64 = crate::routes::invoice_gen::DEFAULT_DOMAIN_DAYS_BEFORE;
/// Domains synced with their registrar per daily run.
pub const SYNC_BATCH: i64 = 200;
/// Fallback when settings are unavailable (mirrors `domains.renewal_reminders` default).
pub const REMINDER_DAYS: &[i64] = &[30, 14, 7];

#[derive(Debug, Default, Serialize, PartialEq, Eq)]
pub struct ProcessStats {
    pub registered: u32,
    pub renewed: u32,
    pub failed: u32,
}

#[derive(Debug, Default, Serialize, PartialEq, Eq)]
pub struct DailyStats {
    pub expired: u64,
    pub renewal_invoices: u32,
    pub reminders: u32,
    pub synced: u32,
    pub sync_failed: u32,
    pub registrant_reminders: u32,
    pub registrant_overdue: u32,
    /// EPP messages polled (and acknowledged) from supporting registrars.
    pub epp_polled: u32,
    pub epp_acked: u32,
}

fn today() -> time::Date {
    OffsetDateTime::now_utc().date()
}

fn contact_of(d: &Domain) -> Contact {
    serde_json::from_value(d.contact.clone()).unwrap_or_default()
}

/// Run registrar operations for paid orders and renewals.
pub async fn process(s: &AppState) -> AppResult<ProcessStats> {
    let mut st = ProcessStats::default();
    let t = today();
    for (d, sealed) in db::paid_pending(&s.pool).await? {
        let Some(reg) = crate::addons::registrar(s, &d.registrar).await? else {
            db::mark_error(&s.pool, d.id, "unknown registrar", true).await?;
            st.failed += 1;
            continue;
        };
        let exp = db::add_years(t, d.years);
        let exp_s = exp.to_string();
        let r = if d.kind == "transfer" {
            let code = sealed
                .and_then(|b| s.secret_box.as_ref().and_then(|sb| sb.open(&b)))
                .and_then(|b| String::from_utf8(b).ok())
                .unwrap_or_default();
            reg.transfer_with_fields(&d.name, &code, &exp_s, &d.extra_fields)
                .await
        } else {
            #[derive(serde::Serialize, serde::Deserialize)]
            struct RegInput {
                nameservers: Vec<String>,
                extra_fields: serde_json::Value,
            }
            let i = crate::addon_functions::rewrite_input(
                s,
                "domain.register",
                serde_json::json!({ "domain_id": d.id, "name": d.name, "registrar": d.registrar, "years": d.years }),
                RegInput { nameservers: d.nameservers.clone(), extra_fields: d.extra_fields.clone() },
            )
            .await;
            let ns = if i.nameservers.len() <= 13
                && i.nameservers
                    .iter()
                    .all(|n| !n.trim().is_empty() && n.len() <= 253)
            {
                i.nameservers
            } else {
                d.nameservers.clone()
            };
            reg.register_with_fields(
                &d.name,
                d.years as u32,
                &exp_s,
                &contact_of(&d),
                &ns,
                &i.extra_fields,
            )
            .await
        };
        match r {
            Ok(()) => {
                db::mark_active(&s.pool, d.id, t, exp).await?;
                st.registered += 1;
                if let Some(fresh) = db::get(&s.pool, d.id).await? {
                    crate::registrant_verify::require(s, &fresh, t, false).await?;
                }
            }
            Err(e) => {
                let fatal = matches!(e, RegistrarError::Unavailable | RegistrarError::BadAuthCode);
                db::mark_error(&s.pool, d.id, &e.to_string(), fatal).await?;
                st.failed += 1;
            }
        }
    }
    for r in db::paid_renewals(&s.pool).await? {
        let Some(d) = db::get(&s.pool, r.domain_id).await? else {
            continue;
        };
        let Some(reg) = crate::addons::registrar(s, &d.registrar).await? else {
            continue;
        };
        let new_exp = db::add_years(r.for_expiry, r.years);
        match reg
            .renew(&d.name, r.years as u32, &new_exp.to_string())
            .await
        {
            Ok(()) => {
                db::apply_renewal(&s.pool, &r, new_exp).await?;
                st.renewed += 1;
            }
            Err(e) => {
                db::mark_error(&s.pool, d.id, &e.to_string(), false).await?;
                st.failed += 1;
            }
        }
    }
    Ok(st)
}

pub async fn recipient_pub(
    s: &AppState,
    d: &Domain,
) -> AppResult<Option<(String, String, String)>> {
    recipient(s, d).await
}

async fn recipient(s: &AppState, d: &Domain) -> AppResult<Option<(String, String, String)>> {
    let Some(c) = customers::get(&s.pool, d.customer_id).await? else {
        return Ok(None);
    };
    if let Some(uid) = c.owner_user_id {
        if let Some(u) = users::find(&s.pool, uid).await? {
            let name = if u.display_name.is_empty() {
                u.email.clone()
            } else {
                u.display_name.clone()
            };
            return Ok(Some((u.email.clone(), mail::user_locale(s, &u), name)));
        }
    }
    Ok(Some((
        c.email.clone(),
        s.cfg.default_locale.clone(),
        c.first_name.clone(),
    )))
}

/// Daily pass: expire, raise auto-renew invoices, send reminders.
pub async fn daily(s: &AppState, today: time::Date) -> AppResult<DailyStats> {
    let mut st = DailyStats {
        expired: db::expire_overdue(&s.pool, today).await?,
        ..Default::default()
    };
    (st.registrant_reminders, st.registrant_overdue) =
        crate::registrant_verify::daily(s, today).await?;
    let gen = crate::routes::invoice_gen::load(s).await.map_err(|e| e.0)?;
    if gen.generate_domains {
        let lead = gen.domain_days_before.clamp(0, 365);
        for d in db::due_auto_renew(&s.pool, today, lead).await? {
            let cur = customers::get(&s.pool, d.customer_id)
                .await?
                .map(|c| c.currency)
                .unwrap_or_default();
            let Some(t) = db::tld(&s.pool, &d.tld, &cur).await? else {
                continue;
            };
            if db::create_renewal(&s.pool, &d, &t, 1).await?.is_some() {
                st.renewal_invoices += 1;
            }
        }
    }
    let remind = db::renewal_reminder_settings(&s.pool).await?;
    if remind.enabled {
        let thresholds = remind.as_thresholds();
        let max = thresholds.iter().copied().max().unwrap_or(0);
        for d in db::expiring(&s.pool, today, max).await? {
            let Some(exp) = d.expires_on else { continue };
            let left = (exp - today).whole_days();
            let Some(th) = db::threshold(left, &thresholds) else {
                continue;
            };
            if !db::claim_reminder(&s.pool, &d, th).await? {
                continue;
            }
            if let Some((to, locale, name)) = recipient(s, &d).await? {
                let link = format!("{}/domains/{}", s.cfg.public_url, d.id);
                let (days, exps) = (left.to_string(), exp.to_string());
                mail::enqueue(
                    s,
                    "domain_expiry",
                    &locale,
                    &to,
                    mail::vars(&[
                        ("name", &name),
                        ("domain", &d.name),
                        ("expires_on", &exps),
                        ("days", &days),
                        ("link", &link),
                    ]),
                )
                .await?;
                st.reminders += 1;
            }
        }
    }
    // Registrar sync: pull expiry/status/nameservers for a batch per day.
    for d in db::sync_batch(&s.pool, SYNC_BATCH).await? {
        match crate::routes::domains::sync_one(s, &d).await {
            Ok(()) => st.synced += 1,
            Err(e) => {
                db::mark_error(&s.pool, d.id, &format!("sync: {}", e.0), false).await?;
                st.sync_failed += 1;
            }
        }
    }
    // WHMCS-style EPP poll: drain supporting registrar queues into the audit
    // table (ack each message so the next becomes available).
    for r in s.registrars.list() {
        let Ok(Some(_)) = crate::addons::registrar(s, r.id).await else {
            continue;
        };
        match crate::routes::domains::drain_epp_for_registrar(s, r.id, true, 50, None, None).await {
            Ok((stats, _)) => {
                st.epp_polled += stats.polled;
                st.epp_acked += stats.acked;
            }
            Err(e) if e.0.code() == "error.epp_poll_unsupported" => {}
            Err(_) => {}
        }
    }
    Ok(st)
}

/// Enqueue `domains.process` per 5 minutes, `usage.bill` hourly and `domains.daily`
/// once per company-time-zone day.
pub async fn schedule(s: &AppState, ok: &(dyn Fn(&str) -> bool + Sync)) -> AppResult<()> {
    let now = OffsetDateTime::now_utc();
    if ok(PROCESS_JOB) {
        jobs::enqueue(
            &s.pool,
            PROCESS_JOB,
            json!({}),
            None,
            Some(&format!("{PROCESS_JOB}:{}", now.unix_timestamp() / 300)),
            3,
        )
        .await?;
    }
    if ok(crate::routes::usage::BILL_JOB) {
        let hour = now.unix_timestamp() / 3600;
        jobs::enqueue(
            &s.pool,
            crate::routes::usage::BILL_JOB,
            json!({}),
            None,
            Some(&format!("usage.bill:{hour}")),
            3,
        )
        .await?;
    }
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
use pelty_provisioning::registrar::{Contact, RegistrarError, TransferStatus};
/// Days before expiry an auto-renew invoice is raised.
pub const RENEW_LEAD_DAYS: i64 = 14;
    pub transfers_pending: u32,
    pub transfers_completed: u32,
    pub transfers_failed: u32,
    pub transfers_pending: u32,
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferPoll {
    Pending,
    Completed,
    Failed,
fn normalize_transfer_status(raw: &str) -> &'static str {
    let s = raw.trim().to_ascii_lowercase();
    match s.as_str() {
        "completed" | "complete" | "done" | "active" | "approved" => "completed",
        "failed" | "fail" | "rejected" | "cancelled" | "canceled" | "denied" => "failed",
        _ => "pending",
async fn mail_transfer(s: &AppState, d: &Domain, template: &str, reason: Option<&str>) {
    let Ok(Some((to, locale, name))) = recipient(s, d).await else {
        return;
    let link = format!("{}/domains/{}", s.cfg.public_url, d.id);
    let exp = d.expires_on.map(|e| e.to_string()).unwrap_or_default();
    let why = reason.unwrap_or_default();
    let _ = mail::enqueue(
        s,
        template,
        &locale,
        &to,
        mail::vars(&[
            ("name", &name),
            ("domain", &d.name),
            ("expires_on", &exp),
            ("reason", &why),
            ("link", &link),
        ]),
    )
    .await;
/// Apply a registrar transfer poll to the local domain row.
pub async fn apply_transfer_status(
    ts: &TransferStatus,
    fallback_expires: time::Date,
) -> AppResult<TransferPoll> {
    let prev = d.transfer_status.as_deref().unwrap_or("pending");
    let status = normalize_transfer_status(&ts.status);
    let detail = ts
        .detail
        .as_deref()
        .map(str::trim)
        .filter(|x| !x.is_empty());
    match status {
        "completed" => {
            let exp = ts
                .expires_on
                .as_deref()
                .and_then(|x| {
                    time::Date::parse(x, &time::format_description::well_known::Iso8601::DATE).ok()
                })
                .unwrap_or(fallback_expires);
            let registered = d.registered_on.unwrap_or_else(today);
            db::set_transfer_status(&s.pool, d.id, "completed", detail, None).await?;
            db::mark_active(&s.pool, d.id, registered, exp).await?;
            if let Some(fresh) = db::get(&s.pool, d.id).await? {
                crate::registrant_verify::require(s, &fresh, today(), false).await?;
                if prev != "completed" {
                    mail_transfer(s, &fresh, "domain_transfer_completed", None).await;
                    s.emit(pelty_extensions::events::DomainEvent::new(
                        "domain.transfer_completed",
                        json!({ "domain_id": d.id, "name": d.name }),
                    ));
            Ok(TransferPoll::Completed)
        "failed" => {
            let msg = detail.unwrap_or("transfer failed");
            db::set_transfer_status(&s.pool, d.id, "failed", Some(msg), Some("failed")).await?;
            if prev != "failed" {
                    mail_transfer(s, &fresh, "domain_transfer_failed", Some(msg)).await;
                    s.emit(pelty_extensions::events::DomainEvent::new(
                        "domain.transfer_failed",
                        json!({ "domain_id": d.id, "name": d.name, "reason": msg }),
                    ));
            Ok(TransferPoll::Failed)
        _ => {
            db::set_transfer_status(&s.pool, d.id, "pending", detail, Some("transferring")).await?;
            Ok(TransferPoll::Pending)
/// Poll the registrar for an inbound transfer and update local state.
pub async fn poll_transfer(s: &AppState, d: &Domain) -> AppResult<TransferPoll> {
    let fallback = d
        .expires_on
        .unwrap_or_else(|| db::add_years(today(), d.years.max(1)));
    let Some(reg) = crate::addons::registrar(s, &d.registrar).await? else {
        return Ok(TransferPoll::Pending);
    match reg.get_transfer_status(&d.name).await {
        Ok(ts) => apply_transfer_status(s, d, &ts, fallback).await,
        // Synchronous registrars: a successful transfer() already means done.
        Err(RegistrarError::Unsupported) => {
            apply_transfer_status(
                d,
                &TransferStatus {
                    status: "completed".into(),
                    detail: None,
                    expires_on: Some(fallback.to_string()),
                },
                fallback,
        Err(e) => {
            db::set_transfer_status(
                &s.pool,
                d.id,
                "pending",
                Some(&e.to_string()),
                Some("transferring"),
            Ok(TransferPoll::Pending)
            Ok(()) if d.kind == "transfer" => {
                db::mark_transferring(&s.pool, d.id, exp).await?;
                let fresh = db::get(&s.pool, d.id).await?.unwrap_or_else(|| d.clone());
                mail_transfer(s, &fresh, "domain_transfer_initiated", None).await;
                s.emit(pelty_extensions::events::DomainEvent::new(
                    "domain.transfer_initiated",
                    json!({ "domain_id": fresh.id, "name": fresh.name }),
                ));
                match poll_transfer(s, &fresh).await? {
                    TransferPoll::Completed => st.registered += 1,
                    TransferPoll::Pending => st.transfers_pending += 1,
                    TransferPoll::Failed => st.failed += 1,
    for d in db::due_auto_renew(&s.pool, today, RENEW_LEAD_DAYS).await? {
        let cur = customers::get(&s.pool, d.customer_id)
            .await?
            .map(|c| c.currency)
            .unwrap_or_default();
        let Some(t) = db::tld(&s.pool, &d.tld, &cur).await? else {
        if db::create_renewal(&s.pool, &d, &t, 1).await?.is_some() {
            st.renewal_invoices += 1;
    // Poll in-flight inbound transfers.
    for d in db::transferring_batch(&s.pool, SYNC_BATCH).await? {
        match poll_transfer(s, &d).await {
            Ok(TransferPoll::Completed) => st.transfers_completed += 1,
            Ok(TransferPoll::Failed) => st.transfers_failed += 1,
            Ok(TransferPoll::Pending) => st.transfers_pending += 1,
                db::set_transfer_status(
                    &s.pool,
                    d.id,
                    "pending",
                    Some(&e.to_string()),
                    Some("transferring"),
                )
                .await?;
                st.transfers_pending += 1;
use pelty_core::{AppError, AppResult};
use serde::{Deserialize, Serialize};
/// Domains synced with their registrar per daily run (default).
/// Hours after which a live domain is eligible for another registrar sync.
pub const SYNC_STALE_HOURS: i64 = 20;
const SYNC_SETTINGS_KEY: &str = "domains.registrar_sync";
/// WHMCS-style domain registrar sync cadence (Admin → Domains).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RegistrarSyncSettings {
    pub enabled: bool,
    pub batch_size: i64,
    pub stale_hours: i64,
impl Default for RegistrarSyncSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            batch_size: SYNC_BATCH,
            stale_hours: SYNC_STALE_HOURS,
impl RegistrarSyncSettings {
    pub fn clamp(mut self) -> Self {
        self.batch_size = self.batch_size.clamp(1, 1000);
        self.stale_hours = self.stale_hours.clamp(1, 168);
        self
    pub fn validate(self) -> AppResult<Self> {
        if !(1..=1000).contains(&self.batch_size) || !(1..=168).contains(&self.stale_hours) {
            return Err(AppError::Validation("error.validation"));
        Ok(self.clamp())
pub async fn sync_settings(s: &AppState) -> AppResult<RegistrarSyncSettings> {
    let v = pelty_database::settings::get(&s.pool, SYNC_SETTINGS_KEY).await?;
    Ok(
        v.and_then(|v| serde_json::from_value::<RegistrarSyncSettings>(v).ok())
            .unwrap_or_default()
            .clamp(),
pub async fn set_sync_settings(s: &AppState, cfg: RegistrarSyncSettings) -> AppResult<()> {
    let cfg = cfg.validate()?;
    pelty_database::settings::set(&s.pool, SYNC_SETTINGS_KEY, json!(cfg)).await
    // Registrar sync: pull expiry/status/nameservers for a configurable batch.
    let sync = sync_settings(s).await?;
    if sync.enabled {
        for d in db::sync_batch(&s.pool, sync.batch_size, sync.stale_hours).await? {
            match crate::routes::domains::sync_one(s, &d).await {
                Ok(()) => st.synced += 1,
                Err(e) => {
                    db::mark_error(&s.pool, d.id, &format!("sync: {}", e.0), false).await?;
                    st.sync_failed += 1;
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sync_settings_defaults_and_clamp() {
        let d = RegistrarSyncSettings::default();
        assert!(d.enabled);
        assert_eq!(d.batch_size, SYNC_BATCH);
        assert_eq!(d.stale_hours, SYNC_STALE_HOURS);
        let c = RegistrarSyncSettings {
            enabled: false,
            batch_size: 5000,
            stale_hours: 0,
        .clamp();
        assert!(!c.enabled);
        assert_eq!(c.batch_size, 1000);
        assert_eq!(c.stale_hours, 1);
        assert!(RegistrarSyncSettings {
            enabled: true,
            batch_size: 0,
            stale_hours: 20,
        .validate()
        .is_err());
        assert!(RegistrarSyncSettings {
            enabled: true,
            batch_size: 50,
            stale_hours: 24,
        .validate()
        .is_ok());
