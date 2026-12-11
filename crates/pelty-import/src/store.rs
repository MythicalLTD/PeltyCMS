//! Game-store platforms (Tebex, CraftingStore) -> PeltyCMS.
//!
//! Both platforms are first read into one neutral [`StoreExport`] (by
//! [`crate::tebex`] / [`crate::craftingstore`], from an API pull made by
//! [`crate::store_fetch`] or from an uploaded JSON export), then converted
//! into the WHMCS-shaped [`WhmcsData`] so the same transactional, idempotent
//! writer does every insert. Store-only data without a WHMCS equivalent
//! (one-time packages, images, in-game commands, gift cards, linked game
//! accounts) travels in [`StoreExtras`] and is written by [`write`] inside
//! the same transaction, so dry runs stay exact.
//!
//! Card data is never present in either API and is never read.
use crate::foreign::{self, Currencies};
use crate::import::{lookup, remember, ts, ImportError, Report, Tx};
use crate::map;
use crate::whmcs::*;
use rust_decimal::Decimal;
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use time::Date;
use uuid::Uuid;

// ---------------------------------------------------------------- model

#[derive(Debug, Clone, Default)]
pub struct StoreCategory {
    pub id: i64,
    /// 0 = top level.
    pub parent: i64,
    pub name: String,
    pub description: String,
    pub order: i64,
    pub hidden: bool,
}

/// An in-game command run by the delivery module.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StoreCommand {
    /// purchase | renewal | expiry | refund | chargeback
    pub trigger: String,
    pub command: String,
    pub require_online: bool,
    pub delay_secs: i64,
}

/// A checkout question on a package (Tebex variable, CraftingStore input).
#[derive(Debug, Clone, Default)]
pub struct StoreField {
    pub key: String,
    pub label: String,
    /// text | textarea | select | checkbox
    pub kind: String,
    pub options: Vec<String>,
    pub required: bool,
}

#[derive(Debug, Clone, Default)]
pub struct StorePackage {
    pub id: i64,
    pub category: i64,
    pub name: String,
    pub description: String,
    pub price: Decimal,
    /// Empty: the store currency.
    pub currency: String,
    pub image: String,
    /// One-time purchase (most store packages); otherwise a subscription
    /// renewing every `period`.
    pub one_time: bool,
    /// (unit, length), unit day|week|month|year.
    pub period: Option<(String, i64)>,
    pub hidden: bool,
    pub order: i64,
    pub commands: Vec<StoreCommand>,
    pub fields: Vec<StoreField>,
    /// Kept in `products.module_config.store` (limits, slug, expiry, ...).
    pub meta: serde_json::Map<String, Value>,
}

#[derive(Debug, Clone, Default)]
pub struct StoreCoupon {
    pub id: i64,
    pub code: String,
    pub percent: bool,
    pub value: Decimal,
    pub packages: Vec<i64>,
    pub categories: Vec<i64>,
    /// 0 = unlimited.
    pub max_uses: i64,
    pub uses: i64,
    pub starts: Option<Date>,
    pub expires: Option<Date>,
    pub note: String,
}

#[derive(Debug, Clone, Default)]
pub struct StoreGiftCard {
    pub id: i64,
    pub code: String,
    pub currency: String,
    pub starting: Decimal,
    pub remaining: Decimal,
    pub void: bool,
    pub note: String,
    pub expires: Option<Date>,
}

