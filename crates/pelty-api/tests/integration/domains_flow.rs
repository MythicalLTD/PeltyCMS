use crate::common;
use axum::http::StatusCode;
use common::*;
use serde_json::{json, Value};

async fn pay(app: &axum::Router, admin: &Sess, iid: &str, amount: &Value) {
    let r = call(app, "POST", &format!("/api/v1/admin/invoices/{iid}/payments"), Some(json!({"amount": amount, "idempotency_key": format!("k-{iid}"), "reference": format!("dom-{iid}")})), &admin.h()).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
}

#[tokio::test]
async fn epp_message_poll_ack() {
    let (app, state) = app().await;
    let admin = sess(&app, &state, "admin").await;
    let cust = sess(&app, &state, "customer").await;
    let tld = format!("e{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
    let base = json!({"tld": tld, "currency": "EUR", "register_price": "9.00", "renew_price": "9.00", "transfer_price": "9.00", "min_years": 1, "max_years": 5, "registrar": "mock", "active": true});
    assert_eq!(
        call(&app, "PUT", "/api/v1/admin/tlds", Some(base), &admin.h())
            .await
            .status,
        StatusCode::OK
    );
    // Empty queue before any lifecycle ops.
    let r = call(
        &app,
        "POST",
        "/api/v1/admin/domains/epp-messages/poll",
        Some(json!({"registrar": "mock"})),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["empty"], true);

    let name = format!("epp-{tld}.{tld}");
    let r = call(
        &app,
        "POST",
        "/api/v1/client/domains",
        Some(json!({
            "name": name, "years": 1, "kind": "register",
            "nameservers": ["ns1.example.com", "ns2.example.com"],
            "contact": {"name": "Ada", "email": "ada@example.com", "country": "RO"}
        })),
        &cust.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let iid = r.body["invoice_id"].as_str().unwrap().to_string();
    let total = r.body["total"].clone();
    pay(&app, &admin, &iid, &total).await;
    assert!(
        pelty_api::domains::process(&state)
            .await
            .unwrap()
            .registered
            >= 1
    );

    let r = call(
        &app,
        "POST",
        "/api/v1/admin/domains/epp-messages/poll",
        Some(json!({"registrar": "mock"})),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["empty"], false, "{:?}", r.body);
    let mid = r.body["message"]["id"].as_str().unwrap().to_string();
    assert_eq!(r.body["message"]["status"], "pending");
    assert_eq!(r.body["message"]["code"], "register");
    assert_eq!(r.body["message"]["domain"], name.to_ascii_lowercase());

    let r = call(
        &app,
        "GET",
        "/api/v1/admin/domains/epp-messages?registrar=mock&status=pending",
        None,
        &admin.h(),
    )
    .await;
    assert!(
        r.body["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["id"] == mid),
        "{:?}",
        r.body
    );

    let r = call(
        &app,
        "POST",
        &format!("/api/v1/admin/domains/epp-messages/{mid}/ack"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["message"]["status"], "acked");

    // Second poll after ack: queue empty again (one register message).
    let r = call(
        &app,
        "POST",
        "/api/v1/admin/domains/epp-messages/poll",
        Some(json!({"registrar": "mock"})),
        &admin.h(),
    )
    .await;
    assert_eq!(r.body["empty"], true, "{:?}", r.body);

    // Drain: register another name to enqueue a message, then poll+ack in one pass.
    let name2 = format!("epp2-{tld}.{tld}");
    let r = call(
        &app,
        "POST",
        "/api/v1/client/domains",
        Some(json!({
            "name": name2, "years": 1, "kind": "register",
            "nameservers": ["ns1.example.com", "ns2.example.com"],
            "contact": {"name": "Ada", "email": "ada@example.com", "country": "RO"}
        })),
        &cust.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let iid = r.body["invoice_id"].as_str().unwrap().to_string();
    let total = r.body["total"].clone();
    pay(&app, &admin, &iid, &total).await;
    assert!(
        pelty_api::domains::process(&state)
            .await
            .unwrap()
            .registered
            >= 1
    );

    let r = call(
        &app,
        "POST",
        "/api/v1/admin/domains/epp-messages/poll",
        Some(json!({"registrar": "mock", "drain": true, "max": 10})),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert!(r.body["polled"].as_u64().unwrap_or(0) >= 1, "{:?}", r.body);
    assert_eq!(r.body["polled"], r.body["drained"], "{:?}", r.body);
    assert_eq!(r.body["messages"][0]["status"], "acked");
    assert_eq!(r.body["empty"], false);

    // Unsupported registrar id that is listed but not message-capable.
    let r = call(
        &app,
        "POST",
        "/api/v1/admin/domains/epp-messages/poll",
        Some(json!({"registrar": "godaddy"})),
        &admin.h(),
    )
    .await;
    // Unconfigured real registrar → unavailable; if somehow enabled without
    // poll hooks, conflict. Either way not OK with a message.
    assert!(
        matches!(
            r.status,
            StatusCode::UNPROCESSABLE_ENTITY | StatusCode::CONFLICT
        ),
        "{:?}",
        r.body
    );
}

#[tokio::test]
async fn domains_end_to_end() {
    let (app, state) = app().await;
    let admin = sess(&app, &state, "admin").await;
    let cust = sess(&app, &state, "customer").await;
    let other = sess(&app, &state, "customer").await;
    let tld = format!("t{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);

    assert_eq!(
        call(&app, "GET", "/api/v1/admin/tlds", None, &cust.h())
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    let r = call(&app, "GET", "/api/v1/admin/registrars", None, &admin.h()).await;
    assert!(
        r.body["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["id"] == "mock" && i["enabled"] == true),
        "{:?}",
        r.body
    );
    // Validation: unknown registrar, negative price.
    let base = json!({"tld": tld, "currency": "EUR", "register_price": "10.99", "renew_price": "12.50", "transfer_price": "8.00", "min_years": 1, "max_years": 5, "registrar": "mock", "active": true});
    let mut bad = base.clone();
    bad["registrar"] = json!("nope");
    assert_eq!(
        call(&app, "PUT", "/api/v1/admin/tlds", Some(bad), &admin.h())
            .await
            .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let mut bad = base.clone();
    bad["renew_price"] = json!("-1");
    assert_eq!(
        call(&app, "PUT", "/api/v1/admin/tlds", Some(bad), &admin.h())
            .await
            .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    for cur in ["EUR", "USD", "RON"] {
        let mut b = base.clone();
        b["currency"] = json!(cur);
        let r = call(&app, "PUT", "/api/v1/admin/tlds", Some(b), &admin.h()).await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
        assert_eq!(r.body["register_price"], "10.9900");
    }

    let r = call(&app, "GET", "/api/v1/client/domains/tlds", None, &cust.h()).await;
    assert!(r.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|t| t["tld"] == tld.as_str()));

    let name = format!(
        "shop-{}.{tld}",
        &uuid::Uuid::new_v4().simple().to_string()[..6]
    );
    let r = call(
        &app,
        "GET",
        &format!("/api/v1/client/domains/check?name={}", name.to_uppercase()),
        None,
        &cust.h(),
    )
    .await;
    assert_eq!(r.body["available"], true, "{:?}", r.body);
    assert_eq!(r.body["name"], name.as_str());
    let r = call(
        &app,
        "GET",
        &format!("/api/v1/client/domains/check?name=taken.{tld}"),
        None,
        &cust.h(),
    )
    .await;
    assert_eq!(r.body["available"], false);
    let r = call(
        &app,
        "GET",
        "/api/v1/client/domains/check?name=x.unknowntld",
        None,
        &cust.h(),
    )
    .await;
    assert_eq!(r.body["supported"], false);
    let r = call(
        &app,
        "GET",
        "/api/v1/client/domains/check?name=bad_name",
        None,
        &cust.h(),
    )
    .await;
    assert_eq!(r.body["error"]["code"], "error.invalid_domain");

    let contact = json!({"name": "Ana Pop", "email": "ana@example.test", "country": "RO"});
    // Bad inputs.
    let r = call(
        &app,
        "POST",
        "/api/v1/client/domains",
        Some(json!({"name": name, "kind": "register", "years": 9, "contact": contact})),
        &cust.h(),
    )
    .await;
    assert_eq!(r.body["error"]["code"], "error.invalid_years");
    let r = call(&app, "POST", "/api/v1/client/domains", Some(json!({"name": name, "kind": "register", "nameservers": ["ns1.only.test"], "contact": contact})), &cust.h()).await;
    assert_eq!(r.body["error"]["code"], "error.nameserver_count");
    let r = call(
        &app,
        "POST",
        "/api/v1/client/domains",
        Some(json!({"name": name, "kind": "register", "contact": {"name": "", "email": "x"}})),
        &cust.h(),
    )
    .await;
    assert_eq!(r.body["error"]["code"], "error.invalid_contact");
    let r = call(
        &app,
        "POST",
        "/api/v1/client/domains",
        Some(json!({"name": format!("taken.{tld}"), "kind": "register", "contact": contact})),
        &cust.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::CONFLICT);

    // Register 2 years: exact price 2 × 10.99 (before tax).
    let r = call(&app, "POST", "/api/v1/client/domains", Some(json!({"name": name, "kind": "register", "years": 2, "nameservers": ["ns1.host.test", "ns2.host.test"], "contact": contact})), &cust.h()).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let did = r.body["domain"]["id"].as_str().unwrap().to_string();
    let iid = r.body["invoice_id"].as_str().unwrap().to_string();
    assert_eq!(r.body["domain"]["status"], "pending");
    let inv = call(
        &app,
        "GET",
        &format!("/api/v1/admin/invoices/{iid}"),
        None,
        &admin.h(),
    )
    .await;
    let sub = inv.body["invoice"]["subtotal"]
        .as_str()
        .or(inv.body["subtotal"].as_str())
        .unwrap()
        .to_string();
    assert_eq!(
        sub.parse::<rust_decimal::Decimal>().unwrap(),
        "21.98".parse().unwrap(),
        "{:?}",
        inv.body
    );
    let total = inv.body["invoice"]["total"].clone();
    let total = if total.is_null() {
        inv.body["total"].clone()
    } else {
        total
    };
    // Same name twice is a conflict; other customers can't see it.
    let r = call(
        &app,
        "POST",
        "/api/v1/client/domains",
        Some(json!({"name": name, "kind": "register", "contact": contact})),
        &other.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::CONFLICT);
    assert_eq!(
        call(
            &app,
            "GET",
            &format!("/api/v1/client/domains/{did}"),
            None,
            &other.h()
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );

    // Unpaid: processing does nothing.
    pelty_api::domains::process(&state).await.unwrap();
    let r = call(
        &app,
        "GET",
        &format!("/api/v1/client/domains/{did}"),
        None,
        &cust.h(),
    )
    .await;
    assert_eq!(r.body["domain"]["status"], "pending");
    pay(&app, &admin, &iid, &total).await;
    let st = pelty_api::domains::process(&state).await.unwrap();
    assert!(st.registered >= 1);
    let r = call(
        &app,
        "GET",
        &format!("/api/v1/client/domains/{did}"),
        None,
        &cust.h(),
    )
    .await;
    assert_eq!(r.body["domain"]["status"], "active");
    let today = time::OffsetDateTime::now_utc().date();
    assert_eq!(
        r.body["domain"]["expires_on"],
        pelty_database::domains::add_years(today, 2).to_string()
    );

    // Nameservers / contact / auto-renew.
    let r = call(
        &app,
        "PUT",
        &format!("/api/v1/client/domains/{did}/nameservers"),
        Some(json!({"nameservers": ["NS1.new.test", "ns2.new.test", "ns3.new.test"]})),
        &cust.h(),
    )
    .await;
    assert_eq!(
        r.body["domain"]["nameservers"],
        json!(["ns1.new.test", "ns2.new.test", "ns3.new.test"])
    );
    let r = call(&app, "PUT", &format!("/api/v1/client/domains/{did}/contact"), Some(json!({"contact": {"name": "Ana P", "email": "ana2@example.test", "city": "Cluj", "country": "RO"}, "privacy": true})), &cust.h()).await;
    assert_eq!(r.body["domain"]["contact"]["city"], "Cluj");
    assert_eq!(r.body["domain"]["privacy"], true);
    // Local WHOIS drift: refresh from the registrar restores the remote contact.
    let drifted = json!({"name": "Drifted", "email": "drift@example.test", "country": "RO"});
    sqlx::query("UPDATE domains SET contact = $2 WHERE id = $1")
        .bind(uuid::Uuid::parse_str(&did).unwrap())
        .bind(&drifted)
        .execute(&state.pool)
        .await
        .unwrap();
    let r = call(
        &app,
        "POST",
        &format!("/api/v1/client/domains/{did}/contact/sync"),
        None,
        &cust.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["domain"]["contact"]["city"], "Cluj");
    assert_eq!(r.body["domain"]["contact"]["email"], "ana2@example.test");
    assert_eq!(
        call(
            &app,
            "POST",
            &format!("/api/v1/client/domains/{did}/contact/sync"),
            None,
            &other.h()
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );
    sqlx::query("UPDATE domains SET contact = $2 WHERE id = $1")
        .bind(uuid::Uuid::parse_str(&did).unwrap())
        .bind(&drifted)
        .execute(&state.pool)
        .await
        .unwrap();
    let r = call(
        &app,
        "POST",
        &format!("/api/v1/admin/domains/{did}/contact/sync"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["domain"]["contact"]["name"], "Ana P");
    sqlx::query("UPDATE domains SET contact = $2 WHERE id = $1")
        .bind(uuid::Uuid::parse_str(&did).unwrap())
        .bind(&drifted)
        .execute(&state.pool)
        .await
        .unwrap();
    let r = call(
        &app,
        "POST",
        "/api/v1/admin/domains/bulk",
        Some(json!({"ids": [did], "action": "sync_contacts"})),
        &admin.h(),
    )
    .await;
    assert_eq!(r.body["ok"], 1, "{:?}", r.body);
    assert_eq!(r.body["failed"], 0, "{:?}", r.body);
    let r = call(
        &app,
        "GET",
        &format!("/api/v1/admin/domains/{did}"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(r.body["domain"]["contact"]["email"], "ana2@example.test");
    let r = call(
        &app,
        "POST",
        "/api/v1/client/domains/bulk",
        Some(json!({"ids": [did], "action": "sync_contacts"})),
        &cust.h(),
    )
    .await;
    assert_eq!(r.body["ok"], 1, "{:?}", r.body);
    let audits: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)::bigint FROM audit_log WHERE action = 'domain.contact_synced' AND target = $1",
    )
    .bind(&did)
    .fetch_one(&state.pool)
    .await
    .unwrap();
    assert!(
        audits >= 4,
        "client, admin, and bulk WHOIS sync each audit per domain ({audits})"
    );
    sqlx::query("UPDATE domains SET status = 'pending' WHERE id = $1")
        .bind(uuid::Uuid::parse_str(&did).unwrap())
        .execute(&state.pool)
        .await
        .unwrap();
    assert_eq!(
        call(
            &app,
            "POST",
            &format!("/api/v1/client/domains/{did}/contact/sync"),
            None,
            &cust.h()
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        call(
            &app,
            "POST",
            "/api/v1/client/domains/bulk",
            Some(json!({"ids": [did], "action": "sync_contacts"})),
            &cust.h()
        )
        .await
        .body["failed"],
        1
    );
    sqlx::query("UPDATE domains SET status = 'active' WHERE id = $1")
        .bind(uuid::Uuid::parse_str(&did).unwrap())
        .execute(&state.pool)
        .await
        .unwrap();
    assert_eq!(
        call(
            &app,
            "PUT",
            &format!("/api/v1/client/domains/{did}/nameservers"),
            Some(json!({"nameservers": []})),
            &other.h()
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );

    // Transfer lock: dedicated client/admin endpoints push via registrar module.
    let r = call(
        &app,
        "PUT",
        &format!("/api/v1/client/domains/{did}/lock"),
        Some(json!({"locked": false})),
        &cust.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["domain"]["registrar_lock"], false);
    assert_eq!(r.body["transfer_lock"]["can_sync"], true);
    assert_eq!(
        call(
            &app,
            "PUT",
            &format!("/api/v1/client/domains/{did}/lock"),
            Some(json!({"locked": true})),
            &other.h()
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );
    let r = call(
        &app,
        "PUT",
        &format!("/api/v1/admin/domains/{did}/lock"),
        Some(json!({"locked": true})),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["domain"]["registrar_lock"], true);
    // Drift local flag; sync restores lock from the registrar module.
    sqlx::query("UPDATE domains SET registrar_lock = false WHERE id = $1")
        .bind(uuid::Uuid::parse_str(&did).unwrap())
        .execute(&state.pool)
        .await
        .unwrap();
    let r = call(
        &app,
        "POST",
        &format!("/api/v1/admin/domains/{did}/sync"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["domain"]["registrar_lock"], true);
    let r = call(
        &app,
        "POST",
        "/api/v1/client/domains/bulk",
        Some(json!({"ids": [did], "action": "lock", "value": false})),
        &cust.h(),
    )
    .await;
    assert_eq!(r.body["ok"], 1, "{:?}", r.body);
    let r = call(
        &app,
        "GET",
        &format!("/api/v1/client/domains/{did}"),
        None,
        &cust.h(),
    )
    .await;
    assert_eq!(r.body["domain"]["registrar_lock"], false);
    let r = call(
        &app,
        "POST",
        "/api/v1/admin/domains/bulk",
        Some(json!({"ids": [did], "action": "lock", "value": true})),
        &admin.h(),
    )
    .await;
    assert_eq!(r.body["ok"], 1, "{:?}", r.body);

    // EPP code: owner only, audited, stable for the mock registrar.
    let r = call(
        &app,
        "POST",
        &format!("/api/v1/client/domains/{did}/epp"),
        None,
        &cust.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert!(r.body["code"].as_str().unwrap().starts_with("MOCK-"));
    assert_eq!(
        call(
            &app,
            "POST",
            &format!("/api/v1/client/domains/{did}/epp"),
            None,
            &other.h()
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );

    // Manual renewal: one invoice per term.
    let r = call(
        &app,
        "POST",
        &format!("/api/v1/client/domains/{did}/renew"),
        Some(json!({"years": 1})),
        &cust.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let rinv = r.body["invoice_id"].as_str().unwrap().to_string();
    let rtotal = r.body["total"].clone();
    let r = call(
        &app,
        "POST",
        &format!("/api/v1/client/domains/{did}/renew"),
        Some(json!({"years": 1})),
        &cust.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::CONFLICT);
    pay(&app, &admin, &rinv, &rtotal).await;
    pelty_api::domains::process(&state).await.unwrap();
    let r = call(
        &app,
        "GET",
        &format!("/api/v1/client/domains/{did}"),
        None,
        &cust.h(),
    )
    .await;
    assert_eq!(
        r.body["domain"]["expires_on"],
        pelty_database::domains::add_years(today, 3).to_string()
    );
    assert_eq!(r.body["renewals"][0]["applied"], true);

    // Expiry soon: daily pass raises an auto-renew invoice and one reminder.
    let soon = today + time::Duration::days(5);
    let r = call(
        &app,
        "PATCH",
        &format!("/api/v1/admin/domains/{did}"),
        Some(json!({"expires_on": soon.to_string()})),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let st = pelty_api::domains::daily(&state, today).await.unwrap();
    assert!(st.renewal_invoices >= 1 && st.reminders >= 1, "{st:?}");
    let again = pelty_api::domains::daily(&state, today).await.unwrap();
    let r = call(
        &app,
        "GET",
        &format!("/api/v1/client/domains/{did}"),
        None,
        &cust.h(),
    )
    .await;
    let pending: Vec<_> = r.body["renewals"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|x| x["applied"] == false)
        .collect();
    assert_eq!(pending.len(), 1, "auto-renew invoice raised once");
    let _ = again;
    let mails = mails_to(&state, &cust.email).await;
    assert_eq!(
        mails.iter().filter(|m| m.text.contains(&name)).count(),
        1,
        "one reminder"
    );
    // Lapsed domains enter the grace period (then redemption, then expired).
    call(
        &app,
        "PATCH",
        &format!("/api/v1/admin/domains/{did}"),
        Some(json!({"expires_on": (today - time::Duration::days(1)).to_string()})),
        &admin.h(),
    )
    .await;
    pelty_api::domains::daily(&state, today).await.unwrap();
    let r = call(
        &app,
        "GET",
        &format!("/api/v1/admin/domains/{did}"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(r.body["domain"]["status"], "grace");
    // Sync pulls the registrar's view back.
    let r = call(
        &app,
        "POST",
        &format!("/api/v1/admin/domains/{did}/sync"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(r.body["domain"]["status"], "active", "{:?}", r.body);
    // Bulk sync uses the same registrar pull for selected domains.
    let r = call(
        &app,
        "POST",
        "/api/v1/admin/domains/bulk",
        Some(json!({"ids": [did], "action": "sync"})),
        &admin.h(),
    )
    .await;
    assert_eq!(r.body["ok"], 1, "{:?}", r.body);
    assert_eq!(r.body["failed"], 0, "{:?}", r.body);

    // Transfer: EPP code required, sealed, bad code fails the order.
    let tname = format!(
        "move-{}.{tld}",
        &uuid::Uuid::new_v4().simple().to_string()[..6]
    );
    let r = call(
        &app,
        "POST",
        "/api/v1/client/domains",
        Some(json!({"name": tname, "kind": "transfer", "contact": contact})),
        &cust.h(),
    )
    .await;
    assert_eq!(r.body["error"]["code"], "error.auth_code_required");
    let r = call(
        &app,
        "POST",
        "/api/v1/client/domains",
        Some(json!({"name": tname, "kind": "transfer", "contact": contact, "auth_code": "BAD"})),
        &cust.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let tid = r.body["domain"]["id"].as_str().unwrap().to_string();
    assert!(
        r.body["total"]
            .as_str()
            .unwrap()
            .parse::<rust_decimal::Decimal>()
            .unwrap()
            >= "8.00".parse().unwrap()
    );
    pay(
        &app,
        &admin,
        r.body["invoice_id"].as_str().unwrap(),
        &r.body["total"],
    )
    .await;
    pelty_api::domains::process(&state).await.unwrap();
    let r = call(
        &app,
        "GET",
        &format!("/api/v1/admin/domains/{tid}"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(r.body["domain"]["status"], "failed");
    assert!(r.body["domain"]["last_error"]
        .as_str()
        .unwrap()
        .contains("authorization"));
    // Failed orders free the name.
    let r = call(
        &app,
        "POST",
        "/api/v1/client/domains",
        Some(
            json!({"name": tname, "kind": "transfer", "contact": contact, "auth_code": "GOOD-123"}),
        ),
        &cust.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK);
    let tid = r.body["domain"]["id"].as_str().unwrap().to_string();
    pay(
        &app,
        &admin,
        r.body["invoice_id"].as_str().unwrap(),
        &r.body["total"],
    )
    .await;
    pelty_api::domains::process(&state).await.unwrap();
    let r = call(
        &app,
        "GET",
        &format!("/api/v1/client/domains/{tid}"),
        None,
        &cust.h(),
    )
    .await;
    assert_eq!(r.body["domain"]["status"], "active");
    assert_eq!(r.body["domain"]["transfer_status"], "completed");
    assert!(r.body["domain"]["transfer_status_checked_at"].is_string());
    assert!(r.body["domain"].get("auth_code_sealed").is_none());

    // Pending / failed transfer polls via the native mock registrar.
    let mock = std::sync::Arc::new(pelty_addon_registrar_mock::mock::MockRegistrar::default());
    state.registrars.register_dyn(mock.clone());
    let pending_name = format!(
        "xfer-pending-{}.{tld}",
        &uuid::Uuid::new_v4().simple().to_string()[..6]
    );
    let r = call(
        &app,
        "POST",
        "/api/v1/client/domains",
        Some(json!({"name": pending_name, "kind": "transfer", "contact": contact, "auth_code": "GOOD-123"})),
        &cust.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let pid = r.body["domain"]["id"].as_str().unwrap().to_string();
    pay(
        &app,
        &admin,
        r.body["invoice_id"].as_str().unwrap(),
        &r.body["total"],
    )
    .await;
    let st = pelty_api::domains::process(&state).await.unwrap();
    assert!(st.transfers_pending >= 1, "{st:?}");
    let r = call(
        &app,
        "GET",
        &format!("/api/v1/client/domains/{pid}"),
        None,
        &cust.h(),
    )
    .await;
    assert_eq!(r.body["domain"]["status"], "transferring");
    assert_eq!(r.body["domain"]["transfer_status"], "pending");
    let r = call(
        &app,
        "POST",
        &format!("/api/v1/client/domains/{pid}/transfer-status"),
        None,
        &cust.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["domain"]["status"], "transferring");
    assert_eq!(r.body["domain"]["transfer_status"], "pending");
    mock.set_transfer_poll(&pending_name, "");
    let r = call(
        &app,
        "POST",
        &format!("/api/v1/admin/domains/{pid}/transfer-status"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["domain"]["status"], "active");
    assert_eq!(r.body["domain"]["transfer_status"], "completed");

    let fail_name = format!(
        "xfer-fail-{}.{tld}",
        &uuid::Uuid::new_v4().simple().to_string()[..6]
    );
    let r = call(
        &app,
        "POST",
        "/api/v1/client/domains",
        Some(json!({"name": fail_name, "kind": "transfer", "contact": contact, "auth_code": "GOOD-123"})),
        &cust.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let fid = r.body["domain"]["id"].as_str().unwrap().to_string();
    pay(
        &app,
        &admin,
        r.body["invoice_id"].as_str().unwrap(),
        &r.body["total"],
    )
    .await;
    let st = pelty_api::domains::process(&state).await.unwrap();
    assert!(st.failed >= 1, "{st:?}");
    let r = call(
        &app,
        "GET",
        &format!("/api/v1/admin/domains/{fid}"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(r.body["domain"]["status"], "failed");
    assert_eq!(r.body["domain"]["transfer_status"], "failed");

    let r = call(
        &app,
        "GET",
        &format!("/api/v1/admin/domains?q={tld}"),
        None,
        &admin.h(),
    )
    .await;
    assert!(r.body["total"].as_i64().unwrap() >= 3);
    let r = call(&app, "GET", "/api/v1/client/domains", None, &other.h()).await;
    assert_eq!(r.body["total"], 0);
    assert_eq!(
        call(
            &app,
            "DELETE",
            &format!("/api/v1/admin/tlds/{tld}/ron"),
            None,
            &admin.h()
        )
        .await
        .status,
        StatusCode::OK
    );
}
    let r = call(&app, "PUT", &format!("/api/v1/client/domains/{did}/contact"), Some(json!({"contact": {"name": "Ana P", "email": "ana2@example.test", "city": "Cluj"}, "privacy": true})), &cust.h()).await;
    // Grace/redemption end dates are stamped from expiry + TLD days (default 30/30).
    let exp = today - time::Duration::days(1);
        r.body["domain"]["grace_period_ends"],
        (exp + time::Duration::days(30)).to_string()
        r.body["domain"]["redemption_period_ends"],
        (exp + time::Duration::days(60)).to_string()
    assert!(r.body["domain"]["grace_period_ends"].is_null());
    assert!(r.body["domain"]["redemption_period_ends"].is_null());
    // EPP / transfer-out: registrar lock must be off first (WHMCS parity).
    assert_eq!(r.status, StatusCode::CONFLICT, "{:?}", r.body);
    assert_eq!(r.body["error"]["code"], "error.epp_locked");
        &format!("/api/v1/client/domains/{did}/addons"),
        Some(json!({"registrar_lock": false})),
    // Owner reveal: audited, emailed, stable mock code. Staff can reveal too.
        Some(json!({"email": true})),
    assert_eq!(r.body["emailed"], true);
    let epp_jobs: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM jobs WHERE kind = 'email.send' AND payload->>'template' = 'domain_epp_code'",
    .fetch_one(&state.pool)
    .await
    .unwrap();
    assert!(epp_jobs >= 1, "expected domain_epp_code email job");
        &format!("/api/v1/admin/domains/{did}/epp"),
        Some(json!({"email": false})),
    assert_eq!(r.body["emailed"], false);
        mails
            .any(|m| m.text.contains("MOCK-") && m.text.contains(&name)),
        "EPP code emailed"
        mails
            .filter(|m| m.subject.contains("expires") && m.text.contains(&name))
            .count(),
async fn domain_renewal_reminder_schedule() {
    let ah = admin.h();
        "/api/v1/admin/settings/domain-renewal-reminders",
        &ah,
    assert_eq!(r.body["enabled"], true);
    assert_eq!(r.body["days_before"], json!([30, 14, 7]));
            "/api/v1/admin/settings/domain-renewal-reminders",
            Some(json!({"enabled": true, "days_before": [0]})),
            &ah
        "/api/v1/admin/settings/domain-renewal-reminders",
        Some(json!({"enabled": true, "days_before": [14, 7, 7]})),
        &ah,
    assert_eq!(r.body["days_before"], json!([7, 14]));
    let uid: uuid::Uuid = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(&cust.email)
        .fetch_one(&state.pool)
    let cid = pelty_database::customers::id_for_user(&state.pool, uid)
        "rr-{}.test",
        &uuid::Uuid::new_v4().simple().to_string()[..8]
    let did: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO domains (customer_id, name, tld, kind, status, registrar, years, expires_on, contact) \
         VALUES ($1, $2, 'test', 'register', 'active', 'mock', 1, $3, '{}'::jsonb) RETURNING id",
    .bind(cid)
    .bind(&name)
    .bind(soon)
    assert!(st.reminders >= 1, "{st:?}");
    assert_eq!(again.reminders, 0, "one claim per threshold");
        "one domain_expiry mail"
    // Disabled schedule skips further domains.
        "/api/v1/admin/settings/domain-renewal-reminders",
        Some(json!({"enabled": false, "days_before": [7]})),
        &ah,
    sqlx::query("DELETE FROM domain_reminders WHERE domain_id = $1")
        .bind(did)
    let off = pelty_api::domains::daily(&state, today).await.unwrap();
    assert_eq!(off.reminders, 0, "disabled");
