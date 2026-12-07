//! GoDaddy registrar.
#[allow(unused_imports)]
use md5::{Digest, Md5};
use pelty_addon_registrar_common::*;
use pelty_provisioning::registrar::{
    Contact, DnsZoneRecord, RegistrarError, RegistrarModule, RegistrarResult, RemoteDomain,
};
use pelty_provisioning::registrars::{RegRequest, RegTransport};
use pelty_provisioning::BoxFuture;
use serde_json::{json, Value};
use std::sync::Arc;

pub const ID: &str = "godaddy";
pub const NAME: &str = "GoDaddy";

static NO_FIELDS: Value = Value::Null;

/// Top-level members the module sets itself; a field can't replace them.
const GD_RESERVED: &[&str] = &[
    "domain",
    "period",
    "nameServers",
    "renewAuto",
    "privacy",
    "consent",
    "authCode",
];

/// Set `path` inside `v`, creating objects; never replaces a non-object on
/// the way, nor a whole object (e.g. a contact) at the end.
fn set_path(v: &mut Value, path: &[&str], val: Value) {
    let Some(o) = v.as_object_mut() else { return };
    match path {
        [last] => {
            if !o.get(*last).is_some_and(Value::is_object) {
                o.insert(last.to_string(), val);
            }
        }
        [head, rest @ ..] => set_path(
            o.entry(head.to_string()).or_insert_with(|| json!({})),
            rest,
            val,
        ),
        [] => {}
    }
}

/// Merge custom domain fields into a GoDaddy purchase/transfer body, keeping
/// the key's case (GoDaddy members are camelCase). `a.b` nests into an object
/// (`contactRegistrant.nexusCategory`); booleans and numbers stay JSON-typed.
pub fn gd_merge_fields(body: &mut Value, fields: &Value) {
    for (k, s) in pelty_provisioning::registrar::field_params(fields, &[]) {
        let path: Vec<&str> = k.split('.').collect();
        if path.iter().any(|p| p.is_empty())
            || GD_RESERVED.iter().any(|r| r.eq_ignore_ascii_case(path[0]))
        {
            continue;
        }
        let v = match &fields[&k] {
            Value::Bool(b) => Value::Bool(*b),
            Value::Number(n) => Value::Number(n.clone()),
            _ => Value::String(s),
        };
        set_path(body, &path, v);
    }
}

/// DNS types GoDaddy's records API accepts (no Namecheap URL/FRAME aliases).
const GD_DNS_TYPES: &[&str] = &["A", "AAAA", "CNAME", "MX", "NS", "TXT", "SRV", "CAA"];

pub fn settings() -> Vec<SettingField> {
    #[allow(unused_mut)]
    let mut v = vec![
        f("api_key", "text", true),
        f("api_secret", "text", true),
        f("customer_ip", "text", false),
        // Customer UUID (or shopper id) for v2 DNSSEC DS publish/clear.
        f("customer_id", "text", false),
        // Optional JSON array of DomainDnssec objects used when enabling DNSSEC.
        f("dnssec_records", "textarea", false),
    ];
    v.push(f("test_mode", "bool", false));
    v.push(f("api_base", "text", false));
    v
}

pub struct GoDaddy(Conn);

impl std::ops::Deref for GoDaddy {
    type Target = Conn;
    fn deref(&self) -> &Conn {
        &self.0
    }
}

impl GoDaddy {
    pub fn new(transport: Arc<dyn RegTransport>) -> Self {
        GoDaddy(Conn::new(NAME, transport, &Value::Null))
    }
    pub fn with_settings(transport: Arc<dyn RegTransport>, settings: &Value) -> Self {
        GoDaddy(Conn::new(NAME, transport, settings))
    }
}

