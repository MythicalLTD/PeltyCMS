//! Domains: client search/order/manage, admin TLD pricing and domain admin
//! (`services.manage`). Registrar work runs in the `domains.*` jobs.
use crate::error::ApiResult;
use crate::extract::{perms, CurrentUser, RequirePermission};
use crate::routes::customers::customer_for;
use crate::routes::{paged, ListQuery};
use crate::AppState;
use axum::extract::{Path, Query, State};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use pelty_core::AppError;
use pelty_database::audit;
use pelty_database::domains::{self as db, Domain, NewOrder, Tld};
use pelty_provisioning::registrar::{Contact, DnsZoneRecord, RegistrarError};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use uuid::Uuid;

/// Soft registrar push: `Unsupported` is ignored (local DB still updates).
async fn reg_ok(r: Result<(), RegistrarError>) -> ApiResult<()> {
    match r {
        Ok(()) | Err(RegistrarError::Unsupported) => Ok(()),
        Err(_) => Err(AppError::Validation("error.registrar_rejected").into()),
    }
}

async fn push_lock(s: &AppState, d: &Domain, locked: bool) -> ApiResult<()> {
    if d.status != "active" {
        return Ok(());
    }
    let Some(reg) = crate::addons::registrar(s, &d.registrar).await? else {
        return Ok(());
    };
    reg_ok(reg.set_lock(&d.name, locked).await).await
}

async fn push_privacy(s: &AppState, d: &Domain, enabled: bool) -> ApiResult<()> {
    if d.status != "active" {
        return Ok(());
    }
    let Some(reg) = crate::addons::registrar(s, &d.registrar).await? else {
        return Ok(());
    };
    reg_ok(reg.set_id_protection(&d.name, enabled).await).await
}

async fn push_dns(s: &AppState, d: &Domain, records: &[db::DnsRecord]) -> ApiResult<()> {
    if d.status != "active" || !d.dns_management {
        return Ok(());
    }
    let Some(reg) = crate::addons::registrar(s, &d.registrar).await? else {
        return Ok(());
    };
    let zone: Vec<DnsZoneRecord> = records
        .iter()
        .map(|r| DnsZoneRecord {
            rtype: r.rtype.clone(),
            host: r.host.clone(),
            value: r.value.clone(),
            ttl: r.ttl.max(0) as u32,
            priority: r.priority.map(|p| p.max(0) as u32),
        })
        .collect();
    reg_ok(reg.replace_dns(&d.name, &zone).await).await
}

/// DNS types the registrar/DNS host can publish. Cloudflare rejects URL/FRAME.
fn dns_types_for(registrar: &str) -> &'static [&'static str] {
    match registrar {
        "cloudflare" => &["A", "AAAA", "CNAME", "MX", "TXT", "SRV", "CAA", "NS"],
        _ => db::DNS_TYPES,
    }
}

fn is_dns_host(registrar: &str) -> bool {
    matches!(registrar, "cloudflare")
}

/// Pull remote zone into the local `domain_dns_records` table.
async fn pull_dns(s: &AppState, d: &Domain) -> ApiResult<Vec<db::DnsRecord>> {
    let Some(reg) = crate::addons::registrar(s, &d.registrar).await? else {
        return Err(AppError::Validation("error.registrar_rejected").into());
    };
    let remote = match reg.get_dns(&d.name).await {
        Ok(v) => v,
        Err(RegistrarError::Unsupported) => {
            return Err(AppError::Validation("error.registrar_rejected").into());
        }
        Err(_) => return Err(AppError::Validation("error.registrar_rejected").into()),
    };
    let allowed = dns_types_for(&d.registrar);
    let mapped: Vec<db::DnsRecord> = remote
        .into_iter()
        .filter(|r| allowed.iter().any(|t| t.eq_ignore_ascii_case(&r.rtype)))
        .map(|r| db::DnsRecord {
            id: Uuid::nil(),
            rtype: r.rtype,
            host: r.host,
            value: r.value,
            ttl: r.ttl as i32,
            priority: r.priority.map(|p| p as i32),
        })
        .collect();
    Ok(s.domains().replace_dns(d.id, &mapped).await?)
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/client/domains/tlds", get(client_tlds))
        .route(
            "/admin/settings/domain-defaults",
            get(get_defaults).put(put_defaults),
        )
        .route(
            "/admin/settings/domain-renewal-reminders",
            get(get_renewal_reminders).put(put_renewal_reminders),
        )
        .route("/client/domains/check", get(client_check))
        .route("/client/domains", get(client_list).post(client_order))
        .route("/client/domains/{id}", get(client_get))
        .route("/client/domains/{id}/nameservers", put(client_ns))
        .route("/client/domains/{id}/contact", put(client_contact))
        .route(
            "/client/domains/{id}/contact/sync",
            post(client_contact_sync),
        )
        .route("/client/domains/{id}/auto-renew", put(client_auto_renew))
        .route("/client/domains/{id}/renew", post(client_renew))
        .route("/client/domains/{id}/epp", post(client_epp))
        .route("/admin/tlds", get(admin_tlds).put(admin_tld_upsert))
        .route(
            "/admin/tlds/{tld}/{currency}",
            axum::routing::delete(admin_tld_delete),
        )
        .route("/admin/registrars", get(admin_registrars))
        .route("/admin/domains", get(admin_list))
        .route("/admin/domains/run", post(admin_run))
        .route("/admin/domains/{id}", get(admin_get).patch(admin_update))
        .route("/admin/domains/{id}/sync", post(admin_sync))
        .route("/admin/domains/{id}/contact/sync", post(admin_contact_sync))
        .route("/admin/domains/{id}/epp", post(admin_epp))
        .route(
            "/client/domains/{id}/dns",
            get(client_dns).put(client_dns_put),
        )
        .route("/client/domains/{id}/dns/sync", post(client_dns_sync))
        .route("/client/domains/{id}/addons", put(client_addons))
        .route("/client/domains/bulk", post(client_bulk))
        .route("/admin/domains/{id}/dns", get(admin_dns).put(admin_dns_put))
        .route("/admin/domains/{id}/dns/sync", post(admin_dns_sync))
        .route("/admin/domains/bulk", post(admin_bulk))
        .route("/admin/tlds/bulk-adjust", post(admin_tld_adjust))
        .route("/admin/tlds/bulk-edit", post(admin_tld_bulk_edit))
        .route("/admin/tlds/copy-currency", post(admin_tld_copy))
        .route("/public/domains/tlds", get(public_tlds))
        .route("/public/domains/check", get(public_check))
        .route("/public/domains/whois", get(public_whois))
        .route(
            "/public/domains/verify-registrant",
            post(public_verify_registrant),
        )
        .route(
            "/client/domains/{id}/registrant-verification/resend",
            post(client_rv_resend),
        )
        .route(
            "/admin/domains/{id}/registrant-verification",
            post(admin_rv_action),
        )
        .route(
            "/admin/settings/registrant-verification",
            get(admin_rv_settings).put(admin_rv_settings_put),
        )
}

fn validate_contact(c: &Contact) -> ApiResult<Value> {
    let email_ok = c.email.contains('@') && c.email.len() <= 254;
    if c.name.trim().is_empty() || c.name.len() > 200 || !email_ok || c.country.len() > 2 {
        return Err(AppError::Validation("error.invalid_contact").into());
    }
    let long = [
        &c.organization,
        &c.phone,
        &c.address,
        &c.city,
        &c.postal_code,
    ]
    .iter()
    .any(|f| f.len() > 300);
    if long {
        return Err(AppError::Validation("error.invalid_contact").into());
    }
    Ok(serde_json::to_value(c).map_err(AppError::internal)?)
}

async fn currency_of(s: &AppState, cid: Uuid) -> ApiResult<String> {
    Ok(s.clients()
        .get(cid)
        .await?
        .ok_or(AppError::NotFound)?
        .currency)
}

async fn detail(s: &AppState, d: Domain) -> ApiResult<Json<Value>> {
    let renewals = s.domains().renewals(d.id).await?;
    let rv = pelty_database::registrant_verify::get(&s.pool, d.id).await?;
    Ok(Json(
        json!({ "domain": d, "renewals": renewals, "registrant_verification": rv }),
    ))
}

async fn paged_domains_with_verify(
    s: &AppState,
    items: Vec<Domain>,
    page: i64,
    per: i64,
    total: i64,
) -> ApiResult<Json<Value>> {
    let ids: Vec<Uuid> = items.iter().map(|d| d.id).collect();
    let sums = pelty_database::registrant_verify::list_summaries(&s.pool, &ids).await?;
    let by_id: HashMap<Uuid, _> = sums.into_iter().map(|r| (r.domain_id, r)).collect();
    let rows: Vec<Value> = items
        .into_iter()
        .map(|d| {
            let mut row = serde_json::to_value(&d).map_err(AppError::internal)?;
            if let Some(sum) = by_id.get(&d.id) {
                row["registrant_verification"] = json!({
                    "status": sum.status,
                    "pending_suspension": sum.pending_suspension,
                });
            }
            Ok(row)
        })
        .collect::<Result<_, AppError>>()?;
    Ok(Json(paged(rows, page, per, total)))
}

