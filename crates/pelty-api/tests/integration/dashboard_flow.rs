//! Regression: unpaid invoices without a due date are not overdue and must not break the dashboard.
use crate::common::*;
use axum::http::StatusCode;
use rust_decimal::Decimal;
use serde_json::Value;
use std::collections::BTreeMap;
use std::str::FromStr;
use time::OffsetDateTime;
use uuid::Uuid;

fn totals(body: &Value, section: &str, currency: &str) -> (Decimal, i64) {
    body[section]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["currency"] == currency)
        .map(|row| {
            (
                Decimal::from_str(row["amount"].as_str().unwrap()).unwrap(),
                row["count"].as_i64().unwrap(),
            )
        })
        .unwrap_or((Decimal::ZERO, 0))
}

#[tokio::test]
async fn admin_dashboard_handles_undated_unpaid_invoices() {
    let (app, state) = app().await;
    let admin = sess(&app, &state, "admin").await;
    let client = sess(&app, &state, "customer").await;
    let profile = call(&app, "GET", "/api/v1/client/profile", None, &client.h()).await;
    assert_eq!(profile.status, StatusCode::OK, "{}", profile.body);
    let customer: Uuid = profile.body["id"].as_str().unwrap().parse().unwrap();
    let path = "/api/v1/admin/dashboard";
    let baseline = call(&app, "GET", path, None, &admin.h()).await;
    assert_eq!(baseline.status, StatusCode::OK, "{}", baseline.body);
    let mut expected = BTreeMap::new();
    for currency in ["EUR", "USD"] {
        expected.insert(
            currency,
            (
                totals(&baseline.body, "unpaid", currency),
                totals(&baseline.body, "overdue", currency),
            ),
        );
    }
    let now = OffsetDateTime::now_utc();
    for (currency, total, paid, due_at, overdue) in [
        ("EUR", 10, 2, None, false),
        ("EUR", 30, 4, Some(now + time::Duration::days(7)), false),
        ("EUR", 20, 3, Some(now - time::Duration::days(7)), true),
        ("USD", 7, 1, None, false),
    ] {
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO invoices(id,customer_id,number,currency,status,total,amount_paid,due_at,finalized_at) VALUES($1,$2,$3,$4,'unpaid',$5,$6,$7,now())")
            .bind(id).bind(customer).bind(format!("dashboard-{id}")).bind(currency)
            .bind(Decimal::from(total)).bind(Decimal::from(paid)).bind(due_at)
            .execute(&state.pool).await.unwrap();
        let (unpaid, past_due) = expected.get_mut(currency).unwrap();
        unpaid.0 += Decimal::from(total - paid);
        unpaid.1 += 1;
        if overdue {
            past_due.0 += Decimal::from(total - paid);
            past_due.1 += 1;
        }
        let response = call(&app, "GET", path, None, &admin.h()).await;
        assert_eq!(
            response.status,
            StatusCode::OK,
            "currency={currency}, due_at={due_at:?}: {}",
            response.body
        );
        for (currency, (unpaid, past_due)) in &expected {
            assert_eq!(
                totals(&response.body, "unpaid", currency),
                *unpaid,
                "unpaid {currency}"
            );
            assert_eq!(
                totals(&response.body, "overdue", currency),
                *past_due,
                "overdue {currency}"
            );
            assert!(
                response.body["overdue"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|row| row["currency"] == *currency)
                    .count()
                    <= 1
            );
        }
    }
}

