//! HEXONET registrar (ISPAPI key=value protocol).
use pelty_addon_registrar_common::*;
use pelty_provisioning::registrar::{
    Contact, DnsZoneRecord, RegistrarError, RegistrarModule, RegistrarResult, RemoteDomain,
};
use pelty_provisioning::registrars::{RegRequest, RegTransport};
use pelty_provisioning::BoxFuture;
use serde_json::{json, Map, Value};
use std::sync::Arc;

pub const ID: &str = "hexonet";
pub const NAME: &str = "HEXONET";

static NO_FIELDS: Value = Value::Null;

/// Custom domain fields as ISPAPI extension parameters (`X-…`).
pub fn hx_ext_params(fields: &Value) -> Vec<(String, String)> {
    pelty_provisioning::registrar::field_params(fields, &[])
        .into_iter()
        .map(|(k, v)| {
            let k = if k.len() > 2 && k[..2].eq_ignore_ascii_case("x-") {
                k
            } else {
                format!("X-{}", k.to_ascii_uppercase().replace(['_', '.'], "-"))
            };
            (k, v)
        })
        .collect()
}

/// Parse an ISPAPI / HEXONET plain-text response.
pub fn hx_parse(body: &str) -> (u32, String, Map<String, Value>) {
    let mut code = 0;
    let mut desc = String::new();
    let mut props: Map<String, Value> = Map::new();
    for line in body.lines() {
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let (k, v) = (k.trim(), v.trim().to_string());
        if k.eq_ignore_ascii_case("code") {
            code = v.parse().unwrap_or(0);
        } else if k.eq_ignore_ascii_case("description") {
            desc = v;
        } else if let Some(rest) = k.strip_prefix("property[") {
            let name = rest.split(']').next().unwrap_or("").to_ascii_lowercase();
            if let Value::Array(a) = props.entry(name).or_insert_with(|| json!([])) {
                a.push(Value::String(v));
            }
        }
    }
    (code, desc, props)
}

fn first(props: &Map<String, Value>, k: &str) -> Option<String> {
    props
        .get(k)?
        .as_array()?
        .first()?
        .as_str()
        .map(str::to_string)
}

fn zone_name(domain: &str) -> String {
    let d = domain.trim().trim_end_matches('.').to_ascii_lowercase();
    format!("{d}.")
}

/// Format one DNS resource record for UpdateDNSZone `RR#` parameters.
pub fn hx_rr(domain: &str, r: &DnsZoneRecord) -> String {
    let zone = zone_name(domain);
    let host = r.host.trim();
    let name = if host.is_empty() || host == "@" {
        zone.clone()
    } else if host.ends_with('.') {
        host.to_string()
    } else {
        format!("{host}.{zone}")
    };
    let rtype = r.rtype.to_ascii_uppercase();
    match rtype.as_str() {
        "MX" => format!(
            "{name} {} IN MX {} {}",
            r.ttl,
            r.priority.unwrap_or(10),
            r.value
        ),
        _ => format!("{name} {} IN {rtype} {}", r.ttl, r.value),
    }
}

/// Parse `RR` / `PROPERTY[RR]` style zone lines into [`DnsZoneRecord`].
pub fn hx_parse_rrs(props: &Map<String, Value>, domain: &str) -> Vec<DnsZoneRecord> {
    let zone = zone_name(domain);
    let zone_bare = zone.trim_end_matches('.');
    let Some(arr) = props.get("rr").and_then(|a| a.as_array()) else {
        return vec![];
    };
    let mut out = vec![];
    for item in arr {
        let Some(line) = item.as_str() else { continue };
        let parts: Vec<&str> = line.split_whitespace().collect();
        // name [ttl] IN TYPE [prio] data…
        if parts.len() < 4 {
            continue;
        }
        let mut i = 1;
        let ttl = if parts[1].bytes().all(|b| b.is_ascii_digit()) {
            let t = parts[1].parse().unwrap_or(3600);
            i = 2;
            t
        } else {
            3600
        };
        if !parts.get(i).is_some_and(|p| p.eq_ignore_ascii_case("IN")) {
            continue;
        }
        let rtype = parts.get(i + 1).copied().unwrap_or("A");
        if rtype.eq_ignore_ascii_case("SOA") {
            continue;
        }
        let mut priority = None;
        let data_i = if rtype.eq_ignore_ascii_case("MX") && parts.len() > i + 3 {
            priority = parts[i + 2].parse().ok();
            i + 3
        } else {
            i + 2
        };
        if data_i >= parts.len() {
            continue;
        }
        let value = parts[data_i..].join(" ");
        let mut host = parts[0].trim_end_matches('.').to_string();
        if host.eq_ignore_ascii_case(zone_bare) || host == "@" {
            host = "@".into();
        } else if let Some(rest) = host
            .strip_suffix(&format!(".{zone_bare}"))
            .or_else(|| host.strip_suffix(&format!(".{zone}")))
        {
            host = rest.to_string();
        }
        out.push(DnsZoneRecord {
            rtype: rtype.to_ascii_uppercase(),
            host,
            value,
            ttl,
            priority,
        });
    }
    out
}

