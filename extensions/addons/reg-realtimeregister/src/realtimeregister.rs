//! Realtime Register registrar (REST JSON API).
use pelty_addon_registrar_common::*;
use pelty_provisioning::registrar::{
    Contact, DnsZoneRecord, RegistrarError, RegistrarModule, RegistrarResult, RemoteDomain,
};
use pelty_provisioning::registrars::{RegRequest, RegTransport};
use pelty_provisioning::BoxFuture;
use serde_json::{json, Value};
use std::sync::Arc;

pub const ID: &str = "realtimeregister";
pub const NAME: &str = "Realtime Register";

static NO_FIELDS: Value = Value::Null;

pub fn settings() -> Vec<SettingField> {
    let mut v = vec![
        f("api_key", "text", true),
        f("customer", "text", true),
        f("registrant", "text", true),
    ];
    v.push(f("test_mode", "bool", false));
    v.push(f("api_base", "text", false));
    v
}

pub struct RealtimeRegister(Conn);

impl std::ops::Deref for RealtimeRegister {
    type Target = Conn;
    fn deref(&self) -> &Conn {
        &self.0
    }
}

impl RealtimeRegister {
    pub fn new(transport: Arc<dyn RegTransport>) -> Self {
        RealtimeRegister(Conn::new(NAME, transport, &Value::Null))
    }
    pub fn with_settings(transport: Arc<dyn RegTransport>, settings: &Value) -> Self {
        RealtimeRegister(Conn::new(NAME, transport, settings))
    }

    fn months(years: u32) -> u32 {
        years.saturating_mul(12).max(12)
    }

    fn dns_records(v: &Value) -> Vec<DnsZoneRecord> {
        let mut out = vec![];
        for r in v["records"]
            .as_array()
            .or_else(|| v.as_array())
            .into_iter()
            .flatten()
        {
            let rtype = r["type"].as_str().unwrap_or("A");
            if rtype.eq_ignore_ascii_case("SOA") {
                continue;
            }
            out.push(DnsZoneRecord {
                rtype: rtype.into(),
                host: r["name"].as_str().unwrap_or("@").into(),
                value: r["content"].as_str().unwrap_or_default().into(),
                ttl: r["ttl"].as_u64().unwrap_or(3600) as u32,
                priority: r["prio"].as_u64().map(|p| p as u32),
            });
        }
        out
    }

