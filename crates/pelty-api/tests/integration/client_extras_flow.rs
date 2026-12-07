use crate::common;
use axum::http::StatusCode;
use common::*;
use serde_json::json;

#[tokio::test]
async fn notes_fields_and_todos() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let staff = sess(&app, &st, "staff").await;
    let cust = sess(&app, &st, "customer").await;
    let cid = call(&app, "GET", "/api/v1/client/profile", None, &cust.h())
        .await
        .body["id"]
        .as_str()
        .unwrap()
        .to_string();

    // Notes: customer cannot touch them; empty note rejected.
    let np = format!("/api/v1/admin/customers/{cid}/notes");
    assert_eq!(
        call(&app, "POST", &np, Some(json!({"body": "x"})), &cust.h())
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(&app, "POST", &np, Some(json!({"body": "  "})), &admin.h())
            .await
            .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let r = call(
        &app,
        "POST",
        &np,
        Some(json!({"body": "VIP client", "sticky": true})),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let nid = r.body["id"].as_str().unwrap().to_string();
    let l = call(&app, "GET", &np, None, &admin.h()).await;
    assert_eq!(l.body["items"][0]["body"], "VIP client");
    assert_eq!(l.body["items"][0]["sticky"], true);
    assert!(l.body["items"][0]["pinned_at"].as_str().is_some());
    // Body-only edits must not clear the pin.
    assert_eq!(
        call(
            &app,
            "PUT",
            &format!("{np}/{nid}"),
            Some(json!({"body": "VIP"})),
            &admin.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    let after_edit = call(&app, "GET", &np, None, &admin.h()).await;
    assert_eq!(after_edit.body["items"][0]["body"], "VIP");
    assert_eq!(after_edit.body["items"][0]["sticky"], true);
    assert_eq!(
        call(&app, "DELETE", &format!("{np}/{nid}"), None, &admin.h())
            .await
            .status,
        StatusCode::OK
    );
    assert_eq!(
        call(&app, "DELETE", &format!("{np}/{nid}"), None, &admin.h())
            .await
            .status,
        StatusCode::NOT_FOUND
    );

    // Fields: a public dropdown and an admin-only text field.
    assert_eq!(
        call(
            &app,
            "POST",
            "/api/v1/admin/client-fields",
            Some(json!({"name": "x", "field_type": "dropdown"})),
            &admin.h()
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let r = call(&app, "POST", "/api/v1/admin/client-fields", Some(json!({"name": "Source", "field_type": "dropdown", "options": ["Google", "Friend"], "required": true})), &admin.h()).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let pubf = r.body["id"].as_str().unwrap().to_string();
    let r = call(
        &app,
        "POST",
        "/api/v1/admin/client-fields",
        Some(json!({"name": "Risk", "field_type": "text", "admin_only": true})),
        &admin.h(),
    )
    .await;
    let privf = r.body["id"].as_str().unwrap().to_string();

    let c = call(&app, "GET", "/api/v1/client/fields", None, &cust.h()).await;
    assert_eq!(c.status, StatusCode::OK);
    assert!(!c.body["fields"]
        .as_array()
        .unwrap()
        .iter()
        .any(|f| f["id"] == privf.as_str()));
    assert_eq!(
        call(
            &app,
            "PUT",
            "/api/v1/client/fields",
            Some(json!({"values": {pubf.clone(): "Spam"}})),
            &cust.h()
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        call(
            &app,
            "PUT",
            "/api/v1/client/fields",
            Some(json!({"values": {privf.clone(): "low"}})),
            &cust.h()
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        call(
            &app,
            "PUT",
            "/api/v1/client/fields",
            Some(json!({"values": {pubf.clone(): "Friend"}})),
            &cust.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    let fp = format!("/api/v1/admin/customers/{cid}/fields");
    assert_eq!(
        call(
            &app,
            "PUT",
            &fp,
            Some(json!({"values": {privf.clone(): "low"}})),
            &admin.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    let a = call(&app, "GET", &fp, None, &admin.h()).await;
    assert_eq!(a.body["values"][pubf.as_str()], "Friend");
    assert_eq!(a.body["values"][privf.as_str()], "low");
    let c = call(&app, "GET", "/api/v1/client/fields", None, &cust.h()).await;
    assert!(c.body["values"].get(privf.as_str()).is_none());
    assert_eq!(
        call(
            &app,
            "DELETE",
            &format!("/api/v1/admin/client-fields/{privf}"),
            None,
            &admin.h()
        )
        .await
        .status,
        StatusCode::OK
    );

    // Conditional fields: show/require by country and peer field (Lite-style).
    assert_eq!(
        call(
            &app,
            "PUT",
            "/api/v1/client/profile",
            Some(json!({"country": "RO"})),
            &cust.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    let r = call(
        &app,
        "POST",
        "/api/v1/admin/client-fields",
        Some(json!({
            "name": "Account type",
            "field_type": "dropdown",
            "options": ["Personal", "Business"]
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let typef = r.body["id"].as_str().unwrap().to_string();
    let r = call(
        &app,
        "POST",
        "/api/v1/admin/client-fields",
        Some(json!({
            "name": "CNP",
            "field_type": "text",
            "show_countries": ["RO"],
            "require_countries": ["RO"]
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let cnp = r.body["id"].as_str().unwrap().to_string();
    let r = call(
        &app,
        "POST",
        "/api/v1/admin/client-fields",
        Some(json!({
            "name": "VAT ID",
            "field_type": "text",
            "show_field_id": typef,
            "show_field_values": ["Business"],
            "require_field_id": typef,
            "require_field_values": ["Business"]
        })),
        &admin.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let vat = r.body["id"].as_str().unwrap().to_string();

    // RO customer: CNP required when visible.
    assert_eq!(
        call(
            &app,
            "PUT",
            "/api/v1/client/fields",
            Some(json!({"values": {cnp.clone(): ""}})),
            &cust.h()
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        call(
            &app,
            "PUT",
            "/api/v1/client/fields",
            Some(json!({"values": {cnp.clone(): "123", typef.clone(): "Personal"}})),
            &cust.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    // Peer-gated VAT is hidden for Personal; client may not set it.
    assert_eq!(
        call(
            &app,
            "PUT",
            "/api/v1/client/fields",
            Some(json!({"values": {vat.clone(): "RO12"}})),
            &cust.h()
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        call(
            &app,
            "PUT",
            "/api/v1/client/fields",
            Some(json!({"values": {typef.clone(): "Business"}})),
            &cust.h()
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        call(
            &app,
            "PUT",
            "/api/v1/client/fields",
            Some(json!({"values": {typef.clone(): "Business", vat.clone(): "RO99"}})),
            &cust.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    // Outside RO the CNP gate no longer applies; writing a hidden field is rejected.
    assert_eq!(
        call(
            &app,
            "PUT",
            "/api/v1/client/profile",
            Some(json!({"country": "US"})),
            &cust.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    assert_eq!(
        call(
            &app,
            "PUT",
            "/api/v1/client/fields",
            Some(json!({"values": {typef.clone(): "Personal"}})),
            &cust.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    assert_eq!(
        call(
            &app,
            "PUT",
            "/api/v1/client/fields",
            Some(json!({"values": {cnp.clone(): "x"}})),
            &cust.h()
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let listed = call(&app, "GET", "/api/v1/client/fields", None, &cust.h()).await;
    assert_eq!(listed.body["country"], "US");
    assert!(listed.body["fields"]
        .as_array()
        .unwrap()
        .iter()
        .any(|f| f["id"] == cnp.as_str() && f["show_countries"][0] == "RO"));
    assert!(listed.body["values"].get(cnp.as_str()).is_none());
    assert!(listed.body["values"].get(vat.as_str()).is_none());

    assert_eq!(
        call(
            &app,
            "POST",
            "/api/v1/admin/client-fields",
            Some(json!({
                "name": "Chain B",
                "field_type": "text",
                "show_field_id": typef,
                "show_field_values": ["NotAnOption"]
            })),
            &admin.h()
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        call(
            &app,
            "PUT",
            &format!("/api/v1/admin/client-fields/{typef}"),
            Some(json!({
                "name": "Account type",
                "field_type": "dropdown",
                "options": ["Personal", "Business"],
                "show_field_id": vat,
                "show_field_values": ["RO99"]
            })),
            &admin.h()
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );

    // To-dos: staff may manage; customer may not; bad status rejected.
    assert_eq!(
        call(
            &app,
            "POST",
            "/api/v1/admin/todos",
            Some(json!({"title": "Call"})),
            &cust.h()
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(
            &app,
            "POST",
            "/api/v1/admin/todos",
            Some(json!({"title": "Call", "status": "nope"})),
            &staff.h()
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let r = call(
        &app,
        "POST",
        "/api/v1/admin/todos",
        Some(json!({"title": "Call client", "due_date": "2030-01-02"})),
        &staff.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let tid = r.body["id"].as_str().unwrap().to_string();
    let open = call(
        &app,
        "GET",
        "/api/v1/admin/todos?status=open",
        None,
        &admin.h(),
    )
    .await;
    assert!(open.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|t| t["id"] == tid.as_str()));
    assert_eq!(
        call(
            &app,
            "PUT",
            &format!("/api/v1/admin/todos/{tid}"),
            Some(json!({"title": "Call client", "status": "done"})),
            &admin.h()
        )
        .await
        .status,
        StatusCode::OK
    );
    let open = call(
        &app,
        "GET",
        "/api/v1/admin/todos?status=open",
        None,
        &admin.h(),
    )
    .await;
    assert!(!open.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|t| t["id"] == tid.as_str()));
    assert_eq!(
        call(
            &app,
            "DELETE",
            &format!("/api/v1/admin/todos/{tid}"),
            None,
            &staff.h()
        )
        .await
        .status,
        StatusCode::OK
    );

    // Follow-ups linked to a client / ticket (WHMCS-style).
    const SUPPORT: &str = "00000000-0000-0000-0002-000000000001";
    let tk = call(
        &app,
        "POST",
        "/api/v1/client/tickets",
        Some(json!({"department_id": SUPPORT, "subject": "Follow up please", "body": "Need a callback"})),
        &cust.h(),
    )
    .await;
    assert_eq!(tk.status, StatusCode::OK, "{:?}", tk.body);
    let ticket_id = tk.body["ticket"]["id"].as_str().unwrap().to_string();
    let ticket_number = tk.body["ticket"]["number"].as_i64().unwrap();

    assert_eq!(
        call(
            &app,
            "POST",
            "/api/v1/admin/todos",
            Some(json!({"title": "Call VIP", "customer_id": uuid::Uuid::new_v4()})),
            &admin.h()
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    // ticket_id alone infers the client; matching customer_id is accepted.
    let r = call(
        &app,
        "POST",
        "/api/v1/admin/todos",
        Some(json!({
            "title": "Call about ticket",
            "due_date": "2031-02-03",
            "customer_id": cid,
            "ticket_id": ticket_id
        })),
        &staff.h(),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let linked = r.body["id"].as_str().unwrap().to_string();
    let by_client = call(
        &app,
        "GET",
        &format!("/api/v1/admin/todos?customer_id={cid}&status=open"),
        None,
        &admin.h(),
    )
    .await;
    assert_eq!(by_client.status, StatusCode::OK);
    let item = by_client.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == linked)
        .expect("linked todo listed for client");
    assert_eq!(item["customer_id"], cid);
    assert_eq!(item["ticket_id"], ticket_id);
    assert_eq!(item["ticket_number"], ticket_number);
    let by_ticket = call(
        &app,
        "GET",
        &format!("/api/v1/admin/todos?ticket_id={ticket_id}"),
        None,
        &admin.h(),
    )
    .await;
    assert!(by_ticket.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|t| t["id"] == linked));
    // Wrong customer for this ticket is rejected.
    let other = sess(&app, &st, "customer").await;
    let other_cid = call(&app, "GET", "/api/v1/client/profile", None, &other.h())
        .await
        .body["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        call(
            &app,
            "POST",
            "/api/v1/admin/todos",
            Some(
                json!({"title": "Wrong client", "customer_id": other_cid, "ticket_id": ticket_id})
            ),
            &admin.h()
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
}

#[tokio::test]
async fn pinned_notes_float_to_top_via_pin_endpoint() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let cust = sess(&app, &st, "customer").await;
    let cid = call(&app, "GET", "/api/v1/client/profile", None, &cust.h())
        .await
        .body["id"]
        .as_str()
        .unwrap()
        .to_string();
    let np = format!("/api/v1/admin/customers/{cid}/notes");

    let older = call(
        &app,
        "POST",
        &np,
        Some(json!({"body": "older unpinned"})),
        &admin.h(),
    )
    .await;
    assert_eq!(older.status, StatusCode::OK, "{:?}", older.body);
    let older_id = older.body["id"].as_str().unwrap().to_string();

    let newer = call(
        &app,
        "POST",
        &np,
        Some(json!({"body": "newer unpinned"})),
        &admin.h(),
    )
    .await;
    assert_eq!(newer.status, StatusCode::OK, "{:?}", newer.body);
    let newer_id = newer.body["id"].as_str().unwrap().to_string();

    let listed = call(&app, "GET", &np, None, &admin.h()).await;
    assert_eq!(listed.body["items"][0]["id"], newer_id);
    assert_eq!(listed.body["items"][1]["id"], older_id);

    let pin = call(
        &app,
        "PUT",
        &format!("{np}/{older_id}/pin"),
        Some(json!({"sticky": true})),
        &admin.h(),
    )
    .await;
    assert_eq!(pin.status, StatusCode::OK, "{:?}", pin.body);
    assert_eq!(pin.body["sticky"], true);

    let pinned_first = call(&app, "GET", &np, None, &admin.h()).await;
    assert_eq!(pinned_first.body["items"][0]["id"], older_id);
    assert_eq!(pinned_first.body["items"][0]["sticky"], true);
    assert!(pinned_first.body["items"][0]["pinned_at"]
        .as_str()
        .is_some());
    assert_eq!(pinned_first.body["items"][1]["id"], newer_id);
    assert_eq!(pinned_first.body["items"][1]["sticky"], false);

    let unpin = call(
        &app,
        "PUT",
        &format!("{np}/{older_id}/pin"),
        Some(json!({"sticky": false})),
        &admin.h(),
    )
    .await;
    assert_eq!(unpin.status, StatusCode::OK, "{:?}", unpin.body);
    let restored = call(&app, "GET", &np, None, &admin.h()).await;
    assert_eq!(restored.body["items"][0]["id"], newer_id);
    assert_eq!(restored.body["items"][1]["sticky"], false);
    assert!(restored.body["items"][1]["pinned_at"].is_null());
}

#[tokio::test]
async fn pinned_notes_float_to_top_via_pin_endpoint() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let cust = sess(&app, &st, "customer").await;
    let cid = call(&app, "GET", "/api/v1/client/profile", None, &cust.h())
        .await
        .body["id"]
        .as_str()
        .unwrap()
        .to_string();
    let np = format!("/api/v1/admin/customers/{cid}/notes");

    let older = call(
        &app,
        "POST",
        &np,
        Some(json!({"body": "older unpinned"})),
        &admin.h(),
    )
    .await;
    assert_eq!(older.status, StatusCode::OK, "{:?}", older.body);
    let older_id = older.body["id"].as_str().unwrap().to_string();

    let newer = call(
        &app,
        "POST",
        &np,
        Some(json!({"body": "newer unpinned"})),
        &admin.h(),
    )
    .await;
    assert_eq!(newer.status, StatusCode::OK, "{:?}", newer.body);
    let newer_id = newer.body["id"].as_str().unwrap().to_string();

    let listed = call(&app, "GET", &np, None, &admin.h()).await;
    assert_eq!(listed.body["items"][0]["id"], newer_id);
    assert_eq!(listed.body["items"][1]["id"], older_id);

    let pin = call(
        &app,
        "PUT",
        &format!("{np}/{older_id}/pin"),
        Some(json!({"sticky": true})),
        &admin.h(),
    )
    .await;
    assert_eq!(pin.status, StatusCode::OK, "{:?}", pin.body);
    assert_eq!(pin.body["sticky"], true);

    let pinned_first = call(&app, "GET", &np, None, &admin.h()).await;
    assert_eq!(pinned_first.body["items"][0]["id"], older_id);
    assert_eq!(pinned_first.body["items"][0]["sticky"], true);
    assert!(pinned_first.body["items"][0]["pinned_at"]
        .as_str()
        .is_some());
    assert_eq!(pinned_first.body["items"][1]["id"], newer_id);
    assert_eq!(pinned_first.body["items"][1]["sticky"], false);

    let unpin = call(
        &app,
        "PUT",
        &format!("{np}/{older_id}/pin"),
        Some(json!({"sticky": false})),
        &admin.h(),
    )
    .await;
    assert_eq!(unpin.status, StatusCode::OK, "{:?}", unpin.body);
    let restored = call(&app, "GET", &np, None, &admin.h()).await;
    assert_eq!(restored.body["items"][0]["id"], newer_id);
    assert_eq!(restored.body["items"][1]["sticky"], false);
    assert!(restored.body["items"][1]["pinned_at"].is_null());
}

#[tokio::test]
async fn later_pin_ranks_above_earlier_among_sticky_notes() {
    let (app, st) = app().await;
    let admin = sess(&app, &st, "admin").await;
    let cust = sess(&app, &st, "customer").await;
    let cid = call(&app, "GET", "/api/v1/client/profile", None, &cust.h())
        .await
        .body["id"]
        .as_str()
        .unwrap()
        .to_string();
    let np = format!("/api/v1/admin/customers/{cid}/notes");
    let a = call(&app, "POST", &np, Some(json!({"body": "a"})), &admin.h())
        .await
        .body["id"]
        .as_str()
        .unwrap()
        .to_string();
    let b = call(&app, "POST", &np, Some(json!({"body": "b"})), &admin.h())
        .await
        .body["id"]
        .as_str()
        .unwrap()
        .to_string();
    for id in [&a, &b] {
        assert_eq!(
            call(
                &app,
                "PUT",
                &format!("{np}/{id}/pin"),
                Some(json!({"sticky": true})),
                &admin.h()
            )
            .await
            .status,
            StatusCode::OK
        );
    }
    let items = call(&app, "GET", &np, None, &admin.h()).await.body["items"].clone();
    assert_eq!(items[0]["id"], b);
    assert_eq!(items[1]["id"], a);
    assert!(items[0]["pinned_at"].as_str() >= items[1]["pinned_at"].as_str());
}
