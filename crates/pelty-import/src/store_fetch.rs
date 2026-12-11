//! Live API pulls for the store importers. Each pull returns ONE JSON
//! document in the same shape the JSON-export importers read
//! ([`crate::tebex::parse`], [`crate::craftingstore::parse`]), so API and file
//! imports share one parser and a pull can be saved and re-imported later.
//!
//! * Tebex: the Plugin API (secret key, `X-Tebex-Secret`) for coupons, gift
//!   cards and payments; the Headless API (public webstore token) for the
//!   catalog, because Tebex retired the Plugin API package listing.
//! * CraftingStore: API v7 (`token` header): information, categories,
//!   packages, coupons, gift cards, payments. Endpoints a plan does not
//!   expose (404) are skipped with a warning.
//!
//! Keys are only sent to the vendor's own hosts and are never logged.
use serde_json::{json, Map, Value};
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct Endpoints {
    pub tebex_plugin: String,
    pub tebex_headless: String,
    pub craftingstore: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Self {
            tebex_plugin: "https://plugin.tebex.io".into(),
            tebex_headless: "https://headless.tebex.io/api".into(),
            craftingstore: "https://api.craftingstore.net/v7".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FetchError {
    /// Key rejected (401/403).
    Auth(String),
    /// Unexpected status from the vendor.
    Http(u16, String),
    /// DNS, TLS, timeout, ...
    Network(String),
    /// Bad input (missing or malformed key) or a non-JSON answer.
    Invalid(String),
}

impl std::fmt::Display for FetchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FetchError::Auth(what) => write!(
                f,
                "{what}: the key was rejected (check it and its permissions)"
            ),
            FetchError::Http(code, what) => write!(f, "{what}: the store API answered HTTP {code}"),
            FetchError::Network(e) => write!(f, "could not reach the store API: {e}"),
            FetchError::Invalid(e) => f.write_str(e),
        }
    }
}
impl std::error::Error for FetchError {}

/// Max pages per list (Tebex payments: 25 per page).
const MAX_PAGES: u32 = 4000;

