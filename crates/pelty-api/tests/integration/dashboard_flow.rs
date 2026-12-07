//! Regression: unpaid invoices without a due date are not overdue and must not break the dashboard.
//! Also covers WHMCS-style home counts (orders today, open tickets, expiring domains).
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
async fn admin_dashboard_whmcs_home_widgets() {
    let (app, state) = app().await;
    let admin = sess(&app, &state, "admin").await;
    let client = sess(&app, &state, "customer").await;
    let profile = call(&app, "GET", "/api/v1/client/profile", None, &client.h()).await;
    assert_eq!(profile.status, StatusCode::OK, "{}", profile.body);
    let customer: Uuid = profile.body["id"].as_str().unwrap().parse().unwrap();
    let path = "/api/v1/admin/dashboard";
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
    ] {
        assert!(before.body.get(key).is_some(), "missing {key}");
    }
    let orders_today = before.body["orders_today"].as_i64().unwrap();
    let open_tickets = before.body["open_tickets"].as_i64().unwrap();
    let expiring = before.body["expiring_domains"].as_i64().unwrap();

    let order_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO orders(id, customer_id, status, currency, total) VALUES ($1,$2,'pending','EUR',10)",
    )
    .bind(order_id)
    .bind(customer)
    .execute(&state.pool)
    .await
    .unwrap();

    let dep: Uuid =
        sqlx::query_scalar("SELECT id FROM ticket_departments ORDER BY sort_order LIMIT 1")
            .fetch_one(&state.pool)
            .await
            .unwrap();
    let ticket_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO tickets(id, customer_id, department_id, subject, status) VALUES ($1,$2,$3,'dash widget', 'open')",
    )
    .bind(ticket_id)
    .bind(customer)
    .bind(dep)
    .execute(&state.pool)
    .await
    .unwrap();

    let domain_id = Uuid::new_v4();
    let expires = OffsetDateTime::now_utc().date() + time::Duration::days(10);
    sqlx::query(
        "INSERT INTO domains(id, customer_id, name, tld, kind, status, registrar, years, expires_on)
         VALUES ($1,$2,'dash-widget.example','example','register','active','mock',1,$3)",
    )
    .bind(domain_id)
    .bind(customer)
    .bind(expires)
    .execute(&state.pool)
    .await
    .unwrap();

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
        .as_array()
        .unwrap()
        .iter()
        .any(|o| o["id"] == order_id.to_string()));
    assert!(after.body["open_ticket_items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|t| t["id"] == ticket_id.to_string()));
    assert!(after.body["expiring_domain_items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|d| d["id"] == domain_id.to_string() && d["name"] == "dash-widget.example"));

    let prefs = call(&app, "GET", "/api/v1/admin/prefs", None, &admin.h()).await;
    assert_eq!(prefs.status, StatusCode::OK, "{}", prefs.body);
    let catalog = prefs.body["widgets"].as_array().unwrap();
    for w in [
        "orders_today",
        "overdue_invoices",
        "open_tickets",
        "expiring_domains",
    ] {
        assert!(
            catalog.iter().any(|x| x == w),
            "widget catalog missing {w}: {catalog:?}"
        );
        assert!(
            prefs.body["prefs"]["widgets"]
                .as_array()
                .unwrap()
                .iter()
                .any(|x| x == w),
            "default prefs missing {w}"
        );
    }

    let legacy = call(
        &app,
        "PUT",
        "/api/v1/admin/prefs",
        Some(serde_json::json!({
            "widgets": ["stats", "revenue", "activity"],
            "quick_links": []
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(legacy.status, StatusCode::OK, "{}", legacy.body);
    let merged = call(&app, "GET", "/api/v1/admin/prefs", None, &admin.h()).await;
    assert_eq!(merged.status, StatusCode::OK, "{}", merged.body);
    let saved = merged.body["prefs"]["widgets"].as_array().unwrap();
    for w in [
        "orders_today",
        "overdue_invoices",
        "open_tickets",
        "expiring_domains",
    ] {
        assert!(saved.iter().any(|x| x == w), "normalize missing {w}: {saved:?}");
    }
}
