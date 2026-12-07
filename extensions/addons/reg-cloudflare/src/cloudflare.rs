//! Cloudflare as a DNS host: create a zone on "register", push/pull DNS on
//! `replace_dns` / `get_dns`, toggle DNSSEC. Domain commerce (transfer, lock,
//! WHOIS privacy) is not supported — use a real registrar for those.
use pelty_addon_registrar_common::*;
use pelty_provisioning::BoxFuture;
use pelty_provisioning::registrar::{
    Contact, DnsZoneRecord, RegistrarError, RegistrarModule, RegistrarResult, RemoteDomain,
};
use pelty_provisioning::registrars::{RegRequest, RegTransport};
use serde_json::{Value, json};
use std::sync::Arc;

pub const ID: &str = "cloudflare";
pub const NAME: &str = "Cloudflare DNS";

/// Record types Cloudflare's DNS API accepts for zone CRUD.
pub const CF_DNS_TYPES: &[&str] = &["A", "AAAA", "CNAME", "MX", "TXT", "SRV", "CAA", "NS"];

pub fn settings() -> Vec<SettingField> {
    vec![
        f("api_token", "secret", true),
        f("account_id", "text", false),
        f("api_base", "text", false),
    ]
}

pub struct Cloudflare(Conn);

impl std::ops::Deref for Cloudflare {
    type Target = Conn;
    fn deref(&self) -> &Conn {
        &self.0
    }
}

impl Cloudflare {
    pub fn new(transport: Arc<dyn RegTransport>) -> Self {
        Cloudflare(Conn::new(NAME, transport, &Value::Null))
    }
    pub fn with_settings(transport: Arc<dyn RegTransport>, settings: &Value) -> Self {
        Cloudflare(Conn::new(NAME, transport, settings))
    }

    fn api_root(&self) -> String {
        Conn::base(
            self,
            "https://api.cloudflare.com/client/v4",
            "https://api.cloudflare.com/client/v4",
        )
    }

    async fn cf(
        &self,
        method: &'static str,
        path: &str,
        body: Option<Value>,
    ) -> RegistrarResult<Value> {
        self.need(&["api_token"])?;
        let body_s = body.map(|b| b.to_string()).unwrap_or_default();
        let mut headers = vec![
            ("Accept".into(), "application/json".into()),
            (
                "Authorization".into(),
                format!("Bearer {}", self.s("api_token")),
            ),
        ];
        if !body_s.is_empty() {
            headers.push(("Content-Type".into(), "application/json".into()));
        }
        let (st, resp) = self
            .send(RegRequest {
                method,
                url: format!("{}{path}", self.api_root()),
                headers,
                body: body_s,
            })
            .await?;
        let v: Value = serde_json::from_str(&resp).unwrap_or(Value::Null);
        if !ok2xx(st) || v["success"] == false {
            let msg = v["errors"]
                .as_array()
                .and_then(|a| a.first())
                .and_then(|e| e["message"].as_str())
                .or(v["errors"].as_str())
                .unwrap_or("Cloudflare API error");
            return Err(RegistrarError::Remote(msg.chars().take(300).collect()));
        }
        Ok(v["result"].clone())
    }

    /// Full JSON envelope (needed for pagination `result_info`).
    async fn cf_raw(
        &self,
        method: &'static str,
        path: &str,
        body: Option<Value>,
    ) -> RegistrarResult<Value> {
        self.need(&["api_token"])?;
        let body_s = body.map(|b| b.to_string()).unwrap_or_default();
        let mut headers = vec![
            ("Accept".into(), "application/json".into()),
            (
                "Authorization".into(),
                format!("Bearer {}", self.s("api_token")),
            ),
        ];
        if !body_s.is_empty() {
            headers.push(("Content-Type".into(), "application/json".into()));
        }
        let (st, resp) = self
            .send(RegRequest {
                method,
                url: format!("{}{path}", self.api_root()),
                headers,
                body: body_s,
            })
            .await?;
        let v: Value = serde_json::from_str(&resp).unwrap_or(Value::Null);
        if !ok2xx(st) || v["success"] == false {
            let msg = v["errors"]
                .as_array()
                .and_then(|a| a.first())
                .and_then(|e| e["message"].as_str())
                .or(v["errors"].as_str())
                .unwrap_or("Cloudflare API error");
            return Err(RegistrarError::Remote(msg.chars().take(300).collect()));
        }
        Ok(v)
    }

