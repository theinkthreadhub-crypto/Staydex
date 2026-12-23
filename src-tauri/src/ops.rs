//! Inventory (materials, recipes, suppliers, purchase), online orders, tokens, business type, outlets, updates.

use crate::biz::{self, CashInput};
use crate::db::{self, e, now_iso, today, Res};
use crate::licence;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

pub const UNITS: &[&str] = &["kg", "g", "l", "ml", "pcs", "packet", "dozen"];

fn day_ok(d: &str) -> bool {
    d.len() == 10 && d.as_bytes()[4] == b'-' && d.as_bytes()[7] == b'-'
}

// ---------------------------------------------------------------- materials (raw stock)

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Material {
    #[serde(default)]
    pub id: i64,
    pub name: String,
    pub unit: String,
    #[serde(default)]
    pub stock: f64,
    #[serde(default)]
    pub min_stock: f64,
    /// last purchase rate, paise per unit
    #[serde(default)]
    pub cost: i64,
}

pub fn list_materials(conn: &Connection) -> Res<Vec<Material>> {
    let mut st = conn.prepare("SELECT id, name, unit, stock, min_stock, cost FROM materials WHERE deleted_at IS NULL ORDER BY name").map_err(e)?;
    let rows = st
        .query_map([], |r| Ok(Material { id: r.get(0)?, name: r.get(1)?, unit: r.get(2)?, stock: r.get(3)?, min_stock: r.get(4)?, cost: r.get(5)? }))
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    Ok(rows)
}

pub fn save_material(conn: &Connection, m: Material) -> Res<Material> {
    licence::need(conn, "inventory")?;
    let name = m.name.trim();
    if name.is_empty() || name.len() > 60 {
        return Err("Enter the material name".into());
    }
    if !UNITS.contains(&m.unit.as_str()) {
        return Err("Choose a unit".into());
    }
    let now = now_iso();
    let id = if m.id > 0 {
        conn.execute("UPDATE materials SET name=?1, unit=?2, min_stock=?3, updated_at=?4 WHERE id=?5", params![name, m.unit, m.min_stock.max(0.0), now, m.id]).map_err(e)?;
        m.id
    } else {
        let dup: Option<i64> = conn.query_row("SELECT id FROM materials WHERE lower(name)=lower(?1) AND deleted_at IS NULL", params![name], |r| r.get(0)).optional().map_err(e)?;
        if dup.is_some() {
            return Err(format!("{name} already exists"));
        }
        conn.execute("INSERT INTO materials(name, unit, stock, min_stock, cost, updated_at) VALUES (?1,?2,?3,?4,0,?5)", params![name, m.unit, m.stock.max(0.0), m.min_stock.max(0.0), now]).map_err(e)?;
        let id = conn.last_insert_rowid();
        if m.stock > 0.0 {
            move_log(conn, Some(id), None, m.stock, "opening", "", "Opening stock")?;
        }
        id
    };
    list_materials(conn)?.into_iter().find(|x| x.id == id).ok_or_else(|| "Material not found".into())
}

pub fn delete_material(conn: &Connection, id: i64) -> Res<()> {
    let used: i64 = conn.query_row("SELECT COUNT(*) FROM recipes WHERE material_id=?1", params![id], |r| r.get(0)).map_err(e)?;
    if used > 0 {
        return Err("This material is used in a recipe. Remove it from the recipe first.".into());
    }
    conn.execute("UPDATE materials SET deleted_at=?1 WHERE id=?2", params![now_iso(), id]).map_err(e)?;
    Ok(())
}

pub(crate) fn move_log(conn: &Connection, material: Option<i64>, item: Option<i64>, qty: f64, kind: &str, reference: &str, note: &str) -> Res<()> {
    conn.execute(
        "INSERT INTO stock_moves(material_id, item_id, qty, kind, ref, note, user, at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
        params![material, item, qty, kind, reference, note, db::current_user(), now_iso()],
    )
    .map_err(e)?;
    Ok(())
}

