//! Customer SMS for billing alerts (invoice due soon / service suspended).
//! Queues `sms.send` jobs; the worker renders a short locale template and
//! delivers through the admin-configured [`SmsSender`].
use crate::AppState;
use pelty_core::{AppError, AppResult};
use pelty_notifications::{render, truncate_body, SmsMessage, SmsSender};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::Arc;
use uuid::Uuid;

pub const JOB_KIND: &str = "sms.send";
pub const BODY_MAX: usize = 160;

/// Templates this transport currently covers (WHMCS SMS parity scaffold).
pub const TEMPLATES: &[&str] = &["invoice_due_soon", "service_suspended"];

pub type Vars = BTreeMap<String, String>;

pub fn vars(pairs: &[(&str, &str)]) -> Vars {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// Phone + display name + locale for an SMS, when the customer has a number.
pub async fn recipient(
    s: &AppState,
    customer_id: Uuid,
) -> AppResult<Option<(String, String, Option<String>)>> {
    Ok(pelty_database::overdue::sms_recipient(&s.pool, customer_id).await?)
}

/// Queue a templated SMS when the transport is enabled and a phone exists.
pub async fn enqueue(s: &AppState, name: &str, locale: &str, to: &str, v: Vars) -> AppResult<()> {
    if !TEMPLATES.contains(&name) {
        return Err(AppError::Validation("error.unknown_template"));
    }
    if !enabled(s).await? {
        return Ok(());
    }
    let to = to.trim();
    if to.is_empty() || to.len() > 40 {
        return Ok(());
    }
    pelty_database::jobs::enqueue(
        &s.pool,
        JOB_KIND,
        json!({ "template": name, "locale": locale, "to": to, "vars": v }),
        None,
        None,
        5,
    )
    .await?;
    Ok(())
}

/// True when admin SMS settings select a live provider.
pub async fn enabled(s: &AppState) -> AppResult<bool> {
    Ok(s.active_sms().name() != "log")
}

/// Convenience: look up the customer phone and enqueue when present.
pub async fn notify_customer(
    s: &AppState,
    customer_id: Uuid,
    template: &str,
    extra: &[(&str, &str)],
) -> AppResult<()> {
    let Some((to, name, locale)) = recipient(s, customer_id).await? else {
        return Ok(());
    };
    let locale = locale
        .filter(|l| s.i18n.has(l))
        .unwrap_or_else(|| s.cfg.default_locale.clone());
    let mut v = vars(extra);
    v.insert("name".into(), name);
    v.entry("company".into())
        .or_insert_with(|| s.i18n.t(&locale, "app.name").to_string());
    enqueue(s, template, &locale, &to, v).await
}

fn render_body(s: &AppState, name: &str, locale: &str, v: &Vars) -> String {
    let key = format!("sms.{name}");
    let tpl = s.i18n.t(locale, &key).to_string();
    truncate_body(&render(&tpl, v, false), BODY_MAX)
}

/// Worker side of `sms.send`.
pub async fn deliver(s: &AppState, payload: &Value) -> Result<Value, String> {
    let name = payload["template"].as_str().ok_or("missing template")?;
    let locale = payload["locale"].as_str().unwrap_or("en");
    let to = payload["to"].as_str().ok_or("missing recipient")?;
    let v: Vars = serde_json::from_value(payload["vars"].clone()).unwrap_or_default();
    let body = render_body(s, name, locale, &v);
    let msg = SmsMessage {
        to: to.to_string(),
        body,
    };
    let sender = s.active_sms();
    let provider = sender.name();
    let res = sender.send(&msg).await;
    let entry = pelty_database::sms_log::NewEntry {
        recipient: to,
        template: name,
        locale,
        body_text: &msg.body,
        status: if res.is_ok() { "sent" } else { "failed" },
        error: res.as_ref().err().map(String::as_str),
        provider,
    };
    if let Err(e) = pelty_database::sms_log::record(&s.pool, &entry).await {
        tracing::warn!(error = %e, "sms log insert failed");
    }
    if res.is_ok() {
        s.emit(pelty_extensions::events::DomainEvent::new(
            "sms.sent",
            json!({
                "template": name,
                "to": to,
                "provider": provider,
            }),
        ));
    } else {
        s.emit(pelty_extensions::events::DomainEvent::new(
            "sms.failed",
            json!({
                "template": name,
                "to": to,
                "provider": provider,
                "error": res.as_ref().err(),
            }),
        ));
    }
    res?;
    Ok(json!({ "template": name, "to": to, "provider": provider }))
}

/// Send immediately with an explicit sender (admin test).
pub async fn send_now(sender: Arc<dyn SmsSender>, to: &str, body: &str) -> Result<(), String> {
    sender
        .send(&SmsMessage {
            to: to.to_string(),
            body: truncate_body(body, BODY_MAX),
        })
        .await
}