pub fn settings() -> Vec<SettingField> {
    let mut v = vec![
        f("login", "text", true),
        f("password", "text", true),
        f("contact_handle", "text", true),
    ];
    v.push(f("entity", "text", false));
    v.push(f("test_mode", "bool", false));
    v.push(f("api_base", "text", false));
    v
}

pub struct Hexonet(Conn);

impl std::ops::Deref for Hexonet {
    type Target = Conn;
    fn deref(&self) -> &Conn {
        &self.0
    }
}

impl Hexonet {
    pub fn new(transport: Arc<dyn RegTransport>) -> Self {
        Hexonet(Conn::new(NAME, transport, &Value::Null))
    }
    pub fn with_settings(transport: Arc<dyn RegTransport>, settings: &Value) -> Self {
        Hexonet(Conn::new(NAME, transport, settings))
    }

    fn entity(&self) -> String {
        let e = self.s("entity");
        if !e.is_empty() {
            return e;
        }
        if self.test() {
            "1234".into()
        } else {
            "54cd".into()
        }
    }

    async fn hx(
        &self,
        command: &str,
        extra: &[(&str, String)],
    ) -> RegistrarResult<(u32, Map<String, Value>)> {
        self.need(&["login", "password"])?;
        let mut p: Vec<(&str, String)> = vec![
            ("s_login", self.s("login")),
            ("s_pw", self.s("password")),
            ("s_entity", self.entity()),
            ("command", command.into()),
        ];
        p.extend(extra.iter().cloned());
        let url = format!(
            "{}?{}",
            self.base(
                "https://api.ispapi.net/api/call.cgi",
                "https://api-ote.ispapi.net/api/call.cgi"
            ),
            qs(&p)
        );
        let (st, body) = self.send(RegRequest::get(url)).await?;
        let (code, desc, props) = hx_parse(&body);
        if !ok2xx(st) || !(200..300).contains(&code) {
            return Err(remote(if desc.is_empty() {
                format!("HTTP {st}")
            } else {
                format!("{code} {desc}")
            }));
        }
        Ok((code, props))
    }
}

