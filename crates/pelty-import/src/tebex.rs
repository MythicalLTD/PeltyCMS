//! Tebex -> [`StoreExport`].
//!
//! Accepts one JSON document whose keys hold Tebex API responses, exactly
//! as [`crate::store_fetch::fetch_tebex`] saves them, or a hand-made export:
//!
//! * `information`: Headless `GET /accounts/{token}` or Plugin `GET /information`;
//! * `categories`: Headless `GET /categories?includePackages=1` (packages
//!   nested) or a plain list; `listing`: Plugin `GET /listing`;
//! * `packages`: Plugin `GET /packages` or any list of packages, merged by id
//!   with the nested ones (may carry `commands` and `variables`);
//! * `commands`: optional `[{package_id, command, trigger, require_online, delay}]`;
//! * `coupons`, `gift_cards` (or `gift-cards`), `payments`: Plugin API
//!   responses (paginated responses merged into one list).
//!
//! Every field is read leniently (numbers or strings, missing = default).
use crate::store::*;
use serde_json::{Map, Value};
use std::collections::BTreeMap;

pub fn parse(json: &str) -> Result<StoreExport, String> {
    let v: Value = serde_json::from_str(json).map_err(|e| format!("not valid JSON: {e}"))?;
    if !v.is_object() {
        return Err("expected a JSON object with categories/packages/coupons/... keys".into());
    }
    Ok(from_value(&v))
}

fn store_currency(v: &Value) -> String {
    let info = v.get("information").unwrap_or(&Value::Null);
    let c = s(
        info,
        &[
            "data.currency",
            "account.currency.iso_4217",
            "currency.iso_4217",
            "currency",
        ],
    );
    if c.len() == 3 {
        c.to_ascii_uppercase()
    } else {
        String::new()
    }
}

/// Collects categories (recursively) and the packages nested in them.
fn walk(cat: &Value, parent: i64, cats: &mut Vec<StoreCategory>, pkgs: &mut BTreeMap<i64, Value>) {
    let id = i(cat, &["id"]);
    if id <= 0 {
        return;
    }
    let own_parent = id_of(cat.get("parent")).max(i(cat, &["parent_id"]));
    let parent = if own_parent > 0 { own_parent } else { parent };
    cats.push(StoreCategory {
        id,
        parent: if parent == id { 0 } else { parent },
        name: s(cat, &["name", "title"]),
        description: plain(&s(cat, &["description"])),
        order: i(cat, &["order", "sort_order"]),
        hidden: b(cat, &["disabled", "hidden"]),
    });
    for p in rows(cat.get("packages").unwrap_or(&Value::Null)) {
        let mut p = p.clone();
        if let Value::Object(o) = &mut p {
            if id_of(o.get("category")) <= 0 && i(&Value::Object(o.clone()), &["category_id"]) <= 0
            {
                o.insert("category_id".into(), Value::from(id));
            }
        }
        merge(pkgs, p);
    }
    for key in ["subcategories", "children", "categories"] {
        for c in rows(cat.get(key).unwrap_or(&Value::Null)) {
            walk(c, id, cats, pkgs);
        }
    }
}

/// Merges a package object into the map: later non-null fields win.
fn merge(pkgs: &mut BTreeMap<i64, Value>, p: Value) {
    let id = i(&p, &["id"]);
    if id <= 0 {
        return;
    }
    let slot = pkgs.entry(id).or_insert_with(|| Value::Object(Map::new()));
    if let (Value::Object(dst), Value::Object(src)) = (slot, p) {
        for (k, v) in src {
            if !v.is_null() {
                dst.insert(k, v);
            }
        }
    }
}