#[derive(Debug, Clone, Default)]
pub struct PaymentLine {
    pub package: i64,
    pub name: String,
    pub quantity: i64,
    /// Zero when the platform does not report per-line prices.
    pub price: Decimal,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PayStatus {
    #[default]
    Paid,
    Refunded,
    Chargeback,
    Pending,
    Failed,
}

impl PayStatus {
    /// Maps the many spellings both platforms use.
    pub fn parse(s: &str) -> PayStatus {
        match s
            .trim()
            .to_ascii_lowercase()
            .replace([' ', '-'], "_")
            .as_str()
        {
            "" | "complete" | "completed" | "paid" | "success" | "succeeded" | "delivered" => {
                PayStatus::Paid
            }
            "refund" | "refunded" | "partially_refunded" => PayStatus::Refunded,
            "chargeback" | "charged_back" | "disputed" | "dispute" => PayStatus::Chargeback,
            "pending" | "pending_checkout" | "processing" | "awaiting_payment" | "unpaid" => {
                PayStatus::Pending
            }
            _ => PayStatus::Failed, // declined, cancelled, failed, expired, ...
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct StorePayment {
    pub id: i64,
    /// Platform transaction reference (`tbx-...`).
    pub txn: String,
    pub amount: Decimal,
    pub currency: String,
    pub date: Option<Date>,
    pub status: PayStatus,
    pub gateway: String,
    pub email: String,
    pub player_name: String,
    pub player_uuid: String,
    pub lines: Vec<PaymentLine>,
}

/// Everything read from a store, platform-neutral.
#[derive(Debug, Clone, Default)]
pub struct StoreExport {
    /// `tebex` | `craftingstore`
    pub source: String,
    /// Store default currency (ISO 4217).
    pub currency: String,
    pub categories: Vec<StoreCategory>,
    pub packages: Vec<StorePackage>,
    pub coupons: Vec<StoreCoupon>,
    pub gift_cards: Vec<StoreGiftCard>,
    pub payments: Vec<StorePayment>,
    /// Problems met while reading (pagination stopped, endpoint missing, ...).
    pub warnings: Vec<String>,
}

/// What a source contains, for the preview screen.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct Found {
    pub categories: usize,
    pub packages: usize,
    pub commands: usize,
    pub coupons: usize,
    pub gift_cards: usize,
    pub payments: usize,
    pub customers: usize,
}

impl StoreExport {
    pub fn found(&self) -> Found {
        let customers: HashSet<String> = self.payments.iter().filter_map(customer_key).collect();
        Found {
            categories: self.categories.len(),
            packages: self.packages.len(),
            commands: self.packages.iter().map(|p| p.commands.len()).sum(),
            coupons: self.coupons.len(),
            gift_cards: self.gift_cards.len(),
            payments: self.payments.len(),
            customers: customers.len(),
        }
    }

    /// Drops payment history (and therefore customers): catalog-only import.
    pub fn without_payments(mut self) -> Self {
        self.payments.clear();
        self
    }
}

/// Store-only records carried next to the WHMCS model.
#[derive(Debug, Clone, Default)]
pub struct StoreExtras {
    /// Products sold once (written with the `one_time` cycle).
    pub one_time: Vec<i64>,
    /// (product, image URL, extra module_config under `store`).
    pub product_meta: Vec<(i64, String, Value)>,
    pub game_commands: Vec<GameCommand>,
    pub gift_cards: Vec<StoreGiftCard>,
    pub game_accounts: Vec<GameAccount>,
}

impl StoreExtras {
    pub fn is_empty(&self) -> bool {
        self.one_time.is_empty()
            && self.product_meta.is_empty()
            && self.game_commands.is_empty()
            && self.gift_cards.is_empty()
            && self.game_accounts.is_empty()
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct GameCommand {
    /// Stable key: `<package>:<n>`.
    pub key: String,
    pub product: i64,
    pub trigger: String,
    pub command: String,
    pub require_online: bool,
    pub delay_secs: i32,
    pub sort: i32,
}

/// A game identity seen on a payment, linked to the imported customer.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GameAccount {
    pub client: i64,
    pub game: String,
    pub field: String,
    pub value: String,
}

// ---------------------------------------------------------- JSON helpers

/// Rows of a list response: a bare array, `{"data": [...]}` or
/// `{"data": {"data": [...]}}`. Anything else is empty.
pub fn rows(v: &Value) -> Vec<&Value> {
    match v {
        Value::Array(a) => a.iter().collect(),
        Value::Object(o) => match o.get("data") {
            Some(d @ Value::Array(_)) => rows(d),
            Some(d @ Value::Object(_)) => rows(d),
            _ => vec![],
        },
        _ => vec![],
    }
}

/// First non-null value among `keys`; a key may be a dotted path (`a.b`).
pub fn get<'a>(v: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    keys.iter().find_map(|k| {
        let mut cur = v;
        for part in k.split('.') {
            cur = cur.get(part)?;
        }
        (!cur.is_null()).then_some(cur)
    })
}

pub fn s(v: &Value, keys: &[&str]) -> String {
    match get(v, keys) {
        Some(Value::String(x)) => x.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

pub fn i(v: &Value, keys: &[&str]) -> i64 {
    match get(v, keys) {
        Some(Value::Number(n)) => n
            .as_i64()
            .or_else(|| n.as_f64().map(|f| f as i64))
            .unwrap_or(0),
        Some(Value::String(x)) => {
            let x = x.trim();
            x.parse::<i64>()
                .ok()
                .or_else(|| {
                    x.parse::<Decimal>()
                        .ok()
                        .map(|d| d.trunc().try_into().unwrap_or(0))
                })
                .unwrap_or(0)
        }
        Some(Value::Bool(b)) => i64::from(*b),
        _ => 0,
    }
}

/// Exact decimal from a number or a numeric string (`"4.99"`, `"€4,99"` no).
pub fn d(v: &Value, keys: &[&str]) -> Decimal {
    match get(v, keys) {
        Some(Value::Number(n)) => n.to_string().parse().unwrap_or_default(),
        Some(Value::String(x)) => x.trim().parse().unwrap_or_default(),
        _ => Decimal::ZERO,
    }
}

pub fn b(v: &Value, keys: &[&str]) -> bool {
    match get(v, keys) {
        Some(Value::Bool(x)) => *x,
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0) != 0.0,
        Some(Value::String(x)) => matches!(
            x.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        ),
        _ => false,
    }
}

/// ISO date/datetime string, or a unix timestamp in seconds or milliseconds.
pub fn date(v: &Value, keys: &[&str]) -> Option<Date> {
    let unix = |n: i64| {
        let secs = if n > 100_000_000_000 { n / 1000 } else { n };
        time::OffsetDateTime::from_unix_timestamp(secs)
            .ok()
            .map(|t| t.date())
    };
    match get(v, keys)? {
        Value::Number(n) => unix(n.as_i64()?),
        Value::String(x) => {
            let x = x.trim();
            if !x.is_empty() && x.chars().all(|c| c.is_ascii_digit()) {
                return unix(x.parse().ok()?);
            }
            map::parse_date(x)
        }
        _ => None,
    }
}

/// Integer ids from `[1, "2", {"id": 3}]`.
pub fn ids(v: Option<&Value>) -> Vec<i64> {
    let Some(Value::Array(a)) = v else {
        return vec![];
    };
    a.iter()
        .filter_map(|x| match x {
            Value::Object(_) => Some(i(x, &["id"])),
            Value::Number(n) => n.as_i64(),
            Value::String(s) => s.trim().parse().ok(),
            _ => None,
        })
        .filter(|&n| n > 0)
        .collect()
}

/// An id given as a number, numeric string or `{"id": n}` object.
pub fn id_of(v: Option<&Value>) -> i64 {
    match v {
        Some(o @ Value::Object(_)) => i(o, &["id"]),
        Some(Value::Number(n)) => n.as_i64().unwrap_or(0),
        Some(Value::String(x)) => x.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

/// Strips HTML tags from short labels (category descriptions are HTML).
pub fn plain(html: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in html.chars() {
        match c {
            '<' => tag = true,
            '>' => {
                tag = false;
                out.push(' ');
            }
            _ if !tag => out.push(c),
            _ => {}
        }
    }
    let out = out
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'");
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Stable positive id from a text key (customers have no numeric id).
pub fn stable_id(key: &str) -> i64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in key.as_bytes() {
        h ^= u64::from(*byte);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    ((h & 0x001f_ffff_ffff_ffff) | 1) as i64
}

fn valid_email(e: &str) -> bool {
    e.len() >= 3 && e.len() <= 254 && e.contains('@') && !e.contains(char::is_whitespace)
}

/// Minecraft UUID with or without dashes.
fn mc_uuid(u: &str) -> Option<String> {
    let hex: String = u.chars().filter(|c| *c != '-').collect();
    (hex.len() == 32 && hex.chars().all(|c| c.is_ascii_hexdigit())).then(|| {
        let h = hex.to_ascii_lowercase();
        format!(
            "{}-{}-{}-{}-{}",
            &h[..8],
            &h[8..12],
            &h[12..16],
            &h[16..20],
            &h[20..]
        )
    })
}

/// Customers are keyed by email, else by player identity.
fn customer_key(p: &StorePayment) -> Option<String> {
    let e = p.email.trim().to_ascii_lowercase();
    if valid_email(&e) {
        return Some(format!("email:{e}"));
    }
    if let Some(u) = mc_uuid(&p.player_uuid) {
        return Some(format!("uuid:{u}"));
    }
    if !p.player_uuid.trim().is_empty() {
        return Some(format!("player-id:{}", p.player_uuid.trim()));
    }
    let n = p.player_name.trim().to_ascii_lowercase();
    (!n.is_empty()).then(|| format!("player:{n}"))
}

/// Platform placeholders -> PeltyCMS delivery placeholders.
pub fn translate_command(cmd: &str) -> String {
    const MAP: [(&str, &str); 18] = [
        ("{username}", "{username}"),
        ("{name}", "{username}"),
        ("{player}", "{username}"),
        ("{playername}", "{username}"),
        ("{ingamename}", "{username}"),
        ("{uuid}", "{uuid}"),
        ("{id}", "{uuid}"),
        ("{steamid}", "{steamid}"),
        ("{steam_id}", "{steamid}"),
        ("{discord_id}", "{discord_id}"),
        ("{discordid}", "{discord_id}"),
        ("{packagename}", "{package}"),
        ("{package_name}", "{package}"),
        ("{packageid}", "{package_id}"),
        ("{price}", "{amount}"),
        ("{currency}", "{currency}"),
        ("{transaction}", "{order_id}"),
        ("{transactionid}", "{order_id}"),
    ];
    let mut out = String::with_capacity(cmd.len());
    let mut rest = cmd.trim();
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let tail = &rest[start..];
        let Some(end) = tail.find('}') else {
            out.push_str(tail);
            rest = "";
            break;
        };
        let token = &tail[..=end];
        let lower = token.to_ascii_lowercase();
        match MAP.iter().find(|(k, _)| *k == lower) {
            Some((_, v)) => out.push_str(v),
            None => out.push_str(token),
        }
        rest = &tail[end + 1..];
    }
    out.push_str(rest);
    // Tebex lets commands start with a slash; consoles do not want one.
    let out = out.trim().trim_start_matches('/').to_string();
    out.replace(['\r', '\n'], " ")
}

/// `purchase` | `renewal` | `expiry` | `refund` | `chargeback`.
pub fn trigger(s: &str) -> Option<&'static str> {
    Some(
        match s
            .trim()
            .to_ascii_lowercase()
            .replace([' ', '-'], "_")
            .as_str()
        {
            "" | "purchase" | "initial" | "buy" | "bought" | "on_purchase" | "paid"
            | "delivery" => "purchase",
            "renewal" | "renew" | "renewed" | "on_renew" | "recurring" => "renewal",
            "expiry" | "expire" | "expired" | "expiration" | "removal" | "on_expire" => "expiry",
            "refund" | "refunded" | "on_refund" => "refund",
            "chargeback" | "charged_back" | "on_chargeback" => "chargeback",
            _ => return None,
        },
    )
}

/// Converts `(unit, length)` periods in days to a cycle WHMCS knows.
pub fn period_from_days(days: i64) -> Option<(String, i64)> {
    match days {
        28..=31 => Some(("month".into(), 1)),
        89..=92 => Some(("month".into(), 3)),
        180..=184 => Some(("month".into(), 6)),
        365 | 366 => Some(("year".into(), 1)),
        _ => None,
    }
}

// ------------------------------------------------------------ conversion

/// Category order: a child sorts right after its parent.
fn flatten(cats: &[StoreCategory]) -> Vec<(i64, String, i32, bool)> {
    let by: HashMap<i64, &StoreCategory> = cats.iter().map(|c| (c.id, c)).collect();
    let mut out = vec![];
    for c in cats {
        let mut names = vec![c.name.trim().to_string()];
        let mut order = c.order.clamp(0, 999);
        let mut hidden = c.hidden;
        let mut cur = c.parent;
        let mut depth = 0;
        let mut seen = HashSet::from([c.id]);
        while let Some(p) = by.get(&cur) {
            if !seen.insert(p.id) || depth > 8 {
                break; // cycle in bad data
            }
            names.push(p.name.trim().to_string());
            order += (p.order.clamp(0, 999) + 1) * 1000_i64.pow(depth + 1);
            hidden |= p.hidden;
            cur = p.parent;
            depth += 1;
        }
        names.reverse();
        let name = names
            .into_iter()
            .filter(|n| !n.is_empty())
            .collect::<Vec<_>>()
            .join(" / ");
        out.push((c.id, name, order.min(i32::MAX as i64) as i32, hidden));
    }
    out
}

/// Store -> WHMCS-shaped model (+ store extras). Pure, unit-tested.
pub fn convert(x: &StoreExport) -> (WhmcsData, Vec<String>) {
    let src = x.source.as_str();
    let mut w = WhmcsData::default();
    let mut warn = x.warnings.clone();
    let mut cur = Currencies::default();
    let store_cur = if x.currency.trim().len() == 3 {
        x.currency.trim().to_ascii_uppercase()
    } else {
        "EUR".to_string()
    };
    cur.id(&store_cur);

    // ---- categories
    let cat_ids: HashSet<i64> = x.categories.iter().map(|c| c.id).collect();
    for (id, name, order, hidden) in flatten(&x.categories) {
        w.product_groups.push(ProductGroup {
            id,
            name: if name.is_empty() {
                format!("Category {id}")
            } else {
                name
            },
            hidden,
            order,
        });
    }
    let mut fallback = false;

    // ---- packages
    for p in &x.packages {
        let gid = if cat_ids.contains(&p.category) {
            p.category
        } else {
            fallback = true;
            0
        };
        w.products.push(Product {
            id: p.id,
            gid,
            name: p.name.clone(),
            description: p.description.clone(),
            hidden: p.hidden,
            retired: false,
            servertype: String::new(),
            order: p.order.clamp(0, i32::MAX as i64) as i32,
        });
        let code = if p.currency.trim().is_empty() {
            store_cur.as_str()
        } else {
            p.currency.as_str()
        };
        let cid = cur.id(code);
        let mut row = foreign::disabled_pricing(p.id, cid);
        let price = p.price.max(Decimal::ZERO).round_dp(2);
        if p.one_time {
            foreign::set_price(&mut row, "One Time", price, Decimal::ZERO);
            w.store.one_time.push(p.id);
        } else {
            let cycle = p.period.as_ref().and_then(|(u, n)| foreign::cycle(u, *n));
            let cycle = cycle.unwrap_or_else(|| {
                warn.push(format!(
                    "{src} package {} ({}): subscription period {:?} has no PeltyCMS cycle, imported as monthly",
                    p.id, p.name, p.period
                ));
                "Monthly"
            });
            foreign::set_price(&mut row, cycle, price, Decimal::ZERO);
        }
        w.pricing.push(row);

        let mut meta = p.meta.clone();
        meta.insert("source".into(), Value::String(src.to_string()));
        meta.insert("source_id".into(), Value::from(p.id));
        w.store
            .product_meta
            .push((p.id, p.image.clone(), Value::Object(meta)));

        let mut n: i32 = 0;
        for c in &p.commands {
            let command = translate_command(&c.command);
            let Some(t) = trigger(&c.trigger) else {
                warn.push(format!(
                    "{src} package {}: command {:?} has unknown trigger {:?}, skipped",
                    p.id, c.command, c.trigger
                ));
                continue;
            };
            if command.is_empty() || command.len() > 1000 {
                warn.push(format!(
                    "{src} package {}: command {:?} is empty or longer than 1000 characters, skipped",
                    p.id, c.command
                ));
                continue;
            }
            w.store.game_commands.push(GameCommand {
                key: format!("{}:{n}", p.id),
                product: p.id,
                trigger: t.to_string(),
                command,
                require_online: c.require_online,
                delay_secs: c.delay_secs.clamp(0, 2_592_000) as i32,
                sort: n,
            });
            n += 1;
        }

        for (k, f) in p.fields.iter().enumerate() {
            let label = if f.label.trim().is_empty() {
                f.key.clone()
            } else {
                f.label.clone()
            };
            let fieldtype = match f.kind.as_str() {
                "select" if !f.options.is_empty() => "dropdown",
                "checkbox" => "tickbox",
                "textarea" => "textarea",
                _ => "text",
            };
            w.custom_fields.push(CustomField {
                id: p.id.saturating_mul(1000).saturating_add(k as i64),
                type_: "product".into(),
                relid: p.id,
                fieldname: label,
                fieldtype: fieldtype.into(),
                description: if f.key != f.label {
                    f.key.clone()
                } else {
                    String::new()
                },
                fieldoptions: f
                    .options
                    .iter()
                    .map(|o| o.replace(',', " "))
                    .collect::<Vec<_>>()
                    .join(","),
                regexpr: if f.kind == "number" {
                    "^-?[0-9]+([.][0-9]+)?$".into()
                } else {
                    String::new()
                },
                required: f.required,
                adminonly: false,
                sortorder: k as i32,
            });
        }
    }
    if fallback {
        w.product_groups.push(ProductGroup {
            id: 0,
            name: "Imported packages".into(),
            hidden: false,
            order: i32::MAX,
        });
    }

    // ---- coupons
    let pkgs_by_cat: HashMap<i64, Vec<i64>> = x.packages.iter().fold(HashMap::new(), |mut m, p| {
        m.entry(p.category).or_default().push(p.id);
        m
    });
    for c in &x.coupons {
        let mut applies: Vec<i64> = c.packages.clone();
        for cat in &c.categories {
            applies.extend(pkgs_by_cat.get(cat).cloned().unwrap_or_default());
        }
        if applies.is_empty() && !(c.packages.is_empty() && c.categories.is_empty()) {
            warn.push(format!(
                "{src} coupon {} ({}): none of its packages/categories were found, skipped",
                c.id, c.code
            ));
            continue;
        }
        applies.sort_unstable();
        applies.dedup();
        w.promotions.push(Promotion {
            id: c.id,
            code: c.code.clone(),
            type_: if c.percent {
                "Percentage".into()
            } else {
                "Fixed Amount".into()
            },
            recurring: false,
            value: c.value,
            appliesto: applies
                .iter()
                .map(|n| n.to_string())
                .collect::<Vec<_>>()
                .join(","),
            maxuses: c.max_uses.max(0),
            uses: c.uses.max(0),
            startdate: c.starts,
            expirationdate: c.expires,
            notes: c.note.clone(),
        });
    }

    // ---- gift cards
    for g in &x.gift_cards {
        let mut g = g.clone();
        if g.currency.trim().len() != 3 {
            g.currency = store_cur.clone();
        }
        g.currency = g.currency.trim().to_ascii_uppercase();
        cur.id(&g.currency);
        w.store.gift_cards.push(g);
    }

    // ---- payments -> customers, invoices, transactions
    let catalog: HashMap<i64, &StorePackage> = x.packages.iter().map(|p| (p.id, p)).collect();
    let mut clients: BTreeMap<i64, Client> = BTreeMap::new();
    let mut accounts: HashSet<(i64, String, String)> = HashSet::new();
    let mut tx_ids: HashSet<i64> = HashSet::new();
    let mut inv_ids: HashSet<i64> = HashSet::new();
    for p in &x.payments {
        let Some(key) = customer_key(p) else {
            warn.push(format!(
                "{src} payment {}: no email or player, skipped",
                p.id
            ));
            continue;
        };
        if p.id <= 0 || !inv_ids.insert(p.id) {
            warn.push(format!(
                "{src} payment {} has a missing or duplicate id, skipped",
                p.id
            ));
            continue;
        }
        let code = if p.currency.trim().len() == 3 {
            p.currency.trim().to_ascii_uppercase()
        } else {
            store_cur.clone()
        };
        let cid_cur = cur.id(&code);
        let uid = stable_id(&key);
        let email = p.email.trim().to_ascii_lowercase();
        let c = clients.entry(uid).or_insert_with(|| Client {
            id: uid,
            firstname: if p.player_name.trim().is_empty() {
                email.split('@').next().unwrap_or_default().to_string()
            } else {
                p.player_name.trim().to_string()
            },
            email: if valid_email(&email) {
                email.clone()
            } else {
                String::new()
            },
            currency: cid_cur,
            status: "Active".into(),
            ..Default::default()
        });
        if c.email.is_empty() && valid_email(&email) {
            c.email = email.clone();
        }
        if let Some(u) = mc_uuid(&p.player_uuid) {
            accounts.insert((uid, "uuid".into(), u));
            if !p.player_name.trim().is_empty() {
                accounts.insert((uid, "username".into(), p.player_name.trim().to_string()));
            }
        }

        let total = p.amount.max(Decimal::ZERO).round_dp(2);
        let prefix = if src == "tebex" { "TBX" } else { "CS" };
        // Per-line prices when they add up, else one line with the total.
        let mut lines: Vec<(String, Decimal)> = p
            .lines
            .iter()
            .map(|l| {
                let unit = if l.price > Decimal::ZERO {
                    l.price
                } else {
                    catalog.get(&l.package).map(|c| c.price).unwrap_or_default()
                };
                let qty = l.quantity.max(1);
                let name = if l.name.trim().is_empty() {
                    catalog
                        .get(&l.package)
                        .map(|c| c.name.clone())
                        .unwrap_or_else(|| format!("Package {}", l.package))
                } else {
                    l.name.clone()
                };
                let name = if qty > 1 {
                    format!("{name} x{qty}")
                } else {
                    name
                };
                (name, (unit * Decimal::from(qty)).round_dp(2))
            })
            .collect();
        let sum: Decimal = lines.iter().map(|l| l.1).sum();
        if lines.len() != 1 && (lines.is_empty() || sum != total) {
            let names = lines
                .iter()
                .map(|l| l.0.clone())
                .collect::<Vec<_>>()
                .join(", ");
            lines = vec![(
                if names.is_empty() {
                    format!("{prefix} order {}", p.id)
                } else {
                    names
                },
                total,
            )];
        } else if lines.len() == 1 {
            lines[0].1 = total;
        }
        for (n, (desc, amount)) in lines.into_iter().enumerate() {
            w.invoice_items.push(InvoiceItem {
                id: p.id.saturating_mul(100).saturating_add(n as i64),
                invoiceid: p.id,
                type_: String::new(),
                relid: 0,
                description: desc,
                amount,
                taxed: false,
            });
        }
        let status = match p.status {
            PayStatus::Paid => "Paid",
            PayStatus::Refunded | PayStatus::Chargeback => "Refunded",
            PayStatus::Pending => "Unpaid",
            PayStatus::Failed => "Cancelled",
        };
        w.invoices.push(Invoice {
            id: p.id,
            userid: uid,
            invoicenum: format!("{prefix}-{}", p.id),
            date: p.date,
            duedate: p.date,
            datepaid: (status == "Paid").then_some(p.date).flatten(),
            subtotal: total,
            total,
            status: status.into(),
            ..Default::default()
        });
        let gateway = if p.gateway.trim().is_empty() {
            String::new()
        } else {
            map::clip(p.gateway.trim(), 60)
        };
        if matches!(
            p.status,
            PayStatus::Paid | PayStatus::Refunded | PayStatus::Chargeback
        ) && total > Decimal::ZERO
            && tx_ids.insert(p.id)
        {
            w.transactions.push(Transaction {
                id: p.id,
                userid: uid,
                currency: cid_cur,
                gateway: gateway.clone(),
                date: p.date,
                amountin: total,
                amountout: Decimal::ZERO,
                transid: p.txn.clone(),
                invoiceid: p.id,
            });
            if p.status != PayStatus::Paid {
                w.transactions.push(Transaction {
                    id: -p.id,
                    userid: uid,
                    currency: cid_cur,
                    gateway: if p.status == PayStatus::Chargeback {
                        "chargeback".into()
                    } else {
                        gateway
                    },
                    date: p.date,
                    amountin: Decimal::ZERO,
                    amountout: total,
                    transid: format!("{}:refund", p.txn),
                    invoiceid: p.id,
                });
            }
        }
    }
    w.clients = clients.into_values().collect();
    let mut accounts: Vec<_> = accounts.into_iter().collect();
    accounts.sort();
    w.store.game_accounts = accounts
        .into_iter()
        .map(|(client, field, value)| GameAccount {
            client,
            game: "minecraft".into(),
            field,
            value,
        })
        .collect();

    w.currencies = cur.rows;
    (w, warn)
}

// ------------------------------------------------------------ entry points

/// Source names accepted by [`parse`] / [`run`].
pub const SOURCES: [&str; 2] = ["tebex", "craftingstore"];

/// Reads a JSON export (or a saved API pull) of `source`.
pub fn parse(source: &str, json: &str) -> Result<StoreExport, String> {
    match source {
        "tebex" => crate::tebex::parse(json),
        "craftingstore" => crate::craftingstore::parse(json),
        other => Err(format!(
            "unknown store source {other:?} (tebex | craftingstore)"
        )),
    }
}

/// Reads an already-parsed document of `source` (e.g. a live API pull).
pub fn from_value(source: &str, v: &Value) -> Result<StoreExport, String> {
    match source {
        "tebex" => Ok(crate::tebex::from_value(v)),
        "craftingstore" => Ok(crate::craftingstore::from_value(v)),
        other => Err(format!(
            "unknown store source {other:?} (tebex | craftingstore)"
        )),
    }
}

/// Converts and imports in one transaction (`dry_run` rolls back); the
/// report carries reader, conversion and writer warnings in that order.
pub async fn run(
    pool: &sqlx::PgPool,
    x: &StoreExport,
    dry_run: bool,
) -> Result<Report, ImportError> {
    let (data, mut warnings) = convert(x);
    let mut rep = crate::import::run_source(pool, &data, dry_run, &x.source).await?;
    warnings.append(&mut rep.warnings);
    rep.warnings = warnings;
    Ok(rep)
}

// ---------------------------------------------------------------- writer

fn sha256_hex(s: &str) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(s.as_bytes()))
}

/// Same normalization as `pelty_database::gift_cards::normalize`.
pub fn gift_code_normalize(code: &str) -> String {
    code.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_uppercase()
}

/// Writes [`StoreExtras`] (called by the importer inside its transaction).
pub(crate) async fn write(
    tx: &mut Tx<'_>,
    data: &WhmcsData,
    rep: &mut Report,
    customers: &HashMap<i64, (Uuid, String)>,
    products: &HashMap<i64, Uuid>,
) -> Result<(), ImportError> {
    let x = &data.store;
    if x.is_empty() {
        return Ok(());
    }
    // ---- images + store metadata (once per product)
    for (pid, image, meta) in &x.product_meta {
        let Some(prod) = products.get(pid) else {
            continue;
        };
        let sid = pid.to_string();
        if lookup(tx, "product_meta", &sid).await?.is_some() {
            continue;
        }
        let image = image.trim();
        let image = if (image.starts_with("https://") || image.starts_with("http://"))
            && image.len() <= 500
            && !image.contains(char::is_whitespace)
        {
            image
        } else {
            ""
        };
        sqlx::query("UPDATE products SET image_url=CASE WHEN $2 <> '' THEN $2 ELSE image_url END, module_config = module_config || jsonb_build_object('store', $3::jsonb) WHERE id=$1")
            .bind(prod)
            .bind(image)
            .bind(meta)
            .execute(&mut **tx)
            .await?;
        remember(tx, "product_meta", &sid, *prod).await?;
        if !image.is_empty() {
            rep.created("product_images");
        }
    }

    // ---- in-game delivery commands
    for c in &x.game_commands {
        if lookup(tx, "game_command", &c.key).await?.is_some() {
            rep.skipped("game_commands");
            continue;
        }
        let Some(prod) = products.get(&c.product) else {
            rep.warnings.push(format!(
                "command {} references a package that was not imported, skipped",
                c.key
            ));
            continue;
        };
        let id: Uuid = sqlx::query_scalar("INSERT INTO game_commands (product_id, trigger, command, require_online, delay_secs, sort_order) VALUES ($1,$2,$3,$4,$5,$6) RETURNING id")
            .bind(prod)
            .bind(&c.trigger)
            .bind(&c.command)
            .bind(c.require_online)
            .bind(c.delay_secs)
            .bind(c.sort)
            .fetch_one(&mut **tx)
            .await?;
        remember(tx, "game_command", &c.key, id).await?;
        rep.created("game_commands");
    }

    // ---- gift cards (codes stored hashed, like natively issued cards)
    for g in &x.gift_cards {
        let sid = g.id.to_string();
        if lookup(tx, "gift_card", &sid).await?.is_some() {
            rep.skipped("gift_cards");
            continue;
        }
        let norm = gift_code_normalize(&g.code);
        if norm.len() < 4 || norm.len() > 64 {
            rep.warnings.push(format!(
                "gift card {}: code is not 4-64 letters/digits, skipped",
                g.id
            ));
            continue;
        }
        let amount = g.starting.max(g.remaining).round_dp(4);
        if amount <= Decimal::ZERO {
            rep.warnings
                .push(format!("gift card {}: zero value, skipped", g.id));
            continue;
        }
        let balance = g.remaining.clamp(Decimal::ZERO, amount).round_dp(4);
        let hash = sha256_hex(&norm);
        let taken: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM gift_cards WHERE code_hash=$1)")
                .bind(&hash)
                .fetch_one(&mut **tx)
                .await?;
        if taken {
            rep.warnings.push(format!(
                "gift card {} (…{}) already exists in PeltyCMS, skipped",
                g.id,
                &norm[norm.len() - 4..]
            ));
            continue;
        }
        let status = if g.void {
            "disabled"
        } else if balance.is_zero() {
            "redeemed"
        } else {
            "active"
        };
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO gift_cards (id, code_hash, code_last4, currency, amount, balance, status, note, expires_at) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)")
            .bind(id)
            .bind(&hash)
            .bind(&norm[norm.len() - 4..])
            .bind(&g.currency)
            .bind(amount)
            .bind(balance)
            .bind(status)
            .bind(map::clip(&g.note, 500))
            .bind(ts(g.expires))
            .execute(&mut **tx)
            .await?;
        remember(tx, "gift_card", &sid, id).await?;
        rep.created("gift_cards");
    }

    // ---- linked game accounts (for in-game delivery)
    for a in &x.game_accounts {
        let Some((cid, _)) = customers.get(&a.client) else {
            continue;
        };
        let r = sqlx::query("INSERT INTO customer_game_accounts (customer_id, game, field, value) VALUES ($1,$2,$3,$4) ON CONFLICT (customer_id, game, field) DO NOTHING")
            .bind(cid)
            .bind(&a.game)
            .bind(&a.field)
            .bind(map::clip(&a.value, 100))
            .execute(&mut **tx)
            .await?;
        if r.rows_affected() == 1 {
            rep.created("game_accounts");
        } else {
            rep.skipped("game_accounts");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn helpers_are_tolerant() {
        let v = json!({"a": "4.99", "b": 5, "c": {"d": "x"}, "e": null, "f": "1", "t": 1700000000});
        assert_eq!(d(&v, &["a"]).to_string(), "4.99");
        assert_eq!(i(&v, &["e", "b"]), 5);
        assert_eq!(s(&v, &["c.d"]), "x");
        assert!(b(&v, &["f"]));
        assert_eq!(date(&v, &["t"]).unwrap().to_string(), "2023-11-14");
        assert_eq!(
            date(&json!({"x": "2024-05-21T18:09:17+00:00"}), &["x"])
                .unwrap()
                .to_string(),
            "2024-05-21"
        );
        assert_eq!(rows(&json!({"data": [1, 2]})).len(), 2);
        assert_eq!(rows(&json!([1])).len(), 1);
        assert_eq!(ids(Some(&json!([1, "2", {"id": 3}, 0]))), vec![1, 2, 3]);
        assert_eq!(plain("<p>Hi&nbsp;<b>there</b></p>"), "Hi there");
    }

    #[test]
    fn statuses_and_triggers() {
        assert_eq!(PayStatus::parse("Complete"), PayStatus::Paid);
        assert_eq!(PayStatus::parse("Refund"), PayStatus::Refunded);
        assert_eq!(PayStatus::parse("Chargeback"), PayStatus::Chargeback);
        assert_eq!(PayStatus::parse("Pending Checkout"), PayStatus::Pending);
        assert_eq!(PayStatus::parse("Declined"), PayStatus::Failed);
        assert_eq!(trigger("expire"), Some("expiry"));
        assert_eq!(trigger(""), Some("purchase"));
        assert_eq!(trigger("on teleport"), None);
    }

    #[test]
    fn commands_get_pelty_placeholders() {
        assert_eq!(
            translate_command("/lp user {username} parent add vip"),
            "lp user {username} parent add vip"
        );
        assert_eq!(
            translate_command("give {PLAYER} diamond 1 # {packageName} {price}{currency}"),
            "give {username} diamond 1 # {package} {amount}{currency}"
        );
        assert_eq!(translate_command("say {custom} {"), "say {custom} {");
    }

    #[test]
    fn stable_ids_are_stable_and_positive() {
        assert_eq!(stable_id("email:a@b.c"), stable_id("email:a@b.c"));
        assert_ne!(stable_id("email:a@b.c"), stable_id("email:a@b.d"));
        assert!(stable_id("x") > 0);
        assert_eq!(
            mc_uuid("365bfa21803249ee9b634fe890c9d43f").unwrap(),
            "365bfa21-8032-49ee-9b63-4fe890c9d43f"
        );
    }

    #[test]
    fn categories_flatten_with_parents() {
        let cats = vec![
            StoreCategory {
                id: 1,
                name: "Ranks".into(),
                order: 2,
                ..Default::default()
            },
            StoreCategory {
                id: 2,
                parent: 1,
                name: "Monthly".into(),
                order: 0,
                ..Default::default()
            },
            StoreCategory {
                id: 3,
                name: "Keys".into(),
                order: 1,
                hidden: true,
                ..Default::default()
            },
        ];
        let f = flatten(&cats);
        assert_eq!(f[1].1, "Ranks / Monthly");
        assert!(f[0].2 < f[1].2, "child sorts after parent");
        assert!(f[2].2 < f[0].2, "Keys (1) before Ranks (2)");
        assert!(f[2].3);
    }

    #[test]
    fn gift_codes_normalize_like_native_cards() {
        assert_eq!(gift_code_normalize("abcd-12 34"), "ABCD1234");
        assert_eq!(sha256_hex("A").len(), 64);
    }
}
