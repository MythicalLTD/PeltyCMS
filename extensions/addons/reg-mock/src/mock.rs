//! In-memory registrar for tests and demos.
use pelty_provisioning::registrar::{
    Contact, EppMessage, PremiumQuote, RegistrarError, RegistrarModule, RegistrarResult,
    RemoteDomain, TldCost,
};
use pelty_provisioning::BoxFuture;
use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct MockEntry {
    expires_on: String,
    nameservers: Vec<String>,
    contact: Contact,
    status: String,
    #[serde(default)]
    locked: bool,
    #[serde(default)]
    privacy: bool,
    #[serde(default)]
    dnssec: bool,
    #[serde(default)]
    dns: Vec<pelty_provisioning::registrar::DnsZoneRecord>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default)]
struct MockState {
    #[serde(default)]
    domains: HashMap<String, MockEntry>,
    #[serde(default)]
    messages: Vec<EppMessage>,
    #[serde(default)]
    next_msg: u64,
}

/// In-memory registrar: names starting with `taken` are unavailable and the
/// transfer auth code `BAD` is rejected. `calls` records every operation.
#[derive(Default)]
pub struct MockRegistrar {
    domains: Mutex<HashMap<String, MockEntry>>,
    messages: Mutex<VecDeque<EppMessage>>,
    next_msg: Mutex<u64>,
    pub calls: Mutex<Vec<String>>,
}

impl MockRegistrar {
    fn log(&self, s: String) {
        if let Ok(mut c) = self.calls.lock() {
            c.push(s);
        }
    }
    fn with<T>(
        &self,
        f: impl FnOnce(&mut HashMap<String, MockEntry>) -> RegistrarResult<T>,
    ) -> RegistrarResult<T> {
        let mut g = self
            .domains
            .lock()
            .map_err(|_| RegistrarError::Remote("poisoned".into()))?;
        f(&mut g)
    }
    fn push_msg(&self, code: &str, domain: &str, msg: String) {
        let id = {
            let Ok(mut n) = self.next_msg.lock() else {
                return;
            };
            *n += 1;
            format!("MOCK-{n}")
        };
        let Ok(mut q) = self.messages.lock() else {
            return;
        };
        let count = (q.len() as u32).saturating_add(1);
        q.push_back(EppMessage {
            id,
            msg,
            queue_count: Some(count),
            q_date: Some(chrono_date()),
            domain: Some(domain.to_ascii_lowercase()),
            code: Some(code.into()),
        });
        // Refresh counts so the head always reports remaining depth.
        let total = q.len() as u32;
        for (i, m) in q.iter_mut().enumerate() {
            m.queue_count = Some(total.saturating_sub(i as u32));
        }
    }
    /// Domain table (+ EPP inbox) as JSON, so a stateless host (a WASM addon
    /// instance is fresh per call) can persist it between calls.
    pub fn snapshot(&self) -> String {
        let domains = self.domains.lock().map(|g| g.clone()).unwrap_or_default();
        let messages = self
            .messages
            .lock()
            .map(|q| q.iter().cloned().collect())
            .unwrap_or_default();
        let next_msg = self.next_msg.lock().map(|n| *n).unwrap_or(0);
        serde_json::to_string(&MockState {
            domains,
            messages,
            next_msg,
        })
        .unwrap_or_else(|_| "{}".into())
    }
    /// Rebuild from [`Self::snapshot`]; unreadable input starts empty.
    /// Accepts the legacy domains-only map for older addon kv values.
    pub fn from_snapshot(s: &str) -> Self {
        let v: serde_json::Value = serde_json::from_str(s).unwrap_or(serde_json::Value::Null);
        if v.get("domains").is_some() || v.get("messages").is_some() || v.get("next_msg").is_some()
        {
            let st: MockState = serde_json::from_value(v).unwrap_or_default();
            return MockRegistrar {
                domains: Mutex::new(st.domains),
                messages: Mutex::new(st.messages.into()),
                next_msg: Mutex::new(st.next_msg),
                calls: Mutex::new(Vec::new()),
            };
        }
        MockRegistrar {
            domains: Mutex::new(serde_json::from_str(s).unwrap_or_default()),
            messages: Mutex::new(VecDeque::new()),
            next_msg: Mutex::new(0),
            calls: Mutex::new(Vec::new()),
        }
    }
    /// Test hook: make the remote report a different expiry/status.
    pub fn set_remote(&self, domain: &str, expires_on: &str, status: &str) {
        let _ = self.with(|m| {
            if let Some(e) = m.get_mut(domain) {
                e.expires_on = expires_on.into();
                e.status = status.into();
            }
            Ok(())
        });
    }
    /// Test hook: enqueue a registrar message.
    pub fn enqueue(&self, code: &str, domain: &str, msg: impl Into<String>) {
        self.push_msg(code, domain, msg.into());
    }
}