/// Wastage, damage or a stock count correction. `qty` is the change (negative = less stock).
pub fn adjust_stock(conn: &mut Connection, material_id: i64, qty: f64, kind: &str, note: &str) -> Res<()> {
    licence::need(conn, "inventory")?;
    if !["wastage", "adjust"].contains(&kind) || qty == 0.0 {
        return Err("Enter the quantity".into());
    }
    let tx = conn.transaction().map_err(e)?;
    let q = if kind == "wastage" { -qty.abs() } else { qty };
    tx.execute("UPDATE materials SET stock = stock + ?1, updated_at=?2 WHERE id=?3", params![q, now_iso(), material_id]).map_err(e)?;
    move_log(&tx, Some(material_id), None, q, kind, "", note.trim())?;
    tx.commit().map_err(e)
}

#[derive(Serialize)]
pub struct Move {
    pub at: String,
    pub name: String,
    pub unit: String,
    pub qty: f64,
    pub kind: String,
    pub reference: String,
    pub note: String,
    pub user: String,
}

pub fn list_moves(conn: &Connection, from: &str, to: &str) -> Res<Vec<Move>> {
    let mut st = conn
        .prepare(
            "SELECT m.at, COALESCE(mt.name, i.name, ''), COALESCE(mt.unit, 'pcs'), m.qty, m.kind, m.ref, m.note, m.user
             FROM stock_moves m LEFT JOIN materials mt ON mt.id=m.material_id LEFT JOIN items i ON i.id=m.item_id
             WHERE substr(m.at,1,10) BETWEEN ?1 AND ?2 ORDER BY m.id DESC LIMIT 2000",
        )
        .map_err(e)?;
    let rows = st
        .query_map(params![from, to], |r| Ok(Move { at: r.get(0)?, name: r.get(1)?, unit: r.get(2)?, qty: r.get(3)?, kind: r.get(4)?, reference: r.get(5)?, note: r.get(6)?, user: r.get(7)? }))
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    Ok(rows)
}

// ---------------------------------------------------------------- recipes

#[derive(Serialize, Deserialize, Debug)]
pub struct RecipeRow {
    pub material_id: i64,
    pub qty: f64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub unit: String,
}

pub fn get_recipe(conn: &Connection, item_id: i64) -> Res<Vec<RecipeRow>> {
    let mut st = conn
        .prepare("SELECT r.material_id, r.qty, m.name, m.unit FROM recipes r JOIN materials m ON m.id=r.material_id WHERE r.item_id=?1 ORDER BY m.name")
        .map_err(e)?;
    let rows = st
        .query_map(params![item_id], |r| Ok(RecipeRow { material_id: r.get(0)?, qty: r.get(1)?, name: r.get(2)?, unit: r.get(3)? }))
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    Ok(rows)
}

/// Item ids that have a recipe.
pub fn recipe_items(conn: &Connection) -> Res<Vec<i64>> {
    let mut st = conn.prepare("SELECT DISTINCT item_id FROM recipes").map_err(e)?;
    let rows = st.query_map([], |r| r.get(0)).map_err(e)?.collect::<Result<Vec<_>, _>>().map_err(e)?;
    Ok(rows)
}

pub fn save_recipe(conn: &mut Connection, item_id: i64, rows: Vec<RecipeRow>) -> Res<()> {
    licence::need(conn, "inventory")?;
    let tx = conn.transaction().map_err(e)?;
    tx.execute("DELETE FROM recipes WHERE item_id=?1", params![item_id]).map_err(e)?;
    for r in rows.iter().filter(|r| r.qty > 0.0) {
        tx.execute("INSERT OR REPLACE INTO recipes(item_id, material_id, qty) VALUES (?1,?2,?3)", params![item_id, r.material_id, r.qty]).map_err(e)?;
    }
    tx.commit().map_err(e)
}

