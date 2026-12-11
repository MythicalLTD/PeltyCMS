//! CraftingStore -> [`StoreExport`].
//!
//! Reads one JSON document whose keys hold CraftingStore v7 API responses
//! (`{"success": true, "data": [...]}`, pages already merged), as saved by
//! [`crate::store_fetch::fetch_craftingstore`], or a hand-made export with
//! the same keys: `information`, `categories`, `packages`, `coupons`,
//! `gift_cards` (or `gift-cards`), `payments`. Payments listed once per
//! package line are grouped back into one order by transaction id.
use crate::store::*;
use rust_decimal::Decimal;
use serde_json::{Map, Value};
use std::collections::BTreeMap;

pub fn parse(json: &str) -> Result<StoreExport, String> {
    let v: Value = serde_json::from_str(json).map_err(|e| format!("not valid JSON: {e}"))?;
    if !v.is_object() {
        return Err("expected a JSON object with categories/packages/coupons/... keys".into());
    }
    Ok(from_value(&v))
}

fn enabled(v: &Value) -> bool {
    match get(v, &["enabled", "active"]) {
        Some(_) => b(v, &["enabled", "active"]),
        None => !b(v, &["disabled", "hidden"]),
    }
}

fn category(c: &Value) -> StoreCategory {
    StoreCategory {
        id: i(c, &["id"]),
        parent: id_of(get(c, &["parentId", "parent_id", "parent"])).max(0),
        name: s(c, &["name", "title"]),
        description: plain(&s(c, &["description"])),
        order: i(c, &["order", "displayOrder", "priority", "position"]),
        hidden: !enabled(c),
    }
}

fn package(p: &Value) -> StorePackage {
    let kind = s(p, &["type", "packageType"]).to_ascii_lowercase();
    let subscription = kind.contains("subscription") || b(p, &["subscription", "isSubscription"]);
    let days = i(
        p,
        &[
            "duration",
            "interval",
            "subscriptionInterval",
            "durationDays",
        ],
    );
    let mut commands = vec![];
    for c in rows(p.get("commands").unwrap_or(&Value::Null)) {
        let command = match c {
            Value::String(x) => x.clone(),
            _ => s(c, &["command"]),
        };
        if command.trim().is_empty() {
            continue;
        }
        commands.push(StoreCommand {
            trigger: s(c, &["executeOn", "trigger", "type", "on"]),
            command,
            require_online: b(c, &["requireOnline", "require_online", "online"]),
            delay_secs: i(c, &["delay", "delaySeconds"]),
        });
    }
    let fields = rows(get(p, &["inputs", "variables", "fields"]).unwrap_or(&Value::Null))
        .into_iter()
        .filter_map(|f| {
            let key = s(f, &["key", "name", "identifier"]);
            let label = s(f, &["label", "description", "name"]);
            if key.is_empty() && label.is_empty() {
                return None;
            }
            let options: Vec<String> = rows(f.get("options").unwrap_or(&Value::Null))
                .into_iter()
                .map(|o| match o {
                    Value::String(x) => x.clone(),
                    _ => s(o, &["label", "name", "value"]),
                })
                .filter(|o| !o.is_empty())
                .collect();
            let t = s(f, &["type"]).to_ascii_lowercase();
            let kind = if !options.is_empty() || t == "select" || t == "dropdown" {
                "select"
            } else if t == "number" || t == "numeric" {
                "number"
            } else if t == "checkbox" || t == "boolean" {
                "checkbox"
            } else if t == "textarea" {
                "textarea"
            } else {
                "text"
            };
            Some(StoreField {
                key: if key.is_empty() { label.clone() } else { key },
                label,
                kind: kind.into(),
                options,
                required: b(f, &["required"]),
            })
        })
        .collect();
    let mut meta = Map::new();
    for k in ["slug", "maxPerUser", "globalLimit", "stock"] {
        if let Some(v) = p.get(k).filter(|v| !v.is_null()) {
            meta.insert(k.into(), v.clone());
        }
    }
    if !subscription && days > 0 {
        meta.insert("expires_after".into(), Value::String(format!("{days} day")));
    }
    StorePackage {
        id: i(p, &["id"]),
        category: id_of(get(p, &["categoryId", "category_id", "category"])),
        name: s(p, &["name", "title"]),
        description: s(p, &["description"]),
        price: d(p, &["price", "amount"]),
        currency: s(p, &["currency"]),
        image: s(p, &["image", "imageUrl", "image_url", "icon"]),
        one_time: !subscription,
        period: if subscription {
            period_from_days(days)
        } else {
            None
        },
        hidden: !enabled(p),
        order: i(p, &["order", "displayOrder", "priority", "position"]),
        commands,
        fields,
        meta,
    }
}

