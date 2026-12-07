//! Customer emails driven by domain events (WHMCS "email on event"):
//! welcome, order confirmation, payment receipt, refund, service lifecycle
//! (provision / suspend / unsuspend / terminate / cancel) and ticket opened.
//! Each send respects the operator's disabled list.
use crate::AppState;
use pelty_extensions::events::DomainEvent;
use serde_json::Value;
use uuid::Uuid;

/// Primary customer template for an event name, if any.
pub fn template_for(event: &str) -> Option<&'static str> {
    Some(match event {
        "user.registered" => "client_signup",
        "order.created" => "order_confirmation",
        "invoice.created" => "invoice_created",
        "invoice.paid" => "invoice_payment_confirmation",
        "invoice.refunded" => "invoice_refund_confirmation",
        "service.provisioned" => "new_service_info",
        "service.suspended" => "service_suspended",
        "service.unsuspended" => "service_unsuspended",
        "service.terminated" => "service_terminated",
        "service.cancelled" => "cancellation_confirmation",
        "ticket.created" => "ticket_opened",
        "ticket.closed" => "ticket_feedback_request",
        _ => return None,
    })
}

/// Human-facing suspend reason for merge fields.
fn suspend_reason(s: &AppState, locale: &str, raw: &str) -> String {
    if raw == pelty_database::overdue::REASON {
        s.i18n.t(locale, "overdue.reason").to_string()
    } else {
        raw.to_string()
    }
}

fn id(p: &Value, k: &str) -> Option<Uuid> {
    p[k].as_str().and_then(|v| v.parse().ok())
}

pub async fn on_event(s: &AppState, e: &DomainEvent) {
    if let Some(tpl) = template_for(e.name) {
        if let Err(err) = send(s, tpl, &e.payload).await {
            tracing::warn!(event = e.name, error = %err, "event mail failed");
        }
    }
    // WHMCS also mails staff on new orders.
    if e.name == "order.created" {
        if let Err(err) = notify_admins_new_order(s, &e.payload).await {
            tracing::warn!(error = %err, "admin_new_order mail failed");
        }
    }
}

async fn send(s: &AppState, tpl: &str, p: &Value) -> pelty_core::AppResult<()> {
    let base = &s.cfg.public_url;
    let pool = &s.pool;
    use pelty_database::event_mail as q;
    let mut extra: Vec<(String, String)> = Vec::new();
    let customer: Option<Uuid> = match tpl {
        "client_signup" => {
            let Some(uid) = id(p, "user_id") else {
                return Ok(());
            };
            let r = q::user(pool, uid).await?;
            let Some((email, name, locale)) = r else {
                return Ok(());
            };
            let locale = locale
                .filter(|l| s.i18n.has(l))
                .unwrap_or_else(|| s.cfg.default_locale.clone());
            let name = name
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| email.clone());
            let v = crate::mail::vars(&[
                ("name", &name),
                ("email", &email),
                ("link", &format!("{base}/client")),
            ]);
            return crate::mail::enqueue(s, tpl, &locale, &email, v).await;
        }
        "order_confirmation" => {
            let Some(oid) = id(p, "order_id") else {
                return Ok(());
            };
            let r = q::order(pool, oid).await?;
            r.map(|(c, n, t, _)| {
                extra = vec![
                    ("order_number".into(), n.to_string()),
                    ("total".into(), money(&t)),
                    ("link".into(), format!("{base}/client/orders")),
                ];
                c
            })
        }
        "ticket_feedback_request" => {
            let Some(tid) = id(p, "ticket_id") else {
                return Ok(());
            };
            let r = q::ticket(pool, tid).await?;
            r.map(|(c, n, sub)| {
                extra = vec![
                    ("ticket_number".into(), n.to_string()),
                    ("subject".into(), sub),
                    ("link".into(), format!("{base}/client/tickets/{tid}")),
                ];
                c
            })
        }
        "invoice_created" | "invoice_payment_confirmation" | "invoice_refund_confirmation" => {
            let Some(iid) = id(p, "invoice_id") else {
                return Ok(());
            };
            let r = q::invoice(pool, iid).await?;
            match r {
                // Drafts are not sent to customers; the email goes when it is issued.
                Some((_, _, _, st, _)) if tpl == "invoice_created" && st != "unpaid" => None,
                Some((c, n, t, _, due)) => {
                    let total = match (tpl, p["amount"].as_str()) {
                        ("invoice_refund_confirmation", Some(a)) => a.to_string(),
                        _ => money(&t),
                    };
                    extra = vec![
                        (
                            "invoice_number".into(),
                            pelty_database::invoices::display_number(n, iid),
                        ),
                        ("total".into(), total),
                        ("due_date".into(), due.unwrap_or_default()),
                        ("link".into(), format!("{base}/client/invoices/{iid}")),
                    ];
                    Some(c)
                }
                None => None,
            }
        }
        "ticket_opened" => {
            let Some(tid) = id(p, "ticket_id") else {
                return Ok(());
            };
            let r = q::ticket(pool, tid).await?;
            r.map(|(c, n, sub)| {
                extra = vec![
                    ("ticket_number".into(), n.to_string()),
                    ("subject".into(), sub),
                    ("link".into(), format!("{base}/client/tickets/{tid}")),
                ];
                c
            })
        }
        _ => {
            let Some(sid) = id(p, "service_id") else {
                return Ok(());
            };
            let r = q::service(pool, sid).await?;
            let reason = p["reason"].as_str().unwrap_or("").to_string();
            r.map(|(c, name, remote, cancel)| {
                extra = vec![
                    ("service".into(), name),
                    ("username".into(), remote.unwrap_or_default()),
                    ("server".into(), String::new()),
                    ("cancel_date".into(), cancel.unwrap_or_default()),
                    ("reason".into(), reason),
                    ("link".into(), format!("{base}/client/services/{sid}")),
                ];
                c
            })
        }
    };
    let Some(c) = customer else { return Ok(()) };
    let Some((to, name, locale)) = pelty_database::overdue::recipient(pool, c).await? else {
        return Ok(());
    };
    let locale = crate::mail::resolve_locale(s, locale);
    let mut v: crate::mail::Vars = extra.into_iter().collect();
    v.insert("name".into(), name);
    if tpl == "service_suspended" {
        let raw = v.get("reason").cloned().unwrap_or_default();
        v.insert("reason".into(), suspend_reason(s, &locale, &raw));
    }
    crate::mail::enqueue(s, tpl, &locale, &to, v).await
}