/// Uses up (sign = -1) or gives back (sign = +1) the materials in the recipes of a bill's items.
pub fn consume(tx: &Connection, bill_id: i64, sign: f64) -> Res<()> {
    let no: String = tx.query_row("SELECT no FROM bills WHERE id=?1", params![bill_id], |r| r.get(0)).map_err(e)?;
    let mut st = tx
        // the item's own recipe, plus the recipes of what goes into a combo
        .prepare(
            "SELECT material_id, SUM(q) FROM (
                SELECT r.material_id, r.qty * l.qty AS q FROM bill_lines l JOIN recipes r ON r.item_id=l.item_id WHERE l.bill_id=?1
                UNION ALL
                SELECT r.material_id, r.qty * c.qty * l.qty FROM bill_lines l JOIN combo_parts c ON c.combo_id=l.item_id
                  JOIN recipes r ON r.item_id=c.item_id WHERE l.bill_id=?1
             ) GROUP BY material_id",
        )
        .map_err(e)?;
    let used: Vec<(i64, f64)> = st.query_map(params![bill_id], |r| Ok((r.get(0)?, r.get(1)?))).map_err(e)?.collect::<Result<Vec<_>, _>>().map_err(e)?;
    let now = now_iso();
    for (m, q) in used {
        tx.execute("UPDATE materials SET stock = stock + ?1, updated_at=?2 WHERE id=?3", params![sign * q, now, m]).map_err(e)?;
        move_log(tx, Some(m), None, sign * q, if sign < 0.0 { "sale" } else { "return" }, &no, "")?;
    }
    Ok(())
}

// ---------------------------------------------------------------- suppliers

#[derive(Serialize, Deserialize, Debug)]
pub struct Supplier {
    #[serde(default)]
    pub id: i64,
    pub name: String,
    #[serde(default)]
    pub phone: String,
    #[serde(default)]
    pub gstin: String,
    #[serde(default)]
    pub address: String,
    #[serde(default)]
    pub due: i64,
    #[serde(default)]
    pub purchases: i64,
}

pub fn list_suppliers(conn: &Connection) -> Res<Vec<Supplier>> {
    let mut st = conn
        .prepare("SELECT s.id, s.name, s.phone, s.gstin, s.address, s.due, (SELECT COALESCE(SUM(total),0) FROM purchases p WHERE p.supplier_id=s.id AND p.cancelled=0) FROM suppliers s WHERE s.deleted_at IS NULL ORDER BY s.name")
        .map_err(e)?;
    let rows = st
        .query_map([], |r| Ok(Supplier { id: r.get(0)?, name: r.get(1)?, phone: r.get(2)?, gstin: r.get(3)?, address: r.get(4)?, due: r.get(5)?, purchases: r.get(6)? }))
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    Ok(rows)
}

pub fn save_supplier(conn: &Connection, s: Supplier) -> Res<i64> {
    licence::need(conn, "inventory")?;
    let name = s.name.trim();
    if name.is_empty() {
        return Err("Enter the supplier name".into());
    }
    let phone: String = s.phone.chars().filter(|c| c.is_ascii_digit()).collect();
    if s.id > 0 {
        conn.execute("UPDATE suppliers SET name=?1, phone=?2, gstin=?3, address=?4 WHERE id=?5", params![name, phone, s.gstin.trim().to_uppercase(), s.address.trim(), s.id]).map_err(e)?;
        Ok(s.id)
    } else {
        conn.execute("INSERT INTO suppliers(name, phone, gstin, address, created_at) VALUES (?1,?2,?3,?4,?5)", params![name, phone, s.gstin.trim().to_uppercase(), s.address.trim(), now_iso()]).map_err(e)?;
        Ok(conn.last_insert_rowid())
    }
}

/// Pays a supplier: due goes down and the payment is an expense in the cash book.
pub fn pay_supplier(conn: &mut Connection, id: i64, amount: i64, mode: &str, note: &str) -> Res<()> {
    licence::need(conn, "inventory")?;
    crate::auth::can(conn, "accounts")?;
    if amount <= 0 {
        return Err("Enter the amount".into());
    }
    let tx = conn.transaction().map_err(e)?;
    let name: String = tx.query_row("SELECT name FROM suppliers WHERE id=?1", params![id], |r| r.get(0)).map_err(|_| "Supplier not found".to_string())?;
    tx.execute("UPDATE suppliers SET due = due - ?1 WHERE id=?2", params![amount, id]).map_err(e)?;
    biz::add_cash_tx(&tx, &CashInput { kind: "expense".into(), category: "Supplier payment".into(), amount, mode: mode.into(), note: format!("{name}{}", if note.trim().is_empty() { String::new() } else { format!(" · {}", note.trim()) }), day: None }, &format!("supplier:{id}"))?;
    tx.commit().map_err(e)
}