    async fn zone_id(&self, domain: &str) -> RegistrarResult<String> {
        let v = self
            .cf(
                "GET",
                &format!("/zones?name={}&status=active", enc(domain)),
                None,
            )
            .await?;
        v.as_array()
            .and_then(|a| a.first())
            .and_then(|z| z["id"].as_str())
            .map(str::to_string)
            .ok_or(RegistrarError::UnknownDomain)
    }

    fn record_name(domain: &str, host: &str) -> String {
        let h = host.trim().trim_end_matches('.');
        if h.is_empty() || h == "@" {
            domain.to_string()
        } else if h.eq_ignore_ascii_case(domain) || h.ends_with(&format!(".{domain}")) {
            h.to_string()
        } else {
            format!("{h}.{domain}")
        }
    }

    fn host_from_name(domain: &str, name: &str) -> String {
        if name.eq_ignore_ascii_case(domain) {
            "@".into()
        } else {
            name.trim_end_matches(&format!(".{domain}"))
                .trim_end_matches('.')
                .to_string()
        }
    }

    fn parse_record(domain: &str, r: &Value) -> DnsZoneRecord {
        DnsZoneRecord {
            rtype: r["type"].as_str().unwrap_or("A").into(),
            host: Self::host_from_name(domain, r["name"].as_str().unwrap_or_default()),
            value: r["content"].as_str().unwrap_or_default().into(),
            ttl: r["ttl"].as_u64().unwrap_or(3600) as u32,
            priority: r["priority"].as_u64().map(|p| p as u32),
        }
    }

    fn record_body(domain: &str, r: &DnsZoneRecord) -> RegistrarResult<Value> {
        let rtype = r.rtype.trim().to_ascii_uppercase();
        if !CF_DNS_TYPES.contains(&rtype.as_str()) {
            return Err(RegistrarError::Remote(format!(
                "Cloudflare does not support DNS record type {rtype}"
            )));
        }
        let mut body = json!({
            "type": rtype,
            "name": Self::record_name(domain, &r.host),
            "content": r.value,
            "ttl": r.ttl.max(1),
        });
        if let Some(pr) = r.priority {
            body["priority"] = json!(pr);
        }
        Ok(body)
    }

    /// All DNS records in the zone (paginated; Cloudflare caps `per_page` at 50000).
    async fn list_zone_records(&self, zid: &str) -> RegistrarResult<Vec<Value>> {
        let mut out = vec![];
        let mut page = 1u32;
        loop {
            let env = self
                .cf_raw(
                    "GET",
                    &format!("/zones/{zid}/dns_records?per_page=100&page={page}"),
                    None,
                )
                .await?;
            let batch = env["result"].as_array().cloned().unwrap_or_default();
            let n = batch.len();
            out.extend(batch);
            let total_pages = env["result_info"]["total_pages"].as_u64().unwrap_or(1) as u32;
            if page >= total_pages || n == 0 {
                break;
            }
            page += 1;
        }
        Ok(out)
    }
}

