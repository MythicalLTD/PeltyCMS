//! Customer emails driven by domain events (WHMCS "email on event"):
//! welcome, order confirmation, payment receipt, refund, service lifecycle
//! and ticket opened. Each send respects the operator's disabled list.
use crate::AppState;
use pelty_extensions::events::DomainEvent;
use serde_json::Value;
use uuid::Uuid;

/// Primary customer template for an event name, if any.
///
/// `order.created` and `ticket.closed` are handled explicitly in [`on_event`]
/// (confirmation + staff notice, feedback with dedupe).
pub fn template_for(event: &str) -> Option<&'static str> {
    Some(match event {
        "user.registered" => "client_signup",
        "invoice.created" => "invoice_created",
        "invoice.paid" => "invoice_payment_confirmation",
        "invoice.refunded" => "invoice_refund_confirmation",
        "service.provisioned" => "new_service_info",
        "service.unsuspended" => "service_unsuspended",
        "service.terminated" => "service_terminated",
        "service.cancelled" => "cancellation_confirmation",
        "ticket.created" => "ticket_opened",
        _ => return None,
    })
}

fn id(p: &Value, k: &str) -> Option<Uuid> {
    p[k].as_str().and_then(|v| v.parse().ok())
}

pub async fn on_event(s: &AppState, e: &DomainEvent) {
    match e.name {
        "order.created" => {
            if let Some(oid) = id(&e.payload, "order_id") {
                if let Err(err) = send_order_confirmation(s, oid).await {
                    tracing::warn!(event = e.name, error = %err, "event mail failed");
                }
            }
            if let Err(err) = notify_admins_new_order(s, &e.payload).await {
                tracing::warn!(error = %err, "admin_new_order mail failed");
            }
        }
        "ticket.closed" => {
            if let Err(err) = send_ticket_feedback_request(s, &e.payload).await {
                tracing::warn!(event = e.name, error = %err, "ticket feedback mail failed");
            }
        }
        _ => {
            if let Some(tpl) = template_for(e.name) {
                if let Err(err) = send(s, tpl, &e.payload).await {
                    tracing::warn!(event = e.name, error = %err, "event mail failed");
                }
            }
        }
    }
}

/// Queue the customer order confirmation (WHMCS "Order Confirmation"), including
/// a plain-text items summary. Used by `order.created` and admin resend.
pub async fn send_order_confirmation(s: &AppState, order_id: Uuid) -> pelty_core::AppResult<()> {
    send(
        s,
        "order_confirmation",
        &serde_json::json!({ "order_id": order_id }),
    )
    .await
}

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
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

async fn order_items_summary(s: &AppState, order_id: Uuid, currency: &str) -> String {
    let Ok(rows) = pelty_database::orders::items(&s.pool, order_id).await else {
        return String::new();
    };
    let lines: Vec<(String, String, String, String)> = rows
        .into_iter()
        .map(|it| {
            let amount = money(&format!("{} {currency}", it.amount));
            let setup = if it.setup_fee > rust_decimal::Decimal::ZERO {
                money(&format!("{} {currency}", it.setup_fee))
            } else {
                String::new()
            };
            (it.product_name, it.cycle, amount, setup)
        })
        .collect();
    format_order_items(&lines)
}

async fn send_ticket_feedback_request(s: &AppState, p: &Value) -> pelty_core::AppResult<()> {
    let Some(tid) = id(p, "ticket_id") else {
        return Ok(());
    };
    if !pelty_database::event_mail::claim_feedback_request(&s.pool, tid).await? {
        return Ok(());
    }
    send(s, "ticket_feedback_request", p).await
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
            match r {
                Some((c, n, t, _)) => {
                    let currency = t.split_once(' ').map(|(_, c)| c).unwrap_or("");
                    let items = order_items_summary(s, oid, currency).await;
                    extra = vec![
                        ("order_number".into(), n.to_string()),
                        ("items".into(), items),
                        ("total".into(), money(&t)),
                        ("link".into(), format!("{base}/client/orders")),
                    ];
                    Some(c)
                }
                None => None,
            }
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
            r.map(|(c, name, remote, cancel)| {
                extra = vec![
                    ("service".into(), name),
                    ("username".into(), remote.unwrap_or_default()),
                    ("server".into(), String::new()),
                    ("cancel_date".into(), cancel.unwrap_or_default()),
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
    let locale = locale
        .filter(|l| s.i18n.has(l))
        .unwrap_or_else(|| s.cfg.default_locale.clone());
    let mut v: crate::mail::Vars = extra.into_iter().collect();
    v.insert("name".into(), name);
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
        assert_eq!(template_for("order.created"), None);
        assert_eq!(template_for("ticket.closed"), None);
        assert_eq!(money("49.5000 EUR"), "49.50 EUR");
        for e in [
            "user.registered",
            "service.cancelled",
            "ticket.created",
        ] {
            assert!(pelty_notifications::template::def(template_for(e).unwrap()).is_some());
        }
        for tpl in ["order_confirmation", "admin_new_order", "ticket_feedback_request"] {
            assert!(pelty_notifications::template::def(tpl).is_some());
        }
        let d = pelty_notifications::template::def("order_confirmation").unwrap();
        assert!(d.vars.contains(&"items"));
        assert_eq!(
            pelty_notifications::template::category("order_confirmation"),
            "product"
        );
        assert_eq!(
            pelty_notifications::template::category("admin_new_order"),
            "admin"
        );
    }

    #[test]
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
    }
}