fn package(p: &Value, extra_cmds: &[&Value]) -> StorePackage {
    let id = i(p, &["id"]);
    let kind = s(p, &["type"]).to_ascii_lowercase();
    let unit = s(p, &["expiry_period", "expiry.period"]).to_ascii_lowercase();
    let len = i(p, &["expiry_length", "expiry.length"]);
    let subscription = kind == "subscription" || b(p, &["subscription", "recurring"]);
    let image = {
        let direct = s(p, &["image", "image_url"]);
        if !direct.is_empty() && direct != "false" {
            direct
        } else {
            let media = rows(p.get("media").unwrap_or(&Value::Null));
            media
                .iter()
                .find(|m| b(m, &["primary"]))
                .or(media.first())
                .map(|m| s(m, &["url"]))
                .unwrap_or_default()
        }
    };
    let mut commands = vec![];
    let own = rows(p.get("commands").unwrap_or(&Value::Null));
    for c in own.iter().copied().chain(extra_cmds.iter().copied()) {
        let command = match c {
            Value::String(x) => x.clone(),
            _ => s(c, &["command", "cmd"]),
        };
        if command.trim().is_empty() {
            continue;
        }
        commands.push(StoreCommand {
            trigger: s(c, &["trigger", "type", "on", "condition"]),
            command,
            require_online: b(
                c,
                &[
                    "require_online",
                    "requireOnline",
                    "online",
                    "requires_online",
                ],
            ),
            delay_secs: i(c, &["delay", "delay_secs", "delay_seconds"]),
        });
    }
    let fields = rows(p.get("variables").unwrap_or(&Value::Null))
        .into_iter()
        .chain(rows(p.get("options").unwrap_or(&Value::Null)))
        .filter_map(|f| {
            let key = s(f, &["identifier", "key", "name"]);
            let label = s(f, &["description", "label", "name", "identifier"]);
            if key.is_empty() && label.is_empty() {
                return None;
            }
            let options: Vec<String> = rows(f.get("options").unwrap_or(&Value::Null))
                .into_iter()
                .map(|o| match o {
                    Value::String(x) => x.clone(),
                    _ => s(o, &["name", "value", "label"]),
                })
                .filter(|o| !o.is_empty())
                .collect();
            let t = s(f, &["type"]).to_ascii_lowercase();
            let kind = if !options.is_empty() || t == "dropdown" || t == "select" {
                "select"
            } else if t == "numeric" || t == "number" {
                "number"
            } else if t == "checkbox" || t == "boolean" {
                "checkbox"
            } else {
                "text"
            };
            Some(StoreField {
                key: if key.is_empty() { label.clone() } else { key },
                label,
                kind: kind.into(),
                options,
                required: !b(f, &["optional"])
                    && (b(f, &["required"]) || get(f, &["required"]).is_none()),
            })
        })
        .collect();
    let mut meta = Map::new();
    for k in [
        "slug",
        "ident",
        "user_limit",
        "global_limit",
        "disable_quantity",
        "disable_gifting",
    ] {
        if let Some(v) = p.get(k).filter(|v| !v.is_null()) {
            meta.insert(k.into(), v.clone());
        }
    }
    if !subscription && !unit.is_empty() && len > 0 {
        // Expiring one-time package (e.g. a 30-day rank): keep the length,
        // the expiry command still runs from the imported commands.
        meta.insert(
            "expires_after".into(),
            Value::String(format!("{len} {unit}")),
        );
    }
    StorePackage {
        id,
        category: id_of(p.get("category")).max(i(p, &["category_id"])),
        name: s(p, &["name"]),
        description: s(p, &["description"]),
        price: {
            let base = d(p, &["base_price", "price", "total_price"]);
            if base.is_zero() {
                d(p, &["total_price"])
            } else {
                base
            }
        },
        currency: s(p, &["currency.iso_4217", "currency"]),
        image,
        one_time: !subscription,
        period: (subscription && len > 0 && !unit.is_empty()).then(|| (unit.clone(), len)),
        hidden: b(p, &["disabled", "hidden"]),
        order: i(p, &["order", "sort_order"]),
        commands,
        fields,
        meta,
    }
}