#[utoipa::path(get, path = "/api/v1/client/domains/tlds", responses((status = 200)))]
pub async fn client_tlds(State(s): State<AppState>, u: CurrentUser) -> ApiResult<Json<Value>> {
    let c = customer_for(&s, &u, "domains").await?;
    let cur = currency_of(&s, c).await?;
    Ok(Json(
        json!({ "items": s.domains().tlds(true, Some(&cur)).await?, "currency": cur }),
    ))
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct CheckQuery {
    pub name: String,
}

#[utoipa::path(get, path = "/api/v1/client/domains/check", params(CheckQuery), responses((status = 200), (status = 422)))]
pub async fn client_check(
    State(s): State<AppState>,
    u: CurrentUser,
    headers: axum::http::HeaderMap,
    Query(q): Query<CheckQuery>,
) -> ApiResult<Json<Value>> {
    crate::captcha::require(&s, &headers, "domain_lookup", u.ip.as_deref()).await?;
    let c = customer_for(&s, &u, "domains").await?;
    let cur = currency_of(&s, c).await?;
    let (name, tld) = db::normalize(&q.name)?;
    let Some(t) = s.domains().tld(&tld, &cur).await?.filter(|t| t.active) else {
        return Ok(Json(
            json!({ "name": name, "tld": tld, "supported": false, "available": false }),
        ));
    };
    let reg = crate::addons::registrar(&s, &t.registrar)
        .await?
        .ok_or(AppError::Validation("error.registrar_unavailable"))?;
    let available = !s.domains().name_taken(&name).await?
        && reg
            .available(&name)
            .await
            .map_err(|_| AppError::Validation("error.registrar_unavailable"))?;
    let premium = if available {
        premium_for(&s, reg.as_ref(), &name, &cur, t.allow_premium).await
    } else {
        Ok(None)
    };
    let (premium, premium_error) = match premium {
        Ok(p) => (p, None),
        Err(AppError::Validation(k)) => (None, Some(k)),
        Err(e) => return Err(e.into()),
    };
    Ok(Json(
        json!({ "name": name, "tld": tld, "supported": true, "available": available && premium_error.is_none(), "pricing": t,
        "premium": premium.map(|(r, n)| json!({ "register_price": r, "renew_price": n })), "premium_error": premium_error }),
    ))
}

/// Premium sell prices (register, renew) for `name`, per the premium settings
/// and the TLD's `allow_premium` flag.
async fn premium_for(
    s: &AppState,
    reg: &dyn pelty_provisioning::registrar::RegistrarModule,
    name: &str,
    cur: &str,
    allow_premium: bool,
) -> Result<Option<(rust_decimal::Decimal, rust_decimal::Decimal)>, AppError> {
    let q = reg
        .premium_price(name)
        .await
        .map_err(|_| AppError::Validation("error.registrar_unavailable"))?;
    if q.is_some() && !allow_premium {
        return Err(AppError::Validation("error.domain_premium_disabled"));
    }
    let p = pelty_database::domain_pricing::premium_settings(&s.pool).await?;
    pelty_database::domain_pricing::premium_quote(
        &p,
        cur,
        q.as_ref()
            .map(|q| (q.currency.as_str(), q.register.as_str(), q.renew.as_str())),
    )
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct OrderBody {
    pub name: String,
    /// `register` or `transfer`.
    pub kind: String,
    #[serde(default = "one")]
    pub years: i32,
    #[serde(default)]
    pub nameservers: Vec<String>,
    #[schema(value_type = Object)]
    pub contact: Contact,
    #[serde(default)]
    pub privacy: bool,
    #[serde(default)]
    pub dns_management: bool,
    /// EPP code (transfers only); sealed at rest.
    #[serde(default)]
    pub auth_code: String,
    /// Promo code valid for domains.
    #[serde(default)]
    pub coupon: Option<String>,
    /// Claim the free domain of this service or pending order item.
    #[serde(default)]
    pub free_service_id: Option<Uuid>,
    #[serde(default)]
    pub free_order_item_id: Option<Uuid>,
    /// Values for the TLD's additional fields.
    #[serde(default)]
    #[schema(value_type = Object)]
    pub extra_fields: Value,
}

fn one() -> i32 {
    1
}

#[utoipa::path(post, path = "/api/v1/client/domains", request_body = OrderBody, responses((status = 200), (status = 409), (status = 422)))]
pub async fn client_order(
    State(s): State<AppState>,
    u: CurrentUser,
    Json(b): Json<OrderBody>,
) -> ApiResult<Json<Value>> {
    let c = customer_for(&s, &u, "domains").await?;
    pelty_database::kyc::ensure_can_order(&s.pool, c).await?;
    pelty_database::users::ensure_verified_for_order(&s.pool, c).await?;
    if b.kind != "register" && b.kind != "transfer" {
        return Err(AppError::Validation("error.validation").into());
    }
    let cur = currency_of(&s, c).await?;
    let (name, tld) = db::normalize(&b.name)?;
    let t = s
        .domains()
        .tld(&tld, &cur)
        .await?
        .filter(|t| t.active)
        .ok_or(AppError::Validation("error.tld_unsupported"))?;
    let defaults = pelty_database::domain_defaults::get(&s.pool).await?;
    let mut ns = db::normalize_ns(&b.nameservers)?;
    if ns.is_empty() {
        ns = defaults.nameservers.clone();
    }
    let contact = validate_contact(&b.contact)?;
    if s.domains().name_taken(&name).await? {
        return Err(AppError::Conflict("error.domain_taken").into());
    }
    let reg = crate::addons::registrar(&s, &t.registrar)
        .await?
        .ok_or(AppError::Validation("error.registrar_unavailable"))?;
    let sealed = if b.kind == "transfer" {
        let code = b.auth_code.trim();
        if (code.is_empty() && t.epp_required) || code.len() > 64 {
            return Err(AppError::Validation("error.auth_code_required").into());
        }
        let sb = s
            .secret_box
            .as_ref()
            .ok_or(AppError::Validation("error.encryption_not_configured"))?;
        Some(sb.seal(code.as_bytes()))
    } else {
        if !reg
            .available(&name)
            .await
            .map_err(|_| AppError::Validation("error.registrar_unavailable"))?
        {
            return Err(AppError::Conflict("error.domain_taken").into());
        }
        None
    };
    let extra = pelty_database::domain_pricing::validate_extra(
        &pelty_database::domain_pricing::tld_fields(&s.pool, &tld).await?,
        &b.extra_fields,
    )?;
    let allow_premium = t.allow_premium;
    let mut t = t;
    let premium_renew = if b.kind == "register" {
        match premium_for(&s, reg.as_ref(), &name, &cur, allow_premium).await? {
            Some((r, n)) => {
                t.register_price = r;
                t.renew_price = n;
                Some(n)
            }
            None => None,
        }
    } else {
        None
    };
    // Cancel-only pre-event: refuse a registration or transfer.
    crate::addon_ext::pre_event(&s, "domain.before_order", json!({ "customer_id": c, "name": name, "tld": t.tld, "kind": b.kind, "years": b.years, "privacy": b.privacy, "dns_management": b.dns_management })).await?;
    let (d, inv) = s
        .domains()
        .create_order(NewOrder {
            premium_renew,
            extra_fields: extra,
            customer_id: c,
            name: &name,
            tld: &t,
            kind: &b.kind,
            years: b.years,
            nameservers: &ns,
            contact: &contact,
            privacy: b.privacy,
            dns_management: b.dns_management,
            auth_code_sealed: sealed,
            coupon: b.coupon.as_deref(),
            free_service: b.free_service_id,
            free_order_item: b.free_order_item_id,
        })
        .await?;
    if b.dns_management && !defaults.dns_template.is_empty() {
        s.domains()
            .replace_dns(d.id, &defaults.records_for(&d.name))
            .await?;
    }
    audit::record(
        &s.pool,
        Some(u.user_id),
        "domain.ordered",
        Some(&d.id.to_string()),
        u.ip.as_deref(),
        json!({ "name": d.name, "kind": d.kind }),
    )
    .await?;
    s.emit(pelty_extensions::events::DomainEvent::new("domain.ordered", json!({ "domain_id": d.id, "customer_id": c, "name": d.name, "kind": d.kind, "invoice_id": inv.id })));
    Ok(Json(
        json!({ "domain": d, "invoice_id": inv.id, "total": inv.total }),
    ))
}

#[utoipa::path(get, path = "/api/v1/client/domains", params(ListQuery), responses((status = 200)))]
pub async fn client_list(
    State(s): State<AppState>,
    u: CurrentUser,
    Query(q): Query<ListQuery>,
) -> ApiResult<Json<Value>> {
    let c = customer_for(&s, &u, "domains").await?;
    let (limit, offset, page, per) = q.bounds();
    let (items, total) = s
        .domains()
        .list(Some(c), q.status(), q.q(), limit, offset)
        .await?;
    paged_domains_with_verify(&s, items, page, per, total).await
}

#[utoipa::path(get, path = "/api/v1/client/domains/{id}", responses((status = 200), (status = 404)))]
pub async fn client_get(
    State(s): State<AppState>,
    u: CurrentUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let c = customer_for(&s, &u, "domains").await?;
    let d = s.domains().get_owned(id, c).await?;
    detail(&s, d).await
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct NsBody {
    pub nameservers: Vec<String>,
}

async fn apply_ns(s: &AppState, d: &Domain, ns: &[String]) -> ApiResult<()> {
    if d.status == "active" {
        let reg = crate::addons::registrar(s, &d.registrar)
            .await?
            .ok_or(AppError::Validation("error.registrar_unavailable"))?;
        reg.set_nameservers(&d.name, ns)
            .await
            .map_err(|_| AppError::Validation("error.registrar_rejected"))?;
    } else if d.status != "pending" {
        return Err(AppError::Validation("error.domain_not_active").into());
    }
    s.domains().set_nameservers(d.id, ns).await?;
    Ok(())
}

#[utoipa::path(put, path = "/api/v1/client/domains/{id}/nameservers", request_body = NsBody, responses((status = 200), (status = 422)))]
pub async fn client_ns(
    State(s): State<AppState>,
    u: CurrentUser,
    Path(id): Path<Uuid>,
    Json(b): Json<NsBody>,
) -> ApiResult<Json<Value>> {
    let c = customer_for(&s, &u, "domains").await?;
    let d = s.domains().get_owned(id, c).await?;
    let ns = db::normalize_ns(&b.nameservers)?;
    // Pre-event: addons may veto or rewrite the nameserver list (re-validated).
    let pre = crate::addon_ext::pre_event(
        &s,
        "domain.before_nameservers",
        json!({ "domain_id": id, "name": d.name, "nameservers": ns, "by_staff": false }),
    )
    .await?;
    let ns = match pre
        .get("nameservers")
        .and_then(|v| serde_json::from_value::<Vec<String>>(v.clone()).ok())
    {
        Some(v) if v != ns => db::normalize_ns(&v)?,
        _ => ns,
    };
    apply_ns(&s, &d, &ns).await?;
    let out = detail(&s, s.domains().get_owned(id, c).await?).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "domain.nameservers_changed",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({ "nameservers": ns }),
    )
    .await?;
    s.emit(pelty_extensions::events::DomainEvent::new(
        "domain.nameservers_changed",
        json!({ "domain_id": id, "nameservers": ns }),
    ));
    Ok(out)
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct ContactBody {
    #[schema(value_type = Object)]
    pub contact: Contact,
    #[serde(default)]
    pub privacy: bool,
}

#[utoipa::path(put, path = "/api/v1/client/domains/{id}/contact", request_body = ContactBody, responses((status = 200), (status = 422)))]
pub async fn client_contact(
    State(s): State<AppState>,
    u: CurrentUser,
    Path(id): Path<Uuid>,
    Json(b): Json<ContactBody>,
) -> ApiResult<Json<Value>> {
    let c = customer_for(&s, &u, "domains").await?;
    let d = s.domains().get_owned(id, c).await?;
    let v = validate_contact(&b.contact)?;
    if d.status == "active" {
        let reg = crate::addons::registrar(&s, &d.registrar)
            .await?
            .ok_or(AppError::Validation("error.registrar_unavailable"))?;
        reg.set_contact(&d.name, &b.contact)
            .await
            .map_err(|_| AppError::Validation("error.registrar_rejected"))?;
    }
    s.domains().set_contact(id, &v, b.privacy).await?;
    let after = s.domains().get_owned(id, c).await?;
    crate::registrant_verify::contact_changed(
        &s,
        &d,
        &after,
        time::OffsetDateTime::now_utc().date(),
    )
    .await?;
    let out = detail(&s, s.domains().get_owned(id, c).await?).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "domain.contact_changed",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({}),
    )
    .await?;
    s.emit(pelty_extensions::events::DomainEvent::new(
        "domain.contact_changed",
        json!({ "domain_id": id }),
    ));
    Ok(out)
}

/// Pull the registrar's WHOIS / registrant contact into the local domain row.
#[utoipa::path(post, path = "/api/v1/client/domains/{id}/contact/sync", responses((status = 200), (status = 422)))]
pub async fn client_contact_sync(
    State(s): State<AppState>,
    u: CurrentUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let c = customer_for(&s, &u, "domains").await?;
    let d = s.domains().get_owned(id, c).await?;
    sync_contact_one(&s, &d).await?;
    record_contact_synced(&s, id, Some(u.user_id), u.ip.as_deref(), false).await?;
    detail(&s, s.domains().get_owned(id, c).await?).await
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct AutoRenewBody {
    pub auto_renew: bool,
}

#[utoipa::path(put, path = "/api/v1/client/domains/{id}/auto-renew", request_body = AutoRenewBody, responses((status = 200)))]
pub async fn client_auto_renew(
    State(s): State<AppState>,
    u: CurrentUser,
    Path(id): Path<Uuid>,
    Json(b): Json<AutoRenewBody>,
) -> ApiResult<Json<Value>> {
    let c = customer_for(&s, &u, "domains").await?;
    s.domains().get_owned(id, c).await?;
    s.domains().set_auto_renew(id, b.auto_renew).await?;
    let out = detail(&s, s.domains().get_owned(id, c).await?).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "domain.auto_renew_set",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({ "auto_renew": b.auto_renew }),
    )
    .await?;
    s.emit(pelty_extensions::events::DomainEvent::new(
        "domain.auto_renew_changed",
        json!({ "domain_id": id, "auto_renew": b.auto_renew }),
    ));
    Ok(out)
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct EppBody {
    /// Email the code to the domain owner (WHMCS DomainRequestEPPCode parity).
    /// Defaults to true when the body is omitted or the field is absent.
    #[serde(default = "epp_email_default")]
    pub email: bool,
}

impl Default for EppBody {
    fn default() -> Self {
        Self { email: true }
    }
}

fn epp_email_default() -> bool {
    true
}

/// Pull the transfer-out (EPP) auth code from the registrar. Active unlocked
/// domains only — a registrar lock must be cleared first (transfer-out flow).
async fn fetch_epp(s: &AppState, d: &Domain) -> ApiResult<String> {
    if d.status != "active" {
        return Err(AppError::Validation("error.domain_not_active").into());
    }
    if d.registrar_lock {
        return Err(AppError::Conflict("error.epp_locked").into());
    }
    let reg = crate::addons::registrar(s, &d.registrar)
        .await?
        .ok_or(AppError::Validation("error.registrar_unavailable"))?;
    let code = reg
        .epp_code(&d.name)
        .await
        .map_err(|_| AppError::Validation("error.registrar_rejected"))?;
    code.ok_or(AppError::Conflict("error.epp_unsupported").into())
}

/// Queue the sensitive EPP email when a recipient is available.
async fn email_epp(s: &AppState, d: &Domain, code: &str) -> ApiResult<bool> {
    let Some((to, locale, name)) = crate::domains::recipient_pub(s, d).await? else {
        return Ok(false);
    };
    let link = format!(
        "{}/domains/{}",
        s.cfg.public_url.trim_end_matches('/'),
        d.id
    );
    crate::mail::enqueue(
        s,
        "domain_epp_code",
        &locale,
        &to,
        crate::mail::vars(&[
            ("name", &name),
            ("domain", &d.name),
            ("code", code),
            ("link", &link),
        ]),
    )
    .await?;
    Ok(true)
}

/// Reveal the transfer-out (EPP) code. Audited; owner only, active unlocked domains.
#[utoipa::path(post, path = "/api/v1/client/domains/{id}/epp", request_body = EppBody, responses((status = 200), (status = 409), (status = 422)))]
pub async fn client_epp(
    State(s): State<AppState>,
    u: CurrentUser,
    Path(id): Path<Uuid>,
    body: Option<Json<EppBody>>,
) -> ApiResult<Json<Value>> {
    let b = body.map(|Json(b)| b).unwrap_or_default();
    let c = customer_for(&s, &u, "domains").await?;
    let d = s.domains().get_owned(id, c).await?;
    let code = fetch_epp(&s, &d).await?;
    let emailed = if b.email {
        email_epp(&s, &d, &code).await?
    } else {
        false
    };
    audit::record(
        &s.pool,
        Some(u.user_id),
        "domain.epp_revealed",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({ "emailed": emailed }),
    )
    .await?;
    s.emit(pelty_extensions::events::DomainEvent::new(
        "domain.epp_revealed",
        json!({ "domain_id": id, "by": u.user_id, "emailed": emailed }),
    ));
    Ok(Json(json!({ "code": code, "emailed": emailed })))
}

/// Staff reveal of the transfer-out (EPP) code. Audited; emails the owner by default.
#[utoipa::path(post, path = "/api/v1/admin/domains/{id}/epp", request_body = EppBody, responses((status = 200), (status = 409), (status = 422)))]
pub async fn admin_epp(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::ServicesManage>,
    Path(id): Path<Uuid>,
    body: Option<Json<EppBody>>,
) -> ApiResult<Json<Value>> {
    let b = body.map(|Json(b)| b).unwrap_or_default();
    let d = s.domains().get(id).await?.ok_or(AppError::NotFound)?;
    let code = fetch_epp(&s, &d).await?;
    let emailed = if b.email {
        email_epp(&s, &d, &code).await?
    } else {
        false
    };
    audit::record(
        &s.pool,
        Some(u.user_id),
        "domain.epp_revealed",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({ "by_staff": true, "emailed": emailed }),
    )
    .await?;
    s.emit(pelty_extensions::events::DomainEvent::new(
        "domain.epp_revealed",
        json!({ "domain_id": id, "by": u.user_id, "by_staff": true, "emailed": emailed }),
    ));
    Ok(Json(json!({ "code": code, "emailed": emailed })))
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct RenewBody {
    #[serde(default = "one")]
    pub years: i32,
}

#[utoipa::path(post, path = "/api/v1/client/domains/{id}/renew", request_body = RenewBody, responses((status = 200), (status = 409), (status = 422)))]
pub async fn client_renew(
    State(s): State<AppState>,
    u: CurrentUser,
    Path(id): Path<Uuid>,
    Json(b): Json<RenewBody>,
) -> ApiResult<Json<Value>> {
    let c = customer_for(&s, &u, "domains").await?;
    let d = s.domains().get_owned(id, c).await?;
    if !db::RENEWABLE.contains(&d.status.as_str()) {
        return Err(AppError::Validation("error.domain_not_active").into());
    }
    let cur = currency_of(&s, c).await?;
    let t = s
        .domains()
        .tld(&d.tld, &cur)
        .await?
        .ok_or(AppError::Validation("error.tld_unsupported"))?;
    let inv = s
        .domains()
        .create_renewal(&d, &t, b.years)
        .await?
        .ok_or(AppError::Conflict("error.renewal_exists"))?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "domain.renewal_requested",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({ "invoice_id": inv.id, "years": b.years }),
    )
    .await?;
    s.emit(pelty_extensions::events::DomainEvent::new(
        "domain.renewal_requested",
        json!({ "domain_id": id, "invoice_id": inv.id, "years": b.years }),
    ));
    Ok(Json(json!({ "invoice_id": inv.id, "total": inv.total })))
}

// ---- admin ----

#[utoipa::path(get, path = "/api/v1/admin/tlds", responses((status = 200)))]
pub async fn admin_tlds(
    State(s): State<AppState>,
    _p: RequirePermission<perms::ServicesManage>,
) -> ApiResult<Json<Value>> {
    Ok(Json(
        json!({ "items": s.domains().tlds(false, None).await? }),
    ))
}

#[utoipa::path(put, path = "/api/v1/admin/tlds", request_body(content = Object), responses((status = 200), (status = 422)))]
pub async fn admin_tld_upsert(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::ServicesManage>,
    Json(b): Json<Tld>,
) -> ApiResult<Json<Tld>> {
    if crate::addons::registrar(&s, &b.registrar).await?.is_none() {
        return Err(AppError::Validation("error.registrar_unavailable").into());
    }
    let t = s.domains().upsert_tld(&b).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "tld.saved",
        Some(&t.tld),
        u.ip.as_deref(),
        json!({ "currency": t.currency }),
    )
    .await?;
    Ok(Json(t))
}

#[utoipa::path(delete, path = "/api/v1/admin/tlds/{tld}/{currency}", responses((status = 200), (status = 404)))]
pub async fn admin_tld_delete(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::ServicesManage>,
    Path((tld, currency)): Path<(String, String)>,
) -> ApiResult<Json<Value>> {
    s.domains()
        .delete_tld(&tld, &currency.to_ascii_uppercase())
        .await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "tld.deleted",
        Some(&tld),
        u.ip.as_deref(),
        json!({ "currency": currency }),
    )
    .await?;
    Ok(Json(json!({ "ok": true })))
}

#[utoipa::path(get, path = "/api/v1/admin/registrars", responses((status = 200)))]
pub async fn admin_registrars(
    State(s): State<AppState>,
    _p: RequirePermission<perms::ServicesManage>,
) -> ApiResult<Json<Value>> {
    let mut items = vec![];
    for r in s.registrars.list() {
        let enabled = crate::addons::registrar(&s, r.id).await?.is_some();
        items.push(json!({
            "id": r.id,
            "name": r.name,
            "enabled": enabled,
            "addon_id": crate::addons::builtin_id("registrar", r.id),
            "dns_host": is_dns_host(r.id),
        }));
    }
    Ok(Json(json!({ "items": items })))
}

#[utoipa::path(get, path = "/api/v1/admin/domains", params(ListQuery), responses((status = 200)))]
pub async fn admin_list(
    State(s): State<AppState>,
    _p: RequirePermission<perms::ServicesManage>,
    Query(q): Query<ListQuery>,
) -> ApiResult<Json<Value>> {
    let (limit, offset, page, per) = q.bounds();
    let (items, total) = s
        .domains()
        .list(None, q.status(), q.q(), limit, offset)
        .await?;
    paged_domains_with_verify(&s, items, page, per, total).await
}

#[utoipa::path(get, path = "/api/v1/admin/domains/{id}", responses((status = 200), (status = 404)))]
pub async fn admin_get(
    State(s): State<AppState>,
    _p: RequirePermission<perms::ServicesManage>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let d = s.domains().get(id).await?.ok_or(AppError::NotFound)?;
    detail(&s, d).await
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct AdminUpdate {
    pub status: Option<String>,
    #[schema(value_type = Option<String>)]
    pub expires_on: Option<time::Date>,
    pub auto_renew: Option<bool>,
    pub dns_management: Option<bool>,
    pub registrar_lock: Option<bool>,
    pub privacy: Option<bool>,
    pub admin_notes: Option<String>,
}

#[utoipa::path(patch, path = "/api/v1/admin/domains/{id}", request_body = AdminUpdate, responses((status = 200), (status = 422)))]
pub async fn admin_update(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::ServicesManage>,
    Path(id): Path<Uuid>,
    Json(b): Json<AdminUpdate>,
) -> ApiResult<Json<Value>> {
    let d = s
        .domains()
        .admin_update(id, b.status.as_deref(), b.expires_on, b.auto_renew)
        .await?;
    if b.dns_management.is_some() || b.registrar_lock.is_some() || b.privacy.is_some() {
        if let Some(locked) = b.registrar_lock {
            push_lock(&s, &d, locked).await?;
        }
        if let Some(privacy) = b.privacy {
            push_privacy(&s, &d, privacy).await?;
        }
        s.domains()
            .set_flags(id, b.dns_management, b.registrar_lock, b.privacy)
            .await?;
    }
    if let Some(n) = &b.admin_notes {
        s.domains().set_admin_notes(id, n).await?;
    }
    let d = s.domains().get(d.id).await?.ok_or(AppError::NotFound)?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "domain.updated",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({ "status": b.status, "expires_on": b.expires_on }),
    )
    .await?;
    s.emit(pelty_extensions::events::DomainEvent::new(
        "domain.updated",
        json!({ "domain_id": id, "status": b.status, "by": u.user_id }),
    ));
    detail(&s, d).await
}

#[utoipa::path(post, path = "/api/v1/admin/domains/{id}/sync", responses((status = 200), (status = 422)))]
pub async fn admin_sync(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::ServicesManage>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let d = s.domains().get(id).await?.ok_or(AppError::NotFound)?;
    sync_one(&s, &d).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "domain.synced",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({}),
    )
    .await?;
    s.emit(pelty_extensions::events::DomainEvent::new(
        "domain.synced",
        json!({ "domain_id": id }),
    ));
    detail(&s, s.domains().get(id).await?.ok_or(AppError::NotFound)?).await
}