fn coupon(c: &Value) -> StoreCoupon {
    let t = s(c, &["type", "discountType", "discount_type"]).to_ascii_lowercase();
    StoreCoupon {
        id: i(c, &["id"]),
        code: s(c, &["code"]),
        percent: t.starts_with("percent"),
        value: d(c, &["amount", "discount", "value", "percentage"]),
        packages: ids(get(c, &["packages", "packageIds", "package_ids"])),
        categories: ids(get(c, &["categories", "categoryIds", "category_ids"])),
        max_uses: i(c, &["maxUses", "max_uses", "limit", "usageLimit"]),
        uses: i(c, &["uses", "used", "timesUsed", "usageCount"]),
        starts: date(c, &["startsAt", "startDate", "starts_at", "start_date"]),
        expires: date(
            c,
            &[
                "expiresAt",
                "expireDate",
                "expiryDate",
                "expires_at",
                "expire_date",
            ],
        ),
        note: s(c, &["note", "description"]),
    }
}

fn gift_card(g: &Value) -> StoreGiftCard {
    let starting = d(
        g,
        &[
            "startAmount",
            "initialAmount",
            "starting",
            "amount",
            "value",
        ],
    );
    let remaining = match get(
        g,
        &["balance", "amountLeft", "remaining", "remainingAmount"],
    ) {
        Some(_) => d(
            g,
            &["balance", "amountLeft", "remaining", "remainingAmount"],
        ),
        None => starting,
    };
    StoreGiftCard {
        id: i(g, &["id"]),
        code: s(g, &["code"]),
        currency: s(g, &["currency"]),
        starting,
        remaining,
        void: !enabled(g) || b(g, &["void", "voided"]),
        note: s(g, &["note", "description"]),
        expires: date(g, &["expiresAt", "expireDate", "expires_at"]),
    }
}

/// One row per package line; rows sharing a transaction id are one order.
fn payments(list: Vec<&Value>) -> Vec<StorePayment> {
    let mut by: BTreeMap<String, StorePayment> = BTreeMap::new();
    let mut order: Vec<String> = vec![];
    for p in list {
        let id = i(p, &["id", "paymentId"]);
        let txn = s(p, &["transactionId", "transaction_id", "txn"]);
        let key = if txn.is_empty() {
            format!("id:{id}")
        } else {
            format!("txn:{txn}")
        };
        let price = d(p, &["price", "amount", "total"]);
        let line = PaymentLine {
            package: i(p, &["packageId", "package_id"]),
            name: s(p, &["packageName", "package_name", "package.name"]),
            quantity: i(p, &["quantity"]).max(1),
            price,
        };
        let new = || StorePayment {
            id,
            txn: txn.clone(),
            amount: Decimal::ZERO,
            currency: s(p, &["currency"]),
            date: date(p, &["timestamp", "createdAt", "created_at", "date"]),
            status: PayStatus::parse(&s(p, &["status"])),
            gateway: s(p, &["gateway", "gatewayName"]),
            email: s(p, &["email"]),
            player_name: s(p, &["inGameName", "playerName", "username", "ign"]),
            player_uuid: s(p, &["uuid", "playerUuid"]),
            lines: vec![],
        };
        if !by.contains_key(&key) {
            order.push(key.clone());
        }
        let e = by.entry(key).or_insert_with(new);
        if id > 0 && (e.id <= 0 || id < e.id) {
            e.id = id; // lowest row id names the order: stable across pulls
        }
        e.amount += price;
        if line.package > 0 || !line.name.is_empty() {
            e.lines.push(line);
        }
    }
    order.into_iter().filter_map(|k| by.remove(&k)).collect()
}

