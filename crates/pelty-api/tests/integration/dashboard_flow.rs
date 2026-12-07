//! Regression: unpaid invoices without a due date are not overdue and must not break the dashboard.
//! Also covers WHMCS-parity client-area actionable to-dos on `/client/dashboard`.
use crate::common::*;
use axum::http::StatusCode;
use rust_decimal::Decimal;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::str::FromStr;
use time::OffsetDateTime;
use uuid::Uuid;

const SUPPORT: &str = "00000000-0000-0000-0002-000000000001";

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
async fn client_dashboard_todos_compose_invoices_domains_email_and_tickets() {
    let (app, state) = app().await;
    let admin = sess(&app, &state, "admin").await;
    let client = sess(&app, &state, "customer").await;
    let other = sess(&app, &state, "customer").await;

    let profile = call(&app, "GET", "/api/v1/client/profile", None, &client.h()).await;
    assert_eq!(profile.status, StatusCode::OK, "{}", profile.body);
    let customer: Uuid = profile.body["id"].as_str().unwrap().parse().unwrap();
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
    sqlx::query(
        "INSERT INTO invoices(id,customer_id,number,currency,status,total,amount_paid,due_at,finalized_at)
         VALUES($1,$2,$3,'EUR','unpaid',25,0,now() + interval '7 days',now())",
    )
    .bind(inv)
    .bind(customer)
    .bind(format!("TODO-{inv}"))
    .execute(&state.pool)
    .await
    .unwrap();

    let paid = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO invoices(id,customer_id,number,currency,status,total,amount_paid,due_at,finalized_at)
         VALUES($1,$2,$3,'EUR','paid',10,10,now(),now())",
    )
    .bind(paid)
    .bind(customer)
    .bind(format!("PAID-{paid}"))
    .execute(&state.pool)
    .await
    .unwrap();

    let domain = Uuid::new_v4();
    let dname = format!("{domain}.example.test");
    sqlx::query(
        "INSERT INTO domains(id,customer_id,name,tld,kind,status,registrar,years)
         VALUES($1,$2,$3,'example.test','register','pending','mock',1)",
    )
    .bind(domain)
    .bind(customer)
    .bind(&dname)
    .execute(&state.pool)
    .await
    .unwrap();

    let active_dom = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO domains(id,customer_id,name,tld,kind,status,registrar,years)
         VALUES($1,$2,$3,'example.test','register','active','mock',1)",
    )
    .bind(active_dom)
    .bind(customer)
    .bind(format!("{active_dom}.active.test"))
    .execute(&state.pool)
    .await
    .unwrap();

    let open = call(
        &app,
        "POST",
        "/api/v1/client/tickets",
        Some(json!({"department_id": SUPPORT, "subject": "Need help", "body": "please"})),
        &client.h(),
    )
    .await;
    assert_eq!(open.status, StatusCode::OK, "{}", open.body);
    let tid = open.body["ticket"]["id"].as_str().unwrap();
    let replied = call(
        &app,
        "POST",
        &format!("/api/v1/admin/tickets/{tid}/reply"),
        Some(json!({"body": "Here is the fix"})),
        &admin.h(),
    )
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
    )
    .await;
    assert_eq!(quiet.status, StatusCode::OK, "{}", quiet.body);

    let d1 = call(&app, "GET", "/api/v1/client/dashboard", None, &client.h()).await;
    assert_eq!(d1.status, StatusCode::OK, "{}", d1.body);
    let todos = d1.body["todos"].as_array().unwrap();
    let by_kind = |k: &str| todos.iter().filter(|t| t["kind"] == k).collect::<Vec<_>>();

    assert_eq!(by_kind("unverified_email").len(), 1);
    assert_eq!(by_kind("unpaid_invoice").len(), 1);
    assert_eq!(by_kind("unpaid_invoice")[0]["id"], inv.to_string());
    assert_eq!(
        by_kind("unpaid_invoice")[0]["href"],
        format!("/invoices/{inv}")
    );
    assert_eq!(by_kind("pending_domain").len(), 1);
    assert_eq!(by_kind("pending_domain")[0]["title"], dname);
    assert_eq!(
        by_kind("pending_domain")[0]["href"],
        format!("/domains/{domain}")
    );
    assert_eq!(by_kind("ticket_reply").len(), 1);
    assert_eq!(by_kind("ticket_reply")[0]["id"], tid);
    assert!(
        by_kind("ticket_reply")[0]["title"]
            .as_str()
            .unwrap()
            .contains("Need help"),
        "{:?}",
        by_kind("ticket_reply")[0]
    );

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
    );
    assert!(!foreign.body["todos"]
        .as_array()
        .unwrap()
        .iter()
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

    // Dismiss persists across reloads; foreign customers cannot dismiss.
    let bad = call(
        &app,
        "POST",
        "/api/v1/client/dashboard/todos/dismiss",
        Some(json!({"kind": "unpaid_invoice", "id": inv})),
        &other.h(),
    )
    .await;
    assert_eq!(bad.status, StatusCode::NOT_FOUND, "{}", bad.body);

    let dismiss = call(
        &app,
        "POST",
        "/api/v1/client/dashboard/todos/dismiss",
        Some(json!({"kind": "unpaid_invoice", "id": inv})),
        &client.h(),
    )
    .await;
    assert_eq!(dismiss.status, StatusCode::OK, "{}", dismiss.body);
    let invalid = call(
        &app,
        "POST",
        "/api/v1/client/dashboard/todos/dismiss",
        Some(json!({"kind": "nope", "id": inv})),
        &client.h(),
    )
    .await;
    assert_eq!(invalid.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", invalid.body);

    let d3 = call(&app, "GET", "/api/v1/client/dashboard", None, &client.h()).await;
    assert_eq!(d3.status, StatusCode::OK, "{}", d3.body);
    assert!(!kinds(&d3.body).contains(&"unpaid_invoice".to_string()));
    assert!(kinds(&d3.body).contains(&"pending_domain".to_string()));
    assert!(kinds(&d3.body).contains(&"ticket_reply".to_string()));
}