// GoDaddy
impl GoDaddy {
    async fn gd(
        &self,
        method: &'static str,
        path: &str,
        body: Option<Value>,
    ) -> RegistrarResult<Value> {
        self.need(&["api_key", "api_secret"])?;
        let mut headers = vec![
            (
                "Authorization".to_string(),
                format!("sso-key {}:{}", self.s("api_key"), self.s("api_secret")),
            ),
            ("Accept".to_string(), "application/json".to_string()),
        ];
        if body.is_some() {
            headers.push(("Content-Type".into(), "application/json".into()));
        }
        let req = RegRequest {
            method,
            url: format!(
                "{}{path}",
                self.base("https://api.godaddy.com", "https://api.ote-godaddy.com")
            ),
            headers,
            body: body.map(|b| b.to_string()).unwrap_or_default(),
        };
        let (st, resp) = self.send(req).await?;
        let v: Value = if resp.trim().is_empty() {
            Value::Null
        } else {
            serde_json::from_str(&resp).unwrap_or(Value::Null)
        };
        if st == 404 {
            return Err(RegistrarError::UnknownDomain);
        }
        if !ok2xx(st) {
            return Err(remote(
                v["message"]
                    .as_str()
                    .map(str::to_string)
                    .unwrap_or(format!("HTTP {st}")),
            ));
        }
        Ok(v)
    }
    fn gd_contact(c: &Contact) -> Value {
        let (first, last) = names(c);
        json!({"nameFirst": first, "nameLast": last, "organization": c.organization, "email": c.email, "phone": c.phone,
            "addressMailing": {"address1": c.address, "city": c.city, "state": c.city, "postalCode": c.postal_code, "country": c.country}})
    }
    fn gd_consent(&self) -> Value {
        let ip = self.s("customer_ip");
        json!({"agreementKeys": ["DNRA"], "agreedBy": if ip.is_empty() { "127.0.0.1".into() } else { ip }, "agreedAt": "1970-01-01T00:00:00Z"})
    }

    fn customer_id(&self) -> RegistrarResult<String> {
        let id = self.s("customer_id");
        if id.is_empty() {
            return Err(RegistrarError::Remote(
                "GoDaddy DNSSEC needs customer_id (customer UUID) in addon settings".into(),
            ));
        }
        Ok(id)
    }

    /// DS records configured in settings, or already published on the domain.
    async fn dnssec_records_for_enable(
        &self,
        domain: &str,
        customer_id: &str,
    ) -> RegistrarResult<Vec<Value>> {
        if let Some(arr) = self.cfg.get("dnssec_records").and_then(|v| match v {
            Value::Array(a) => Some(a.clone()),
            Value::String(s) if !s.trim().is_empty() => serde_json::from_str::<Vec<Value>>(s).ok(),
            _ => None,
        }) {
            if !arr.is_empty() {
                return Ok(arr);
            }
        }
        let v = self
            .gd(
                "GET",
                &format!(
                    "/v2/customers/{}/domains/{}?includes=dnssecRecords",
                    enc(customer_id),
                    enc(domain)
                ),
                None,
            )
            .await?;
        let existing = v["dnssecRecords"].as_array().cloned().unwrap_or_default();
        if !existing.is_empty() {
            return Ok(existing);
        }
        // Zone DS rows (when GoDaddy DNS already signed the zone).
        let zone = self
            .gd(
                "GET",
                &format!("/v1/domains/{}/records/DS", enc(domain)),
                None,
            )
            .await
            .unwrap_or(Value::Null);
        let mut from_zone = vec![];
        for r in zone.as_array().into_iter().flatten() {
            if let Some(ds) = Self::ds_from_zone_record(r) {
                from_zone.push(ds);
            }
        }
        if from_zone.is_empty() {
            return Err(RegistrarError::Remote(
                "no DNSSEC DS records to publish; set dnssec_records in addon settings or sign the zone in GoDaddy DNS first".into(),
            ));
        }
        Ok(from_zone)
    }

    fn ds_from_zone_record(r: &Value) -> Option<Value> {
        let data = r["data"].as_str()?.split_whitespace().collect::<Vec<_>>();
        if data.len() < 4 {
            return None;
        }
        let key_tag: u64 = data[0].parse().ok()?;
        let alg = Self::dnssec_alg_name(data[1].parse().ok()?);
        let digest_type = Self::dnssec_digest_name(data[2].parse().ok()?);
        Some(json!({
            "keyTag": key_tag,
            "algorithm": alg,
            "digestType": digest_type,
            "digest": data[3],
        }))
    }