pub fn from_value(v: &Value) -> StoreExport {
    let info = v.get("information").unwrap_or(&Value::Null);
    let mut x = StoreExport {
        source: "craftingstore".into(),
        currency: s(
            info,
            &[
                "data.store.currency",
                "data.currency",
                "store.currency",
                "currency",
            ],
        )
        .to_ascii_uppercase(),
        ..Default::default()
    };
    x.categories = rows(v.get("categories").unwrap_or(&Value::Null))
        .into_iter()
        .map(category)
        .filter(|c| c.id > 0)
        .collect();
    let mut seen = std::collections::HashSet::new();
    x.packages = rows(v.get("packages").unwrap_or(&Value::Null))
        .into_iter()
        .map(package)
        .filter(|p| p.id > 0 && seen.insert(p.id))
        .collect();
    x.coupons = rows(v.get("coupons").unwrap_or(&Value::Null))
        .into_iter()
        .map(coupon)
        .filter(|c| c.id > 0)
        .collect();
    x.gift_cards = rows(
        get(v, &["gift_cards", "gift-cards", "giftcards", "giftCards"]).unwrap_or(&Value::Null),
    )
    .into_iter()
    .map(gift_card)
    .filter(|g| g.id > 0)
    .collect();
    x.payments = payments(rows(v.get("payments").unwrap_or(&Value::Null)));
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

    const FIXTURE: &str = include_str!("../tests/fixtures/craftingstore.json");

    #[test]
    fn reads_v7_responses() {
        let x = parse(FIXTURE).unwrap();
        assert_eq!(x.currency, "USD");
        assert_eq!(x.categories.len(), 3);
        assert_eq!(x.categories[2].parent, 1);
        assert!(x.categories[1].hidden);
        assert_eq!(x.packages.len(), 3);
        let rank = &x.packages[0];
        assert_eq!(rank.price.to_string(), "15.00");
        assert_eq!(rank.commands.len(), 2);
        assert!(rank.commands[0].require_online);
        let sub = &x.packages[2];
        assert!(!sub.one_time);
        assert_eq!(sub.period, Some(("month".into(), 1)));
        assert_eq!(x.coupons.len(), 1);
        assert_eq!(x.gift_cards.len(), 2);
        assert!(x.gift_cards[1].void);
        // 3 rows, two share a transaction id.
        assert_eq!(x.payments.len(), 2);
        let first = &x.payments[0];
        assert_eq!(first.id, 900);
        assert_eq!(first.amount.to_string(), "20.00");
        assert_eq!(first.lines.len(), 2);
    }

    #[test]
    fn converts_to_the_import_model() {
        let (w, warn) = convert(&parse(FIXTURE).unwrap());
        assert_eq!(w.product_groups.len(), 3);
        assert!(w.product_groups.iter().any(|g| g.name == "Ranks / Legacy"));
        assert_eq!(w.products.len(), 3);
        assert_eq!(w.store.game_commands.len(), 3);
        assert!(w
            .store
            .game_commands
            .iter()
            .any(|c| c.command == "lp user {username} parent add knight" && c.require_online));
        assert_eq!(w.promotions.len(), 1);
        assert_eq!(w.promotions[0].type_, "Fixed Amount");
        assert_eq!(w.promotions[0].maxuses, 50);
        assert_eq!(w.invoices.len(), 2);
        assert_eq!(
            w.invoice_items
                .iter()
                .filter(|i| i.invoiceid == 900)
                .count(),
            2
        );
        assert_eq!(w.clients.len(), 2);
        assert_eq!(w.transactions.len(), 2);
        assert_eq!(w.store.gift_cards.len(), 2);
        assert!(warn.is_empty(), "{warn:?}");
    }
}
