//! Sizes (Half / Full), add-ons (extra cheese) and combos (burger + fries + coke) for menu items.
//!
//! A line with options keeps the same item, a longer name ("Paneer Tikka (Full) + Extra cheese"), the
//! price worked out here from the database, and `opts` = the chosen option ids ("3,7"). Prices never
//! come from a screen, phone or guest page.

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

use crate::db::{self, e, now_iso, Item, Res};

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ItemOption {
    #[serde(default)]
    pub id: i64,
    #[serde(default)]
    pub item_id: i64,
    /// `size` (one must be chosen, its price replaces the item price) or `addon` (any number, price added)
    pub kind: String,
    pub name: String,
    /// paise before GST
    pub price: i64,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ComboPart {
    #[serde(default)]
    pub combo_id: i64,
    pub item_id: i64,
    pub qty: i64,
    #[serde(default)]
    pub name: String,
}

#[derive(Serialize, Debug, Default)]
pub struct Extras {
    pub options: Vec<ItemOption>,
    pub parts: Vec<ComboPart>,
}

/// All live options and combo parts (the screens join them to the menu).
pub fn extras(conn: &Connection) -> Res<Extras> {
    let mut st = conn
        .prepare("SELECT id, item_id, kind, name, price FROM item_options WHERE deleted_at IS NULL ORDER BY item_id, kind DESC, sort, id")
        .map_err(e)?;
    let options = st
        .query_map([], |r| Ok(ItemOption { id: r.get(0)?, item_id: r.get(1)?, kind: r.get(2)?, name: r.get(3)?, price: r.get(4)? }))
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    let mut st = conn
        .prepare("SELECT c.combo_id, c.item_id, c.qty, i.name FROM combo_parts c JOIN items i ON i.id=c.item_id WHERE i.deleted_at IS NULL ORDER BY c.combo_id, i.name")
        .map_err(e)?;
    let parts = st
        .query_map([], |r| Ok(ComboPart { combo_id: r.get(0)?, item_id: r.get(1)?, qty: r.get(2)?, name: r.get(3)? }))
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    Ok(Extras { options, parts })
}

/// Replace the sizes, add-ons and combo parts of one item. `gst_incl`: the typed prices include GST.
pub fn save(conn: &mut Connection, item_id: i64, options: Vec<ItemOption>, parts: Vec<ComboPart>, gst_incl: bool) -> Res<Extras> {
    let item = db::get_item(conn, item_id)?;
    let sizes = options.iter().filter(|o| o.kind == "size").count();
    if sizes == 1 {
        return Err("Add at least two sizes (for example Half and Full), or none".into());
    }
    if options.len() > 40 || parts.len() > 20 {
        return Err("Too many options for one item".into());
    }
    let mut seen = std::collections::HashSet::new();
    for o in &options {
        let n = o.name.trim();
        if n.is_empty() || n.chars().count() > 40 {
            return Err("Each size or add-on needs a name (max 40 characters)".into());
        }
        if o.kind != "size" && o.kind != "addon" {
            return Err("Unknown option type".into());
        }
        if o.price < 0 || o.price > 100_000_000 {
            return Err(format!("Price of {n} is out of range"));
        }
        if o.kind == "size" && o.price == 0 {
            return Err(format!("Enter a price for the size {n}"));
        }
        if !seen.insert((o.kind.clone(), n.to_lowercase())) {
            return Err(format!("{n} is listed twice"));
        }
    }
    for p in &parts {
        if p.item_id == item_id {
            return Err("A combo cannot contain itself".into());
        }
        if p.qty <= 0 || p.qty > 20 {
            return Err("Combo quantity must be between 1 and 20".into());
        }
        let part = db::get_item(conn, p.item_id)?;
        let nested: i64 = conn.query_row("SELECT COUNT(*) FROM combo_parts WHERE combo_id=?1", params![part.id], |r| r.get(0)).map_err(e)?;
        if nested > 0 {
            return Err(format!("{} is itself a combo", part.name));
        }
    }
    let now = now_iso();
    let tx = conn.transaction().map_err(e)?;
    let keep: Vec<i64> = options.iter().filter(|o| o.id > 0).map(|o| o.id).collect();
    // removed options are kept (deleted) so old bills still explain themselves
    let mut st = tx.prepare("SELECT id FROM item_options WHERE item_id=?1 AND deleted_at IS NULL").map_err(e)?;
    let live: Vec<i64> = st.query_map(params![item_id], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    drop(st);
    for id in live.iter().filter(|id| !keep.contains(id)) {
        tx.execute("UPDATE item_options SET deleted_at=?1 WHERE id=?2", params![now, id]).map_err(e)?;
    }
    for (n, o) in options.iter().enumerate() {
        let price = if gst_incl { db::ex_gst(o.price, item.gst) } else { o.price };
        let name = o.name.trim();
        let updated = if o.id > 0 && live.contains(&o.id) {
            tx.execute("UPDATE item_options SET kind=?1, name=?2, price=?3, sort=?4 WHERE id=?5", params![o.kind, name, price, n as i64, o.id]).map_err(e)?
        } else {
            0
        };
        if updated == 0 {
            tx.execute("INSERT INTO item_options(item_id, kind, name, price, sort) VALUES (?1,?2,?3,?4,?5)", params![item_id, o.kind, name, price, n as i64]).map_err(e)?;
        }
    }
    tx.execute("DELETE FROM combo_parts WHERE combo_id=?1", params![item_id]).map_err(e)?;
    for p in &parts {
        tx.execute(
            "INSERT INTO combo_parts(combo_id, item_id, qty) VALUES (?1,?2,?3) ON CONFLICT(combo_id, item_id) DO UPDATE SET qty = qty + excluded.qty",
            params![item_id, p.item_id, p.qty],
        )
        .map_err(e)?;
    }
    tx.execute("UPDATE items SET updated_at=?1 WHERE id=?2", params![now, item_id]).map_err(e)?;
    db::audit(&tx, "item_options_saved", &format!("{} · {} options · {} combo parts", item.name, options.len(), parts.len()))?;
    tx.commit().map_err(e)?;
    extras(conn)
}

/// Name, price (paise before GST) and `opts` key of an item with the chosen options.
/// An item with sizes needs exactly one size; add-ons are optional.
pub fn priced(conn: &Connection, item: &Item, opts: &[i64]) -> Res<(String, i64, String)> {
    let mut ids: Vec<i64> = opts.to_vec();
    ids.sort_unstable();
    ids.dedup();
    let mut st = conn
        .prepare("SELECT id, kind, name, price FROM item_options WHERE item_id=?1 AND deleted_at IS NULL ORDER BY kind DESC, sort, id")
        .map_err(e)?;
    let all: Vec<(i64, String, String, i64)> = st
        .query_map(params![item.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .map_err(e)?
        .collect::<Result<_, _>>()
        .map_err(e)?;
    if let Some(bad) = ids.iter().find(|id| !all.iter().any(|o| o.0 == **id)) {
        return Err(format!("An option of {} was changed (#{bad}). Pick it again.", item.name));
    }
    let has_sizes = all.iter().any(|o| o.1 == "size");
    let sizes: Vec<_> = all.iter().filter(|o| o.1 == "size" && ids.contains(&o.0)).collect();
    if sizes.len() > 1 {
        return Err(format!("Choose one size for {}", item.name));
    }
    if has_sizes && sizes.is_empty() {
        return Err(format!("Choose a size for {}", item.name));
    }
    let addons: Vec<_> = all.iter().filter(|o| o.1 == "addon" && ids.contains(&o.0)).collect();
    let mut name = item.name.clone();
    let mut price = item.price;
    if let Some(s) = sizes.first() {
        name = format!("{name} ({})", s.2);
        price = s.3;
    }
    if !addons.is_empty() {
        name = format!("{name} + {}", addons.iter().map(|a| a.2.as_str()).collect::<Vec<_>>().join(", "));
        price += addons.iter().map(|a| a.3).sum::<i64>();
    }
    let key = ids.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",");
    Ok((name, price, key))
}

/// "2 Burger, Fries, Coke" for the kitchen, or empty when the item is not a combo.
pub fn combo_note(conn: &Connection, item_id: i64) -> String {
    let Ok(mut st) = conn.prepare("SELECT c.qty, i.name FROM combo_parts c JOIN items i ON i.id=c.item_id WHERE c.combo_id=?1 ORDER BY i.name") else {
        return String::new();
    };
    let rows: Vec<(i64, String)> = st.query_map(params![item_id], |r| Ok((r.get(0)?, r.get(1)?))).map(|m| m.flatten().collect()).unwrap_or_default();
    rows.into_iter().map(|(q, n)| if q > 1 { format!("{q} {n}") } else { n }).collect::<Vec<_>>().join(", ")
}

/// Sizes / add-ons of one item for the phone, guest and cloud menus: price with GST (what the guest pays)
/// and before GST (`base`), plus what a combo includes.
pub fn menu_json(x: &Extras, item: &Item) -> serde_json::Value {
    let opts: Vec<serde_json::Value> = x
        .options
        .iter()
        .filter(|o| o.item_id == item.id)
        .map(|o| serde_json::json!({ "id": o.id, "kind": o.kind, "name": o.name, "base": o.price, "price": db::with_gst(o.price, item.gst) }))
        .collect();
    let combo = x.parts.iter().filter(|p| p.combo_id == item.id).map(|p| if p.qty > 1 { format!("{} {}", p.qty, p.name) } else { p.name.clone() }).collect::<Vec<_>>().join(", ");
    serde_json::json!({ "opts": opts, "combo": combo })
}

/// Parse "3,7" (or a list) into option ids.
pub fn parse_key(key: &str) -> Vec<i64> {
    key.split(',').filter_map(|s| s.trim().parse().ok()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (Connection, i64, i64, i64) {
        let mut c = Connection::open_in_memory().unwrap();
        db::migrate_for_tests(&c);
        crate::horeca::seed(&mut c, false).unwrap();
        let ids: Vec<i64> = c.prepare("SELECT id FROM items WHERE kind='menu' ORDER BY id LIMIT 3").unwrap().query_map([], |r| r.get(0)).unwrap().flatten().collect();
        (c, ids[0], ids[1], ids[2])
    }

    #[test]
    fn sizes_addons_and_combo() {
        let (mut c, a, b, d) = setup();
        let o = |kind: &str, name: &str, price: i64| ItemOption { id: 0, item_id: 0, kind: kind.into(), name: name.into(), price };
        assert!(save(&mut c, a, vec![o("size", "Half", 10000)], vec![], false).is_err(), "one size is not a choice");
        let x = save(&mut c, a, vec![o("size", "Half", 10000), o("size", "Full", 18000), o("addon", "Extra cheese", 3000), o("addon", "Mint dip", 1000)], vec![], false).unwrap();
        let ids: Vec<i64> = x.options.iter().map(|o| o.id).collect();
        let item = db::get_item(&c, a).unwrap();
        assert!(priced(&c, &item, &[]).unwrap_err().contains("Choose a size"));
        assert!(priced(&c, &item, &[ids[0], ids[1]]).is_err());
        let (name, price, key) = priced(&c, &item, &[ids[3], ids[1], ids[2]]).unwrap();
        assert_eq!(price, 18000 + 3000 + 1000);
        assert!(name.ends_with("(Full) + Extra cheese, Mint dip"), "{name}");
        assert_eq!(parse_key(&key).len(), 3);
        // an option of another item is refused
        let other = db::get_item(&c, b).unwrap();
        assert!(priced(&c, &other, &[ids[0]]).is_err());
        // GST-included prices are stored before GST; removed options stay for old bills
        let x2 = save(&mut c, a, vec![ItemOption { id: ids[0], ..o("size", "Half", 10500) }, o("size", "Full", 21000)], vec![], true).unwrap();
        assert_eq!(x2.options.len(), 2);
        assert_eq!(x2.options[0].id, ids[0], "kept options keep their id");
        let gone: i64 = c.query_row("SELECT COUNT(*) FROM item_options WHERE item_id=?1 AND deleted_at IS NOT NULL", params![a], |r| r.get(0)).unwrap();
        assert_eq!(gone, 3);
        assert!(priced(&c, &item, &[ids[3]]).is_err(), "removed add-on cannot be ordered");
        // combo
        assert!(save(&mut c, d, vec![], vec![ComboPart { combo_id: 0, item_id: d, qty: 1, name: String::new() }], false).is_err());
        save(&mut c, d, vec![], vec![ComboPart { combo_id: 0, item_id: a, qty: 1, name: String::new() }, ComboPart { combo_id: 0, item_id: b, qty: 2, name: String::new() }], false).unwrap();
        assert!(combo_note(&c, d).contains(&format!("2 {}", other.name)));
        assert!(save(&mut c, b, vec![], vec![ComboPart { combo_id: 0, item_id: d, qty: 1, name: String::new() }], false).is_err(), "no combo inside a combo");
    }

    /// Table order → KOT → bill → edit, with sizes, add-ons and a combo.
    #[test]
    fn order_kot_bill_edit() {
        let (mut c, a, b, d) = setup();
        let o = |kind: &str, name: &str, price: i64| ItemOption { id: 0, item_id: 0, kind: kind.into(), name: name.into(), price };
        let x = save(&mut c, a, vec![o("size", "Half", 10000), o("size", "Full", 18000), o("addon", "Cheese", 3000)], vec![], false).unwrap();
        let (half, full, cheese) = (x.options[0].id, x.options[1].id, x.options[2].id);
        save(&mut c, d, vec![], vec![ComboPart { combo_id: 0, item_id: b, qty: 1, name: String::new() }], false).unwrap();
        let t: i64 = c.query_row("SELECT id FROM hrc_tables LIMIT 1", [], |r| r.get(0)).unwrap();
        let ord = crate::horeca::open_table(&mut c, t, 2).unwrap();
        assert!(crate::horeca::add_item(&mut c, ord, a, 1, "", &[]).is_err(), "size required");
        crate::horeca::add_item(&mut c, ord, a, 1, "", &[half]).unwrap();
        crate::horeca::add_item(&mut c, ord, a, 1, "", &[half]).unwrap();
        crate::horeca::add_item(&mut c, ord, a, 1, "", &[cheese, full]).unwrap();
        let v = crate::horeca::add_item(&mut c, ord, d, 1, "", &[]).unwrap();
        assert_eq!(v.lines.len(), 3, "same size merges, other size is a new line");
        assert_eq!(v.lines[0].qty, 2);
        assert_eq!(v.lines[0].price, 10000);
        assert_eq!(v.lines[1].price, 21000);
        let k = crate::horeca::send_kot(&mut c, ord).unwrap().unwrap();
        let bname = db::get_item(&c, b).unwrap().name;
        assert_eq!(k.lines[2].2, bname, "combo parts on the KOT");
        let bill = crate::horeca::bill_order(&mut c, crate::horeca::BillOrderInput { redeem: 0, order_id: ord, mode: "Cash".into(), discount: 0, split: vec![], customer: String::new(), phone: String::new(), whatsapp: None }).unwrap();
        let (n, key): (i64, String) = c.query_row("SELECT COUNT(*), MAX(opts) FROM bill_lines l JOIN bills b ON b.id=l.bill_id WHERE b.no=?1", params![bill.no], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!(n, 3);
        assert!(!key.is_empty());
        // the owner raises the Full price; editing the bill keeps what was charged
        save(&mut c, a, vec![ItemOption { id: half, ..o("size", "Half", 10000) }, ItemOption { id: full, ..o("size", "Full", 25000) }, ItemOption { id: cheese, ..o("addon", "Cheese", 3000) }], vec![], false).unwrap();
        let mut fc = vec![full, cheese];
        fc.sort();
        let e2 = db::edit_bill(&mut c, db::EditBill { no: bill.no.clone(), customer: "".into(), phone: None, mode: "Cash".into(), discount: 0, split: vec![], reason: "qty".into(),
            lines: vec![db::NewLine { item_id: a, qty: 2, opts: fc }, db::NewLine { item_id: a, qty: 1, opts: vec![full] }] }).unwrap();
        let prices: Vec<i64> = c.prepare("SELECT l.price FROM bill_lines l JOIN bills b ON b.id=l.bill_id WHERE b.no=?1 ORDER BY l.id").unwrap().query_map(params![e2.no], |r| r.get(0)).unwrap().flatten().collect();
        assert_eq!(prices, vec![21000, 25000], "old line keeps its price, a new size line uses today's price");
    }
}