impl RegistrarModule for Cloudflare {
    fn id(&self) -> &'static str {
        ID
    }
    fn name(&self) -> &'static str {
        NAME
    }
    fn configure(&self, settings: &Value) -> Option<Arc<dyn RegistrarModule>> {
        Some(Arc::new(Cloudflare::with_settings(
            self.transport.clone(),
            settings,
        )))
    }

    fn available<'a>(&'a self, domain: &'a str) -> BoxFuture<'a, RegistrarResult<bool>> {
        Box::pin(async move {
            match self.zone_id(domain).await {
                Ok(_) => Ok(false),
                Err(RegistrarError::UnknownDomain) => Ok(true),
                Err(e) => Err(e),
            }
        })
    }

    fn register<'a>(
        &'a self,
        domain: &'a str,
        _years: u32,
        _expires_on: &'a str,
        _registrant: &'a Contact,
        _nameservers: &'a [String],
    ) -> BoxFuture<'a, RegistrarResult<()>> {
        Box::pin(async move {
            let mut body = json!({ "name": domain, "jump_start": false, "type": "full" });
            let account = self.s("account_id");
            if !account.is_empty() {
                body["account"] = json!({ "id": account });
            }
            self.cf("POST", "/zones", Some(body)).await.map(|_| ())
        })
    }

    fn renew<'a>(
        &'a self,
        _domain: &'a str,
        _years: u32,
        _expires_on: &'a str,
    ) -> BoxFuture<'a, RegistrarResult<()>> {
        Box::pin(async { Err(RegistrarError::Unsupported) })
    }

    fn transfer<'a>(
        &'a self,
        _domain: &'a str,
        _auth_code: &'a str,
        _expires_on: &'a str,
    ) -> BoxFuture<'a, RegistrarResult<()>> {
        Box::pin(async { Err(RegistrarError::Unsupported) })
    }

    fn set_nameservers<'a>(
        &'a self,
        _domain: &'a str,
        _nameservers: &'a [String],
    ) -> BoxFuture<'a, RegistrarResult<()>> {
        Box::pin(async { Err(RegistrarError::Unsupported) })
    }

    fn set_contact<'a>(
        &'a self,
        _domain: &'a str,
        _registrant: &'a Contact,
    ) -> BoxFuture<'a, RegistrarResult<()>> {
        Box::pin(async { Err(RegistrarError::Unsupported) })
    }

    fn info<'a>(&'a self, domain: &'a str) -> BoxFuture<'a, RegistrarResult<RemoteDomain>> {
        Box::pin(async move {
            let zid = self.zone_id(domain).await?;
            let z = self.cf("GET", &format!("/zones/{zid}"), None).await?;
            let ns = z["name_servers"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            Ok(RemoteDomain {
                expires_on: "2099-01-01".into(),
                status: "active".into(),
                nameservers: ns,
            })
        })
    }

    fn replace_dns<'a>(
        &'a self,
        domain: &'a str,
        records: &'a [DnsZoneRecord],
    ) -> BoxFuture<'a, RegistrarResult<()>> {
        Box::pin(async move {
            for r in records {
                Self::record_body(domain, r)?;
            }
            let zid = self.zone_id(domain).await?;
            let existing = self.list_zone_records(&zid).await?;

            // Prefer one-shot batch when the zone is small enough for Free-plan limits.
            if existing.len() + records.len() <= 200 {
                let deletes: Vec<Value> = existing
                    .iter()
                    .filter_map(|r| r["id"].as_str().map(|id| json!({ "id": id })))
                    .collect();
                let mut posts = Vec::with_capacity(records.len());
                for r in records {
                    posts.push(Self::record_body(domain, r)?);
                }
                let body = json!({ "deletes": deletes, "posts": posts });
                match self
                    .cf(
                        "POST",
                        &format!("/zones/{zid}/dns_records/batch"),
                        Some(body),
                    )
                    .await
                {
                    Ok(_) => return Ok(()),
                    // Older accounts / plans may reject batch — fall through.
                    Err(_) => {}
                }
            }

            for r in &existing {
                let id = r["id"].as_str().ok_or_else(|| {
                    RegistrarError::Remote("Cloudflare DNS record missing id".into())
                })?;
                self.cf("DELETE", &format!("/zones/{zid}/dns_records/{id}"), None)
                    .await?;
            }
            for r in records {
                let body = Self::record_body(domain, r)?;
                self.cf("POST", &format!("/zones/{zid}/dns_records"), Some(body))
                    .await?;
            }
            Ok(())
        })
    }

    fn get_dns<'a>(
        &'a self,
        domain: &'a str,
    ) -> BoxFuture<'a, RegistrarResult<Vec<DnsZoneRecord>>> {
        Box::pin(async move {
            let zid = self.zone_id(domain).await?;
            let existing = self.list_zone_records(&zid).await?;
            Ok(existing
                .iter()
                .map(|r| Self::parse_record(domain, r))
                .collect())
        })
    }

    fn set_dnssec<'a>(
        &'a self,
        domain: &'a str,
        enabled: bool,
    ) -> BoxFuture<'a, RegistrarResult<()>> {
        Box::pin(async move {
            let zid = self.zone_id(domain).await?;
            let status = if enabled { "active" } else { "disabled" };
            self.cf(
                "PATCH",
                &format!("/zones/{zid}/dnssec"),
                Some(json!({ "status": status })),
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

    fn cfg(t: MockRegTransport) -> Cloudflare {
        Cloudflare::with_settings(Arc::new(t), &json!({"api_token": "tok"}))
    }

    #[tokio::test]
    async fn pushes_zone_and_dns_via_batch() {
        let t = MockRegTransport::default();
        t.push(
            200,
            r#"{"success":true,"result":[{"id":"zid1","name":"example.com"}]}"#,
        );
        t.push(
            200,
            r#"{"success":true,"result":[{"id":"old","type":"A","name":"example.com","content":"9.9.9.9","ttl":300}],"result_info":{"total_pages":1}}"#,
        );
        t.push(200, r#"{"success":true,"result":{}}"#);
        let m = cfg(t.clone());
        m.replace_dns(
            "example.com",
            &[DnsZoneRecord {
                rtype: "A".into(),
                host: "@".into(),
                value: "1.2.3.4".into(),
                ttl: 300,
                priority: None,
            }],
        )
        .await
        .unwrap();
        assert_eq!(t.requests().last().unwrap().method, "POST");
        assert!(
            t.requests()
                .last()
                .unwrap()
                .url
                .contains("/dns_records/batch")
        );
    }

    #[tokio::test]
    async fn get_dns_paginates_and_maps_apex() {
        let t = MockRegTransport::default();
        t.push(
            200,
            r#"{"success":true,"result":[{"id":"zid1","name":"pelty.io"}]}"#,
        );
        t.push(
            200,
            r#"{"success":true,"result":[{"id":"1","type":"A","name":"pelty.io","content":"1.2.3.4","ttl":600}],"result_info":{"total_pages":2}}"#,
        );
        t.push(
            200,
            r#"{"success":true,"result":[{"id":"2","type":"TXT","name":"_dmarc.pelty.io","content":"v=DMARC1","ttl":3600}],"result_info":{"total_pages":2}}"#,
        );
        let m = cfg(t);
        let records = m.get_dns("pelty.io").await.unwrap();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].host, "@");
        assert_eq!(records[0].value, "1.2.3.4");
        assert_eq!(records[1].host, "_dmarc");
        assert_eq!(records[1].rtype, "TXT");
    }

    #[tokio::test]
    async fn rejects_unsupported_record_types() {
        let t = MockRegTransport::default();
        let m = cfg(t);
        let err = m
            .replace_dns(
                "example.com",
                &[DnsZoneRecord {
                    rtype: "URL".into(),
                    host: "@".into(),
                    value: "https://example.com".into(),
                    ttl: 3600,
                    priority: None,
                }],
            )
            .await
            .unwrap_err();
        assert!(matches!(err, RegistrarError::Remote(msg) if msg.contains("URL")));
    }

    #[tokio::test]
    async fn commerce_ops_unsupported_dnssec_ok() {
        let t = MockRegTransport::default();
        let m = cfg(t.clone());
        assert!(matches!(
            m.renew("x.com", 1, "").await,
            Err(RegistrarError::Unsupported)
        ));
        assert!(matches!(
            m.transfer("x.com", "epp", "").await,
            Err(RegistrarError::Unsupported)
        ));
        t.push(
            200,
            r#"{"success":true,"result":[{"id":"zid1","name":"x.com"}]}"#,
        );
        t.push(200, r#"{"success":true,"result":{"status":"active"}}"#);
        m.set_dnssec("x.com", true).await.unwrap();
        assert!(t.requests().last().unwrap().url.contains("/dnssec"));
    }

    #[tokio::test]
    async fn register_creates_zone_with_account() {
        let t = MockRegTransport::default();
        t.push(200, r#"{"success":true,"result":{"id":"zid1"}}"#);
        let m = Cloudflare::with_settings(
            Arc::new(t.clone()),
            &json!({"api_token": "tok", "account_id": "acc1"}),
        );
        m.register("new.example", 1, "", &Contact::default(), &[])
            .await
            .unwrap();
        let body: Value = serde_json::from_str(&t.requests()[0].body).unwrap();
        assert_eq!(body["account"]["id"], "acc1");
        assert_eq!(body["name"], "new.example");
    }
}