// ---------------------------------------------------------------- purchase

#[derive(Deserialize, Debug)]
pub struct PurchaseLine {
    /// "material" or "item" (shop goods)
    pub kind: String,
    pub id: i64,
    pub qty: f64,
    /// paise per unit, before GST
    pub rate: i64,
    #[serde(default)]
    pub gst: i64,
}

#[derive(Deserialize, Debug)]
pub struct PurchaseInput {
    pub supplier_id: i64,
    #[serde(default)]
    pub invoice_no: String,
    pub day: String,
    pub lines: Vec<PurchaseLine>,
    #[serde(default)]
    pub paid: i64,
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Serialize)]
pub struct PurchaseRow {
    pub id: i64,
    pub day: String,
    pub supplier: String,
    pub invoice_no: String,
    pub items: String,
    pub gst: i64,
    pub total: i64,
    pub paid: i64,
    pub cancelled: bool,
}

pub fn save_purchase(conn: &mut Connection, p: PurchaseInput) -> Res<i64> {
    licence::need(conn, "inventory")?;
    crate::auth::can(conn, "menu")?;
    if !day_ok(&p.day) {
        return Err("Choose the purchase date".into());
    }
    if p.lines.is_empty() {
        return Err("Add at least one item".into());
    }
    let tx = conn.transaction().map_err(e)?;
    let supplier: String = tx.query_row("SELECT name FROM suppliers WHERE id=?1 AND deleted_at IS NULL", params![p.supplier_id], |r| r.get(0)).map_err(|_| "Choose a supplier".to_string())?;
    let (mut sub, mut gst) = (0i64, 0i64);
    for l in &p.lines {
        if l.qty <= 0.0 || l.rate < 0 || !(0..=40).contains(&l.gst) {
            return Err("Check quantity, rate and GST of every line".into());
        }
        let amt = (l.qty * l.rate as f64).round() as i64;
        sub += amt;
        gst += (amt as f64 * l.gst as f64 / 100.0).round() as i64;
    }
    let total = sub + gst;
    let paid = p.paid.clamp(0, total);
    let now = now_iso();
    tx.execute(
        "INSERT INTO purchases(supplier_id, invoice_no, day, subtotal, gst, total, paid, mode, note, user, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
        params![p.supplier_id, p.invoice_no.trim(), p.day, sub, gst, total, paid, p.mode, p.note.trim(), db::current_user(), now],
    )
    .map_err(e)?;
    let pid = tx.last_insert_rowid();
    let reference = format!("PUR-{pid}");
    for l in &p.lines {
        let amt = (l.qty * l.rate as f64).round() as i64;
        let name: String = if l.kind == "material" {
            tx.execute("UPDATE materials SET stock = stock + ?1, cost=?2, updated_at=?3 WHERE id=?4", params![l.qty, l.rate, now, l.id]).map_err(e)?;
            move_log(&tx, Some(l.id), None, l.qty, "purchase", &reference, &supplier)?;
            tx.query_row("SELECT name FROM materials WHERE id=?1", params![l.id], |r| r.get(0)).map_err(e)?
        } else {
            tx.execute("UPDATE items SET stock = stock + ?1, updated_at=?2 WHERE id=?3", params![l.qty.round() as i64, now, l.id]).map_err(e)?;
            move_log(&tx, None, Some(l.id), l.qty, "purchase", &reference, &supplier)?;
            tx.query_row("SELECT name FROM items WHERE id=?1", params![l.id], |r| r.get(0)).map_err(e)?
        };
        tx.execute(
            "INSERT INTO purchase_lines(purchase_id, kind, ref_id, name, qty, rate, gst, amount) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            params![pid, l.kind, l.id, name, l.qty, l.rate, l.gst, amt],
        )
        .map_err(e)?;
    }
    if total > paid {
        tx.execute("UPDATE suppliers SET due = due + ?1 WHERE id=?2", params![total - paid, p.supplier_id]).map_err(e)?;
    }
    if paid > 0 {
        let mode = if ["Cash", "UPI", "Card", "Bank"].contains(&p.mode.as_str()) { p.mode.clone() } else { "Cash".into() };
        biz::add_cash_tx(&tx, &CashInput { kind: "expense".into(), category: "Purchase".into(), amount: paid, mode, note: format!("{supplier} {}", p.invoice_no.trim()), day: Some(p.day.clone()) }, &reference)?;
    }
    db::audit(&tx, "purchase", &format!("{reference} {supplier} {total}"))?;
    tx.commit().map_err(e)?;
    Ok(pid)
}

