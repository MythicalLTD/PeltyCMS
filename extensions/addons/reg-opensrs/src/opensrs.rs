//! OpenSRS registrar.
#[allow(unused_imports)]
use md5::{Digest, Md5};
use pelty_addon_registrar_common::*;
use pelty_provisioning::registrar::{
    Contact, DnsZoneRecord, RegistrarError, RegistrarModule, RegistrarResult, RemoteDomain,
};
use pelty_provisioning::registrars::{RegRequest, RegTransport};
use pelty_provisioning::BoxFuture;
use serde_json::{json, Map, Value};
use std::sync::Arc;

pub const ID: &str = "opensrs";
pub const NAME: &str = "OpenSRS";

pub fn settings() -> Vec<SettingField> {
    #[allow(unused_mut)]
    let mut v = vec![
        f("username", "text", true),
        f("api_key", "text", true),
        f("reg_username", "text", false),
        f("reg_password", "text", false),
    ];
    v.push(f("test_mode", "bool", false));
    v.push(f("api_base", "text", false));
    v
}

pub struct OpenSrs(Conn);

impl std::ops::Deref for OpenSrs {
    type Target = Conn;
    fn deref(&self) -> &Conn {
        &self.0
    }
}

impl OpenSrs {
    pub fn new(transport: Arc<dyn RegTransport>) -> Self {
        OpenSrs(Conn::new(NAME, transport, &Value::Null))
    }
    pub fn with_settings(transport: Arc<dyn RegTransport>, settings: &Value) -> Self {
        OpenSrs(Conn::new(NAME, transport, settings))
    }
}