#[tokio::test]
async fn client_dashboard_counts_open_tickets_and_domains_expiring() {
    let (app, state) = app().await;
    let client = sess(&app, &state, "customer").await;
    let profile = call(&app, "GET", "/api/v1/client/profile", None, &client.h()).await;
    assert_eq!(profile.status, StatusCode::OK, "{}", profile.body);
    let customer: Uuid = profile.body["id"].as_str().unwrap().parse().unwrap();

    let empty = call(&app, "GET", "/api/v1/client/dashboard", None, &client.h()).await;
    assert_eq!(empty.status, StatusCode::OK, "{}", empty.body);
    assert_eq!(empty.body["open_tickets"], 0);
    assert_eq!(empty.body["domains_expiring"], 0);

    sqlx::query(
        "INSERT INTO tickets (id, customer_id, department_id, subject, status, priority)
         VALUES ($1, $2, (SELECT id FROM ticket_departments ORDER BY id LIMIT 1), 'Help', 'open', 'medium')",
    )
    .bind(Uuid::new_v4())
    .bind(customer)
    .execute(&state.pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO domains (id, customer_id, name, tld, kind, status, registrar, years, expires_on, auto_renew)
         VALUES ($1, $2, 'soon.example', 'example', 'register', 'active', 'mock', 1, CURRENT_DATE + 10, true)",
    )
    .bind(Uuid::new_v4())
    .bind(customer)
    .execute(&state.pool)
    .await
    .unwrap();

    // Far-future domain should not count as expiring.
    sqlx::query(
        "INSERT INTO domains (id, customer_id, name, tld, kind, status, registrar, years, expires_on, auto_renew)
         VALUES ($1, $2, 'later.example', 'example', 'register', 'active', 'mock', 1, CURRENT_DATE + 120, false)",
    )
    .bind(Uuid::new_v4())
    .bind(customer)
    .execute(&state.pool)
    .await
    .unwrap();

    let d = call(&app, "GET", "/api/v1/client/dashboard", None, &client.h()).await;
    assert_eq!(d.status, StatusCode::OK, "{}", d.body);
    assert_eq!(d.body["open_tickets"], 1);
    assert_eq!(d.body["domains_expiring"], 1);

    let home = call(&app, "GET", "/api/v1/client/home", None, &client.h()).await;
    assert_eq!(home.status, StatusCode::OK, "{}", home.body);
    let domains = home.body["domains"].as_array().unwrap();
    assert_eq!(domains.len(), 1);
    assert_eq!(domains[0]["name"], "soon.example");
    assert_eq!(domains[0]["days_left"], 10);
    assert_eq!(domains[0]["auto_renew"], true);
    assert_eq!(home.body["tickets"].as_array().unwrap().len(), 1);
}
//! Also covers WHMCS-style home counts (orders today, open tickets, expiring domains).
async fn admin_dashboard_whmcs_home_widgets() {
    let before = call(&app, "GET", path, None, &admin.h()).await;
    assert_eq!(before.status, StatusCode::OK, "{}", before.body);
    for key in [
        "orders_today",
        "open_tickets",
        "expiring_domains",
        "orders_today_items",
        "overdue_invoice_items",
        "open_ticket_items",
        "expiring_domain_items",
        assert!(before.body.get(key).is_some(), "missing {key}");
    let orders_today = before.body["orders_today"].as_i64().unwrap();
    let open_tickets = before.body["open_tickets"].as_i64().unwrap();
    let expiring = before.body["expiring_domains"].as_i64().unwrap();
    let order_id = Uuid::new_v4();
        "INSERT INTO orders(id, customer_id, status, currency, total) VALUES ($1,$2,'pending','EUR',10)",
    .bind(order_id)
    let dep: Uuid =
        sqlx::query_scalar("SELECT id FROM ticket_departments ORDER BY sort_order LIMIT 1")
            .fetch_one(&state.pool)
            .await
            .unwrap();
    let ticket_id = Uuid::new_v4();
        "INSERT INTO tickets(id, customer_id, department_id, subject, status) VALUES ($1,$2,$3,'dash widget', 'open')",
    .bind(ticket_id)
    .bind(dep)
    let domain_id = Uuid::new_v4();
    let expires = OffsetDateTime::now_utc().date() + time::Duration::days(10);
        "INSERT INTO domains(id, customer_id, name, tld, kind, status, registrar, years, expires_on)
         VALUES ($1,$2,'dash-widget.example','example','register','active','mock',1,$3)",
    .bind(domain_id)
    .bind(expires)
    let after = call(&app, "GET", path, None, &admin.h()).await;
    assert_eq!(after.status, StatusCode::OK, "{}", after.body);
    assert_eq!(
        after.body["orders_today"].as_i64().unwrap(),
        orders_today + 1
    );
    assert_eq!(
        after.body["open_tickets"].as_i64().unwrap(),
        open_tickets + 1
    );
    assert_eq!(
        after.body["expiring_domains"].as_i64().unwrap(),
        expiring + 1
    );
    assert!(after.body["orders_today_items"]
        .any(|o| o["id"] == order_id.to_string()));
    assert!(after.body["open_ticket_items"]
        .any(|t| t["id"] == ticket_id.to_string()));
    assert!(after.body["expiring_domain_items"]
        .any(|d| d["id"] == domain_id.to_string() && d["name"] == "dash-widget.example"));
    let prefs = call(&app, "GET", "/api/v1/admin/prefs", None, &admin.h()).await;
    assert_eq!(prefs.status, StatusCode::OK, "{}", prefs.body);
    let widgets = prefs.body["widgets"].as_array().unwrap();
    for w in [
        "orders_today",
        "overdue_invoices",
        "open_tickets",
        "expiring_domains",
        assert!(
            widgets.iter().any(|x| x == w),
            "prefs catalog missing {w}: {widgets:?}"
//! Also covers WHMCS-parity client-area actionable to-dos on `/client/dashboard`.
use serde_json::{json, Value};
const SUPPORT: &str = "00000000-0000-0000-0002-000000000001";
async fn client_dashboard_todos_compose_invoices_domains_email_and_tickets() {
    let other = sess(&app, &state, "customer").await;
    let me = call(&app, "GET", "/api/v1/auth/me", None, &client.h()).await;
    let uid: Uuid = me.body["id"].as_str().unwrap().parse().unwrap();
    // Fresh account: only the unverified-email to-do.
    let d0 = call(&app, "GET", "/api/v1/client/dashboard", None, &client.h()).await;
    assert_eq!(d0.status, StatusCode::OK, "{}", d0.body);
    let kinds = |body: &Value| -> Vec<String> {
        body["todos"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["kind"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(kinds(&d0.body), vec!["unverified_email".to_string()]);
    assert_eq!(d0.body["todos"][0]["href"], "/verify-email");
    let inv = Uuid::new_v4();
        "INSERT INTO invoices(id,customer_id,number,currency,status,total,amount_paid,due_at,finalized_at)
         VALUES($1,$2,$3,'EUR','unpaid',25,0,now() + interval '7 days',now())",
    .bind(inv)
    .bind(format!("TODO-{inv}"))
    let paid = Uuid::new_v4();
        "INSERT INTO invoices(id,customer_id,number,currency,status,total,amount_paid,due_at,finalized_at)
         VALUES($1,$2,$3,'EUR','paid',10,10,now(),now())",
    .bind(paid)
    .bind(format!("PAID-{paid}"))
    let domain = Uuid::new_v4();
    let dname = format!("{domain}.example.test");
        "INSERT INTO domains(id,customer_id,name,tld,kind,status,registrar,years)
         VALUES($1,$2,$3,'example.test','register','pending','mock',1)",
    .bind(domain)
    .bind(&dname)
    let active_dom = Uuid::new_v4();
        "INSERT INTO domains(id,customer_id,name,tld,kind,status,registrar,years)
         VALUES($1,$2,$3,'example.test','register','active','mock',1)",
    .bind(active_dom)
    .bind(format!("{active_dom}.active.test"))
    let open = call(
        &app,
        "POST",
        "/api/v1/client/tickets",
        Some(json!({"department_id": SUPPORT, "subject": "Need help", "body": "please"})),
        &client.h(),
    .await;
    assert_eq!(open.status, StatusCode::OK, "{}", open.body);
    let tid = open.body["ticket"]["id"].as_str().unwrap();
    let replied = call(
        &app,
        "POST",
        &format!("/api/v1/admin/tickets/{tid}/reply"),
        Some(json!({"body": "Here is the fix"})),
        &admin.h(),
    .await;
    assert_eq!(replied.status, StatusCode::OK, "{}", replied.body);
    assert_eq!(replied.body["ticket"]["status"], "answered");
    // A still-open ticket (no staff reply) must not appear as ticket_reply.
    let quiet = call(
        &app,
        "POST",
        "/api/v1/client/tickets",
        Some(json!({"department_id": SUPPORT, "subject": "Still waiting", "body": "ping"})),
        &client.h(),
    .await;
    assert_eq!(quiet.status, StatusCode::OK, "{}", quiet.body);
    let d1 = call(&app, "GET", "/api/v1/client/dashboard", None, &client.h()).await;
    assert_eq!(d1.status, StatusCode::OK, "{}", d1.body);
    let todos = d1.body["todos"].as_array().unwrap();
    let by_kind = |k: &str| todos.iter().filter(|t| t["kind"] == k).collect::<Vec<_>>();
    assert_eq!(by_kind("unverified_email").len(), 1);
    assert_eq!(by_kind("unpaid_invoice").len(), 1);
    assert_eq!(by_kind("unpaid_invoice")[0]["id"], inv.to_string());
        by_kind("unpaid_invoice")[0]["href"],
        format!("/invoices/{inv}")
    assert_eq!(by_kind("pending_domain").len(), 1);
    assert_eq!(by_kind("pending_domain")[0]["title"], dname);
        by_kind("pending_domain")[0]["href"],
        format!("/domains/{domain}")
    assert_eq!(by_kind("ticket_reply").len(), 1);
    assert_eq!(by_kind("ticket_reply")[0]["id"], tid);
    assert!(
        by_kind("ticket_reply")[0]["title"]
            .as_str()
            .unwrap()
            .contains("Need help"),
        "{:?}",
        by_kind("ticket_reply")[0]
    // Another customer's dashboard must not see these items.
    let foreign = call(&app, "GET", "/api/v1/client/dashboard", None, &other.h()).await;
    assert_eq!(foreign.status, StatusCode::OK, "{}", foreign.body);
    assert!(
        foreign.body["todos"]
            .as_array()
            .unwrap()
            .iter()
            .all(|t| t["kind"] == "unverified_email"
                || (t["kind"] != "unpaid_invoice"
                    && t["id"] != inv.to_string()
                    && t["id"] != domain.to_string()
                    && t["id"] != tid)),
        "{:?}",
        foreign.body["todos"]
    assert!(!foreign.body["todos"]
        .any(|t| t["id"] == inv.to_string() || t["id"] == tid || t["title"] == dname));
    // Verifying email clears that to-do.
    sqlx::query("UPDATE users SET email_verified_at = now() WHERE id = $1")
        .bind(uid)
        .execute(&state.pool)
        .await
        .unwrap();
    let d2 = call(&app, "GET", "/api/v1/client/dashboard", None, &client.h()).await;
    assert_eq!(d2.status, StatusCode::OK, "{}", d2.body);
    assert!(!kinds(&d2.body).contains(&"unverified_email".to_string()));
    assert!(kinds(&d2.body).contains(&"unpaid_invoice".to_string()));
    assert!(kinds(&d2.body).contains(&"pending_domain".to_string()));
    assert!(kinds(&d2.body).contains(&"ticket_reply".to_string()));
    let catalog = prefs.body["widgets"].as_array().unwrap();
            catalog.iter().any(|x| x == w),
            "widget catalog missing {w}: {catalog:?}"
            prefs.body["prefs"]["widgets"]
                .as_array()
                .unwrap()
                .iter()
                .any(|x| x == w),
            "default prefs missing {w}"
    let legacy = call(
        "PUT",
        "/api/v1/admin/prefs",
        Some(serde_json::json!({
            "widgets": ["stats", "revenue", "activity"],
            "quick_links": []
        })),
    assert_eq!(legacy.status, StatusCode::OK, "{}", legacy.body);
    let merged = call(&app, "GET", "/api/v1/admin/prefs", None, &admin.h()).await;
    assert_eq!(merged.status, StatusCode::OK, "{}", merged.body);
    let saved = merged.body["prefs"]["widgets"].as_array().unwrap();
        assert!(saved.iter().any(|x| x == w), "normalize missing {w}: {saved:?}");
    // Dismiss persists across reloads; foreign customers cannot dismiss.
    let bad = call(
        "/api/v1/client/dashboard/todos/dismiss",
        Some(json!({"kind": "unpaid_invoice", "id": inv})),
        &other.h(),
    assert_eq!(bad.status, StatusCode::NOT_FOUND, "{}", bad.body);
    let dismiss = call(
        "/api/v1/client/dashboard/todos/dismiss",
        Some(json!({"kind": "unpaid_invoice", "id": inv})),
    assert_eq!(dismiss.status, StatusCode::OK, "{}", dismiss.body);
    let invalid = call(
        "/api/v1/client/dashboard/todos/dismiss",
        Some(json!({"kind": "nope", "id": inv})),
    assert_eq!(invalid.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", invalid.body);
    let d3 = call(&app, "GET", "/api/v1/client/dashboard", None, &client.h()).await;
    assert_eq!(d3.status, StatusCode::OK, "{}", d3.body);
    assert!(!kinds(&d3.body).contains(&"unpaid_invoice".to_string()));
    assert!(kinds(&d3.body).contains(&"pending_domain".to_string()));
    assert!(kinds(&d3.body).contains(&"ticket_reply".to_string()));