pub fn list_purchases(conn: &Connection, from: &str, to: &str) -> Res<Vec<PurchaseRow>> {
    let mut st = conn
        .prepare(
            "SELECT p.id, p.day, s.name, p.invoice_no, COALESCE((SELECT group_concat(printf('%g', l.qty) || ' ' || l.name, ', ') FROM purchase_lines l WHERE l.purchase_id=p.id), ''),
                    p.gst, p.total, p.paid, p.cancelled
             FROM purchases p JOIN suppliers s ON s.id=p.supplier_id WHERE p.day BETWEEN ?1 AND ?2 ORDER BY p.day DESC, p.id DESC LIMIT 1000",
        )
        .map_err(e)?;
    let rows = st
        .query_map(params![from, to], |r| Ok(PurchaseRow { id: r.get(0)?, day: r.get(1)?, supplier: r.get(2)?, invoice_no: r.get(3)?, items: r.get(4)?, gst: r.get(5)?, total: r.get(6)?, paid: r.get(7)?, cancelled: r.get::<_, i64>(8)? == 1 }))
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    Ok(rows)
}

/// Cancels a purchase entry: stock and supplier due go back. Money already paid stays in the cash book.
pub fn cancel_purchase(conn: &mut Connection, id: i64) -> Res<()> {
    crate::auth::can(conn, "menu")?;
    let tx = conn.transaction().map_err(e)?;
    let (sid, total, paid, cancelled): (i64, i64, i64, i64) = tx
        .query_row("SELECT supplier_id, total, paid, cancelled FROM purchases WHERE id=?1", params![id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .map_err(|_| "Purchase not found".to_string())?;
    if cancelled == 1 {
        return Err("Already cancelled".into());
    }
    let mut st = tx.prepare("SELECT kind, ref_id, qty FROM purchase_lines WHERE purchase_id=?1").map_err(e)?;
    let lines: Vec<(String, i64, f64)> = st.query_map(params![id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(e)?.collect::<Result<Vec<_>, _>>().map_err(e)?;
    drop(st);
    let now = now_iso();
    for (k, rid, q) in lines {
        if k == "material" {
            tx.execute("UPDATE materials SET stock = stock - ?1, updated_at=?2 WHERE id=?3", params![q, now, rid]).map_err(e)?;
            move_log(&tx, Some(rid), None, -q, "purchase_cancel", &format!("PUR-{id}"), "")?;
        } else {
            tx.execute("UPDATE items SET stock = stock - ?1, updated_at=?2 WHERE id=?3", params![q.round() as i64, now, rid]).map_err(e)?;
            move_log(&tx, None, Some(rid), -q, "purchase_cancel", &format!("PUR-{id}"), "")?;
        }
    }
    tx.execute("UPDATE suppliers SET due = due - ?1 WHERE id=?2", params![total - paid, sid]).map_err(e)?;
    tx.execute("UPDATE purchases SET cancelled=1 WHERE id=?1", params![id]).map_err(e)?;
    tx.commit().map_err(e)
}

// ---------------------------------------------------------------- tokens

/// Gives a counter bill the next token number of the day (when tokens are on).
pub fn assign_token(tx: &Connection, bill_id: i64) -> Res<i64> {
    let on: bool = tx.query_row("SELECT value FROM settings WHERE key='token_on'", [], |r| r.get::<_, String>(0)).optional().map_err(e)?.as_deref() == Some("1");
    if !on || !licence::on(tx, "tokens") {
        return Ok(0);
    }
    let day = today();
    let n: i64 = tx.query_row("SELECT COALESCE(MAX(no),0)+1 FROM tokens WHERE day=?1", params![day], |r| r.get(0)).map_err(e)?;
    let no: String = tx.query_row("SELECT no FROM bills WHERE id=?1", params![bill_id], |r| r.get(0)).map_err(e)?;
    tx.execute("INSERT INTO tokens(day, no, bill_no, status, at) VALUES (?1,?2,?3,'preparing',?4)", params![day, n, no, now_iso()]).map_err(e)?;
    tx.execute("UPDATE bills SET token=?1 WHERE id=?2", params![n, bill_id]).map_err(e)?;
    Ok(n)
}

#[derive(Serialize)]
pub struct Token {
    pub no: i64,
    pub bill_no: String,
    pub status: String,
    pub at: String,
}

pub fn list_tokens(conn: &Connection) -> Res<Vec<Token>> {
    let mut st = conn.prepare("SELECT no, bill_no, status, at FROM tokens WHERE day=?1 AND status != 'served' ORDER BY no").map_err(e)?;
    let rows = st
        .query_map(params![today()], |r| Ok(Token { no: r.get(0)?, bill_no: r.get(1)?, status: r.get(2)?, at: r.get(3)? }))
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    Ok(rows)
}

pub fn set_token(conn: &Connection, no: i64, status: &str) -> Res<()> {
    if !["preparing", "ready", "served"].contains(&status) {
        return Err("Unknown token status".into());
    }
    conn.execute("UPDATE tokens SET status=?1, at=?2 WHERE day=?3 AND no=?4", params![status, now_iso(), today(), no]).map_err(e)?;
    Ok(())
}

// ---------------------------------------------------------------- business type

/// Changes Retail / Restaurant / Hotel. Data stays; tables and rooms are added when missing.
/// The owner's "Change business type": only before the business is set up. After that the business type comes
/// only with the vendor's plan key from Super Admin (owner rule), so staff or the owner cannot switch it.
pub fn set_edition(conn: &mut Connection, edition: &str) -> Res<()> {
    if licence::edition_locked(conn) {
        return Err("The business type comes with your HoReCa One plan. To change it, contact HoReCa One support (92772 08955).".into());
    }
    change_edition(conn, edition)
}

/// Switches the business type (seeds tables / rooms when needed). The plan key calls this directly.
pub fn change_edition(conn: &mut Connection, edition: &str) -> Res<()> {
    if !["retail", "restaurant", "hotel"].contains(&edition) {
        return Err("Choose a business type".into());
    }
    if edition != "retail" {
        crate::horeca::seed(conn, edition == "hotel")?;
    }
    conn.execute("INSERT INTO settings(key, value) VALUES ('edition', ?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![edition]).map_err(e)?;
    db::audit(conn, "edition_changed", edition)
}

// ---------------------------------------------------------------- outlets

#[derive(Serialize, Deserialize, Clone)]
pub struct OutletLink {
    pub name: String,
    pub path: String,
}

#[derive(Serialize)]
pub struct OutletSummary {
    pub name: String,
    pub path: String,
    pub this_pc: bool,
    pub bills: i64,
    pub sales: i64,
    pub gst: i64,
    pub due: i64,
    pub last_bill: String,
    pub error: String,
}

pub fn outlet_links(conn: &Connection) -> Res<Vec<OutletLink>> {
    let v: Option<String> = conn.query_row("SELECT value FROM settings WHERE key='outlet_links'", [], |r| r.get(0)).optional().map_err(e)?;
    Ok(v.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default())
}

pub fn set_outlet_links(conn: &Connection, links: &[OutletLink]) -> Res<()> {
    licence::need(conn, "outlets")?;
    let s = serde_json::to_string(links).map_err(e)?;
    conn.execute("INSERT INTO settings(key, value) VALUES ('outlet_links', ?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![s]).map_err(e)?;
    Ok(())
}

fn summary(c: &Connection, from: &str, to: &str) -> Res<(i64, i64, i64, i64, String)> {
    let (bills, sales, gst): (i64, i64, i64) = c
        .query_row("SELECT COUNT(*), COALESCE(SUM(total),0), COALESCE(SUM(gst),0) FROM bills WHERE deleted_at IS NULL AND day BETWEEN ?1 AND ?2", params![from, to], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .map_err(e)?;
    let due: i64 = c.query_row("SELECT COALESCE(SUM(amount),0) FROM credit_balances", [], |r| r.get(0)).map_err(e)?;
    let last: String = c.query_row("SELECT COALESCE(MAX(created_at),'') FROM bills WHERE deleted_at IS NULL", [], |r| r.get(0)).map_err(e)?;
    Ok((bills, sales, gst, due, last))
}

/// Sales of this outlet and of every linked outlet (read from their backup files, never changed).
pub fn outlets(conn: &Connection, from: &str, to: &str) -> Res<Vec<OutletSummary>> {
    licence::need(conn, "outlets")?;
    let me: String = conn.query_row("SELECT COALESCE((SELECT value FROM settings WHERE key='shop_name'),'This outlet')", [], |r| r.get(0)).map_err(e)?;
    let (b, s, g, d, l) = summary(conn, from, to)?;
    let mut out = vec![OutletSummary { name: me, path: String::new(), this_pc: true, bills: b, sales: s, gst: g, due: d, last_bill: l, error: String::new() }];
    for link in outlet_links(conn)? {
        let r = rusqlite::Connection::open_with_flags(&link.path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(e).and_then(|c| summary(&c, from, to));
        out.push(match r {
            Ok((b, s, g, d, l)) => OutletSummary { name: link.name, path: link.path, this_pc: false, bills: b, sales: s, gst: g, due: d, last_bill: l, error: String::new() },
            Err(err) => OutletSummary { name: link.name, path: link.path, this_pc: false, bills: 0, sales: 0, gst: 0, due: 0, last_bill: String::new(), error: err },
        });
    }
    Ok(out)
}

// ---------------------------------------------------------------- updates

#[derive(Serialize)]
pub struct UpdateInfo {
    pub current: String,
    pub latest: String,
    pub available: bool,
    pub url: String,
    pub notes: String,
}

const RELEASES: &str = "https://api.github.com/repos/theinkthreadhub-crypto/Staydex/releases?per_page=20";

fn ver(v: &str) -> (u32, u32, u32) {
    let mut p = v.trim_start_matches('v').split('.').map(|x| x.parse().unwrap_or(0));
    (p.next().unwrap_or(0), p.next().unwrap_or(0), p.next().unwrap_or(0))
}

/// Looks for a newer HoReCa One release (tags horeca-vX.Y.Z).
pub fn check_update(current: &str) -> Res<UpdateInfo> {
    let list: serde_json::Value = ureq::get(RELEASES)
        .set("User-Agent", "HoReCa-One")
        .timeout(std::time::Duration::from_secs(12))
        .call()
        .map_err(|_| "Could not reach the update server. Check the internet.".to_string())?
        .into_json()
        .map_err(e)?;
    let mut best: Option<(String, String, String)> = None;
    for r in list.as_array().cloned().unwrap_or_default() {
        let tag = r["tag_name"].as_str().unwrap_or("");
        let Some(v) = tag.strip_prefix("horeca-v") else { continue };
        if r["draft"].as_bool() == Some(true) || r["prerelease"].as_bool() == Some(true) {
            continue;
        }
        let url = r["assets"].as_array().and_then(|a| a.iter().find_map(|x| {
            let n = x["name"].as_str().unwrap_or("");
            (n.ends_with(".exe") && !n.contains("Offline")).then(|| x["browser_download_url"].as_str().unwrap_or("").to_string())
        }));
        if let Some(url) = url {
            if best.as_ref().map(|b| ver(v) > ver(&b.0)).unwrap_or(true) {
                best = Some((v.to_string(), url, r["body"].as_str().unwrap_or("").to_string()));
            }
        }
    }
    let (latest, url, notes) = best.unwrap_or((current.to_string(), String::new(), String::new()));
    Ok(UpdateInfo { available: ver(&latest) > ver(current), current: current.into(), latest, url, notes })
}

/// Downloads the installer and starts it. It installs over this version; all data stays.
pub fn download_update(url: &str, dir: &std::path::Path) -> Res<std::path::PathBuf> {
    if !url.starts_with("https://github.com/theinkthreadhub-crypto/Staydex/releases/download/") {
        return Err("Update link not trusted".into());
    }
    let resp = ureq::get(url).set("User-Agent", "HoReCa-One").timeout(std::time::Duration::from_secs(600)).call().map_err(|_| "Download failed. Try again.".to_string())?;
    std::fs::create_dir_all(dir).map_err(e)?;
    let path = dir.join("HoReCa-One-Update.exe");
    let mut f = std::fs::File::create(&path).map_err(e)?;
    std::io::copy(&mut resp.into_reader(), &mut f).map_err(e)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waiter_user_and_business_id() {
        let c = Connection::open_in_memory().unwrap();
        db::migrate_for_tests(&c);
        crate::auth::create_user(&c, "9876543210", "Owner", "owner", "4826").unwrap();
        crate::auth::create_user(&c, "9123456780", "Raju", "waiter", "7391").unwrap();
        assert_eq!(licence::business_id(&c).unwrap(), "9876543210");
    }

    #[test]
    fn versions_compare() {
        assert!(ver("0.4.0") > ver("0.3.9"));
        assert!(ver("v1.0.0") > ver("0.9.9"));
    }

    #[test]
    fn purchase_recipe_and_bill_flow() {
        let mut c = Connection::open_in_memory().unwrap();
        db::migrate_for_tests(&c);
        crate::horeca::seed(&mut c, false).unwrap();
        let milk = save_material(&c, Material { id: 0, name: "Milk".into(), unit: "l".into(), stock: 0.0, min_stock: 2.0, cost: 0 }).unwrap();
        let sid = save_supplier(&c, Supplier { id: 0, name: "Amul Dairy".into(), phone: "9000000001".into(), gstin: String::new(), address: String::new(), due: 0, purchases: 0 }).unwrap();
        save_purchase(&mut c, PurchaseInput { supplier_id: sid, invoice_no: "A1".into(), day: today(), lines: vec![PurchaseLine { kind: "material".into(), id: milk.id, qty: 10.0, rate: 5600, gst: 0 }], paid: 20000, mode: "Cash".into(), note: String::new() }).unwrap();
        let due: i64 = c.query_row("SELECT due FROM suppliers WHERE id=?1", [sid], |r| r.get(0)).unwrap();
        assert_eq!(due, 56000 - 20000);
        let coffee: i64 = c.query_row("SELECT id FROM items WHERE name='Cold Coffee'", [], |r| r.get(0)).unwrap();
        save_recipe(&mut c, coffee, vec![RecipeRow { material_id: milk.id, qty: 0.25, name: String::new(), unit: String::new() }]).unwrap();
        let b = db::save_bill(&mut c, db::NewBill { redeem: 0, customer: "A".into(), phone: None, mode: "Cash".into(), discount: 0, lines: vec![db::NewLine { item_id: coffee, qty: 2, opts: vec![] }], whatsapp: None, split: vec![], channel: None, day: None }).unwrap();
        let stock: f64 = c.query_row("SELECT stock FROM materials WHERE id=?1", [milk.id], |r| r.get(0)).unwrap();
        assert!((stock - 9.5).abs() < 1e-9);
        db::cancel_bill(&mut c, &b.no, "test cancel").unwrap();
        let stock: f64 = c.query_row("SELECT stock FROM materials WHERE id=?1", [milk.id], |r| r.get(0)).unwrap();
        assert!((stock - 10.0).abs() < 1e-9);
        pay_supplier(&mut c, sid, 36000, "UPI", "").unwrap();
        let due: i64 = c.query_row("SELECT due FROM suppliers WHERE id=?1", [sid], |r| r.get(0)).unwrap();
        assert_eq!(due, 0);
    }
}