/// Refresh WHOIS / registrant contact from the registrar (staff).
#[utoipa::path(post, path = "/api/v1/admin/domains/{id}/contact/sync", responses((status = 200), (status = 422)))]
pub async fn admin_contact_sync(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::ServicesManage>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let d = s.domains().get(id).await?.ok_or(AppError::NotFound)?;
    sync_contact_one(&s, &d).await?;
    record_contact_synced(&s, id, Some(u.user_id), u.ip.as_deref(), true).await?;
    detail(&s, s.domains().get(id).await?.ok_or(AppError::NotFound)?).await
}

#[utoipa::path(post, path = "/api/v1/admin/domains/run", responses((status = 200)))]
pub async fn admin_run(
    State(s): State<AppState>,
    _p: RequirePermission<perms::ServicesManage>,
) -> ApiResult<Json<Value>> {
    let p = crate::domains::process(&s).await?;
    let d = crate::domains::daily(&s, time::OffsetDateTime::now_utc().date()).await?;
    Ok(Json(json!({ "process": p, "daily": d })))
}

// ---- DNS management ----

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct DnsBody {
    #[schema(value_type = Vec<Object>)]
    pub records: Vec<db::DnsRecord>,
}

#[utoipa::path(get, path = "/api/v1/client/domains/{id}/dns", responses((status = 200), (status = 409)))]
pub async fn client_dns(
    State(s): State<AppState>,
    u: CurrentUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let c = customer_for(&s, &u, "domains").await?;
    let d = s.domains().get_owned(id, c).await?;
    if !d.dns_management {
        return Err(AppError::Conflict("error.dns_management_disabled").into());
    }
    Ok(Json(json!({
        "items": s.domains().dns_records(id).await?,
        "types": dns_types_for(&d.registrar),
        "dns_host": is_dns_host(&d.registrar),
        "syncable": true,
    })))
}

#[utoipa::path(put, path = "/api/v1/client/domains/{id}/dns", request_body = DnsBody, responses((status = 200), (status = 409), (status = 422)))]
pub async fn client_dns_put(
    State(s): State<AppState>,
    u: CurrentUser,
    Path(id): Path<Uuid>,
    Json(b): Json<DnsBody>,
) -> ApiResult<Json<Value>> {
    let c = customer_for(&s, &u, "domains").await?;
    let d = s.domains().get_owned(id, c).await?;
    if !d.dns_management {
        return Err(AppError::Conflict("error.dns_management_disabled").into());
    }
    if !matches!(d.status.as_str(), "active" | "grace") {
        return Err(AppError::Validation("error.domain_not_active").into());
    }
    let items = s.domains().replace_dns(id, &b.records).await?;
    push_dns(&s, &d, &items).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "domain.dns_changed",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({ "records": items.len() }),
    )
    .await?;
    s.emit(pelty_extensions::events::DomainEvent::new(
        "domain.dns_changed",
        json!({ "domain_id": id, "records": items.len(), "by_staff": false }),
    ));
    Ok(Json(json!({ "items": items })))
}

#[utoipa::path(get, path = "/api/v1/admin/domains/{id}/dns", responses((status = 200)))]
pub async fn admin_dns(
    State(s): State<AppState>,
    _p: RequirePermission<perms::ServicesManage>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let d = s.domains().get(id).await?.ok_or(AppError::NotFound)?;
    Ok(Json(json!({
        "items": s.domains().dns_records(id).await?,
        "types": dns_types_for(&d.registrar),
        "dns_host": is_dns_host(&d.registrar),
        "syncable": true,
    })))
}