    fn dnssec_alg_name(n: u8) -> &'static str {
        match n {
            1 => "RSAMD5",
            3 => "DSA",
            5 => "RSASHA1",
            6 => "DSA_NSEC3_SHA1",
            7 => "RSASHA1_NSEC3_SHA1",
            8 => "RSASHA256",
            10 => "RSASHA512",
            12 => "ECC_GOST",
            13 => "ECDSAP256SHA256",
            14 => "ECDSAP384SHA384",
            15 => "ED25519",
            16 => "ED448",
            _ => "RSASHA256",
        }
    }

    fn dnssec_digest_name(n: u8) -> &'static str {
        match n {
            1 => "SHA1",
            2 => "SHA256",
            3 => "GOST",
            4 => "SHA384",
            _ => "SHA256",
        }
    }

    fn validate_dns_records(records: &[DnsZoneRecord]) -> RegistrarResult<()> {
        for r in records {
            let t = r.rtype.trim().to_ascii_uppercase();
            if !GD_DNS_TYPES.iter().any(|x| *x == t) {
                return Err(RegistrarError::Remote(format!(
                    "GoDaddy does not support DNS record type {t}"
                )));
            }
            if t == "MX" && r.priority.is_none() {
                return Err(RegistrarError::Remote(
                    "MX records require a priority".into(),
                ));
            }
        }
        Ok(())
    }
}