fn coupon(c: &Value) -> StoreCoupon {
    let disc_type = s(c, &["discount.type", "discount_type", "type"]).to_ascii_lowercase();
    let percent = disc_type.starts_with("percent");
    let effective = s(c, &["effective.type", "effective_on"]).to_ascii_lowercase();
    let unlimited = b(c, &["expire.redeem_unlimited", "redeem_unlimited"]);
    let never = b(c, &["expire.expire_never", "expire_never"]);
    StoreCoupon {
        id: i(c, &["id"]),
        code: s(c, &["code"]),
        percent,
        value: if percent {
            d(
                c,
                &["discount.percentage", "discount_percentage", "percentage"],
            )
        } else {
            d(c, &["discount.value", "discount_amount", "value", "amount"])
        },
        packages: if effective == "package" || effective.is_empty() {
            ids(get(c, &["effective.packages", "packages"]))
        } else {
            vec![]
        },
        categories: if effective == "category" || effective.is_empty() {
            ids(get(c, &["effective.categories", "categories"]))
        } else {
            vec![]
        },
        max_uses: if unlimited {
            0
        } else {
            i(c, &["expire.limit", "redeem_limit", "limit"])
        },
        uses: i(c, &["uses", "used", "times_used"]),
        starts: date(c, &["start_date", "starts_at"]),
        expires: if never {
            None
        } else {
            date(c, &["expire.date", "expire_date", "expires_at"])
        },
        note: s(c, &["note"]),
    }
}

fn gift_card(g: &Value) -> StoreGiftCard {
    StoreGiftCard {
        id: i(g, &["id"]),
        code: s(g, &["code"]),
        currency: s(g, &["balance.currency", "currency"]),
        starting: d(g, &["balance.starting", "starting_balance", "amount"]),
        remaining: d(g, &["balance.remaining", "remaining_balance", "balance"]),
        void: b(g, &["void", "voided"]),
        note: s(g, &["note"]),
        expires: date(g, &["expires_at", "expire_date"]),
    }
}

fn payment(p: &Value) -> StorePayment {
    let lines = rows(p.get("packages").unwrap_or(&Value::Null))
        .into_iter()
        .map(|l| PaymentLine {
            package: i(l, &["id", "package_id"]),
            name: s(l, &["name"]),
            quantity: i(l, &["quantity"]).max(1),
            price: d(l, &["price", "paid_price"]),
        })
        .collect();
    StorePayment {
        id: i(p, &["id"]),
        txn: s(p, &["txn_id", "transaction_id", "transaction"]),
        amount: d(p, &["amount", "price", "total"]),
        currency: s(p, &["currency.iso_4217", "currency"]),
        date: date(p, &["date", "created_at", "time"]),
        status: PayStatus::parse(&s(p, &["status"])),
        gateway: s(p, &["gateway.name", "gateway"]),
        email: s(p, &["email", "customer.email"]),
        player_name: s(p, &["player.name", "player.username", "username"]),
        player_uuid: s(p, &["player.uuid", "player.id", "uuid"]),
        lines,
    }
}