impl RegistrarModule for Hexonet {
    fn id(&self) -> &'static str {
        ID
    }
    fn name(&self) -> &'static str {
        NAME
    }
    fn configure(&self, settings: &Value) -> Option<Arc<dyn RegistrarModule>> {
        Some(Arc::new(Hexonet::with_settings(
            self.transport.clone(),
            settings,
        )))
    }

    fn available<'a>(&'a self, domain: &'a str) -> BoxFuture<'a, RegistrarResult<bool>> {
        Box::pin(async move {
            match self.hx("CheckDomain", &[("domain", domain.into())]).await {
                Ok((code, _)) => Ok(code == 210),
                Err(RegistrarError::Remote(m)) if m.starts_with("211") => Ok(false),
                Err(RegistrarError::Unavailable) => Ok(false),
                Err(e) => Err(e),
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
        _registrant: &'a Contact,
        nameservers: &'a [String],
        fields: &'a Value,
    ) -> BoxFuture<'a, RegistrarResult<()>> {
        Box::pin(async move {
            let _ = expires_on;
            self.need(&["contact_handle"])?;
            let h = self.s("contact_handle");
            let mut p: Vec<(&str, String)> = vec![
                ("domain", domain.into()),
                ("period", years.to_string()),
                ("ownercontact0", h.clone()),
                ("admincontact0", h.clone()),
                ("techcontact0", h.clone()),
                ("billingcontact0", h),
            ];
            let ns_keys = [
                "nameserver0",
                "nameserver1",
                "nameserver2",
                "nameserver3",
                "nameserver4",
            ];
            p.extend(nameservers.iter().zip(ns_keys).map(|(n, k)| (k, n.clone())));
            let ext = hx_ext_params(fields);
            p.extend(ext.iter().map(|(k, v)| (k.as_str(), v.clone())));
            self.hx("AddDomain", &p).await.map(|_| ())
        })
    }

    fn renew<'a>(
        &'a self,
        domain: &'a str,
        years: u32,
        expires_on: &'a str,
    ) -> BoxFuture<'a, RegistrarResult<()>> {
        Box::pin(async move {
            let new_year: i32 = expires_on
                .get(..4)
                .and_then(|y| y.parse().ok())
                .unwrap_or(0);
            self.hx(
                "RenewDomain",
                &[
                    ("domain", domain.into()),
                    ("period", years.to_string()),
                    ("expiration", (new_year - years as i32).to_string()),
                ],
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
            let mut p: Vec<(&str, String)> = vec![
                ("domain", domain.into()),
                ("auth", auth_code.into()),
                ("action", "request".into()),
            ];
            let ext = hx_ext_params(fields);
            p.extend(ext.iter().map(|(k, v)| (k.as_str(), v.clone())));
            self.hx("TransferDomain", &p).await.map(|_| ())
        })
    }

    fn set_nameservers<'a>(
        &'a self,
        domain: &'a str,
        nameservers: &'a [String],
    ) -> BoxFuture<'a, RegistrarResult<()>> {
        Box::pin(async move {
            let ks = [
                "nameserver0",
                "nameserver1",
                "nameserver2",
                "nameserver3",
                "nameserver4",
            ];
            let mut p: Vec<(&str, String)> = vec![("domain", domain.into())];
            p.extend(nameservers.iter().zip(ks).map(|(n, k)| (k, n.clone())));
            self.hx("ModifyDomain", &p).await.map(|_| ())
        })
    }

    fn set_contact<'a>(
        &'a self,
        _domain: &'a str,
        _c: &'a Contact,
    ) -> BoxFuture<'a, RegistrarResult<()>> {
        Box::pin(async move {
            Err(RegistrarError::Remote(format!(
                "{NAME} manages contacts by handle; edit them in the registrar panel"
            )))
        })
    }

    fn info<'a>(&'a self, domain: &'a str) -> BoxFuture<'a, RegistrarResult<RemoteDomain>> {
        Box::pin(async move {
            let bad = || RegistrarError::Remote("registrar returned no expiry date".into());
            let (_, p) = self
                .hx("StatusDomain", &[("domain", domain.into())])
                .await?;
            let exp = first(&p, "expirationdate")
                .or_else(|| first(&p, "registrationexpirationdate"))
                .and_then(|s| iso_date(&s))
                .ok_or_else(bad)?;
            let ns = p
                .get("nameserver")
                .and_then(|a| a.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            Ok(RemoteDomain {
                expires_on: exp,
                status: norm_status(&first(&p, "status").unwrap_or_default()),
                nameservers: ns,
            })
        })
    }

    fn epp_code<'a>(&'a self, domain: &'a str) -> BoxFuture<'a, RegistrarResult<Option<String>>> {
        Box::pin(async move {
            let (_, p) = self
                .hx("StatusDomain", &[("domain", domain.into())])
                .await?;
            Ok(first(&p, "auth"))
        })
    }

    fn get_dns<'a>(
        &'a self,
        domain: &'a str,
    ) -> BoxFuture<'a, RegistrarResult<Vec<DnsZoneRecord>>> {
        Box::pin(async move {
            let (_, p) = self
                .hx("StatusDNSZone", &[("dnszone", zone_name(domain))])
                .await?;
            Ok(hx_parse_rrs(&p, domain))
        })
    }

    fn replace_dns<'a>(
        &'a self,
        domain: &'a str,
        records: &'a [DnsZoneRecord],
    ) -> BoxFuture<'a, RegistrarResult<()>> {
        Box::pin(async move {
            let mut p: Vec<(&str, String)> = vec![("dnszone", zone_name(domain))];
            let owned: Vec<(String, String)> = records
                .iter()
                .enumerate()
                .map(|(i, r)| (format!("rr{i}"), hx_rr(domain, r)))
                .collect();
            p.extend(owned.iter().map(|(k, v)| (k.as_str(), v.clone())));
            self.hx("UpdateDNSZone", &p).await.map(|_| ())
        })
    }

    fn set_dnssec<'a>(
        &'a self,
        domain: &'a str,
        enabled: bool,
    ) -> BoxFuture<'a, RegistrarResult<()>> {
        Box::pin(async move {
            self.hx(
                "UpdateDNSZone",
                &[
                    ("dnszone", zone_name(domain)),
                    (
                        "dnssec-mode",
                        if enabled { "AUTO" } else { "DISABLED" }.into(),
                    ),
                ],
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
    use serde_json::json;

    fn reg(settings: Value) -> (Hexonet, MockRegTransport) {
        let t = MockRegTransport::default();
        (Hexonet::with_settings(Arc::new(t.clone()), &settings), t)
    }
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
    fn cfg() -> Value {
        json!({
            "login": "l",
            "password": "p",
            "contact_handle": "P-ABC1",
            "test_mode": true
        })
    }

    #[tokio::test]
    async fn unconfigured_refuses_without_network() {
        let (r, t) = reg(json!({}));
        assert!(
            matches!(r.available("a.com").await, Err(RegistrarError::Remote(m)) if m.contains("not configured"))
        );
        assert!(t.requests().is_empty());
    }

    #[tokio::test]
    async fn hexonet_flow() {
        let (r, t) = reg(cfg());
        t.push(
            200,
            "[RESPONSE]\ncode = 210\ndescription = Domain name available\nEOF\n",
        );
        assert!(r.available("pelty.com").await.unwrap());
        let q = &t.requests()[0];
        assert!(q
            .url
            .starts_with("https://api-ote.ispapi.net/api/call.cgi?"));
        assert_eq!(q.query("command").as_deref(), Some("CheckDomain"));
        assert_eq!(q.query("s_entity").as_deref(), Some("1234"));

        t.push(
            200,
            "[RESPONSE]\ncode = 211\ndescription = Domain name not available\nEOF\n",
        );
        assert!(!r.available("google.com").await.unwrap());

        t.push(
            200,
            "[RESPONSE]\ncode = 200\ndescription = Command completed successfully\nEOF\n",
        );
        r.register(
            "pelty.com",
            1,
            "",
            &contact(),
            &["ns1.h".into(), "ns2.h".into()],
        )
        .await
        .unwrap();
        let q = &t.requests()[2];
        assert_eq!(
            (
                q.query("command").as_deref(),
                q.query("ownercontact0").as_deref(),
                q.query("nameserver1").as_deref()
            ),
            (Some("AddDomain"), Some("P-ABC1"), Some("ns2.h"))
        );

        t.push(
            200,
            "[RESPONSE]\ncode = 200\ndescription = OK\nproperty[expirationdate][0] = 2028-09-09 10:00:00\nproperty[nameserver][0] = ns1.h\nproperty[status][0] = ACTIVE\nproperty[auth][0] = Xy-9\nEOF\n",
        );
        let i = r.info("pelty.com").await.unwrap();
        assert_eq!(
            (
                i.expires_on.as_str(),
                i.nameservers.len(),
                i.status.as_str()
            ),
            ("2028-09-09", 1, "active")
        );
        t.push(
            200,
            "[RESPONSE]\ncode = 200\nproperty[auth][0] = Xy-9\nEOF\n",
        );
        assert_eq!(
            r.epp_code("pelty.com").await.unwrap().as_deref(),
            Some("Xy-9")
        );

        t.push(
            200,
            "[RESPONSE]\ncode = 200\nproperty[rr][0] = pelty.com. 300 IN A 9.9.9.9\nproperty[rr][1] = www.pelty.com. 300 IN A 1.2.3.4\nEOF\n",
        );
        let dns = r.get_dns("pelty.com").await.unwrap();
        assert_eq!(dns[0].host, "@");
        assert_eq!(dns[0].value, "9.9.9.9");
        assert_eq!(dns[1].host, "www");
        assert_eq!(
            t.requests().last().unwrap().query("command").as_deref(),
            Some("StatusDNSZone")
        );
        assert_eq!(
            t.requests().last().unwrap().query("dnszone").as_deref(),
            Some("pelty.com.")
        );

        t.push(200, "[RESPONSE]\ncode = 200\ndescription = OK\nEOF\n");
        r.replace_dns(
            "pelty.com",
            &[DnsZoneRecord {
                rtype: "A".into(),
                host: "@".into(),
                value: "8.8.8.8".into(),
                ttl: 600,
                priority: None,
            }],
        )
        .await
        .unwrap();
        let reqs = t.requests();
        let q = reqs.last().unwrap();
        assert_eq!(q.query("command").as_deref(), Some("UpdateDNSZone"));
        assert_eq!(
            q.query("rr0").as_deref(),
            Some("pelty.com. 600 IN A 8.8.8.8")
        );
    }

    #[test]
    fn hx_rr_formats_mx() {
        let r = DnsZoneRecord {
            rtype: "MX".into(),
            host: "@".into(),
            value: "mail.pelty.com.".into(),
            ttl: 3600,
            priority: Some(10),
        };
        assert_eq!(
            hx_rr("pelty.com", &r),
            "pelty.com. 3600 IN MX 10 mail.pelty.com."
        );
    }
}