#[utoipa::path(put, path = "/api/v1/admin/domains/{id}/dns", request_body = DnsBody, responses((status = 200), (status = 422)))]
pub async fn admin_dns_put(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::ServicesManage>,
    Path(id): Path<Uuid>,
    Json(b): Json<DnsBody>,
) -> ApiResult<Json<Value>> {
    let d = s.domains().get(id).await?.ok_or(AppError::NotFound)?;
    let items = s.domains().replace_dns(id, &b.records).await?;
    push_dns(&s, &d, &items).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "domain.dns_changed",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({ "records": items.len(), "by": "admin" }),
    )
    .await?;
    s.emit(pelty_extensions::events::DomainEvent::new(
        "domain.dns_changed",
        json!({ "domain_id": id, "records": items.len(), "by_staff": true }),
    ));
    Ok(Json(json!({ "items": items })))
}

#[utoipa::path(post, path = "/api/v1/client/domains/{id}/dns/sync", responses((status = 200), (status = 409), (status = 422)))]
pub async fn client_dns_sync(
    State(s): State<AppState>,
    u: CurrentUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let c = customer_for(&s, &u, "domains").await?;
    let d = s.domains().get_owned(id, c).await?;
    if !d.dns_management {
        return Err(AppError::Conflict("error.dns_management_disabled").into());
    }
    if !matches!(d.status.as_str(), "active" | "grace") {
        return Err(AppError::Validation("error.domain_not_active").into());
    }
    let items = pull_dns(&s, &d).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "domain.dns_synced",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({ "records": items.len() }),
    )
    .await?;
    Ok(Json(json!({
        "items": items,
        "types": dns_types_for(&d.registrar),
        "dns_host": is_dns_host(&d.registrar),
        "syncable": true,
    })))
}

#[utoipa::path(post, path = "/api/v1/admin/domains/{id}/dns/sync", responses((status = 200), (status = 422)))]
pub async fn admin_dns_sync(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::ServicesManage>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let d = s.domains().get(id).await?.ok_or(AppError::NotFound)?;
    let items = pull_dns(&s, &d).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "domain.dns_synced",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({ "records": items.len(), "by": "admin" }),
    )
    .await?;
    Ok(Json(json!({
        "items": items,
        "types": dns_types_for(&d.registrar),
        "dns_host": is_dns_host(&d.registrar),
        "syncable": true,
    })))
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct AddonsBody {
    pub dns_management: Option<bool>,
    pub privacy: Option<bool>,
    pub registrar_lock: Option<bool>,
}

/// Toggle domain add-ons (DNS management, ID protection) and the transfer
/// lock. Paid add-ons are billed with the next renewal.
#[utoipa::path(put, path = "/api/v1/client/domains/{id}/addons", request_body = AddonsBody, responses((status = 200), (status = 422)))]
pub async fn client_addons(
    State(s): State<AppState>,
    u: CurrentUser,
    Path(id): Path<Uuid>,
    Json(b): Json<AddonsBody>,
) -> ApiResult<Json<Value>> {
    let c = customer_for(&s, &u, "domains").await?;
    let d = s.domains().get_owned(id, c).await?;
    if !matches!(d.status.as_str(), "active" | "pending" | "grace") {
        return Err(AppError::Validation("error.domain_not_active").into());
    }
    if let Some(locked) = b.registrar_lock {
        push_lock(&s, &d, locked).await?;
    }
    if let Some(privacy) = b.privacy {
        push_privacy(&s, &d, privacy).await?;
    }
    s.domains()
        .set_flags(id, b.dns_management, b.registrar_lock, b.privacy)
        .await?;
    audit::record(&s.pool, Some(u.user_id), "domain.addons_changed", Some(&id.to_string()), u.ip.as_deref(), json!({ "dns_management": b.dns_management, "privacy": b.privacy, "registrar_lock": b.registrar_lock })).await?;
    detail(&s, s.domains().get_owned(id, c).await?).await
}

// ---- bulk ----

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct BulkBody {
    pub ids: Vec<Uuid>,
    /// `nameservers` | `auto_renew` | `lock` | `renew` | `sync_contacts` (client);
    /// admin also `status`, `sync`.
    pub action: String,
    #[serde(default)]
    pub nameservers: Vec<String>,
    #[serde(default)]
    pub value: Option<bool>,
    #[serde(default)]
    pub status: Option<String>,
    /// Renewal term for `action=renew` (defaults to 1 year).
    #[serde(default = "one")]
    pub years: i32,
}

async fn bulk_one(
    s: &AppState,
    d: &Domain,
    b: &BulkBody,
    ns: &[String],
    admin: bool,
) -> ApiResult<Value> {
    match b.action.as_str() {
        "nameservers" => apply_ns(s, d, ns).await.map(|_| json!(null)),
        "auto_renew" => s
            .domains()
            .set_auto_renew(d.id, b.value.unwrap_or(true))
            .await
            .map(|_| json!(null))
            .map_err(Into::into),
        "lock" => {
            let locked = b.value.unwrap_or(true);
            push_lock(s, d, locked).await?;
            s.domains()
                .set_flags(d.id, None, Some(locked), None)
                .await
                .map(|_| json!(null))
                .map_err(Into::into)
        }
        "renew" => {
            if !db::RENEWABLE.contains(&d.status.as_str()) {
                return Err(AppError::Validation("error.domain_not_active").into());
            }
            let cur = currency_of(s, d.customer_id).await?;
            let t = s
                .domains()
                .tld(&d.tld, &cur)
                .await?
                .ok_or(AppError::Validation("error.tld_unsupported"))?;
            let inv = s
                .domains()
                .create_renewal(d, &t, b.years)
                .await?
                .ok_or(AppError::Conflict("error.renewal_exists"))?;
            s.emit(pelty_extensions::events::DomainEvent::new(
                "domain.renewal_requested",
                json!({ "domain_id": d.id, "invoice_id": inv.id, "years": b.years }),
            ));
            Ok(json!({
                "invoice_id": inv.id,
                "total": inv.total,
                "years": b.years,
                "premium": d.premium,
            }))
        }
        "sync_contacts" => sync_contact_one(s, d).await.map(|_| json!(null)),
        "status" if admin => s
            .domains()
            .admin_update(d.id, b.status.as_deref(), None, None)
            .await
            .map(|_| json!(null))
            .map_err(Into::into),
        "sync" if admin => sync_one(s, d).await.map(|_| json!(null)),
        _ => Err(AppError::Validation("error.validation").into()),
    }
}

async fn bulk(s: &AppState, ds: Vec<Domain>, b: &BulkBody, admin: bool) -> ApiResult<Json<Value>> {
    let ns = if b.action == "nameservers" {
        db::normalize_ns(&b.nameservers)?
    } else {
        vec![]
    };
    if b.action == "nameservers" && ns.len() < 2 {
        return Err(AppError::Validation("error.nameservers_required").into());
    }
    let mut results = vec![];
    for d in ds {
        let r = bulk_one(s, &d, b, &ns, admin).await;
        results.push(match r {
            Ok(extra) => json!({ "id": d.id, "name": d.name, "ok": true, "result": extra }),
            Err(e) => json!({ "id": d.id, "name": d.name, "ok": false, "error": e.0.to_string() }),
        });
    }
    let ok = results.iter().filter(|r| r["ok"] == true).count();
    Ok(Json(
        json!({ "ok": ok, "failed": results.len() - ok, "results": results }),
    ))
}

fn bulk_ids(b: &BulkBody) -> ApiResult<()> {
    if b.ids.is_empty() || b.ids.len() > 200 {
        return Err(AppError::Validation("error.validation").into());
    }
    Ok(())
}

#[utoipa::path(post, path = "/api/v1/client/domains/bulk", request_body = BulkBody, responses((status = 200), (status = 422)))]
pub async fn client_bulk(
    State(s): State<AppState>,
    u: CurrentUser,
    Json(b): Json<BulkBody>,
) -> ApiResult<Json<Value>> {
    bulk_ids(&b)?;
    let c = customer_for(&s, &u, "domains").await?;
    let mut ds = vec![];
    for id in &b.ids {
        ds.push(s.domains().get_owned(*id, c).await?);
    }
    let out = bulk(&s, ds, &b, false).await?;
    if b.action == "sync_contacts" {
        bulk_record_contact_syncs(&s, &out, Some(u.user_id), u.ip.as_deref(), false).await;
    }
    audit::record(
        &s.pool,
        Some(u.user_id),
        "domain.bulk",
        None,
        u.ip.as_deref(),
        json!({ "action": b.action, "count": b.ids.len() }),
    )
    .await?;
    Ok(out)
}

#[utoipa::path(post, path = "/api/v1/admin/domains/bulk", request_body = BulkBody, responses((status = 200), (status = 422)))]
pub async fn admin_bulk(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::ServicesManage>,
    Json(b): Json<BulkBody>,
) -> ApiResult<Json<Value>> {
    bulk_ids(&b)?;
    let mut ds = vec![];
    for id in &b.ids {
        ds.push(s.domains().get(*id).await?.ok_or(AppError::NotFound)?);
    }
    let out = bulk(&s, ds, &b, true).await?;
    if b.action == "sync_contacts" {
        bulk_record_contact_syncs(&s, &out, Some(u.user_id), u.ip.as_deref(), true).await;
    }
    audit::record(
        &s.pool,
        Some(u.user_id),
        "domain.bulk",
        None,
        u.ip.as_deref(),
        json!({ "action": b.action, "count": b.ids.len(), "by": "admin" }),
    )
    .await?;
    Ok(out)
}

/// Registrar-backed WHOIS refresh is only meaningful once the name exists remotely.
fn contact_sync_allowed(status: &str) -> bool {
    matches!(
        status,
        "active" | "grace" | "redemption" | "expired" | "transferring"
    )
}

async fn record_contact_synced(
    s: &AppState,
    domain_id: Uuid,
    user_id: Option<Uuid>,
    ip: Option<&str>,
    by_staff: bool,
) -> ApiResult<()> {
    audit::record(
        &s.pool,
        user_id,
        "domain.contact_synced",
        Some(&domain_id.to_string()),
        ip,
        if by_staff {
            json!({ "by": "admin" })
        } else {
            json!({})
        },
    )
    .await?;
    s.emit(pelty_extensions::events::DomainEvent::new(
        "domain.contact_synced",
        json!({ "domain_id": domain_id, "by_staff": by_staff }),
    ));
    Ok(())
}

async fn bulk_record_contact_syncs(
    s: &AppState,
    out: &Json<Value>,
    user_id: Option<Uuid>,
    ip: Option<&str>,
    by_staff: bool,
) {
    let Some(results) = out.0.get("results").and_then(|v| v.as_array()) else {
        return;
    };
    for r in results {
        if r.get("ok") != Some(&Value::Bool(true)) {
            continue;
        }
        let Some(id) = r
            .get("id")
            .and_then(|v| v.as_str())
            .and_then(|s| Uuid::parse_str(s).ok())
        else {
            continue;
        };
        let _ = record_contact_synced(s, id, user_id, ip, by_staff).await;
    }
}

/// Apply a registrar WHOIS contact locally. When `strict`, invalid contacts
/// fail; otherwise they are skipped (used by full domain sync).
async fn apply_remote_contact(
    s: &AppState,
    d: &Domain,
    contact: &Contact,
    strict: bool,
) -> ApiResult<()> {
    let v = match validate_contact(contact) {
        Ok(v) => v,
        Err(e) if strict => return Err(e),
        Err(_) => return Ok(()),
    };
    let before = d.clone();
    s.domains().set_contact(d.id, &v, d.privacy).await?;
    let after = s.domains().get(d.id).await?.ok_or(AppError::NotFound)?;
    crate::registrant_verify::contact_changed(
        s,
        &before,
        &after,
        time::OffsetDateTime::now_utc().date(),
    )
    .await?;
    Ok(())
}

/// Pull only the registrar's WHOIS / registrant contact into the database.
pub async fn sync_contact_one(s: &AppState, d: &Domain) -> ApiResult<()> {
    if !contact_sync_allowed(&d.status) {
        return Err(AppError::Validation("error.domain_not_active").into());
    }
    let reg = crate::addons::registrar(s, &d.registrar)
        .await?
        .ok_or(AppError::Validation("error.registrar_unavailable"))?;
    let c = match reg.get_contact(&d.name).await {
        Ok(c) if !c.name.trim().is_empty() || !c.email.trim().is_empty() => c,
        Ok(_) | Err(RegistrarError::Unsupported) => {
            return Err(AppError::Validation("error.whois_unavailable").into());
        }
        Err(_) => return Err(AppError::Validation("error.registrar_rejected").into()),
    };
    apply_remote_contact(s, d, &c, true).await
}