fn chrono_date() -> String {
    // Stable demo date; real registrars send registry queue timestamps.
    "2026-05-07".into()
}

fn blank_entry(expires_on: &str, nameservers: Vec<String>, contact: Contact) -> MockEntry {
    MockEntry {
        expires_on: expires_on.into(),
        nameservers,
        contact,
        status: "active".into(),
        locked: true,
        privacy: false,
        dnssec: false,
        dns: vec![],
    }
}

impl RegistrarModule for MockRegistrar {
    fn id(&self) -> &'static str {
        "mock"
    }
    fn name(&self) -> &'static str {
        "Mock registrar"
    }
    /// Fixed EUR cost list (com, net, org) for price-sync tests.
    fn tld_prices<'a>(&'a self) -> BoxFuture<'a, RegistrarResult<Option<Vec<TldCost>>>> {
        let c = |t: &str, r: &str, n: &str, x: &str| TldCost {
            tld: t.into(),
            currency: "EUR".into(),
            register: r.into(),
            renew: n.into(),
            transfer: x.into(),
        };
        Box::pin(async move {
            Ok(Some(vec![
                c("com", "8.50", "9.10", "8.50"),
                c("net", "10.00", "10.00", "9.00"),
                c("org", "7.25", "7.25", "7.25"),
            ]))
        })
    }
    /// Names whose label starts with `premium` are premium (EUR 250 / 30).
    fn premium_price<'a>(
        &'a self,
        domain: &'a str,
    ) -> BoxFuture<'a, RegistrarResult<Option<PremiumQuote>>> {
        let p = domain.starts_with("premium").then(|| PremiumQuote {
            currency: "EUR".into(),
            register: "250.00".into(),
            renew: "30.00".into(),
        });
        Box::pin(async move { Ok(p) })
    }
    fn available<'a>(&'a self, domain: &'a str) -> BoxFuture<'a, RegistrarResult<bool>> {
        let r = self.with(|m| Ok(!domain.starts_with("taken") && !m.contains_key(domain)));
        Box::pin(async move { r })
    }
    fn register<'a>(
        &'a self,
        domain: &'a str,
        years: u32,
        expires_on: &'a str,
        registrant: &'a Contact,
        nameservers: &'a [String],
    ) -> BoxFuture<'a, RegistrarResult<()>> {
        self.log(format!("register {domain} {years}"));
        let r = self.with(|m| {
            if domain.starts_with("taken") || m.contains_key(domain) {
                return Err(RegistrarError::Unavailable);
            }
            m.insert(
                domain.into(),
                blank_entry(expires_on, nameservers.to_vec(), registrant.clone()),
            );
            Ok(())
        });
        if r.is_ok() {
            self.push_msg(
                "register",
                domain,
                format!("Domain {domain} registered for {years} year(s)."),
            );
        }
        Box::pin(async move { r })
    }
    fn renew<'a>(
        &'a self,
        domain: &'a str,
        years: u32,
        expires_on: &'a str,
    ) -> BoxFuture<'a, RegistrarResult<()>> {
        self.log(format!("renew {domain} {years}"));
        let r = self.with(|m| {
            let e = m.get_mut(domain).ok_or(RegistrarError::UnknownDomain)?;
            e.expires_on = expires_on.into();
            e.status = "active".into();
            Ok(())
        });
        if r.is_ok() {
            self.push_msg(
                "renew",
                domain,
                format!("Domain {domain} renewed for {years} year(s)."),
            );
        }
        Box::pin(async move { r })
    }
    fn transfer<'a>(
        &'a self,
        domain: &'a str,
        auth_code: &'a str,
        expires_on: &'a str,
    ) -> BoxFuture<'a, RegistrarResult<()>> {
        self.log(format!("transfer {domain}"));
        let r = self.with(|m| {
            if auth_code == "BAD" || auth_code.is_empty() {
                return Err(RegistrarError::BadAuthCode);
            }
            m.insert(
                domain.into(),
                blank_entry(expires_on, Vec::new(), Contact::default()),
            );
            Ok(())
        });
        if r.is_ok() {
            self.push_msg(
                "transfer",
                domain,
                format!("Domain {domain} transfer completed."),
            );
        }
        Box::pin(async move { r })
    }
    fn set_nameservers<'a>(
        &'a self,
        domain: &'a str,
        nameservers: &'a [String],
    ) -> BoxFuture<'a, RegistrarResult<()>> {
        self.log(format!("ns {domain}"));
        let r = self.with(|m| {
            m.get_mut(domain)
                .ok_or(RegistrarError::UnknownDomain)?
                .nameservers = nameservers.to_vec();
            Ok(())
        });
        Box::pin(async move { r })
    }
    fn set_contact<'a>(
        &'a self,
        domain: &'a str,
        registrant: &'a Contact,
    ) -> BoxFuture<'a, RegistrarResult<()>> {
        self.log(format!("contact {domain}"));
        let r = self.with(|m| {
            m.get_mut(domain)
                .ok_or(RegistrarError::UnknownDomain)?
                .contact = registrant.clone();
            Ok(())
        });
        Box::pin(async move { r })
    }
    fn epp_code<'a>(&'a self, domain: &'a str) -> BoxFuture<'a, RegistrarResult<Option<String>>> {
        Box::pin(async move {
            self.log(format!("epp {domain}"));
            self.with(|m| {
                if !m.contains_key(domain) {
                    return Err(RegistrarError::UnknownDomain);
                }
                // Deterministic, non-secret demo code.
                let sum: u32 = domain.bytes().map(u32::from).sum();
                Ok(Some(format!("MOCK-{sum:06}")))
            })
        })
    }
    fn info<'a>(&'a self, domain: &'a str) -> BoxFuture<'a, RegistrarResult<RemoteDomain>> {
        let r = self.with(|m| {
            let e = m.get(domain).ok_or(RegistrarError::UnknownDomain)?;
            Ok(RemoteDomain {
                expires_on: e.expires_on.clone(),
                status: e.status.clone(),
                nameservers: e.nameservers.clone(),
            })
        });
        Box::pin(async move { r })
    }
    fn set_lock<'a>(&'a self, domain: &'a str, locked: bool) -> BoxFuture<'a, RegistrarResult<()>> {
        self.log(format!("lock {domain} {locked}"));
        let r = self.with(|m| {
            m.get_mut(domain)
                .ok_or(RegistrarError::UnknownDomain)?
                .locked = locked;
            Ok(())
        });
        Box::pin(async move { r })
    }
    fn set_id_protection<'a>(
        &'a self,
        domain: &'a str,
        enabled: bool,
    ) -> BoxFuture<'a, RegistrarResult<()>> {
        self.log(format!("privacy {domain} {enabled}"));
        let r = self.with(|m| {
            m.get_mut(domain)
                .ok_or(RegistrarError::UnknownDomain)?
                .privacy = enabled;
            Ok(())
        });
        Box::pin(async move { r })
    }
    fn replace_dns<'a>(
        &'a self,
        domain: &'a str,
        records: &'a [pelty_provisioning::registrar::DnsZoneRecord],
    ) -> BoxFuture<'a, RegistrarResult<()>> {
        self.log(format!("dns {domain} {}", records.len()));
        let r = self.with(|m| {
            m.get_mut(domain).ok_or(RegistrarError::UnknownDomain)?.dns = records.to_vec();
            Ok(())
        });
        Box::pin(async move { r })
    }
    fn get_dns<'a>(
        &'a self,
        domain: &'a str,
    ) -> BoxFuture<'a, RegistrarResult<Vec<pelty_provisioning::registrar::DnsZoneRecord>>> {
        let r = self.with(|m| {
            Ok(m.get(domain)
                .ok_or(RegistrarError::UnknownDomain)?
                .dns
                .clone())
        });
        Box::pin(async move { r })
    }
    fn set_dnssec<'a>(
        &'a self,
        domain: &'a str,
        enabled: bool,
    ) -> BoxFuture<'a, RegistrarResult<()>> {
        self.log(format!("dnssec {domain} {enabled}"));
        let r = self.with(|m| {
            m.get_mut(domain)
                .ok_or(RegistrarError::UnknownDomain)?
                .dnssec = enabled;
            Ok(())
        });
        Box::pin(async move { r })
    }
    fn poll_message<'a>(&'a self) -> BoxFuture<'a, RegistrarResult<Option<EppMessage>>> {
        self.log("poll".into());
        let r = self
            .messages
            .lock()
            .map_err(|_| RegistrarError::Remote("poisoned".into()))
            .map(|q| q.front().cloned());
        Box::pin(async move { r })
    }
    fn ack_message<'a>(&'a self, msg_id: &'a str) -> BoxFuture<'a, RegistrarResult<()>> {
        self.log(format!("ack {msg_id}"));
        let r = (|| {
            let mut q = self
                .messages
                .lock()
                .map_err(|_| RegistrarError::Remote("poisoned".into()))?;
            let head = q
                .front()
                .ok_or_else(|| RegistrarError::Remote("no message to acknowledge".into()))?;
            if head.id != msg_id {
                return Err(RegistrarError::Remote(format!(
                    "ack id mismatch: expected {}, got {msg_id}",
                    head.id
                )));
            }
            q.pop_front();
            let total = q.len() as u32;
            for (i, m) in q.iter_mut().enumerate() {
                m.queue_count = Some(total.saturating_sub(i as u32));
            }
            Ok(())
        })();
        Box::pin(async move { r })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn mock_registrar_lifecycle() {
        let m = MockRegistrar::default();
        assert!(m.available("example.com").await.unwrap());
        assert!(!m.available("taken.com").await.unwrap());
        let c = Contact {
            name: "A".into(),
            email: "a@x.io".into(),
            ..Default::default()
        };
        m.register("example.com", 1, "2027-01-01", &c, &["ns1.x".into()])
            .await
            .unwrap();
        assert!(matches!(
            m.register("example.com", 1, "2027-01-01", &c, &[]).await,
            Err(RegistrarError::Unavailable)
        ));
        m.renew("example.com", 2, "2029-01-01").await.unwrap();
        assert_eq!(
            m.info("example.com").await.unwrap().expires_on,
            "2029-01-01"
        );
        assert!(matches!(
            m.transfer("other.com", "BAD", "2027-01-01").await,
            Err(RegistrarError::BadAuthCode)
        ));
        assert!(matches!(
            m.renew("nope.com", 1, "2027-01-01").await,
            Err(RegistrarError::UnknownDomain)
        ));
    }

    #[tokio::test]
    async fn epp_poll_ack_queue() {
        let m = MockRegistrar::default();
        let c = Contact {
            name: "A".into(),
            email: "a@x.io".into(),
            ..Default::default()
        };
        m.register("poll.test", 1, "2027-01-01", &c, &[])
            .await
            .unwrap();
        m.enqueue("notice", "poll.test", "Extra notice");
        let first = m.poll_message().await.unwrap().expect("queued");
        assert_eq!(first.code.as_deref(), Some("register"));
        assert_eq!(first.domain.as_deref(), Some("poll.test"));
        assert_eq!(first.queue_count, Some(2));
        // Peek again: same head until ack.
        assert_eq!(m.poll_message().await.unwrap().unwrap().id, first.id);
        m.ack_message(&first.id).await.unwrap();
        let second = m.poll_message().await.unwrap().unwrap();
        assert_eq!(second.msg, "Extra notice");
        assert_eq!(second.queue_count, Some(1));
        m.ack_message(&second.id).await.unwrap();
        assert!(m.poll_message().await.unwrap().is_none());
        // Snapshot round-trip keeps the empty queue and next id.
        let m2 = MockRegistrar::from_snapshot(&m.snapshot());
        assert!(m2.poll_message().await.unwrap().is_none());
        m2.enqueue("ping", "poll.test", "after");
        assert_eq!(
            m2.poll_message().await.unwrap().unwrap().id,
            format!("MOCK-{}", {
                // next_msg was advanced by register+enqueue above
                3
            })
        );
    }
}