// OpenSRS
/// OpenSRS XCP signature: md5(md5(xml + key) + key), lowercase hex.
pub fn opensrs_signature(xml: &str, key: &str) -> String {
    let h = |s: &str| {
        Md5::digest(s.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    };
    h(&format!("{}{key}", h(&format!("{xml}{key}"))))
}

fn xcp_value(v: &Value) -> String {
    match v {
        Value::Object(m) => {
            let items: String = m
                .iter()
                .map(|(k, v)| format!("<item key=\"{}\">{}</item>", xml_escape(k), xcp_value(v)))
                .collect();
            format!("<dt_assoc>{items}</dt_assoc>")
        }
        Value::Array(a) => {
            let items: String = a
                .iter()
                .enumerate()
                .map(|(i, v)| format!("<item key=\"{i}\">{}</item>", xcp_value(v)))
                .collect();
            format!("<dt_array>{items}</dt_array>")
        }
        Value::String(s) => xml_escape(s),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// Value of `<item key="k">` (first, scalar content).
fn xcp_item(xml: &str, key: &str) -> Option<String> {
    let k = format!("<item key=\"{key}\">");
    let i = xml.find(&k)? + k.len();
    let rest = &xml[i..];
    let j = rest.find('<')?;
    Some(xml_unescape(rest[..j].trim()))
}

impl OpenSrs {
    async fn osrs(
        &self,
        action: &str,
        object: &str,
        attrs: Value,
        top: &[(&str, &str)],
    ) -> RegistrarResult<String> {
        self.need(&["username", "api_key"])?;
        let mut body = Map::new();
        body.insert("protocol".into(), json!("XCP"));
        body.insert("action".into(), json!(action));
        body.insert("object".into(), json!(object));
        for (k, v) in top {
            body.insert((*k).into(), json!(v));
        }
        body.insert("attributes".into(), attrs);
        let xml = format!(
            "<?xml version='1.0' encoding='UTF-8' standalone='no' ?><!DOCTYPE OPS_envelope SYSTEM 'ops.dtd'><OPS_envelope><header><version>0.9</version></header><body><data_block>{}</data_block></body></OPS_envelope>",
            xcp_value(&Value::Object(body))
        );
        let sig = opensrs_signature(&xml, &self.s("api_key"));
        let req = RegRequest {
            method: "POST",
            url: self.base(
                "https://rr-n1-tor.opensrs.net:55443",
                "https://horizon.opensrs.net:55443",
            ),
            headers: vec![
                ("Content-Type".into(), "text/xml".into()),
                ("X-Username".into(), self.s("username")),
                ("X-Signature".into(), sig),
            ],
            body: xml,
        };
        let (st, resp) = self.send(req).await?;
        if !ok2xx(st) || xcp_item(&resp, "is_success").as_deref() != Some("1") {
            return Err(remote(
                xcp_item(&resp, "response_text").unwrap_or_else(|| format!("HTTP {st}")),
            ));
        }
        Ok(resp)
    }
    fn osrs_contact(c: &Contact) -> Value {
        let (first, last) = names(c);
        json!({"first_name": first, "last_name": last, "org_name": if c.organization.is_empty() { c.name.clone() } else { c.organization.clone() },
            "address1": c.address, "city": c.city, "state": c.city, "postal_code": c.postal_code, "country": c.country, "phone": c.phone, "email": c.email})
    }
    fn osrs_creds(&self) -> (String, String) {
        let u = self.s("reg_username");
        let p = self.s("reg_password");
        (
            if u.is_empty() { "pelty".into() } else { u },
            if p.is_empty() {
                self.s("api_key").chars().take(16).collect()
            } else {
                p
            },
        )
    }

    /// OpenSRS apex host is an empty subdomain; `@` / bare zone → "".
    fn osrs_subdomain(host: &str) -> String {
        let h = host.trim().trim_end_matches('.');
        if h.is_empty() || h == "@" {
            String::new()
        } else {
            h.to_string()
        }
    }

    fn osrs_host_label(subdomain: &str) -> String {
        let s = subdomain.trim();
        if s.is_empty() {
            "@".into()
        } else {
            s.to_string()
        }
    }

    /// Names from a GET `all_info` (or similar) `nameserver_list` array only.
    fn osrs_parse_nameservers(xml: &str) -> Vec<String> {
        let marker = "<item key=\"nameserver_list\">";
        let Some(start) = xml.find(marker) else {
            return vec![];
        };
        let rest = &xml[start + marker.len()..];
        let chunk = match rest.find("</dt_array>") {
            Some(i) => &rest[..i],
            None => rest,
        };
        chunk
            .match_indices("<item key=\"name\">")
            .filter_map(|(i, _)| xcp_item(&chunk[i..], "name"))
            .filter(|n| !n.is_empty())
            .collect()
    }

    /// Flatten GET_DNS_ZONE `records` assoc into DnsZoneRecord rows.
    fn osrs_parse_dns(xml: &str) -> Vec<DnsZoneRecord> {
        let mut out = vec![];
        for rtype in ["A", "AAAA", "CNAME", "MX", "TXT", "SRV"] {
            let key = format!("<item key=\"{rtype}\">");
            let Some(start) = xml.find(&key) else {
                continue;
            };
            let rest = &xml[start + key.len()..];
            // Walk each <dt_assoc>…</dt_assoc> block under this type array.
            let mut from = 0;
            let lower = rest.to_ascii_lowercase();
            while let Some(i) = lower[from..].find("<dt_assoc>") {
                let block_start = from + i;
                let Some(rel_end) = lower[block_start..].find("</dt_assoc>") else {
                    break;
                };
                let block = &rest[block_start..block_start + rel_end];
                // Nested type arrays end when we hit the next top-level type item.
                if block.contains("<item key=\"A\">")
                    || block.contains("<item key=\"AAAA\">")
                    || block.contains("<item key=\"CNAME\">")
                    || block.contains("<item key=\"MX\">")
                    || block.contains("<item key=\"TXT\">")
                    || block.contains("<item key=\"SRV\">")
                {
                    from = block_start + rel_end + "</dt_assoc>".len();
                    continue;
                }
                let sub = xcp_item(block, "subdomain").unwrap_or_default();
                let host = Self::osrs_host_label(&sub);
                let (value, priority) = match rtype {
                    "A" => (xcp_item(block, "ip_address").unwrap_or_default(), None),
                    "AAAA" => (xcp_item(block, "ipv6_address").unwrap_or_default(), None),
                    "CNAME" | "MX" => (
                        xcp_item(block, "hostname").unwrap_or_default(),
                        xcp_item(block, "priority").and_then(|s| s.parse().ok()),
                    ),
                    "TXT" => (xcp_item(block, "text").unwrap_or_default(), None),
                    "SRV" => {
                        let hostname = xcp_item(block, "hostname").unwrap_or_default();
                        let weight = xcp_item(block, "weight").unwrap_or_else(|| "0".into());
                        let port = xcp_item(block, "port").unwrap_or_else(|| "0".into());
                        (
                            format!("{weight} {port} {hostname}"),
                            xcp_item(block, "priority").and_then(|s| s.parse().ok()),
                        )
                    }
                    _ => (String::new(), None),
                };
                if !value.is_empty() || rtype == "TXT" {
                    out.push(DnsZoneRecord {
                        rtype: rtype.into(),
                        host,
                        value,
                        ttl: 3600,
                        priority,
                    });
                }
                from = block_start + rel_end + "</dt_assoc>".len();
            }
        }
        out
    }

    fn osrs_dns_payload(records: &[DnsZoneRecord]) -> Value {
        let mut by_type: Map<String, Value> = Map::new();
        for r in records {
            let rtype = r.rtype.to_ascii_uppercase();
            let sub = Self::osrs_subdomain(&r.host);
            let obj = match rtype.as_str() {
                "A" => json!({"subdomain": sub, "ip_address": r.value}),
                "AAAA" => json!({"subdomain": sub, "ipv6_address": r.value}),
                "CNAME" => json!({"subdomain": sub, "hostname": r.value}),
                "MX" => json!({
                    "subdomain": sub,
                    "hostname": r.value,
                    "priority": r.priority.unwrap_or(10).to_string(),
                }),
                "TXT" => json!({"subdomain": sub, "text": r.value}),
                "SRV" => {
                    let mut weight = "0".to_string();
                    let mut port = "0".to_string();
                    let mut hostname = r.value.clone();
                    let parts: Vec<&str> = r.value.split_whitespace().collect();
                    if parts.len() >= 3 {
                        weight = parts[0].into();
                        port = parts[1].into();
                        hostname = parts[2..].join(" ");
                    }
                    json!({
                        "subdomain": sub,
                        "priority": r.priority.unwrap_or(0).to_string(),
                        "weight": weight,
                        "port": port,
                        "hostname": hostname,
                    })
                }
                _ => continue,
            };
            let arr = by_type.entry(rtype).or_insert_with(|| Value::Array(vec![]));
            if let Value::Array(a) = arr {
                a.push(obj);
            }
        }
        Value::Object(by_type)
    }
}

impl RegistrarModule for OpenSrs {
    fn id(&self) -> &'static str {
        ID
    }
    fn name(&self) -> &'static str {
        NAME
    }
    fn configure(&self, settings: &Value) -> Option<Arc<dyn RegistrarModule>> {
        Some(Arc::new(OpenSrs::with_settings(
            self.transport.clone(),
            settings,
        )))
    }

    fn available<'a>(&'a self, domain: &'a str) -> BoxFuture<'a, RegistrarResult<bool>> {
        Box::pin(async move {
            {
                let b = self
                    .osrs("LOOKUP", "DOMAIN", json!({"domain": domain}), &[])
                    .await?;
                Ok(xcp_item(&b, "status").as_deref() == Some("available"))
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
            &serde_json::Value::Null,
        )
    }

    fn register_with_fields<'a>(
        &'a self,
        domain: &'a str,
        years: u32,
        expires_on: &'a str,
        registrant: &'a Contact,
        nameservers: &'a [String],
        fields: &'a serde_json::Value,
    ) -> BoxFuture<'a, RegistrarResult<()>> {
        Box::pin(async move {
            let _ = expires_on;
            {
                let (u, pw) = self.osrs_creds();
                let c = Self::osrs_contact(registrant);
                let ns: Vec<Value> = nameservers
                    .iter()
                    .enumerate()
                    .map(|(i, n)| json!({"sortorder": (i + 1).to_string(), "name": n}))
                    .collect();
                let attrs = json!({"domain": domain, "period": years.to_string(), "reg_type": "new", "reg_username": u, "reg_password": pw,
                        "handle": "process", "custom_tech_contact": "0", "custom_nameservers": if ns.is_empty() { "0" } else { "1" },
                        "contact_set": {"owner": c, "admin": c, "billing": c, "tech": c}, "nameserver_list": ns});
                let mut attrs = attrs;
                let tld = pelty_provisioning::registrar::field_params(fields, &[]);
                if !tld.is_empty() {
                    // Custom domain fields go to OpenSRS `tld_data`.
                    attrs["tld_data"] = Value::Object(
                        tld.into_iter()
                            .map(|(k, v)| (k, Value::String(v)))
                            .collect(),
                    );
                }
                self.osrs("SW_REGISTER", "DOMAIN", attrs, &[])
                    .await
                    .map(|_| ())
            }
        })
    }

    fn renew<'a>(
        &'a self,
        domain: &'a str,
        years: u32,
        expires_on: &'a str,
    ) -> BoxFuture<'a, RegistrarResult<()>> {
        Box::pin(async move {
            {
                // OpenSRS wants the *current* expiry year: new expiry minus the renewal term.
                let new_year: i32 = expires_on
                    .get(..4)
                    .and_then(|y| y.parse().ok())
                    .unwrap_or(0);
                let cur = (new_year - years as i32).to_string();
                self.osrs("RENEW", "DOMAIN", json!({"domain": domain, "period": years.to_string(), "currentexpirationyear": cur, "handle": "process", "auto_renew": "0"}), &[]).await.map(|_| ())
            }
        })
    }

    fn transfer<'a>(
        &'a self,
        domain: &'a str,
        auth_code: &'a str,
        expires_on: &'a str,
    ) -> BoxFuture<'a, RegistrarResult<()>> {
        Box::pin(async move {
            let _ = expires_on;
            {
                let (u, pw) = self.osrs_creds();
                self.osrs("SW_REGISTER", "DOMAIN", json!({"domain": domain, "period": "1", "reg_type": "transfer", "auth_info": auth_code, "reg_username": u, "reg_password": pw, "handle": "process"}), &[]).await.map(|_| ())
            }
        })
    }

    fn set_nameservers<'a>(
        &'a self,
        domain: &'a str,
        nameservers: &'a [String],
    ) -> BoxFuture<'a, RegistrarResult<()>> {
        Box::pin(async move {
            // `domain` is a top-level XCP field for this action (not attributes).
            self.osrs(
                "ADVANCED_UPDATE_NAMESERVERS",
                "DOMAIN",
                json!({"op_type": "assign", "assign_ns": nameservers}),
                &[("domain", domain)],
            )
            .await
            .map(|_| ())
        })
    }

    fn set_lock<'a>(&'a self, domain: &'a str, locked: bool) -> BoxFuture<'a, RegistrarResult<()>> {
        Box::pin(async move {
            self.osrs(
                "MODIFY",
                "DOMAIN",
                json!({
                    "domain": domain,
                    "data": "status",
                    "lock_state": if locked { "1" } else { "0" },
                }),
                &[],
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
            self.osrs(
                "MODIFY",
                "DOMAIN",
                json!({
                    "domain": domain,
                    "data": "whois_privacy_state",
                    "state": if enabled { "enable" } else { "disable" },
                }),
                &[],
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
            self.osrs("UPDATE_CONTACTS", "DOMAIN", json!({"domain": domain, "types": ["owner"], "contact_set": {"owner": Self::osrs_contact(c)}}), &[]).await.map(|_| ())
        })
    }

    fn info<'a>(&'a self, domain: &'a str) -> BoxFuture<'a, RegistrarResult<RemoteDomain>> {
        Box::pin(async move {
            let bad = || RegistrarError::Remote("registrar returned no expiry date".into());
            {
                let b = self
                    .osrs(
                        "GET",
                        "DOMAIN",
                        json!({"type": "all_info"}),
                        &[("domain", domain)],
                    )
                    .await?;
                let exp = xcp_item(&b, "registry_expiredate")
                    .and_then(|s| iso_date(&s))
                    .ok_or_else(bad)?;
                Ok(RemoteDomain {
                    expires_on: exp,
                    status: "active".into(),
                    nameservers: Self::osrs_parse_nameservers(&b),
                })
            }
        })
    }

    fn epp_code<'a>(&'a self, domain: &'a str) -> BoxFuture<'a, RegistrarResult<Option<String>>> {
        Box::pin(async move {
            {
                let b = self
                    .osrs(
                        "GET",
                        "DOMAIN",
                        json!({"type": "domain_auth_info"}),
                        &[("domain", domain)],
                    )
                    .await?;
                Ok(xcp_item(&b, "domain_auth_info"))
            }
        })
    }

    fn get_dns<'a>(
        &'a self,
        domain: &'a str,
    ) -> BoxFuture<'a, RegistrarResult<Vec<DnsZoneRecord>>> {
        Box::pin(async move {
            let b = self
                .osrs("GET_DNS_ZONE", "DOMAIN", json!({"domain": domain}), &[])
                .await?;
            Ok(Self::osrs_parse_dns(&b))
        })
    }

    fn replace_dns<'a>(
        &'a self,
        domain: &'a str,
        records: &'a [DnsZoneRecord],
    ) -> BoxFuture<'a, RegistrarResult<()>> {
        Box::pin(async move {
            // SET_DNS_ZONE replaces the whole zone in one call.
            self.osrs(
                "SET_DNS_ZONE",
                "DOMAIN",
                json!({
                    "domain": domain,
                    "records": Self::osrs_dns_payload(records),
                }),
                &[],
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
            // OpenSRS only publishes caller-supplied DS records; there is no
            // XCP auto-sign switch. Disabling clears the DS set at the registry.
            if enabled {
                return Err(RegistrarError::Unsupported);
            }
            self.osrs(
                "SET_DNSSEC_INFO",
                "DOMAIN",
                json!({"domain": domain, "dnssec": []}),
                &[],
            )
            .await
            .map(|_| ())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pelty_provisioning::registrars::MockRegTransport;
    #[allow(unused_imports)]
    use serde_json::json;

    fn reg(settings: Value) -> (OpenSrs, MockRegTransport) {
        let t = MockRegTransport::default();
        (OpenSrs::with_settings(Arc::new(t.clone()), &settings), t)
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
    async fn opensrs_signs_and_parses() {
        assert_eq!(
            opensrs_signature("", ""),
            "74be16979710d4c4e7c6647856088456"
        );
        let (r, t) = reg(json!({"username": "res", "api_key": "KEY", "test_mode": true}));
        t.push(200, r#"<OPS_envelope><body><data_block><dt_assoc><item key="is_success">1</item><item key="response_code">210</item><item key="attributes"><dt_assoc><item key="status">available</item></dt_assoc></item></dt_assoc></data_block></body></OPS_envelope>"#);
        assert!(r.available("pelty.org").await.unwrap());
        let q = &t.requests()[0];
        assert_eq!(q.url, "https://horizon.opensrs.net:55443");
        assert_eq!(
            q.header("X-Signature").map(str::to_string),
            Some(opensrs_signature(&q.body, "KEY"))
        );
        assert!(
            q.body.contains("<item key=\"action\">LOOKUP</item>")
                && q.body.contains("<item key=\"domain\">pelty.org</item>")
        );
        t.push(200, r#"<dt_assoc><item key="is_success">1</item><item key="attributes"><dt_assoc><item key="registry_expiredate">2030-02-03 12:00:00</item><item key="nameserver_list"><dt_array><item key="0"><dt_assoc><item key="name">ns1.o.com</item></dt_assoc></item></dt_array></item></dt_assoc></item></dt_assoc>"#);
        let i = r.info("pelty.org").await.unwrap();
        assert_eq!(
            (i.expires_on.as_str(), i.nameservers.len()),
            ("2030-02-03", 1)
        );
        t.push(200, r#"<item key="is_success">1</item>"#);
        r.renew("pelty.org", 2, "2032-02-03").await.unwrap();
        assert!(t.requests()[2]
            .body
            .contains("<item key=\"currentexpirationyear\">2030</item>"));
        t.push(200, r#"<item key="is_success">0</item><item key="response_text">Invalid domain authorization code</item>"#);
        assert!(matches!(
            r.transfer("x.org", "no", "").await,
            Err(RegistrarError::BadAuthCode)
        ));
        t.push(
            200,
            r#"<item key="is_success">1</item><item key="attributes"><dt_assoc><item key="records"><dt_assoc><item key="A"><dt_array><item key="0"><dt_assoc><item key="subdomain"></item><item key="ip_address">1.2.3.4</item></dt_assoc></item></dt_array></item></dt_assoc></item></dt_assoc></item>"#,
        );
        let rows = r.get_dns("pelty.org").await.unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(
            (rows[0].host.as_str(), rows[0].value.as_str()),
            ("@", "1.2.3.4")
        );
        {
            let reqs = t.requests();
            assert!(reqs.last().unwrap().body.contains("GET_DNS_ZONE"));
        }
        t.push(200, r#"<item key="is_success">1</item>"#);
        r.replace_dns(
            "pelty.org",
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
        let reqs = t.requests();
        let body = &reqs.last().unwrap().body;
        assert!(
            body.contains("SET_DNS_ZONE")
                && body.contains("<item key=\"TXT\">")
                && body.contains("<item key=\"text\">v=spf1 -all</item>")
        );
        t.push(200, r#"<item key="is_success">1</item>"#);
        r.set_nameservers(
            "pelty.org",
            &["ns1.pelty.org".into(), "ns2.pelty.org".into()],
        )
        .await
        .unwrap();
        {
            let reqs = t.requests();
            let body = &reqs.last().unwrap().body;
            assert!(
                body.contains("ADVANCED_UPDATE_NAMESERVERS")
                    && body.contains("<item key=\"domain\">pelty.org</item>")
                    && body.contains("<item key=\"op_type\">assign</item>")
                    && body.contains("<item key=\"0\">ns1.pelty.org</item>")
                    && body.contains("<item key=\"1\">ns2.pelty.org</item>")
            );
        }
        assert!(matches!(
            r.set_dnssec("pelty.org", true).await,
            Err(RegistrarError::Unsupported)
        ));
        t.push(200, r#"<item key="is_success">1</item>"#);
        r.set_dnssec("pelty.org", false).await.unwrap();
        {
            let reqs = t.requests();
            let body = &reqs.last().unwrap().body;
            assert!(
                body.contains("SET_DNSSEC_INFO")
                    && body.contains("<item key=\"domain\">pelty.org</item>")
                    && body.contains("<item key=\"dnssec\"><dt_array></dt_array></item>")
            );
        }
    }

    #[test]
    fn opensrs_parses_nameserver_list_only() {
        let xml = r#"<dt_assoc><item key="org_name">Acme</item><item key="nameserver_list"><dt_array><item key="0"><dt_assoc><item key="name">ns1.o.com</item></dt_assoc></item><item key="1"><dt_assoc><item key="name">ns2.o.com</item></dt_assoc></item></dt_array></item></dt_assoc>"#;
        assert_eq!(
            OpenSrs::osrs_parse_nameservers(xml),
            vec!["ns1.o.com".to_string(), "ns2.o.com".into()]
        );
        assert!(OpenSrs::osrs_parse_nameservers(r#"<item key="name">orphan</item>"#).is_empty());
    }

    #[test]
    fn opensrs_dns_payload_roundtrips_mx() {
        let rows = [DnsZoneRecord {
            rtype: "MX".into(),
            host: "@".into(),
            value: "mail.pelty.org".into(),
            ttl: 3600,
            priority: Some(10),
        }];
        let payload = OpenSrs::osrs_dns_payload(&rows);
        assert_eq!(payload["MX"][0]["hostname"], "mail.pelty.org");
        assert_eq!(payload["MX"][0]["priority"], "10");
        assert_eq!(payload["MX"][0]["subdomain"], "");
    }
}