async fn notify_admins_new_order(s: &AppState, p: &Value) -> pelty_core::AppResult<()> {
    let Some(oid) = id(p, "order_id") else {
        return Ok(());
    };
    let Some((_cid, number, total, customer)) =
        pelty_database::event_mail::order(&s.pool, oid).await?
    else {
        return Ok(());
    };
    let link = format!("{}/admin/orders/{}", s.cfg.public_url, oid);
    let total = money(&total);
    for (to, locale) in pelty_database::affiliates::staff_recipients(&s.pool, "orders.read").await?
    {
        let locale = locale
            .filter(|l| s.i18n.has(l))
            .unwrap_or_else(|| s.cfg.default_locale.clone());
        crate::mail::enqueue(
            s,
            "admin_new_order",
            &locale,
            &to,
            crate::mail::vars(&[
                ("order_number", &number.to_string()),
                ("customer", &customer),
                ("total", &total),
                ("link", &link),
            ]),
        )
        .await?;
    }
    Ok(())
}

/// "49.0000 EUR" -> "49.00 EUR".
fn money(t: &str) -> String {
    let (n, cur) = t.split_once(' ').unwrap_or((t, ""));
    let n = n
        .parse::<rust_decimal::Decimal>()
        .map(|d| d.round_dp(2).to_string())
        .unwrap_or_else(|_| n.to_string());
    format!("{n} {cur}").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mapping_and_money() {
        assert_eq!(
            template_for("invoice.paid"),
            Some("invoice_payment_confirmation")
        );
        assert_eq!(template_for("invoice.overdue"), None);
        assert_eq!(
            template_for("ticket.closed"),
            Some("ticket_feedback_request")
        );
        assert_eq!(money("49.5000 EUR"), "49.50 EUR");
        assert_eq!(template_for("service.suspended"), Some("service_suspended"));
        assert_eq!(
            template_for("service.unsuspended"),
            Some("service_unsuspended")
        );
        for e in [
            "user.registered",
            "order.created",
            "service.suspended",
            "service.unsuspended",
            "service.cancelled",
            "ticket.created",
            "ticket.closed",
        ] {
            assert!(pelty_notifications::template::def(template_for(e).unwrap()).is_some());
        }
    }
}
//! and ticket opened. Each send respects the operator's disabled list.
/// Template sent for an event name, if any.
    let Some(tpl) = template_for(e.name) else {
        return;
    if let Err(err) = send(s, tpl, &e.payload).await {
        tracing::warn!(event = e.name, error = %err, "event mail failed");
/// Queue the customer order confirmation (WHMCS "Order Confirmation"), including
/// a plain-text items summary. Used by `order.created` and admin resend.
pub async fn send_order_confirmation(s: &AppState, order_id: Uuid) -> pelty_core::AppResult<()> {
    send(
        s,
        "order_confirmation",
        &serde_json::json!({ "order_id": order_id }),
    )
    .await
/// Plain-text order lines for `{{items}}` (one product per line).
pub fn format_order_items(items: &[(String, String, String, String)]) -> String {
    // (product_name, cycle, amount+currency, setup_fee+currency or "")
    items
        .iter()
        .map(|(name, cycle, amount, setup)| {
            if setup.is_empty() {
                format!("- {name} ({cycle}): {amount}")
            } else {
                format!("- {name} ({cycle}): {amount} + {setup} setup")
        })
        .collect::<Vec<_>>()
        .join("\n")
async fn order_items_summary(s: &AppState, order_id: Uuid, currency: &str) -> String {
    let Ok(rows) = pelty_database::orders::items(&s.pool, order_id).await else {
        return String::new();
    let lines: Vec<(String, String, String, String)> = rows
        .into_iter()
        .map(|it| {
            let amount = money(&format!("{} {currency}", it.amount));
            let setup = if it.setup_fee > rust_decimal::Decimal::ZERO {
                money(&format!("{} {currency}", it.setup_fee))
            } else {
                String::new()
            (it.product_name, it.cycle, amount, setup)
        })
        .collect();
    format_order_items(&lines)
                Some((c, n, t)) => {
                    let currency = t.split_once(' ').map(|(_, c)| c).unwrap_or("");
                    let items = order_items_summary(s, oid, currency).await;
                        ("order_number".into(), n.to_string()),
                        ("items".into(), items),
                        ("total".into(), money(&t)),
                        ("link".into(), format!("{base}/client/orders")),
        let d = pelty_notifications::template::def("order_confirmation").unwrap();
        assert!(d.vars.contains(&"items"));
            pelty_notifications::template::category("order_confirmation"),
            "product"
    fn items_summary_lines() {
        let s = format_order_items(&[
            (
                "VPS S".into(),
                "monthly".into(),
                "10.00 EUR".into(),
                "5.00 EUR".into(),
            ),
            (
                "Backup".into(),
                "monthly".into(),
                "2.00 EUR".into(),
                "".into(),
            ),
        ]);
        assert!(s.contains("VPS S (monthly): 10.00 EUR + 5.00 EUR setup"));
        assert!(s.contains("- Backup (monthly): 2.00 EUR"));
        assert_eq!(s.lines().count(), 2);
        // Product welcome emails are resolved per product/group (see `maybe_welcome`).
    if maybe_welcome(s, e).await {
/// WHMCS product welcome email: once per service, when it first becomes active
/// (or after a successful module `create`). Returns true when the event was
/// handled here (caller must not fall through to a second template).
async fn maybe_welcome(s: &AppState, e: &DomainEvent) -> bool {
    let sid = match e.name {
        "service.activated" => id(&e.payload, "service_id"),
        "service.created" => id(&e.payload, "service_id"),
        "service.provisioned" if e.payload["action"].as_str() == Some("create") => {
            id(&e.payload, "service_id")
        _ => return false,
    let Some(sid) = sid else {
        return true;
    if let Err(err) = send_welcome(s, e.name, sid).await {
        tracing::warn!(event = e.name, error = %err, "welcome mail failed");
    true
async fn send_welcome(s: &AppState, event: &str, sid: Uuid) -> pelty_core::AppResult<()> {
    let Some((tpl, module)) = pelty_database::catalog::service_welcome(&s.pool, sid).await? else {
    // Module products wait for a successful `create` so credentials are in the mail.
    if event == "service.created" {
        if let Some(m) = module.as_deref() {
            if s.provisioning.get(m).is_some()
                && crate::addons::provisioning_enabled(s, m)
                    .await
                    .unwrap_or(false)
            {
    let Some(tpl) = tpl else {
    if pelty_notifications::template::def(&tpl).is_none() {
        tracing::warn!(%sid, template = %tpl, "unknown welcome email template");
    if !pelty_database::catalog::claim_welcome_sent(&s.pool, sid).await? {
    send(s, &tpl, &serde_json::json!({ "service_id": sid })).await
            r.map(|(c, n, t)| {
        assert_eq!(template_for("service.provisioned"), None);
        assert_eq!(template_for("service.activated"), None);
/// Absolute client checkout URL for an unpaid invoice (WHMCS viewinvoice/pay).
pub fn invoice_payment_url(public_url: &str, invoice_id: Uuid) -> String {
    format!(
        "{}/invoices/{}/pay",
        public_url.trim_end_matches('/'),
        invoice_id
        "quote.accepted" => "quote_accepted",
        "quote_accepted" => {
            let Some(qid) = id(p, "quote_id") else {
            let Some((c, number, _currency, inv)) = q::quote(pool, qid).await? else {
            let iid = id(p, "invoice_id").or(inv);
            let Some(iid) = iid else {
            let total = match q::invoice(pool, iid).await? {
                Some((_, _, t, _, _)) => money(&t),
                None => String::new(),
            extra = vec![
                ("quote_number".into(), number),
                ("total".into(), total),
                ("link".into(), invoice_payment_url(base, iid)),
            ];
            Some(c)
        assert_eq!(template_for("quote.accepted"), Some("quote_accepted"));
        let iid = Uuid::parse_str("00000000-0000-0000-0000-0000000000ab").unwrap();
            invoice_payment_url("https://billing.example/", iid),
            "https://billing.example/invoices/00000000-0000-0000-0000-0000000000ab/pay"
            "quote.accepted",
/// Queue the customer payment confirmation (WHMCS "Invoice Payment Confirmation").
/// Used by `invoice.paid` and admin resend.
pub async fn send_payment_confirmation(
    s: &AppState,
    invoice_id: Uuid,
) -> pelty_core::AppResult<()> {
        "invoice_payment_confirmation",
        &serde_json::json!({ "invoice_id": invoice_id }),
        "invoice_payment_confirmation" => {
            let r = q::invoice_receipt(pool, iid).await?;
                Some((c, n, total, paid, due, inv_date, paid_date, method, txn)) => {
                        ("invoice_date".into(), inv_date.unwrap_or_default()),
                        ("date_paid".into(), paid_date.unwrap_or_default()),
                        ("amount_paid".into(), money(&paid)),
                        ("payment_method".into(), method),
                        ("transaction_id".into(), txn),
                        ("total".into(), money(&total)),
                        ("amount_due".into(), money(&due)),
        "invoice_created" | "invoice_refund_confirmation" => {
    let locale = locale
        .filter(|l| s.i18n.has(l))
        .unwrap_or_else(|| s.cfg.default_locale.clone());
        let d = pelty_notifications::template::def("invoice_payment_confirmation").unwrap();
        for v in [
            "amount_paid",
            "payment_method",
            "transaction_id",
            "date_paid",
            "invoice_date",
            "amount_due",
            assert!(d.vars.contains(&v), "missing {v}");
            pelty_notifications::template::category("invoice_payment_confirmation"),
            "invoice"
///
/// `order.created` and `ticket.closed` are handled explicitly in [`on_event`]
/// (confirmation + staff notice, feedback with dedupe).
    match e.name {
        "order.created" => {
            if let Some(oid) = id(&e.payload, "order_id") {
                if let Err(err) = send_order_confirmation(s, oid).await {
                    tracing::warn!(event = e.name, error = %err, "event mail failed");
            if let Err(err) = notify_admins_new_order(s, &e.payload).await {
                tracing::warn!(error = %err, "admin_new_order mail failed");
        "ticket.closed" => {
            if let Err(err) = send_ticket_feedback_request(s, &e.payload).await {
                tracing::warn!(event = e.name, error = %err, "ticket feedback mail failed");
            if let Some(tpl) = template_for(e.name) {
                if let Err(err) = send(s, tpl, &e.payload).await {
                    tracing::warn!(event = e.name, error = %err, "event mail failed");
async fn send_ticket_feedback_request(s: &AppState, p: &Value) -> pelty_core::AppResult<()> {
    let Some(tid) = id(p, "ticket_id") else {
    if !pelty_database::event_mail::claim_feedback_request(&s.pool, tid).await? {
    send(s, "ticket_feedback_request", p).await
                Some((c, n, t, _)) => {
        assert_eq!(template_for("order.created"), None);
        assert_eq!(template_for("ticket.closed"), None);
        for tpl in ["order_confirmation", "admin_new_order", "ticket_feedback_request"] {
            assert!(pelty_notifications::template::def(tpl).is_some());
            pelty_notifications::template::category("admin_new_order"),
            "admin"