struct Api {
    http: reqwest::Client,
    headers: Vec<(&'static str, String)>,
}

impl Api {
    fn new(headers: Vec<(&'static str, String)>) -> Result<Self, FetchError> {
        for (_, v) in &headers {
            if v.is_empty() || v.len() > 512 || !v.chars().all(|c| c.is_ascii_graphic()) {
                return Err(FetchError::Invalid(
                    "the API key contains spaces or invalid characters".into(),
                ));
            }
        }
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .connect_timeout(Duration::from_secs(10))
            .user_agent(concat!("PeltyCMS-Importer/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| FetchError::Network(e.to_string()))?;
        Ok(Self { http, headers })
    }

    /// GET a JSON document. `Ok(None)` for 404/410 (endpoint not available).
    async fn get(&self, url: &str, what: &str) -> Result<Option<Value>, FetchError> {
        let mut attempt = 0;
        loop {
            attempt += 1;
            let mut req = self.http.get(url).header("Accept", "application/json");
            for (k, v) in &self.headers {
                req = req.header(*k, v.as_str());
            }
            let resp = req
                .send()
                .await
                .map_err(|e| FetchError::Network(e.without_url().to_string()))?;
            let code = resp.status().as_u16();
            match code {
                200..=299 => {
                    let body = resp
                        .text()
                        .await
                        .map_err(|e| FetchError::Network(e.without_url().to_string()))?;
                    if body.trim().is_empty() {
                        return Ok(Some(Value::Null));
                    }
                    return serde_json::from_str(&body).map(Some).map_err(|_| {
                        FetchError::Invalid(format!("{what}: the store API did not return JSON"))
                    });
                }
                401 | 403 => return Err(FetchError::Auth(what.to_string())),
                404 | 410 => return Ok(None),
                429 | 502 | 503 | 504 if attempt < 4 => {
                    let wait = resp
                        .headers()
                        .get("retry-after")
                        .and_then(|v| v.to_str().ok())
                        .and_then(|v| v.trim().parse::<u64>().ok())
                        .unwrap_or(2 * attempt as u64)
                        .clamp(1, 20);
                    tokio::time::sleep(Duration::from_secs(wait)).await;
                }
                _ => return Err(FetchError::Http(code, what.to_string())),
            }
        }
    }
}

/// Last page number advertised by a paginated response, if any.
pub fn last_page(v: &Value) -> Option<u32> {
    for k in [
        "meta.lastPage",
        "meta.last_page",
        "last_page",
        "lastPage",
        "pagination.lastPage",
        "pagination.last_page",
        "meta.pagination.total_pages",
    ] {
        let mut cur = v;
        let mut ok = true;
        for part in k.split('.') {
            match cur.get(part) {
                Some(n) => cur = n,
                None => {
                    ok = false;
                    break;
                }
            }
        }
        if ok {
            if let Some(n) = cur
                .as_u64()
                .or_else(|| cur.as_str().and_then(|s| s.parse().ok()))
            {
                return Some(n.min(u32::MAX as u64) as u32);
            }
        }
    }
    None
}

/// Absolute next-page link (Tebex coupons/payments), if any.
pub fn next_link(v: &Value) -> Option<String> {
    [
        "pagination.next",
        "next_page_url",
        "links.next",
        "meta.next",
    ]
    .iter()
    .find_map(|k| {
        let mut cur = v;
        for part in k.split('.') {
            cur = cur.get(part)?;
        }
        cur.as_str().map(str::to_string)
    })
    .filter(|s| s.starts_with("https://") || s.starts_with("http://"))
}

fn same_host(a: &str, b: &str) -> bool {
    let host = |u: &str| {
        u.split("://")
            .nth(1)
            .and_then(|r| r.split('/').next())
            .map(str::to_ascii_lowercase)
    };
    host(a).is_some() && host(a) == host(b)
}

/// Follows `next` links (or `?page=N` when only a last page is given) and
/// returns every row. Responses without paging info are one page.
async fn all_pages(
    api: &Api,
    first: &str,
    what: &str,
    warnings: &mut Vec<String>,
) -> Result<Option<Value>, FetchError> {
    let Some(v) = api.get(first, what).await? else {
        return Ok(None);
    };
    let mut out: Vec<Value> = crate::store::rows(&v).into_iter().cloned().collect();
    let mut page = 1u32;
    let mut cur = v;
    // A next link pointing back to a page already read (some APIs repeat the
    // last page) would otherwise duplicate rows until MAX_PAGES.
    let mut seen = std::collections::HashSet::from([first.to_string()]);
    loop {
        let next = match next_link(&cur) {
            Some(n) if same_host(&n, first) => Some(n),
            Some(_) => None, // never follow links to other hosts with our key
            None => match last_page(&cur) {
                Some(last) if page < last => {
                    let sep = if first.contains('?') { '&' } else { '?' };
                    Some(format!("{first}{sep}page={}", page + 1))
                }
                _ => None,
            },
        };
        let Some(next) = next else { break };
        if !seen.insert(next.clone()) {
            break;
        }
        if page >= MAX_PAGES {
            warnings.push(format!(
                "{what}: stopped after {MAX_PAGES} pages; import the rest from a JSON export"
            ));
            break;
        }
        page += 1;
        let Some(v) = api.get(&next, what).await? else {
            break;
        };
        let rows = crate::store::rows(&v);
        if rows.is_empty() {
            break;
        }
        out.extend(rows.into_iter().cloned());
        cur = v;
    }
    Ok(Some(Value::Array(out)))
}

fn token_ok(t: &str) -> bool {
    !t.is_empty()
        && t.len() <= 200
        && t.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Tebex credentials: at least one of the two.
#[derive(Debug, Clone, Default)]
pub struct TebexAuth {
    /// Plugin API secret key (Tebex panel: Integrations > Game servers).
    pub secret: Option<String>,
    /// Headless API public webstore token (Integrations > API keys).
    pub public_token: Option<String>,
}

pub async fn fetch_tebex(
    auth: &TebexAuth,
    include_payments: bool,
    ep: &Endpoints,
) -> Result<Value, FetchError> {
    let secret = auth
        .secret
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let public = auth
        .public_token
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if secret.is_none() && public.is_none() {
        return Err(FetchError::Invalid(
            "give the Tebex secret key, the public webstore token, or both".into(),
        ));
    }
    let mut doc = Map::new();
    let mut warnings = vec![];
    if let Some(t) = public {
        if !token_ok(t) {
            return Err(FetchError::Invalid(
                "the Tebex public token may only contain letters, digits, - and _".into(),
            ));
        }
        let api = Api::new(vec![])?;
        let base = format!("{}/accounts/{t}", ep.tebex_headless.trim_end_matches('/'));
        let info = api.get(&base, "Tebex webstore").await?.ok_or_else(|| {
            FetchError::Invalid("Tebex: no webstore with this public token".into())
        })?;
        doc.insert("information".into(), info);
        if let Some(c) = api
            .get(
                &format!("{base}/categories?includePackages=1"),
                "Tebex categories",
            )
            .await?
        {
            doc.insert("categories".into(), c);
        }
    }
    if let Some(sk) = secret {
        let api = Api::new(vec![("X-Tebex-Secret", sk.to_string())])?;
        let base = ep.tebex_plugin.trim_end_matches('/').to_string();
        let info = api
            .get(&format!("{base}/information"), "Tebex secret key")
            .await?
            .ok_or_else(|| {
                FetchError::Invalid("Tebex: the secret key was not recognised".into())
            })?;
        doc.entry("information").or_insert(info);
        if public.is_none() {
            // Retired by Tebex for most stores; used when still served.
            let listing = api.get(&format!("{base}/listing"), "Tebex listing").await;
            let packages = api.get(&format!("{base}/packages"), "Tebex packages").await;
            match (listing, packages) {
                (Ok(Some(l)), p) => {
                    doc.insert("listing".into(), l);
                    if let Ok(Some(p)) = p {
                        doc.insert("packages".into(), p);
                    }
                }
                (_, Ok(Some(p))) => {
                    doc.insert("packages".into(), p);
                }
                _ => warnings.push(
                    "Tebex no longer lists packages for secret keys: add the public webstore token to import categories and packages".into(),
                ),
            }
        }
        if let Some(c) = all_pages(
            &api,
            &format!("{base}/coupons"),
            "Tebex coupons",
            &mut warnings,
        )
        .await?
        {
            doc.insert("coupons".into(), c);
        }
        match api
            .get(&format!("{base}/gift-cards"), "Tebex gift cards")
            .await
        {
            Ok(Some(g)) => {
                doc.insert("gift_cards".into(), g);
            }
            Ok(None) => {}
            // Gift cards need an extra permission on some keys: not fatal.
            Err(FetchError::Auth(_)) => {
                warnings.push("Tebex gift cards: the key may not read gift cards, skipped".into())
            }
            Err(e) => return Err(e),
        }
        if include_payments {
            if let Some(p) = all_pages(
                &api,
                &format!("{base}/payments?paged=1"),
                "Tebex payments",
                &mut warnings,
            )
            .await?
            {
                doc.insert("payments".into(), p);
            }
        }
    } else if include_payments {
        warnings.push(
            "Tebex: coupons, gift cards and payments need the secret key; only the catalog was imported".into(),
        );
    }
    doc.insert("_warnings".into(), json!(warnings));
    Ok(Value::Object(doc))
}

pub async fn fetch_craftingstore(
    token: &str,
    include_payments: bool,
    ep: &Endpoints,
) -> Result<Value, FetchError> {
    let token = token.trim();
    if token.is_empty() {
        return Err(FetchError::Invalid(
            "give the CraftingStore API token".into(),
        ));
    }
    let api = Api::new(vec![("token", token.to_string())])?;
    let base = ep.craftingstore.trim_end_matches('/').to_string();
    let mut doc = Map::new();
    let mut warnings = vec![];
    let info = api
        .get(&format!("{base}/information"), "CraftingStore token")
        .await?
        .ok_or_else(|| FetchError::Invalid("CraftingStore: the token was not recognised".into()))?;
    if info.get("success").and_then(Value::as_bool) == Some(false) {
        return Err(FetchError::Auth("CraftingStore token".into()));
    }
    doc.insert("information".into(), info);
    let mut lists = vec![
        ("categories", "categories", "CraftingStore categories"),
        ("packages", "packages", "CraftingStore packages"),
        ("coupons", "coupons", "CraftingStore coupons"),
        ("gift_cards", "gift-cards", "CraftingStore gift cards"),
    ];
    if include_payments {
        lists.push(("payments", "payments", "CraftingStore payments"));
    }
    for (key, path, what) in lists {
        match all_pages(&api, &format!("{base}/{path}"), what, &mut warnings).await {
            Ok(Some(v)) => {
                doc.insert(key.into(), v);
            }
            Ok(None) => warnings.push(format!("{what}: not available for this store, skipped")),
            Err(FetchError::Auth(_)) if key != "categories" && key != "packages" => {
                warnings.push(format!("{what}: the token may not read this, skipped"))
            }
            Err(e) => return Err(e),
        }
    }
    doc.insert("_warnings".into(), json!(warnings));
    Ok(Value::Object(doc))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paging_info() {
        assert_eq!(last_page(&json!({"meta": {"lastPage": 4}})), Some(4));
        assert_eq!(last_page(&json!({"last_page": "2"})), Some(2));
        assert_eq!(last_page(&json!({"data": []})), None);
        assert_eq!(
            next_link(&json!({"pagination": {"next": "https://plugin.tebex.io/coupons?page=2"}})),
            Some("https://plugin.tebex.io/coupons?page=2".into())
        );
        assert_eq!(next_link(&json!({"next_page_url": null})), None);
        assert_eq!(next_link(&json!({"links": {"next": "javascript:x"}})), None);
        assert!(same_host(
            "https://plugin.tebex.io/a",
            "https://plugin.tebex.io/b?x"
        ));
        assert!(!same_host(
            "https://evil.example/a",
            "https://plugin.tebex.io/b"
        ));
    }

    #[test]
    fn rejects_bad_keys_before_any_request() {
        assert!(Api::new(vec![("token", "has space".into())]).is_err());
        assert!(Api::new(vec![("token", "ok-123".into())]).is_ok());
        assert!(token_ok("abc_DEF-123"));
        assert!(!token_ok("../x"));
    }

    #[tokio::test]
    async fn needs_some_credential() {
        let e = fetch_tebex(&TebexAuth::default(), true, &Endpoints::default())
            .await
            .unwrap_err();
        assert!(matches!(e, FetchError::Invalid(_)));
        let e = fetch_craftingstore("  ", true, &Endpoints::default())
            .await
            .unwrap_err();
        assert!(matches!(e, FetchError::Invalid(_)));
    }
}