/// Pull the registrar's view (expiry, status, nameservers, WHOIS contact) into the database.
pub async fn sync_one(s: &AppState, d: &Domain) -> ApiResult<()> {
    let reg = crate::addons::registrar(s, &d.registrar)
        .await?
        .ok_or(AppError::Validation("error.registrar_unavailable"))?;
    let info = reg
        .info(&d.name)
        .await
        .map_err(|_| AppError::Validation("error.registrar_rejected"))?;
    let exp = time::Date::parse(
        &info.expires_on,
        &time::format_description::well_known::Iso8601::DATE,
    )
    .map_err(|_| AppError::Validation("error.registrar_rejected"))?;
    // Keep our grace/redemption tracking; only adopt hard registrar states.
    let status = match info.status.as_str() {
        "active" if exp >= time::OffsetDateTime::now_utc().date() => Some("active"),
        "transferring" | "cancelled" => Some(info.status.as_str()),
        _ => None,
    };
    s.domains().mark_synced(d.id, exp, status, None).await?;
    if !info.nameservers.is_empty() {
        s.domains().set_nameservers(d.id, &info.nameservers).await?;
    }
    if let Ok(c) = reg.get_contact(&d.name).await {
        let _ = apply_remote_contact(s, d, &c, false).await;
    }
    Ok(())
}

// ---- TLD pricing tools ----

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct AdjustBody {
    #[serde(default)]
    pub tlds: Vec<String>,
    pub currency: Option<String>,
    /// Percent change, e.g. `"10"` = +10%, `"-5"` = -5%.
    #[schema(value_type = String)]
    pub percent: rust_decimal::Decimal,
}

#[utoipa::path(post, path = "/api/v1/admin/tlds/bulk-adjust", request_body = AdjustBody, responses((status = 200), (status = 422)))]
pub async fn admin_tld_adjust(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::ServicesManage>,
    Json(b): Json<AdjustBody>,
) -> ApiResult<Json<Value>> {
    let n = s
        .domains()
        .bulk_adjust_prices(&b.tlds, b.currency.as_deref(), b.percent)
        .await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "tld.bulk_adjusted",
        None,
        u.ip.as_deref(),
        json!({ "percent": b.percent, "tlds": b.tlds, "currency": b.currency, "rows": n }),
    )
    .await?;
    Ok(Json(json!({ "updated": n })))
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct BulkEditBody {
    pub keys: Vec<db::TldKey>,
    #[serde(flatten)]
    pub patch: db::TldBulkPatch,
}

#[utoipa::path(post, path = "/api/v1/admin/tlds/bulk-edit", request_body = BulkEditBody, responses((status = 200), (status = 422)))]
pub async fn admin_tld_bulk_edit(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::ServicesManage>,
    Json(b): Json<BulkEditBody>,
) -> ApiResult<Json<Value>> {
    let (n, rows) = s.domains().bulk_edit_tlds(&b.keys, &b.patch).await?;
    let failed = rows.iter().filter(|r| !r.ok).count();
    audit::record(
        &s.pool,
        Some(u.user_id),
        "tld.bulk_edited",
        None,
        u.ip.as_deref(),
        json!({ "keys": b.keys.len(), "rows": n, "patch": b.patch }),
    )
    .await?;
    // MassBar shape (`ok`/`failed`/`results`) plus `updated` for direct callers.
    Ok(Json(json!({
        "updated": n,
        "ok": n,
        "failed": failed,
        "results": rows.iter().map(|r| json!({
            "id": format!("{}:{}", r.tld, r.currency),
            "ok": r.ok,
            "error": if r.ok { Value::Null } else { json!("error.not_found") },
        })).collect::<Vec<_>>(),
    })))
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct CopyBody {
    pub from: String,
    pub to: String,
    #[schema(value_type = String)]
    pub rate: rust_decimal::Decimal,
    #[serde(default)]
    pub overwrite: bool,
}

#[utoipa::path(post, path = "/api/v1/admin/tlds/copy-currency", request_body = CopyBody, responses((status = 200), (status = 422)))]
pub async fn admin_tld_copy(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::ServicesManage>,
    Json(b): Json<CopyBody>,
) -> ApiResult<Json<Value>> {
    let ok = |c: &str| c.len() == 3 && c.bytes().all(|x| x.is_ascii_alphabetic());
    if !ok(&b.from) || !ok(&b.to) || b.from.eq_ignore_ascii_case(&b.to) {
        return Err(AppError::Validation("error.validation").into());
    }
    let n = s
        .domains()
        .copy_currency(&b.from, &b.to, b.rate, b.overwrite)
        .await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "tld.currency_copied",
        None,
        u.ip.as_deref(),
        json!({ "from": b.from, "to": b.to, "rate": b.rate, "rows": n }),
    )
    .await?;
    Ok(Json(json!({ "updated": n })))
}

// ---- public (storefront) ----