    async fn api(
        &self,
        method: &'static str,
        path: &str,
        body: Option<Value>,
    ) -> RegistrarResult<Value> {
        self.need(&["api_key"])?;
        let mut headers = vec![
            (
                "Authorization".into(),
                format!("ApiKey {}", self.s("api_key")),
            ),
            ("Accept".into(), "application/json".into()),
        ];
        if body.is_some() {
            headers.push(("Content-Type".into(), "application/json".into()));
        }
        let req = RegRequest {
            method,
            url: format!(
                "{}{path}",
                self.base("https://api.yoursrs.com", "https://api.yoursrs-ote.com")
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
            let msg = v["message"]
                .as_str()
                .or_else(|| v["type"].as_str())
                .map(str::to_string)
                .unwrap_or_else(|| format!("HTTP {st}"));
            return Err(remote(msg));
        }
        Ok(v)
    }
}

impl RegistrarModule for RealtimeRegister {
    fn id(&self) -> &'static str {
        ID
    }
    fn name(&self) -> &'static str {
        NAME
    }
    fn configure(&self, settings: &Value) -> Option<Arc<dyn RegistrarModule>> {
        Some(Arc::new(RealtimeRegister::with_settings(
            self.transport.clone(),
            settings,
        )))
    }

    fn available<'a>(&'a self, domain: &'a str) -> BoxFuture<'a, RegistrarResult<bool>> {
        Box::pin(async move {
            let v = self
                .api("GET", &format!("/v2/domains/{}/check", enc(domain)), None)
                .await?;
            Ok(v["available"].as_bool().unwrap_or(false))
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
            self.need(&["customer", "registrant"])?;
            let mut body = json!({
                "customer": self.s("customer"),
                "registrant": self.s("registrant"),
                "period": Self::months(years),
                "autoRenew": false,
            });
            if !nameservers.is_empty() {
                body["ns"] = json!(nameservers);
            }
            // Custom domain fields (TLD extras) merge as top-level JSON members.
            for (k, v) in pelty_provisioning::registrar::field_params(
                fields,
                &[
                    "customer",
                    "registrant",
                    "period",
                    "ns",
                    "authcode",
                    "autoRenew",
                ],
            ) {
                body[&k] = Value::String(v);
            }
            self.api("POST", &format!("/v2/domains/{}", enc(domain)), Some(body))
                .await
                .map(|_| ())
        })
    }

    fn renew<'a>(
        &'a self,
        domain: &'a str,
        years: u32,
        _expires_on: &'a str,
    ) -> BoxFuture<'a, RegistrarResult<()>> {
        Box::pin(async move {
            self.api(
                "POST",
                &format!("/v2/domains/{}/renew", enc(domain)),
                Some(json!({"period": Self::months(years)})),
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
            self.need(&["customer", "registrant"])?;
            let mut body = json!({
                "customer": self.s("customer"),
                "registrant": self.s("registrant"),
                "authcode": auth_code,
                "autoRenew": false,
            });
            for (k, v) in pelty_provisioning::registrar::field_params(
                fields,
                &["customer", "registrant", "authcode", "autoRenew"],
            ) {
                body[&k] = Value::String(v);
            }
            self.api(
                "POST",
                &format!("/v2/domains/{}/transfer", enc(domain)),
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
            self.api(
                "POST",
                &format!("/v2/domains/{}/update", enc(domain)),
                Some(json!({"ns": nameservers})),
            )
            .await
            .map(|_| ())
        })
    }

    fn set_contact<'a>(
        &'a self,
        _domain: &'a str,
        _c: &'a Contact,
    ) -> BoxFuture<'a, RegistrarResult<()>> {
        Box::pin(async move {
            Err(RegistrarError::Remote(format!(
                "{NAME} manages contacts by handle; set registrant in addon settings or the registrar panel"
            )))
        })
    }

    fn info<'a>(&'a self, domain: &'a str) -> BoxFuture<'a, RegistrarResult<RemoteDomain>> {
        Box::pin(async move {
            let bad = || RegistrarError::Remote("registrar returned no expiry date".into());
            let v = self
                .api("GET", &format!("/v2/domains/{}", enc(domain)), None)
                .await?;
            let exp = v["expiryDate"]
                .as_str()
                .and_then(iso_date)
                .ok_or_else(bad)?;
            let st = v["status"]
                .as_array()
                .and_then(|a| a.first())
                .and_then(|x| x.as_str())
                .unwrap_or("OK");
            let ns = v["ns"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            Ok(RemoteDomain {
                expires_on: exp,
                status: if st.eq_ignore_ascii_case("OK") {
                    "active".into()
                } else {
                    norm_status(st)
                },
                nameservers: ns,
            })
        })
    }

    fn epp_code<'a>(&'a self, domain: &'a str) -> BoxFuture<'a, RegistrarResult<Option<String>>> {
        Box::pin(async move {
            let v = self
                .api("GET", &format!("/v2/domains/{}", enc(domain)), None)
                .await?;
            Ok(v["authcode"].as_str().map(str::to_string))
        })
    }

    fn set_id_protection<'a>(
        &'a self,
        domain: &'a str,
        enabled: bool,
    ) -> BoxFuture<'a, RegistrarResult<()>> {
        Box::pin(async move {
            self.api(
                "POST",
                &format!("/v2/domains/{}/update", enc(domain)),
                Some(json!({"privacyProtect": enabled})),
            )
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
                .api("GET", &format!("/v2/domains/{}/zone", enc(domain)), None)
                .await?;
            Ok(Self::dns_records(&v))
        })
    }

    fn replace_dns<'a>(
        &'a self,
        domain: &'a str,
        records: &'a [DnsZoneRecord],
    ) -> BoxFuture<'a, RegistrarResult<()>> {
        Box::pin(async move {
            let body_records: Vec<Value> = records
                .iter()
                .map(|r| {
                    let mut o = json!({
                        "name": r.host,
                        "type": r.rtype,
                        "content": r.value,
                        "ttl": r.ttl,
                    });
                    if let Some(p) = r.priority {
                        o["prio"] = json!(p);
                    }
                    o
                })
                .collect();
            self.api(
                "POST",
                &format!("/v2/domains/{}/zone/update", enc(domain)),
                Some(json!({"records": body_records})),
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
            self.api(
                "POST",
                &format!("/v2/domains/{}/zone/update", enc(domain)),
                Some(json!({"dnssec": enabled})),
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

    fn reg(settings: Value) -> (RealtimeRegister, MockRegTransport) {
        let t = MockRegTransport::default();
        (
            RealtimeRegister::with_settings(Arc::new(t.clone()), &settings),
            t,
        )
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
            "api_key": "k",
            "customer": "cust1",
            "registrant": "reg1",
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
    async fn realtimeregister_flow() {
        let (r, t) = reg(cfg());
        t.push(200, r#"{"available":true}"#);
        assert!(r.available("pelty.nl").await.unwrap());
        let q = &t.requests()[0];
        assert!(q
            .url
            .starts_with("https://api.yoursrs-ote.com/v2/domains/pelty.nl/check"));
        assert_eq!(q.header("Authorization"), Some("ApiKey k"));

        t.push(200, r#"{"available":false,"reason":"registered"}"#);
        assert!(!r.available("google.nl").await.unwrap());

        t.push(
            201,
            r#"{"domainName":"pelty.nl","expiryDate":"2028-01-01T00:00:00Z"}"#,
        );
        r.register(
            "pelty.nl",
            1,
            "",
            &contact(),
            &["ns1.x".into(), "ns2.x".into()],
        )
        .await
        .unwrap();
        let q = &t.requests()[2];
        assert_eq!(q.method, "POST");
        assert!(q.url.ends_with("/v2/domains/pelty.nl"));
        let body: Value = serde_json::from_str(&q.body).unwrap();
        assert_eq!(body["period"], 12);
        assert_eq!(body["customer"], "cust1");
        assert_eq!(body["ns"][0], "ns1.x");

        t.push(
            200,
            r#"{"domainName":"pelty.nl","expiryDate":"2028-06-15T12:00:00Z","status":["OK"],"ns":["ns1.x"],"authcode":"EPP-1"}"#,
        );
        let i = r.info("pelty.nl").await.unwrap();
        assert_eq!(i.expires_on, "2028-06-15");
        assert_eq!(i.status, "active");
        assert_eq!(i.nameservers, vec!["ns1.x".to_string()]);
        t.push(
            200,
            r#"{"domainName":"pelty.nl","expiryDate":"2028-06-15T12:00:00Z","status":["OK"],"authcode":"EPP-1"}"#,
        );
        assert_eq!(
            r.epp_code("pelty.nl").await.unwrap().as_deref(),
            Some("EPP-1")
        );

        t.push(
            200,
            r#"{"records":[{"name":"@","type":"A","content":"9.9.9.9","ttl":300}]}"#,
        );
        assert_eq!(r.get_dns("pelty.nl").await.unwrap()[0].value, "9.9.9.9");
        assert!(t
            .requests()
            .last()
            .unwrap()
            .url
            .ends_with("/v2/domains/pelty.nl/zone"));

        t.push(200, "{}");
        r.replace_dns(
            "pelty.nl",
            &[DnsZoneRecord {
                rtype: "A".into(),
                host: "@".into(),
                value: "1.2.3.4".into(),
                ttl: 600,
                priority: None,
            }],
        )
        .await
        .unwrap();
        let reqs = t.requests();
        let q = reqs.last().unwrap();
        assert!(q.url.ends_with("/v2/domains/pelty.nl/zone/update"));
        let body: Value = serde_json::from_str(&q.body).unwrap();
        assert_eq!(body["records"][0]["content"], "1.2.3.4");

        t.push(400, r#"{"message":"Domain name not available"}"#);
        assert!(matches!(
            r.register("taken.nl", 1, "", &contact(), &[]).await,
            Err(RegistrarError::Unavailable)
        ));
    }
}