impl RegistrarModule for GoDaddy {
    fn id(&self) -> &'static str {
        ID
    }
    fn name(&self) -> &'static str {
        NAME
    }
    fn configure(&self, settings: &Value) -> Option<Arc<dyn RegistrarModule>> {
        Some(Arc::new(GoDaddy::with_settings(
            self.transport.clone(),
            settings,
        )))
    }

    fn available<'a>(&'a self, domain: &'a str) -> BoxFuture<'a, RegistrarResult<bool>> {
        Box::pin(async move {
            {
                let v = self
                    .gd(
                        "GET",
                        &format!("/v1/domains/available?domain={}", enc(domain)),
                        None,
                    )
                    .await?;
                Ok(v["available"].as_bool().unwrap_or(false))
            }
        })
    }

    fn register<'a>(
        &'a self,
        domain: &'a str,
        years: u32,
        expires_on: &'a str,
        registrant: &'a Contact,
        nameservers: &'a [String],
    ) -> BoxFuture<'a, RegistrarResult<()>> {
        self.register_with_fields(
            domain,
            years,
            expires_on,
            registrant,
            nameservers,
            &NO_FIELDS,
        )
    }

    fn register_with_fields<'a>(
        &'a self,
        domain: &'a str,
        years: u32,
        expires_on: &'a str,
        registrant: &'a Contact,
        nameservers: &'a [String],
        fields: &'a Value,
    ) -> BoxFuture<'a, RegistrarResult<()>> {
        Box::pin(async move {
            let _ = expires_on;
            {
                let c = Self::gd_contact(registrant);
                let mut body = json!({"domain": domain, "period": years, "nameServers": nameservers, "renewAuto": false, "privacy": false, "consent": self.gd_consent(),
                        "contactRegistrant": c, "contactAdmin": c, "contactTech": c, "contactBilling": c});
                gd_merge_fields(&mut body, fields);
                self.gd("POST", "/v1/domains/purchase", Some(body))
                    .await
                    .map(|_| ())
            }
        })
    }

    fn renew<'a>(
        &'a self,
        domain: &'a str,
        years: u32,
        _expires_on: &'a str,
    ) -> BoxFuture<'a, RegistrarResult<()>> {
        Box::pin(async move {
            self.gd(
                "POST",
                &format!("/v1/domains/{}/renew", enc(domain)),
                Some(json!({"period": years})),
            )
            .await
            .map(|_| ())
        })
    }

    fn transfer<'a>(
        &'a self,
        domain: &'a str,
        auth_code: &'a str,
        expires_on: &'a str,
    ) -> BoxFuture<'a, RegistrarResult<()>> {
        self.transfer_with_fields(domain, auth_code, expires_on, &NO_FIELDS)
    }

    fn transfer_with_fields<'a>(
        &'a self,
        domain: &'a str,
        auth_code: &'a str,
        expires_on: &'a str,
        fields: &'a Value,
    ) -> BoxFuture<'a, RegistrarResult<()>> {
        Box::pin(async move {
            let _ = expires_on;
            let mut body = json!({"authCode": auth_code, "period": 1, "privacy": false, "renewAuto": false, "consent": self.gd_consent()});
            gd_merge_fields(&mut body, fields);
            self.gd(
                "POST",
                &format!("/v1/domains/{}/transfer", enc(domain)),
                Some(body),
            )
            .await
            .map(|_| ())
        })
    }

    fn set_nameservers<'a>(
        &'a self,
        domain: &'a str,
        nameservers: &'a [String],
    ) -> BoxFuture<'a, RegistrarResult<()>> {
        Box::pin(async move {
            self.gd(
                "PATCH",
                &format!("/v1/domains/{}", enc(domain)),
                Some(json!({"nameServers": nameservers})),
            )
            .await
            .map(|_| ())
        })
    }

    fn set_contact<'a>(
        &'a self,
        domain: &'a str,
        c: &'a Contact,
    ) -> BoxFuture<'a, RegistrarResult<()>> {
        Box::pin(async move {
            self.gd(
                "PATCH",
                &format!("/v1/domains/{}/contacts", enc(domain)),
                Some(json!({"contactRegistrant": Self::gd_contact(c)})),
            )
            .await
            .map(|_| ())
        })
    }

    fn info<'a>(&'a self, domain: &'a str) -> BoxFuture<'a, RegistrarResult<RemoteDomain>> {
        Box::pin(async move {
            let bad = || RegistrarError::Remote("registrar returned no expiry date".into());
            {
                let v = self
                    .gd("GET", &format!("/v1/domains/{}", enc(domain)), None)
                    .await?;
                let exp = v["expires"].as_str().and_then(iso_date).ok_or_else(bad)?;
                let ns = v["nameServers"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str().map(str::to_string))
                            .collect()
                    })
                    .unwrap_or_default();
                Ok(RemoteDomain {
                    expires_on: exp,
                    status: norm_status(v["status"].as_str().unwrap_or("ACTIVE")),
                    nameservers: ns,
                })
            }
        })
    }

    fn epp_code<'a>(&'a self, domain: &'a str) -> BoxFuture<'a, RegistrarResult<Option<String>>> {
        Box::pin(async move {
            {
                let v = self
                    .gd("GET", &format!("/v1/domains/{}", enc(domain)), None)
                    .await?;
                Ok(v["authCode"].as_str().map(str::to_string))
            }
        })
    }

    fn set_lock<'a>(&'a self, domain: &'a str, locked: bool) -> BoxFuture<'a, RegistrarResult<()>> {
        Box::pin(async move {
            self.gd(
                "PATCH",
                &format!("/v1/domains/{}", enc(domain)),
                Some(json!({ "locked": locked })),
            )
            .await
            .map(|_| ())
        })
    }

    fn set_id_protection<'a>(
        &'a self,
        domain: &'a str,
        enabled: bool,
    ) -> BoxFuture<'a, RegistrarResult<()>> {
        Box::pin(async move {
            // Free Domain Privacy: hide WHOIS via exposeWhois; exposing needs consent.
            let ip = {
                let ip = self.s("customer_ip");
                if ip.is_empty() {
                    "127.0.0.1".into()
                } else {
                    ip
                }
            };
            let mut body = json!({ "exposeWhois": !enabled });
            if !enabled {
                body["consent"] = json!({
                    "agreementKeys": ["EXPOSE_WHOIS"],
                    "agreedBy": ip,
                    "agreedAt": "1970-01-01T00:00:00Z",
                });
            }
            self.gd("PATCH", &format!("/v1/domains/{}", enc(domain)), Some(body))
                .await
                .map(|_| ())
        })
    }

    fn get_dns<'a>(
        &'a self,
        domain: &'a str,
    ) -> BoxFuture<'a, RegistrarResult<Vec<DnsZoneRecord>>> {
        Box::pin(async move {
            let v = self
                .gd("GET", &format!("/v1/domains/{}/records", enc(domain)), None)
                .await?;
            let mut out = vec![];
            for r in v.as_array().into_iter().flatten() {
                let host = r["name"].as_str().unwrap_or("@");
                let host = if host.eq_ignore_ascii_case(domain) || host.is_empty() {
                    "@".into()
                } else {
                    host.trim_end_matches(&format!(".{domain}"))
                        .trim_end_matches('.')
                        .to_string()
                };
                out.push(DnsZoneRecord {
                    rtype: r["type"].as_str().unwrap_or("A").into(),
                    host,
                    value: r["data"].as_str().unwrap_or_default().into(),
                    ttl: r["ttl"].as_u64().unwrap_or(600) as u32,
                    priority: r["priority"].as_u64().map(|p| p as u32),
                });
            }
            Ok(out)
        })
    }

    fn replace_dns<'a>(
        &'a self,
        domain: &'a str,
        records: &'a [DnsZoneRecord],
    ) -> BoxFuture<'a, RegistrarResult<()>> {
        Box::pin(async move {
            Self::validate_dns_records(records)?;
            let body: Vec<Value> = records
                .iter()
                .map(|r| {
                    let mut o = json!({
                        "type": r.rtype.trim().to_ascii_uppercase(),
                        "name": if r.host.trim().is_empty() { "@" } else { r.host.trim() },
                        "data": r.value,
                        "ttl": r.ttl.max(600),
                    });
                    if let Some(pr) = r.priority {
                        o["priority"] = json!(pr);
                    }
                    o
                })
                .collect();
            self.gd(
                "PUT",
                &format!("/v1/domains/{}/records", enc(domain)),
                Some(json!(body)),
            )
            .await
            .map(|_| ())
        })
    }

    fn set_dnssec<'a>(
        &'a self,
        domain: &'a str,
        enabled: bool,
    ) -> BoxFuture<'a, RegistrarResult<()>> {
        Box::pin(async move {
            let cid = self.customer_id()?;
            let path = format!(
                "/v2/customers/{}/domains/{}/dnssecRecords",
                enc(&cid),
                enc(domain)
            );
            if enabled {
                let records = self.dnssec_records_for_enable(domain, &cid).await?;
                self.gd("PATCH", &path, Some(json!(records)))
                    .await
                    .map(|_| ())
            } else {
                let v = self
                    .gd(
                        "GET",
                        &format!(
                            "/v2/customers/{}/domains/{}?includes=dnssecRecords",
                            enc(&cid),
                            enc(domain)
                        ),
                        None,
                    )
                    .await?;
                let records = v["dnssecRecords"].as_array().cloned().unwrap_or_default();
                if records.is_empty() {
                    return Ok(());
                }
                self.gd("DELETE", &path, Some(json!(records)))
                    .await
                    .map(|_| ())
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pelty_provisioning::registrars::MockRegTransport;
    #[allow(unused_imports)]
    use serde_json::json;

    fn reg(settings: Value) -> (GoDaddy, MockRegTransport) {
        let t = MockRegTransport::default();
        (GoDaddy::with_settings(Arc::new(t.clone()), &settings), t)
    }
    #[allow(dead_code)]
    fn contact() -> Contact {
        Contact {
            name: "Ada Lovelace".into(),
            email: "ada@example.com".into(),
            phone: "+40.700000000".into(),
            address: "Str 1".into(),
            city: "Cluj".into(),
            postal_code: "400000".into(),
            country: "RO".into(),
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn godaddy_flow() {
        let (r, t) = reg(json!({"api_key": "K", "api_secret": "S"}));
        t.push(200, r#"{"available":true,"domain":"pelty.io"}"#);
        assert!(r.available("pelty.io").await.unwrap());
        let q = &t.requests()[0];
        assert_eq!(q.header("Authorization"), Some("sso-key K:S"));
        assert_eq!(
            q.url,
            "https://api.godaddy.com/v1/domains/available?domain=pelty.io"
        );
        t.push(200, r#"{"orderId":1}"#);
        r.register("pelty.io", 1, "", &contact(), &["ns1.g".into()])
            .await
            .unwrap();
        let b: Value = serde_json::from_str(&t.requests()[1].body).unwrap();
        assert_eq!(b["contactRegistrant"]["nameLast"], "Lovelace");
        assert_eq!(b["consent"]["agreementKeys"][0], "DNRA");
        t.push(200, r#"{"expires":"2027-06-01T00:00:00.000Z","status":"ACTIVE","nameServers":["a","b"],"authCode":"GD-1"}"#);
        assert_eq!(r.info("pelty.io").await.unwrap().expires_on, "2027-06-01");
        t.push(200, r#"{"authCode":"GD-1"}"#);
        assert_eq!(
            r.epp_code("pelty.io").await.unwrap().as_deref(),
            Some("GD-1")
        );
        t.push(404, r#"{"code":"NOT_FOUND","message":"x"}"#);
        assert!(matches!(
            r.info("nope.io").await,
            Err(RegistrarError::UnknownDomain)
        ));
        t.push(204, "");
        r.set_nameservers("pelty.io", &["n1".into()]).await.unwrap();
        assert_eq!(t.requests()[5].method, "PATCH");
        t.push(200, r#"{"orderId":9}"#);
        r.renew("pelty.io", 2, "2027-06-01").await.unwrap();
        t.push(422, r#"{"message":"Invalid authorization code"}"#);
        assert!(matches!(
            r.transfer("pelty.io", "bad", "").await,
            Err(RegistrarError::BadAuthCode)
        ));
        t.push(
            200,
            r#"[{"type":"A","name":"pelty.io","data":"1.2.3.4","ttl":600}]"#,
        );
        let zone = r.get_dns("pelty.io").await.unwrap();
        assert_eq!(zone[0].host, "@");
        assert_eq!(zone[0].value, "1.2.3.4");
        t.push(200, "");
        r.replace_dns(
            "pelty.io",
            &[DnsZoneRecord {
                rtype: "TXT".into(),
                host: "@".into(),
                value: "v=spf1 -all".into(),
                ttl: 600,
                priority: None,
            }],
        )
        .await
        .unwrap();
        assert_eq!(t.requests().last().unwrap().method, "PUT");
        let err = r
            .replace_dns(
                "pelty.io",
                &[DnsZoneRecord {
                    rtype: "URL".into(),
                    host: "@".into(),
                    value: "https://example.com".into(),
                    ttl: 600,
                    priority: None,
                }],
            )
            .await
            .unwrap_err();
        assert!(matches!(err, RegistrarError::Remote(m) if m.contains("URL")));
        t.push(204, "");
        r.set_lock("pelty.io", true).await.unwrap();
        let lock_body: Value = serde_json::from_str(&t.requests().last().unwrap().body).unwrap();
        assert_eq!(lock_body["locked"], true);
        t.push(204, "");
        r.set_id_protection("pelty.io", true).await.unwrap();
        let priv_body: Value = serde_json::from_str(&t.requests().last().unwrap().body).unwrap();
        assert_eq!(priv_body["exposeWhois"], false);
    }

    #[tokio::test]
    async fn godaddy_dnssec_enable_disable() {
        let (r, t) = reg(json!({
            "api_key": "K",
            "api_secret": "S",
            "customer_id": "cust-1",
            "dnssec_records": [{"keyTag": 12345, "algorithm": "RSASHA256", "digestType": "SHA256", "digest": "abcdef"}]
        }));
        t.push(200, "");
        r.set_dnssec("pelty.io", true).await.unwrap();
        {
            let reqs = t.requests();
            let q = reqs.last().unwrap();
            assert_eq!(q.method, "PATCH");
            assert!(q
                .url
                .contains("/v2/customers/cust-1/domains/pelty.io/dnssecRecords"));
            let body: Value = serde_json::from_str(&q.body).unwrap();
            assert_eq!(body[0]["keyTag"], 12345);
        }

        t.push(
            200,
            r#"{"dnssecRecords":[{"keyTag":12345,"algorithm":"RSASHA256","digestType":"SHA256","digest":"abcdef"}]}"#,
        );
        t.push(200, "");
        r.set_dnssec("pelty.io", false).await.unwrap();
        {
            let reqs = t.requests();
            let q = reqs.last().unwrap();
            assert_eq!(q.method, "DELETE");
            assert!(q.url.contains("/dnssecRecords"));
        }
    }

    #[tokio::test]
    async fn godaddy_dnssec_needs_customer_id() {
        let (r, _) = reg(json!({"api_key": "K", "api_secret": "S"}));
        let err = r.set_dnssec("pelty.io", true).await.unwrap_err();
        assert!(matches!(err, RegistrarError::Remote(m) if m.contains("customer_id")));
    }
}