fn ip_of(ext: &axum::http::Extensions) -> String {
    ext.get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
        .map(|c| c.0.ip().to_string())
        .unwrap_or_else(|| "unknown".into())
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct PublicTldQuery {
    pub currency: Option<String>,
}

#[utoipa::path(get, path = "/api/v1/public/domains/tlds", params(PublicTldQuery), responses((status = 200)))]
pub async fn public_tlds(
    State(s): State<AppState>,
    Query(q): Query<PublicTldQuery>,
) -> ApiResult<Json<Value>> {
    let cur = q.currency.map(|c| c.to_ascii_uppercase());
    Ok(Json(
        json!({ "items": s.domains().tlds(true, cur.as_deref()).await? }),
    ))
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct PublicCheckQuery {
    pub name: String,
    pub currency: Option<String>,
    /// Also check these TLDs for the same label (suggestions), max 10.
    #[serde(default)]
    pub suggest: bool,
}

/// Guest domain search for the storefront: availability (via the TLD's
/// registrar addon) plus standard and premium pricing; rate limited per IP.
#[utoipa::path(get, path = "/api/v1/public/domains/check", params(PublicCheckQuery), responses((status = 200), (status = 422), (status = 429)))]
pub async fn public_check(
    State(s): State<AppState>,
    ext: axum::http::Extensions,
    Query(q): Query<PublicCheckQuery>,
) -> ApiResult<Json<Value>> {
    if !s
        .auth_limiter
        .check(&format!("domaincheck:{}", ip_of(&ext)))
    {
        return Err(AppError::RateLimited.into());
    }
    let cur = q
        .currency
        .clone()
        .unwrap_or_else(|| "EUR".into())
        .to_ascii_uppercase();
    let (name, tld) = db::normalize(&q.name)?;
    let label = name.split('.').next().unwrap_or_default().to_string();
    let all = s.domains().tlds(true, Some(&cur)).await?;
    let mut targets: Vec<(String, db::Tld)> = all
        .iter()
        .filter(|t| t.tld == tld)
        .map(|t| (name.clone(), t.clone()))
        .collect();
    if q.suggest {
        targets.extend(
            all.iter()
                .filter(|t| t.tld != tld)
                .take(10)
                .map(|t| (format!("{label}.{}", t.tld), t.clone())),
        );
    }
    let mut results = vec![];
    for (n, t) in targets {
        let (available, premium, premium_error) =
            match crate::addons::registrar(&s, &t.registrar).await? {
                Some(reg) => {
                    let open = !s.domains().name_taken(&n).await?
                        && reg.available(&n).await.unwrap_or(false);
                    if !open {
                        (false, None, None)
                    } else {
                        match premium_for(&s, reg.as_ref(), &n, &cur).await {
                            Ok(p) => (true, p, None),
                            Err(AppError::Validation(k)) => (false, None, Some(k)),
                            Err(e) => return Err(e.into()),
                        }
                    }
                }
                None => (false, None, None),
            };
        results.push(json!({
            "name": n,
            "tld": t.tld,
            "available": available,
            "pricing": t,
            "premium": premium.map(|(r, n)| json!({ "register_price": r, "renew_price": n })),
            "premium_error": premium_error,
        }));
    }
    let supported = results.first().is_some_and(|r| r["tld"] == tld.as_str());
    Ok(Json(
        json!({ "name": name, "tld": tld, "supported": supported, "currency": cur, "results": results }),
    ))
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct WhoisQuery {
    pub name: String,
}

/// Public WHOIS (RDAP) lookup. The RDAP server is the `domains.rdap_base`
/// setting (default `https://rdap.org`); rate limited per IP.
#[utoipa::path(get, path = "/api/v1/public/domains/whois", params(WhoisQuery), responses((status = 200), (status = 422), (status = 429)))]
pub async fn public_whois(
    State(s): State<AppState>,
    ext: axum::http::Extensions,
    Query(q): Query<WhoisQuery>,
) -> ApiResult<Json<Value>> {
    if !s.auth_limiter.check(&format!("whois:{}", ip_of(&ext))) {
        return Err(AppError::RateLimited.into());
    }
    let (name, _) = db::normalize(&q.name)?;
    let base = pelty_database::settings::get(&s.pool, "domains.rdap_base")
        .await?
        .and_then(|v| v.as_str().map(str::to_string))
        .filter(|b| b.starts_with("https://"))
        .unwrap_or_else(|| "https://rdap.org".into());
    let t = s.registrars.transport();
    let info = pelty_provisioning::registrars::rdap_lookup(t.as_ref(), &base, &name)
        .await
        .map_err(|_| AppError::Validation("error.whois_unavailable"))?;
    Ok(Json(json!({ "name": name, "whois": info })))
}

#[utoipa::path(get, path = "/api/v1/admin/settings/domain-defaults", responses((status = 200), (status = 403)))]
pub async fn get_defaults(
    State(s): State<AppState>,
    _p: RequirePermission<perms::SettingsManage>,
) -> ApiResult<Json<Value>> {
    Ok(Json(json!(
        pelty_database::domain_defaults::get(&s.pool).await?
    )))
}

#[utoipa::path(put, path = "/api/v1/admin/settings/domain-defaults", responses((status = 200), (status = 422)))]
pub async fn put_defaults(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::SettingsManage>,
    Json(b): Json<pelty_database::domain_defaults::DomainDefaults>,
) -> ApiResult<Json<Value>> {
    let d = pelty_database::domain_defaults::put(&s.pool, b).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "settings.domain_defaults_updated",
        None,
        u.ip.as_deref(),
        json!({ "nameservers": d.nameservers, "records": d.dns_template.len() }),
    )
    .await?;
    Ok(Json(json!(d)))
}

#[utoipa::path(get, path = "/api/v1/admin/settings/domain-renewal-reminders", responses((status = 200, body = pelty_database::domains::RenewalReminderSettings), (status = 403)))]
pub async fn get_renewal_reminders(
    State(s): State<AppState>,
    _p: RequirePermission<perms::SettingsManage>,
) -> ApiResult<Json<pelty_database::domains::RenewalReminderSettings>> {
    Ok(Json(
        pelty_database::domains::renewal_reminder_settings(&s.pool).await?,
    ))
}

#[utoipa::path(put, path = "/api/v1/admin/settings/domain-renewal-reminders", request_body = pelty_database::domains::RenewalReminderSettings, responses((status = 200, body = pelty_database::domains::RenewalReminderSettings), (status = 422)))]
pub async fn put_renewal_reminders(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::SettingsManage>,
    Json(b): Json<pelty_database::domains::RenewalReminderSettings>,
) -> ApiResult<Json<pelty_database::domains::RenewalReminderSettings>> {
    let v = pelty_database::domains::set_renewal_reminder_settings(&s.pool, b).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "settings.domain_renewal_reminders",
        None,
        u.ip.as_deref(),
        json!(v),
    )
    .await?;
    Ok(Json(v))
}

// ICANN registrant verification

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct TokenBody {
    pub token: String,
}

/// E-mail link target: confirms the registrant address (all its pending domains).
#[utoipa::path(post, path = "/api/v1/public/domains/verify-registrant", request_body = TokenBody, responses((status = 200), (status = 422)))]
pub async fn public_verify_registrant(
    State(s): State<AppState>,
    Json(b): Json<TokenBody>,
) -> ApiResult<Json<Value>> {
    let n = crate::registrant_verify::verify(&s, b.token.trim()).await?;
    if n == 0 {
        return Err(AppError::Validation("error.registrant_token_invalid").into());
    }
    Ok(Json(json!({ "verified": n })))
}

#[utoipa::path(post, path = "/api/v1/client/domains/{id}/registrant-verification/resend", responses((status = 200), (status = 409)))]
pub async fn client_rv_resend(
    State(s): State<AppState>,
    u: CurrentUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let c = customer_for(&s, &u, "domains").await?;
    let d = s.domains().get_owned(id, c).await?;
    let cur = pelty_database::registrant_verify::get(&s.pool, id)
        .await?
        .ok_or(AppError::Conflict("error.registrant_nothing_pending"))?;
    if cur.status == "verified" {
        return Err(AppError::Conflict("error.registrant_nothing_pending").into());
    }
    if cur.sent_at > time::OffsetDateTime::now_utc() - time::Duration::minutes(10) {
        return Err(AppError::Conflict("error.registrant_resend_too_soon").into());
    }
    let v = crate::registrant_verify::resend(&s, &d, false).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "domain.registrant_verification_resent",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({}),
    )
    .await?;
    Ok(Json(json!({ "registrant_verification": v })))
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct RvAction {
    /// `verify` (staff confirmed it), `resend`, or `restart` (new request, new deadline).
    pub action: String,
}

#[utoipa::path(post, path = "/api/v1/admin/domains/{id}/registrant-verification", request_body = RvAction, responses((status = 200), (status = 422)))]
pub async fn admin_rv_action(
    State(s): State<AppState>,
    RequirePermission(u, _): RequirePermission<perms::ServicesManage>,
    Path(id): Path<Uuid>,
    Json(b): Json<RvAction>,
) -> ApiResult<Json<Value>> {
    let d = s.domains().get(id).await?.ok_or(AppError::NotFound)?;
    let today = time::OffsetDateTime::now_utc().date();
    match b.action.as_str() {
        "verify" => {
            pelty_database::registrant_verify::admin_verify(&s.pool, id).await?;
        }
        "resend" => {
            crate::registrant_verify::resend(&s, &d, false).await?;
        }
        "restart" => {
            crate::registrant_verify::require(&s, &d, today, true).await?;
        }
        _ => return Err(AppError::Validation("error.invalid_action").into()),
    }
    audit::record(
        &s.pool,
        Some(u.user_id),
        "domain.registrant_verification_admin",
        Some(&id.to_string()),
        u.ip.as_deref(),
        json!({ "action": b.action }),
    )
    .await?;
    detail(&s, s.domains().get(id).await?.ok_or(AppError::NotFound)?).await
}

#[utoipa::path(get, path = "/api/v1/admin/settings/registrant-verification", responses((status = 200)))]
pub async fn admin_rv_settings(
    State(s): State<AppState>,
    _p: RequirePermission<perms::ServicesManage>,
) -> ApiResult<Json<Value>> {
    let (pending, overdue, verified) = pelty_database::registrant_verify::counts(&s.pool).await?;
    Ok(Json(
        json!({ "enabled": crate::registrant_verify::enabled(&s).await?, "deadline_days": crate::registrant_verify::DEADLINE_DAYS, "pending": pending, "overdue": overdue, "verified": verified }),
    ))
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct RvSettings {
    pub enabled: bool,
}

#[utoipa::path(put, path = "/api/v1/admin/settings/registrant-verification", request_body = RvSettings, responses((status = 200)))]
pub async fn admin_rv_settings_put(
    State(s): State<AppState>,
    RequirePermission(u, p): RequirePermission<perms::ServicesManage>,
    Json(b): Json<RvSettings>,
) -> ApiResult<Json<Value>> {
    crate::registrant_verify::set_enabled(&s, b.enabled).await?;
    audit::record(
        &s.pool,
        Some(u.user_id),
        "settings.registrant_verification",
        None,
        u.ip.as_deref(),
        json!({ "enabled": b.enabled }),
    )
    .await?;
    admin_rv_settings(State(s), RequirePermission(u, p)).await
}
/// Transfer-lock change via the registrar module. Requires an active domain and
/// a configured registrar; `Unsupported` still updates the local flag (same as
/// addons / bulk) so operators can track lock intent for registrars without API
/// lock support.
async fn apply_lock(s: &AppState, d: &Domain, locked: bool) -> ApiResult<()> {
    match reg.set_lock(&d.name, locked).await {
        Ok(()) | Err(RegistrarError::Unsupported) => {}
        .set_flags(d.id, None, Some(locked), None)
        .route("/client/domains/{id}/lock", put(client_lock))
        .route("/admin/domains/{id}/lock", put(admin_lock))
        premium_for(&s, reg.as_ref(), &name, &cur).await
/// Premium sell prices (register, renew) for `name`, per the premium settings.
        match premium_for(&s, reg.as_ref(), &name, &cur).await? {
pub struct LockBody {
    pub locked: bool,
/// Enable or disable the registrar transfer lock for a client-owned domain.
#[utoipa::path(put, path = "/api/v1/client/domains/{id}/lock", request_body = LockBody, responses((status = 200), (status = 422)))]
pub async fn client_lock(
    Json(b): Json<LockBody>,
    apply_lock(&s, &d, b.locked).await?;
        "domain.lock_changed",
        json!({ "locked": b.locked }),
        "domain.lock_changed",
        json!({ "domain_id": id, "locked": b.locked, "by_staff": false }),
/// Enable or disable the registrar transfer lock (staff).
#[utoipa::path(put, path = "/api/v1/admin/domains/{id}/lock", request_body = LockBody, responses((status = 200), (status = 422)))]
pub async fn admin_lock(
    Json(b): Json<LockBody>,
    apply_lock(&s, &d, b.locked).await?;
        "domain.lock_changed",
        json!({ "locked": b.locked, "by": "admin" }),
        "domain.lock_changed",
        json!({ "domain_id": id, "locked": b.locked, "by_staff": true }),
        items.push(json!({ "id": r.id, "name": r.name, "enabled": enabled, "addon_id": crate::addons::builtin_id("registrar", r.id) }));
    if let Ok(locked) = reg.get_lock(&d.name).await {
        let _ = s.domains().set_flags(id, None, Some(locked), None).await;
        json!({ "items": s.domains().dns_records(id).await?, "types": db::DNS_TYPES }),
    s.domains().get(id).await?.ok_or(AppError::NotFound)?;
        json!({ "items": s.domains().dns_records(id).await?, "types": db::DNS_TYPES }),
    /// `nameservers` | `auto_renew` | `lock` | `renew` (client); admin also `status`, `sync`.
/// Pull the registrar's view (expiry, status, nameservers, transfer lock) into the database.
    if let Ok(locked) = reg.get_lock(&d.name).await {
        let _ = s.domains().set_flags(d.id, None, Some(locked), None).await;
use pelty_provisioning::registrar::{Contact, DnsZoneRecord, DsRecord as RegDs, RegistrarError};
async fn push_dnssec(s: &AppState, d: &Domain, enabled: bool) -> ApiResult<()> {
    reg_ok(reg.set_dnssec(&d.name, enabled).await).await
async fn push_ds(s: &AppState, d: &Domain, records: &[db::DsRecord]) -> ApiResult<()> {
    let ds: Vec<RegDs> = records
        .map(|r| RegDs {
            key_tag: r.key_tag.clamp(0, 65_535) as u16,
            algorithm: r.algorithm.clamp(0, 255) as u8,
            digest_type: r.digest_type.clamp(0, 255) as u8,
            digest: r.digest.clone(),
    reg_ok(reg.replace_ds(&d.name, &ds).await).await
fn dnssec_json(enabled: bool, items: Vec<db::DsRecord>) -> Value {
    json!({
        "enabled": enabled,
        "algorithms": db::DS_ALGORITHMS.iter().map(|(v, l)| json!({ "value": v, "label": l })).collect::<Vec<_>>(),
        "digest_types": db::DS_DIGEST_TYPES.iter().map(|(v, l)| json!({ "value": v, "label": l })).collect::<Vec<_>>(),
    })
            "/client/domains/{id}/dnssec",
            get(client_dnssec).put(client_dnssec_put),
            "/admin/domains/{id}/dnssec",
            get(admin_dnssec).put(admin_dnssec_put),
    pub dnssec: Option<bool>,
    if let Some(enabled) = b.dnssec {
        push_dnssec(&s, &d, enabled).await?;
        if !enabled {
            s.domains().replace_ds(id, &[]).await?;
            push_ds(&s, &d, &[]).await?;
        s.domains().set_dnssec(id, enabled).await?;
// ---- DNSSEC / DS records ----
pub struct DnssecBody {
    pub enabled: Option<bool>,
    #[schema(value_type = Option<Vec<Object>>)]
    pub records: Option<Vec<db::DsRecord>>,
#[utoipa::path(get, path = "/api/v1/client/domains/{id}/dnssec", responses((status = 200), (status = 404)))]
pub async fn client_dnssec(
    Ok(Json(dnssec_json(
        d.dnssec,
        s.domains().ds_records(id).await?,
#[utoipa::path(put, path = "/api/v1/client/domains/{id}/dnssec", request_body = DnssecBody, responses((status = 200), (status = 422)))]
pub async fn client_dnssec_put(
    Json(b): Json<DnssecBody>,
    apply_dnssec(&s, &d, &b, false, u.user_id, u.ip.as_deref()).await
#[utoipa::path(get, path = "/api/v1/admin/domains/{id}/dnssec", responses((status = 200), (status = 404)))]
pub async fn admin_dnssec(
    Ok(Json(dnssec_json(
        d.dnssec,
        s.domains().ds_records(id).await?,
#[utoipa::path(put, path = "/api/v1/admin/domains/{id}/dnssec", request_body = DnssecBody, responses((status = 200), (status = 422)))]
pub async fn admin_dnssec_put(
    Json(b): Json<DnssecBody>,
    apply_dnssec(&s, &d, &b, true, u.user_id, u.ip.as_deref()).await
async fn pull_remote_ds(s: &AppState, d: &Domain) -> ApiResult<Option<Vec<db::DsRecord>>> {
        return Ok(None);
        return Ok(None);
    match reg.get_dnssec(&d.name).await {
        Ok(info) if !info.ds_records.is_empty() => {
            let mapped: Vec<db::DsRecord> = info
                .ds_records
                .into_iter()
                .map(|r| db::DsRecord {
                    id: Uuid::nil(),
                    key_tag: i32::from(r.key_tag),
                    algorithm: i32::from(r.algorithm),
                    digest_type: i32::from(r.digest_type),
                    digest: r.digest,
                })
                .collect();
            Ok(Some(s.domains().replace_ds(d.id, &mapped).await?))
        Ok(_) | Err(RegistrarError::Unsupported) => Ok(None),
async fn apply_dnssec(
    b: &DnssecBody,
    by_staff: bool,
    user_id: Uuid,
    ip: Option<&str>,
    let mut enabled = d.dnssec;
    if let Some(v) = b.enabled {
        push_dnssec(s, d, v).await?;
        if !v {
            s.domains().replace_ds(d.id, &[]).await?;
            push_ds(s, d, &[]).await?;
        s.domains().set_dnssec(d.id, v).await?;
        enabled = v;
    let items = if let Some(recs) = &b.records {
        if !enabled && !recs.is_empty() {
            // Publishing DS implies enabling DNSSEC.
            push_dnssec(s, d, true).await?;
            s.domains().set_dnssec(d.id, true).await?;
            enabled = true;
        let items = s.domains().replace_ds(d.id, recs).await?;
        push_ds(s, d, &items).await?;
        items
    } else if enabled && b.enabled == Some(true) {
        // After enabling, adopt DS from the registrar/DNS host when available.
        match pull_remote_ds(s, d).await? {
            Some(items) => items,
            None => s.domains().ds_records(d.id).await?,
        s.domains().ds_records(d.id).await?
        Some(user_id),
        "domain.dnssec_changed",
        ip,
        json!({ "enabled": enabled, "records": items.len(), "by_staff": by_staff }),
        "domain.dnssec_changed",
        json!({ "domain_id": d.id, "enabled": enabled, "records": items.len(), "by_staff": by_staff }),
    Ok(Json(dnssec_json(enabled, items)))
/// Pull the registrar's view (expiry, status, nameservers) into the database.
    let _ = crate::registrant_verify::pull_from_registrar(&s, &d).await;
/// Pull the registrar's view (expiry, status, nameservers, contact verification) into the database.
    let _ = crate::registrant_verify::pull_from_registrar(s, d).await;
            crate::registrant_verify::admin_verify(&s, id).await?;
        .route("/admin/domains/epp-messages", get(admin_epp_messages))
        .route("/admin/domains/epp-messages/poll", post(admin_epp_poll))
        .route("/admin/domains/epp-messages/{id}/ack", post(admin_epp_ack))
#[derive(Debug, Deserialize)]
pub struct EppMsgQuery {
    pub registrar: Option<String>,
    pub limit: Option<i64>,
#[utoipa::path(get, path = "/api/v1/admin/domains/epp-messages", responses((status = 200)))]
pub async fn admin_epp_messages(
    Query(q): Query<EppMsgQuery>,
    let status = q
        .status
        .as_deref()
        .filter(|s| *s == "pending" || *s == "acked");
    let items = pelty_database::epp_messages::list(
        q.registrar.as_deref().filter(|r| !r.is_empty()),
        status,
        q.limit.unwrap_or(50),
pub struct EppPollBody {
    pub registrar: String,
    /// When true, acknowledge each stored message so the next queue item can
    /// be fetched (WHMCS-style drain). Default: false (single review poll).
    pub drain: bool,
    /// Cap when `drain` is set (1..=50, default 20).
    pub max: Option<u32>,
#[derive(Debug, Default)]
pub struct EppDrainStats {
    pub polled: u32,
    pub acked: u32,
async fn store_polled_message(
    registrar: &str,
    msg: &pelty_provisioning::registrar::EppMessage,
    by: Option<Uuid>,
) -> ApiResult<pelty_database::epp_messages::EppStoredMessage> {
    if msg.id.trim().is_empty() || msg.id.len() > 128 {
    let stored = pelty_database::epp_messages::upsert_polled(
        registrar,
        &msg.id,
        &msg.msg.chars().take(4000).collect::<String>(),
        msg.domain.as_deref(),
        msg.code.as_deref(),
        msg.q_date.as_deref(),
        msg.queue_count.map(|c| c as i32),
        by,
        "domain.epp_polled",
        Some(&stored.id.to_string()),
        json!({ "registrar": registrar, "remote_id": msg.id }),
        "domain.epp_polled",
        json!({
            "message_id": stored.id,
            "registrar": registrar,
            "remote_id": msg.id,
            "by": by
        }),
    Ok(stored)
async fn ack_stored_message(
    row: pelty_database::epp_messages::EppStoredMessage,
    by: Option<Uuid>,
) -> ApiResult<pelty_database::epp_messages::EppStoredMessage> {
    if row.status == "acked" {
        return Ok(row);
    let reg = crate::addons::registrar(s, &row.registrar)
    match reg.ack_message(&row.remote_id).await {
        Ok(()) => {}
            return Err(AppError::Conflict("error.epp_poll_unsupported").into());
    let id = row.id;
    let stored = pelty_database::epp_messages::mark_acked(&s.pool, id)
        .unwrap_or(row);
        by,
        "domain.epp_acked",
        json!({ "registrar": stored.registrar, "remote_id": stored.remote_id }),
        "domain.epp_acked",
        json!({
            "message_id": id,
            "registrar": stored.registrar,
            "remote_id": stored.remote_id,
            "by": by
        }),
    Ok(stored)
/// Poll (and optionally drain/ack) a registrar EPP queue. Used by the admin
/// UI and `domains.daily`.
pub async fn drain_epp_for_registrar(
    registrar: &str,
    drain: bool,
    max: u32,
    by: Option<Uuid>,
) -> ApiResult<(
    EppDrainStats,
    Vec<pelty_database::epp_messages::EppStoredMessage>,
)> {
    let registrar = registrar.trim();
    if registrar.is_empty() || registrar.len() > 64 {
    let reg = crate::addons::registrar(s, registrar)
    let mut stats = EppDrainStats::default();
    let mut messages = Vec::new();
    let limit = if drain { max.clamp(1, 50) } else { 1 };
    for _ in 0..limit {
        let msg = match reg.poll_message().await {
            Ok(m) => m,
            Err(RegistrarError::Unsupported) => {
                return Err(AppError::Conflict("error.epp_poll_unsupported").into());
            Err(_) => return Err(AppError::Validation("error.registrar_rejected").into()),
        let Some(msg) = msg else {
            break;
        let stored = store_polled_message(s, registrar, &msg, by, ip).await?;
        stats.polled += 1;
        if drain {
            let acked = ack_stored_message(s, stored.clone(), by, ip).await?;
            stats.acked += 1;
            messages.push(acked);
        } else {
            messages.push(stored);
            break;
    Ok((stats, messages))
/// Poll the next EPP message from a registrar and store it for staff review.
/// Set `drain` to acknowledge each message and continue until the queue is
/// empty (or `max` is reached).
#[utoipa::path(post, path = "/api/v1/admin/domains/epp-messages/poll", request_body = EppPollBody, responses((status = 200), (status = 409), (status = 422)))]
pub async fn admin_epp_poll(
    Json(b): Json<EppPollBody>,
    let (stats, messages) = drain_epp_for_registrar(
        &b.registrar,
        b.drain,
        b.max.unwrap_or(20),
    let empty = messages.is_empty();
    let message = messages
        .last()
        .cloned()
        .map(|m| json!(m))
        .unwrap_or(Value::Null);
        "empty": empty,
        "drained": stats.acked,
        "polled": stats.polled,
        "message": message,
        "messages": messages,
/// Acknowledge a stored EPP message at the registrar and mark it acked locally.
#[utoipa::path(post, path = "/api/v1/admin/domains/epp-messages/{id}/ack", responses((status = 200), (status = 404), (status = 409), (status = 422)))]
pub async fn admin_epp_ack(
    let row = pelty_database::epp_messages::get(&s.pool, id)
        .ok_or(AppError::NotFound)?;
    let stored = ack_stored_message(&s, row, Some(u.user_id), u.ip.as_deref()).await?;
    Ok(Json(json!({ "message": stored })))
            "/client/domains/{id}/transfer-status",
            post(client_transfer_status),
            "/admin/domains/{id}/transfer-status",
            post(admin_transfer_status),
fn transfer_pollable(d: &Domain) -> bool {
    d.kind == "transfer"
        && (d.status == "transferring"
            || d.transfer_status.as_deref() == Some("pending")
            || d.transfer_status.as_deref() == Some("failed"))
/// Poll the registrar for inbound transfer progress (pending / completed / failed).
#[utoipa::path(post, path = "/api/v1/client/domains/{id}/transfer-status", responses((status = 200), (status = 422)))]
pub async fn client_transfer_status(
    if !transfer_pollable(&d) {
        return Err(AppError::Validation("error.domain_not_transferring").into());
    let outcome = crate::domains::poll_transfer(&s, &d).await?;
    let outcome = match outcome {
        crate::domains::TransferPoll::Pending => "pending",
        crate::domains::TransferPoll::Completed => "completed",
        crate::domains::TransferPoll::Failed => "failed",
        "domain.transfer_status_polled",
        json!({ "outcome": outcome }),
        "domain.transfer_status_polled",
        json!({ "domain_id": id, "outcome": outcome, "by_staff": false }),
/// Poll the registrar for inbound transfer progress (staff).
#[utoipa::path(post, path = "/api/v1/admin/domains/{id}/transfer-status", responses((status = 200), (status = 422)))]
pub async fn admin_transfer_status(
    if !transfer_pollable(&d) {
        return Err(AppError::Validation("error.domain_not_transferring").into());
    let outcome = crate::domains::poll_transfer(&s, &d).await?;
    let outcome = match outcome {
        crate::domains::TransferPoll::Pending => "pending",
        crate::domains::TransferPoll::Completed => "completed",
        crate::domains::TransferPoll::Failed => "failed",
        "domain.transfer_status_polled",
        json!({ "outcome": outcome, "by": "admin" }),
        "domain.transfer_status_polled",
        json!({ "domain_id": id, "outcome": outcome, "by_staff": true }),
            "/admin/settings/domain-sync",
            get(admin_domain_sync_settings).put(admin_domain_sync_settings_put),
fn rfc3339(t: time::OffsetDateTime) -> String {
    t.format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_else(|_| t.unix_timestamp().to_string())
async fn domain_sync_payload(s: &AppState) -> ApiResult<Value> {
    let cfg = crate::domains::sync_settings(s).await?;
    let (never_synced, due, fresh) = s.domains().sync_status_counts(cfg.stale_hours).await?;
    let stats = pelty_database::job_stats::for_kinds(&s.pool, &[crate::domains::DAILY_JOB]).await?;
    let last = stats.first();
    let last_result = last.and_then(|r| r.last_result.as_ref());
    Ok(json!({
        "enabled": cfg.enabled,
        "batch_size": cfg.batch_size,
        "stale_hours": cfg.stale_hours,
        "never_synced": never_synced,
        "due": due,
        "fresh": fresh,
        "last_run_at": last.and_then(|r| r.last_finished_at.map(rfc3339)),
        "last_status": last.and_then(|r| r.last_status.clone()),
        "last_synced": last_result.and_then(|v| v.get("synced")).and_then(|v| v.as_u64()).unwrap_or(0),
        "last_sync_failed": last_result.and_then(|v| v.get("sync_failed")).and_then(|v| v.as_u64()).unwrap_or(0),
    }))
#[utoipa::path(get, path = "/api/v1/admin/settings/domain-sync", responses((status = 200)))]
pub async fn admin_domain_sync_settings(
    Ok(Json(domain_sync_payload(&s).await?))
pub struct DomainSyncSettingsBody {
    pub batch_size: i64,
    pub stale_hours: i64,
#[utoipa::path(put, path = "/api/v1/admin/settings/domain-sync", request_body = DomainSyncSettingsBody, responses((status = 200), (status = 422)))]
pub async fn admin_domain_sync_settings_put(
    Json(b): Json<DomainSyncSettingsBody>,
    let cfg = crate::domains::RegistrarSyncSettings {
        enabled: b.enabled,
        batch_size: b.batch_size,
        stale_hours: b.stale_hours,
    crate::domains::set_sync_settings(&s, cfg.clone()).await?;
        "settings.domain_sync",
        json!({ "enabled": cfg.enabled, "batch_size": cfg.batch_size, "stale_hours": cfg.stale_hours }),
    admin_domain_sync_settings(State(s), RequirePermission(u, p)).await
            "/admin/domain-ns-templates",
            get(admin_ns_templates).post(admin_ns_template_create),
            "/admin/domain-ns-templates/{id}",
            put(admin_ns_template_update).delete(admin_ns_template_delete),
        .route("/client/domain-ns-templates", get(client_ns_templates))
            "/client/domains/{id}/apply-ns-template",
            post(client_apply_ns_template),
        .route("/admin/domains/{id}/nameservers", put(admin_ns))
            "/admin/domains/{id}/apply-ns-template",
            post(admin_apply_ns_template),
/// Reveal the transfer-out (EPP) code. Audited; owner only, active domains.
#[utoipa::path(post, path = "/api/v1/client/domains/{id}/epp", responses((status = 200), (status = 409), (status = 422)))]
    let code = code.ok_or(AppError::Conflict("error.epp_unsupported"))?;
        json!({ "domain_id": id, "by": u.user_id }),
    Ok(Json(json!({ "code": code })))
#[utoipa::path(post, path = "/api/v1/admin/domains/{id}/epp", responses((status = 200), (status = 409), (status = 422)))]
    let code = code.ok_or(AppError::Conflict("error.epp_unsupported"))?;
        json!({ "by_staff": true }),
    Ok(Json(json!({ "code": code })))
                .create_renewal(d, &t, 1)
            Ok(json!({ "invoice_id": inv.id }))
/// registrar addon) plus pricing; rate limited per IP.
        let available = match crate::addons::registrar(&s, &t.registrar).await? {
            Some(reg) => {
                !s.domains().name_taken(&n).await? && reg.available(&n).await.unwrap_or(false)
            None => false,
        };
        results.push(json!({ "name": n, "tld": t.tld, "available": available, "pricing": t }));
// ---- Nameserver templates ----
#[serde(deny_unknown_fields)]
pub struct ApplyNsTemplateBody {
    pub template_id: Uuid,
async fn apply_template_to_domain(
    u: &CurrentUser,
    template_id: Uuid,
    let tmpl = pelty_database::ns_templates::get_active(&s.pool, template_id).await?;
    let ns = db::normalize_ns(&tmpl.nameservers)?;
            "domain_id": d.id,
            "name": d.name,
            "nameservers": ns,
            "template_id": template_id,
            "by_staff": by_staff,
    apply_ns(s, d, &ns).await?;
        "domain.ns_template_applied",
        json!({ "template_id": template_id, "template": tmpl.name, "nameservers": ns, "by_staff": by_staff }),
        json!({ "domain_id": d.id, "nameservers": ns, "template_id": template_id }),
    let fresh = s.domains().get(d.id).await?.ok_or(AppError::NotFound)?;
    detail(s, fresh).await
#[utoipa::path(get, path = "/api/v1/admin/domain-ns-templates", responses((status = 200), (status = 403)))]
pub async fn admin_ns_templates(
    // Staff managing domains need the list to apply templates; CRUD stays settings.manage.
        "items": pelty_database::ns_templates::list(&s.pool, false).await?
#[utoipa::path(post, path = "/api/v1/admin/domain-ns-templates", request_body = pelty_database::ns_templates::NsTemplateInput, responses((status = 200), (status = 422)))]
pub async fn admin_ns_template_create(
    Json(b): Json<pelty_database::ns_templates::NsTemplateInput>,
    let t = pelty_database::ns_templates::create(&s.pool, &b).await?;
        "domain.ns_template_created",
        Some(&t.id.to_string()),
        json!({ "name": t.name, "nameservers": t.nameservers }),
    Ok(Json(json!(t)))
#[utoipa::path(put, path = "/api/v1/admin/domain-ns-templates/{id}", request_body = pelty_database::ns_templates::NsTemplateInput, responses((status = 200), (status = 404), (status = 422)))]
pub async fn admin_ns_template_update(
    Json(b): Json<pelty_database::ns_templates::NsTemplateInput>,
    let t = pelty_database::ns_templates::update(&s.pool, id, &b).await?;
        "domain.ns_template_updated",
        json!({ "name": t.name, "nameservers": t.nameservers, "active": t.active }),
    Ok(Json(json!(t)))
#[utoipa::path(delete, path = "/api/v1/admin/domain-ns-templates/{id}", responses((status = 200), (status = 404)))]
pub async fn admin_ns_template_delete(
    pelty_database::ns_templates::delete(&s.pool, id).await?;
        "domain.ns_template_deleted",
#[utoipa::path(get, path = "/api/v1/client/domain-ns-templates", responses((status = 200)))]
pub async fn client_ns_templates(
    let _ = customer_for(&s, &u, "domains").await?;
        "items": pelty_database::ns_templates::list(&s.pool, true).await?
#[utoipa::path(post, path = "/api/v1/client/domains/{id}/apply-ns-template", request_body = ApplyNsTemplateBody, responses((status = 200), (status = 404), (status = 422)))]
pub async fn client_apply_ns_template(
    Json(b): Json<ApplyNsTemplateBody>,
    apply_template_to_domain(&s, &u, &d, b.template_id, false).await
#[utoipa::path(put, path = "/api/v1/admin/domains/{id}/nameservers", request_body = NsBody, responses((status = 200), (status = 422)))]
pub async fn admin_ns(
        json!({ "domain_id": id, "name": d.name, "nameservers": ns, "by_staff": true }),
        json!({ "nameservers": ns, "by_staff": true }),
        json!({ "domain_id": id, "nameservers": ns, "by_staff": true }),
#[utoipa::path(post, path = "/api/v1/admin/domains/{id}/apply-ns-template", request_body = ApplyNsTemplateBody, responses((status = 200), (status = 404), (status = 422)))]
pub async fn admin_apply_ns_template(
    Json(b): Json<ApplyNsTemplateBody>,
    apply_template_to_domain(&s, &u, &d, b.template_id, true).await
/// WHOIS / ID protection change via the registrar module. Requires an active
/// domain and a configured registrar; `Unsupported` still updates the local
/// flag (same as lock / addons) so renewals can bill the privacy add-on even
/// when the registrar has no remote privacy API.
async fn apply_privacy(s: &AppState, d: &Domain, enabled: bool) -> ApiResult<()> {
    match reg.set_id_protection(&d.name, enabled).await {
        .set_flags(d.id, None, None, Some(enabled))
/// Whether a registrar module is configured for this domain (ID protection
/// can be toggled locally even when the remote API returns `Unsupported`).
async fn privacy_supported(s: &AppState, d: &Domain) -> bool {
    matches!(crate::addons::registrar(s, &d.registrar).await, Ok(Some(_)))
        .route("/client/domains/{id}/privacy", put(client_privacy))
        .route("/admin/domains/{id}/privacy", put(admin_privacy))
    let cur = currency_of(s, d.customer_id).await?;
    let tld = s.domains().tld(&d.tld, &cur).await?;
    let pricing = tld.as_ref().map(|t| {
        let renew_price = d.premium_renew_price.unwrap_or(t.renew_price);
            "currency": t.currency,
            "renew_price": renew_price,
            "id_protection_price": t.id_protection_price,
            "dns_management_price": t.dns_management_price,
            "renew_total": db::renew_total(&d, t, 1),
            "years": 1,
    });
    let privacy_ok = privacy_supported(s, &d).await;
        "domain": d,
        "renewals": renewals,
        "registrant_verification": rv,
        "pricing": pricing,
        "privacy_supported": privacy_ok,
        if b.privacy != d.privacy {
            // Contact form may also toggle WHOIS privacy; push when it changes.
            push_privacy(&s, &d, b.privacy).await?;
pub struct PrivacyBody {
/// Enable or disable WHOIS / ID protection for a client-owned domain. Paid
/// privacy is billed with the next renewal (see TLD `id_protection_price`).
#[utoipa::path(put, path = "/api/v1/client/domains/{id}/privacy", request_body = PrivacyBody, responses((status = 200), (status = 422)))]
pub async fn client_privacy(
    Json(b): Json<PrivacyBody>,
    apply_privacy(&s, &d, b.enabled).await?;
        "domain.privacy_changed",
        "domain.privacy_changed",
        json!({ "domain_id": id, "enabled": b.enabled, "by_staff": false }),
/// Enable or disable WHOIS / ID protection (staff).
#[utoipa::path(put, path = "/api/v1/admin/domains/{id}/privacy", request_body = PrivacyBody, responses((status = 200), (status = 422)))]
pub async fn admin_privacy(
    Json(b): Json<PrivacyBody>,
    apply_privacy(&s, &d, b.enabled).await?;
        "domain.privacy_changed",
        json!({ "enabled": b.enabled, "by": "admin" }),
        "domain.privacy_changed",
        json!({ "domain_id": id, "enabled": b.enabled, "by_staff": true }),
    if let Ok(privacy) = reg.get_id_protection(&d.name).await {
        let _ = s.domains().set_flags(id, None, None, Some(privacy)).await;
/// Pull the registrar's view (expiry, status, nameservers, WHOIS privacy) into the database.
    if let Ok(privacy) = reg.get_id_protection(&d.name).await {
        let _ = s.domains().set_flags(d.id, None, None, Some(privacy)).await;
/// Push the local zone to the registrar. Returns whether the registrar accepted
/// the zone. `Unsupported` (or a missing module) still leaves the local cache.
async fn push_dns(s: &AppState, d: &Domain, records: &[db::DnsRecord]) -> ApiResult<bool> {
    match reg.replace_dns(&d.name, &zone).await {
        Ok(()) => Ok(true),
        Err(RegistrarError::Unsupported) => Ok(false),
/// Whether the registrar/DNS host implements zone get/replace (not the trait default).
/// `Unsupported` → local-only cache; any other outcome means the module has DNS hooks.
async fn dns_registrar_supported(s: &AppState, d: &Domain) -> ApiResult<bool> {
    match reg.get_dns(&d.name).await {
        Err(RegistrarError::Unsupported) => Ok(false),
        _ => Ok(true),
fn dns_payload(items: Vec<db::DnsRecord>, supported: bool, pushed: Option<bool>) -> Value {
    let mut v = json!({
        "types": db::DNS_TYPES,
        "registrar_supported": supported,
        "syncable": supported,
    if let Some(p) = pushed {
        v["pushed"] = json!(p);
    v
/// Pull the remote zone into `domain_dns_records`. Clear `error.dns_unsupported`
/// when the registrar has no DNS hooks.
        return Err(AppError::Validation("error.dns_unsupported").into());
            return Err(AppError::Validation("error.dns_unsupported").into());
        .filter(|r| {
            db::DNS_TYPES
                .iter()
                .any(|t| t.eq_ignore_ascii_case(&r.rtype))
    let supported = dns_registrar_supported(&s, &d).await?;
    Ok(Json(dns_payload(
        s.domains().dns_records(id).await?,
        supported,
    let pushed = push_dns(&s, &d, &items).await?;
    let supported = pushed || dns_registrar_supported(&s, &d).await?;
        json!({ "records": items.len(), "pushed": pushed }),
        json!({ "domain_id": id, "records": items.len(), "by_staff": false, "pushed": pushed }),
    Ok(Json(dns_payload(items, supported, Some(pushed))))
    let supported = dns_registrar_supported(&s, &d).await?;
    Ok(Json(dns_payload(
        s.domains().dns_records(id).await?,
        supported,
    let pushed = push_dns(&s, &d, &items).await?;
    let supported = pushed || dns_registrar_supported(&s, &d).await?;
        json!({ "records": items.len(), "by": "admin", "pushed": pushed }),
        json!({ "domain_id": id, "records": items.len(), "by_staff": true, "pushed": pushed }),
    Ok(Json(dns_payload(items, supported, Some(pushed))))
    Ok(Json(dns_payload(items, true, None)))
    Ok(Json(dns_payload(items, true, None)))
use pelty_provisioning::registrar::{
    Contact, DnsZoneRecord, DsRecord as RegDs, RegistrarError,
};
async fn dnssec_can_sync(s: &AppState, d: &Domain) -> bool {
    d.status == "active"
        && crate::addons::registrar(s, &d.registrar)
            .ok()
            .flatten()
            .is_some()
fn dnssec_json(enabled: bool, items: Vec<db::DsRecord>, can_sync: bool) -> Value {
        "can_sync": can_sync,
async fn dnssec_payload(
    enabled: bool,
    items: Vec<db::DsRecord>,
) -> Value {
    dnssec_json(enabled, items, dnssec_can_sync(s, d).await)
fn map_reg_ds(records: Vec<RegDs>) -> Vec<db::DsRecord> {
    records
        .map(|r| db::DsRecord {
            key_tag: i32::from(r.key_tag),
            algorithm: i32::from(r.algorithm),
            digest_type: i32::from(r.digest_type),
            digest: r.digest,
        .collect()
            "/admin/domains/{id}/dnssec/sync",
            post(admin_dnssec_sync),
    Ok(Json(paged(items, page, per, total)))
    Ok(Json(paged(items, page, per, total)))
        let recs = s.domains().ds_records(id).await?.len();
        audit::record(
            &s.pool,
            Some(u.user_id),
            "domain.dnssec_changed",
            Some(&id.to_string()),
            u.ip.as_deref(),
            json!({ "enabled": enabled, "records": recs, "by_staff": true }),
        s.emit(pelty_extensions::events::DomainEvent::new(
            "domain.dnssec_changed",
            json!({ "domain_id": id, "enabled": enabled, "records": recs, "by_staff": true }),
    match sync_dnssec_from_registrar(&s, &d).await {
        Ok(_) => {}
        Err(crate::error::ApiError(AppError::Validation(_))) => {}
        Err(e) => return Err(e),
        dnssec_payload(
            &s,
            &d,
            d.dnssec,
            s.domains().ds_records(id).await?,
        .await,
        dnssec_payload(
            &s,
            &d,
            d.dnssec,
            s.domains().ds_records(id).await?,
        .await,
#[utoipa::path(post, path = "/api/v1/admin/domains/{id}/dnssec/sync", responses((status = 200), (status = 422)))]
pub async fn admin_dnssec_sync(
    let (enabled, stored) = match sync_dnssec_from_registrar(&s, &d).await? {
        Some(pair) => {
            let (enabled, items) = pair;
            audit::record(
                &s.pool,
                Some(u.user_id),
                "domain.dnssec_changed",
                Some(&id.to_string()),
                u.ip.as_deref(),
                json!({ "enabled": enabled, "records": items.len(), "by_staff": true, "sync": true }),
            )
                "domain.dnssec_changed",
                json!({ "domain_id": id, "enabled": enabled, "records": items.len(), "by_staff": true, "sync": true }),
            (enabled, items)
        None => {
            return Err(AppError::Validation("error.dnssec_sync_unavailable").into());
    Ok(Json(dnssec_payload(&s, &d, enabled, stored).await))
/// Pull DNSSEC + DS from the registrar into PeltyCMS (active domains only).
async fn sync_dnssec_from_registrar(
) -> ApiResult<Option<(bool, Vec<db::DsRecord>)>> {
        Ok(info) => {
            let mapped = map_reg_ds(info.ds_records);
            let enabled = info.enabled || !mapped.is_empty();
            let items = s.domains().replace_ds(d.id, &mapped).await?;
            s.domains().set_dnssec(d.id, enabled).await?;
            Ok(Some((enabled, items)))
        Err(RegistrarError::Unsupported) => Ok(None),
    Ok(sync_dnssec_from_registrar(s, d)
        .map(|(_, items)| items))
    Ok(Json(dnssec_payload(&s, &d, enabled, items).await))
/// Whether staff/clients can push transfer-lock changes for this domain.
async fn lock_can_sync(s: &AppState, d: &Domain) -> bool {
        return false;
async fn record_lock_changed(
    user_id: Option<Uuid>,
    domain_id: Uuid,
    locked: bool,
    audit_extra: Value,
        user_id,
        Some(&domain_id.to_string()),
        audit_extra,
        json!({ "domain_id": domain_id, "locked": locked, "by_staff": by_staff }),
    let can_sync = lock_can_sync(s, &d).await;
        "transfer_lock": { "can_sync": can_sync },
    record_lock_changed(
        id,
        b.locked,
        false,
    record_lock_changed(
        id,
        b.locked,
        true,
    let mut d = s
        apply_lock(&s, &d, locked).await?;
        record_lock_changed(
            id,
            locked,
            true,
            json!({ "locked": locked, "by": "admin", "via": "patch" }),
        d = s.domains().get(d.id).await?.ok_or(AppError::NotFound)?;
    if b.dns_management.is_some() || b.privacy.is_some() {
            .set_flags(id, b.dns_management, None, b.privacy)
        apply_lock(&s, &d, locked).await?;
        record_lock_changed(
            id,
            locked,
            false,
            json!({ "locked": locked, "via": "addons" }),
    if b.dns_management.is_some() || b.privacy.is_some() {
            .set_flags(id, b.dns_management, None, b.privacy)
        "domain.addons_changed",
        json!({ "dns_management": b.dns_management, "privacy": b.privacy }),
            apply_lock(s, d, locked).await?;
            Ok(json!(null))