/// Converts the document; never fails (bad rows become warnings later).
pub fn from_value(v: &Value) -> StoreExport {
    let mut x = StoreExport {
        source: "tebex".into(),
        currency: store_currency(v),
        ..Default::default()
    };
    let mut pkgs: BTreeMap<i64, Value> = BTreeMap::new();
    let mut cats = vec![];
    for c in rows(v.get("categories").unwrap_or(&Value::Null)) {
        walk(c, 0, &mut cats, &mut pkgs);
    }
    if let Some(l) = v.get("listing") {
        for c in rows(l.get("categories").unwrap_or(l)) {
            walk(c, 0, &mut cats, &mut pkgs);
        }
    }
    let mut seen = std::collections::HashSet::new();
    cats.retain(|c| seen.insert(c.id));
    x.categories = cats;
    for p in rows(v.get("packages").unwrap_or(&Value::Null)) {
        merge(&mut pkgs, p.clone());
    }
    let cmds = rows(v.get("commands").unwrap_or(&Value::Null));
    for p in pkgs.values() {
        let id = i(p, &["id"]);
        let extra: Vec<&Value> = cmds
            .iter()
            .copied()
            .filter(|c| id_of(get(c, &["package_id", "package"])) == id)
            .collect();
        x.packages.push(package(p, &extra));
    }
    if x.currency.is_empty() {
        x.currency = x
            .packages
            .iter()
            .map(|p| p.currency.clone())
            .find(|c| c.len() == 3)
            .unwrap_or_default();
    }
    x.coupons = rows(v.get("coupons").unwrap_or(&Value::Null))
        .into_iter()
        .map(coupon)
        .filter(|c| c.id > 0)
        .collect();
    x.gift_cards = rows(get(v, &["gift_cards", "gift-cards", "giftcards"]).unwrap_or(&Value::Null))
        .into_iter()
        .map(gift_card)
        .filter(|g| g.id > 0)
        .collect();
    x.payments = rows(v.get("payments").unwrap_or(&Value::Null))
        .into_iter()
        .map(payment)
        .collect();
    if let Some(Value::Array(w)) = v.get("_warnings") {
        x.warnings
            .extend(w.iter().filter_map(|s| s.as_str().map(String::from)));
    }
    x
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::convert;

    pub const FIXTURE: &str = include_str!("../tests/fixtures/tebex.json");

    #[test]
    fn reads_headless_and_plugin_shapes() {
        let x = parse(FIXTURE).unwrap();
        assert_eq!(x.currency, "EUR");
        assert_eq!(x.categories.len(), 3);
        let sub = x.categories.iter().find(|c| c.id == 12).unwrap();
        assert_eq!(sub.parent, 11);
        assert_eq!(sub.description, "Monthly ranks.");
        assert_eq!(x.packages.len(), 4);
        let vip = x.packages.iter().find(|p| p.id == 101).unwrap();
        assert_eq!(vip.price.to_string(), "9.99");
        assert!(vip.one_time);
        assert_eq!(vip.category, 10);
        assert!(vip.image.ends_with("vip.png"));
        assert_eq!(vip.commands.len(), 3, "own + top-level commands");
        assert_eq!(vip.fields.len(), 1);
        assert_eq!(vip.fields[0].options, vec!["Red", "Blue"]);
        let mvp = x.packages.iter().find(|p| p.id == 102).unwrap();
        assert!(!mvp.one_time);
        assert_eq!(mvp.period, Some(("month".into(), 1)));
        assert_eq!(x.coupons.len(), 2);
        assert!(x.coupons[0].percent);
        assert_eq!(x.coupons[0].max_uses, 100);
        assert!(x.coupons[1].expires.is_none());
        assert_eq!(x.gift_cards.len(), 1);
        assert_eq!(x.payments.len(), 3);
        assert_eq!(x.payments[1].status, PayStatus::Refunded);
        let f = x.found();
        assert_eq!((f.payments, f.customers), (3, 2));
    }

    #[test]
    fn converts_to_the_import_model() {
        let (w, warn) = convert(&parse(FIXTURE).unwrap());
        assert_eq!(w.product_groups.len(), 3);
        assert!(w.product_groups.iter().any(|g| g.name == "Ranks / Monthly"));
        assert_eq!(w.products.len(), 4);
        assert_eq!(w.store.one_time.len(), 3);
        let mvp = w.pricing.iter().find(|p| p.relid == 102).unwrap();
        assert_eq!(mvp.monthly.to_string(), "4.99");
        assert_eq!(w.store.game_commands.len(), 4);
        assert!(w
            .store
            .game_commands
            .iter()
            .any(|c| c.trigger == "expiry" && c.command == "lp user {username} parent remove mvp"));
        assert_eq!(w.custom_fields.len(), 1);
        assert_eq!(w.custom_fields[0].fieldtype, "dropdown");
        assert_eq!(w.promotions.len(), 2);
        assert_eq!(w.promotions[0].type_, "Percentage");
        assert_eq!(w.promotions[0].appliesto, "101,102");
        assert_eq!(w.clients.len(), 2);
        assert_eq!(w.invoices.len(), 3);
        assert_eq!(
            w.invoices.iter().find(|i| i.id == 5002).unwrap().status,
            "Refunded"
        );
        assert_eq!(w.transactions.len(), 3, "paid + refund pair, pending none");
        assert_eq!(w.store.gift_cards.len(), 1);
        assert!(w
            .store
            .game_accounts
            .iter()
            .any(|a| a.field == "uuid" && a.value == "069a79f4-44e9-4726-a5be-fca90e38aaf5"));
        assert!(w.currencies.iter().any(|c| c.code == "EUR" && c.default));
        assert!(warn.is_empty(), "{warn:?}");
    }
}
