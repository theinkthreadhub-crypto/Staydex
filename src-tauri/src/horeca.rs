//! HoReCa module: dining tables, orders, KOTs, QR orders, rooms and stays.
//! Every money value is integer paise. Prices always come from the database.

use crate::db::{self, e, get_item, now_iso, uid, BillSummary, PricedLine, Res};
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------- seeds

/// Starter data for a restaurant / cafe / hotel: menu, tables and (for hotels) rooms.
pub fn seed(conn: &mut Connection, with_rooms: bool) -> Res<()> {
    let tx = conn.transaction().map_err(e)?;
    let now = now_iso();
    let menu_count: i64 = tx.query_row("SELECT COUNT(*) FROM items WHERE kind = 'menu'", [], |r| r.get(0)).map_err(e)?;
    if menu_count == 0 {
        let menu: &[(&str, &str, &str, i64, bool)] = &[
            ("C01", "Masala Chai", "Beverages", 2000, true),
            ("C02", "Cold Coffee", "Beverages", 9000, true),
            ("C03", "Sweet Lassi", "Beverages", 7000, true),
            ("C04", "Mineral Water 1L", "Beverages", 2000, true),
            ("S01", "Veg Sandwich", "Snacks", 8000, true),
            ("S02", "Paneer Tikka", "Snacks", 22000, true),
            ("S03", "French Fries", "Snacks", 9000, true),
            ("M01", "Paneer Butter Masala", "Main Course", 24000, true),
            ("M02", "Dal Tadka", "Main Course", 16000, true),
            ("M03", "Butter Chicken", "Main Course", 28000, false),
            ("B01", "Butter Naan", "Breads", 4000, true),
            ("B02", "Tandoori Roti", "Breads", 2000, true),
            ("R01", "Jeera Rice", "Rice", 12000, true),
            ("R02", "Veg Biryani", "Rice", 18000, true),
            ("R03", "Chicken Biryani", "Rice", 24000, false),
            ("D01", "Gulab Jamun (2 pcs)", "Desserts", 6000, true),
        ];
        for (code, name, cat, price, veg) in menu {
            tx.execute(
                "INSERT INTO items(uid, code, name, cat, price, gst, stock, kind, veg, track_stock, updated_at)
                 VALUES (?1,?2,?3,?4,?5,5,0,'menu',?6,0,?7)",
                params![uid(), code, name, cat, price, *veg as i64, now],
            )
            .map_err(e)?;
        }
    }
    let svc: i64 = tx.query_row("SELECT COUNT(*) FROM items WHERE code = 'ROOM'", [], |r| r.get(0)).map_err(e)?;
    if svc == 0 {
        tx.execute(
            "INSERT INTO items(uid, code, name, cat, price, gst, stock, kind, veg, track_stock, updated_at)
             VALUES (?1,'ROOM','Room charges','Rooms',0,5,0,'service',1,0,?2)",
            params![uid(), now],
        )
        .map_err(e)?;
    }
    let tables: i64 = tx.query_row("SELECT COUNT(*) FROM hrc_tables", [], |r| r.get(0)).map_err(e)?;
    if tables == 0 {
        for (i, (name, area, seats)) in [
            ("T1", "Ground", 4), ("T2", "Ground", 4), ("T3", "Ground", 2), ("T4", "Ground", 6),
            ("T5", "Ground", 4), ("T6", "Ground", 4), ("T7", "Terrace", 4), ("T8", "Terrace", 6),
            ("P1", "Parcel", 0), ("P2", "Parcel", 0),
        ]
        .iter()
        .enumerate()
        {
            tx.execute(
                "INSERT INTO hrc_tables(uid, name, area, seats, qr_token, sort, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7)",
                params![uid(), name, area, seats, new_token(), i as i64, now],
            )
            .map_err(e)?;
        }
    }
    if with_rooms {
        let rooms: i64 = tx.query_row("SELECT COUNT(*) FROM hrc_rooms", [], |r| r.get(0)).map_err(e)?;
        if rooms == 0 {
            for (no, ty, rate) in [("101", "Deluxe", 220000), ("102", "Deluxe", 220000), ("103", "Standard", 150000), ("104", "Standard", 150000), ("201", "Suite", 380000), ("202", "Deluxe", 220000)] {
                tx.execute(
                    "INSERT INTO hrc_rooms(uid, no, type, rate, gst, updated_at) VALUES (?1,?2,?3,?4,5,?5)",
                    params![uid(), no, ty, rate, now],
                )
                .map_err(e)?;
            }
        }
    }
    tx.commit().map_err(e)
}

/// Random, unguessable token for table QR links.
fn new_token() -> String {
    uuid::Uuid::new_v4().simple().to_string()[..16].to_string()
}

// ---------------------------------------------------------------- tables and orders

#[derive(Serialize, Debug)]
pub struct TableView {
    pub id: i64,
    pub name: String,
    pub area: String,
    pub seats: i64,
    pub qr_token: String,
    pub order_id: Option<i64>,
    pub guests: i64,
    pub amount: i64,       // running total before tax (paise)
    pub unsent: i64,       // lines not yet sent to kitchen
    pub opened_at: Option<String>,
    pub pending_qr: i64,
    /// the next table booking from 30 minutes ago to 3 hours ahead: "8:00 PM · Ravi (4)"
    pub booking: Option<String>,
}

pub fn list_tables(conn: &Connection) -> Res<Vec<TableView>> {
    let mut st = conn
        .prepare(
            "SELECT t.id, t.name, t.area, t.seats, t.qr_token, o.id, COALESCE(o.guests,0),
                    COALESCE((SELECT SUM(l.qty*l.price) FROM hrc_order_lines l WHERE l.order_id=o.id AND l.void=0),0),
                    COALESCE((SELECT COUNT(*) FROM hrc_order_lines l WHERE l.order_id=o.id AND l.void=0 AND l.kot_id IS NULL),0),
                    o.opened_at,
                    (SELECT COUNT(*) FROM hrc_qr_requests q WHERE q.table_id=t.id AND q.status='pending')
             FROM hrc_tables t LEFT JOIN hrc_orders o ON o.table_id=t.id AND o.status='open'
             WHERE t.deleted_at IS NULL ORDER BY t.sort, t.name",
        )
        .map_err(e)?;
    let rows = st
        .query_map([], |r| {
            Ok(TableView {
                id: r.get(0)?,
                name: r.get(1)?,
                area: r.get(2)?,
                seats: r.get(3)?,
                qr_token: r.get(4)?,
                order_id: r.get(5)?,
                guests: r.get(6)?,
                amount: r.get(7)?,
                unsent: r.get(8)?,
                opened_at: r.get(9)?,
                pending_qr: r.get(10)?,
                booking: None,
            })
        })
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    // table bookings coming up (shown on the table tile)
    let now = chrono::Local::now().naive_local();
    let (from, to) = ((now - chrono::Duration::minutes(30)).format("%Y-%m-%dT%H:%M").to_string(), (now + chrono::Duration::hours(3)).format("%Y-%m-%dT%H:%M").to_string());
    let mut st = conn
        .prepare("SELECT table_id, start_at, guest, party FROM reservations WHERE kind='table' AND status='booked' AND table_id IS NOT NULL AND start_at BETWEEN ?1 AND ?2 ORDER BY start_at")
        .map_err(e)?;
    let next: Vec<(i64, String, String, i64)> = st.query_map(params![from, to], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).map_err(e)?.collect::<Result<Vec<_>, _>>().map_err(e)?;
    let mut rows = rows;
    for t in rows.iter_mut() {
        // the tile shows what the bill will be (GST and round-off included)
        if let Some(o) = t.order_id {
            t.amount = order_total(conn, o)?;
        }
        if let Some((_, at, guest, party)) = next.iter().find(|n| n.0 == t.id) {
            let time = chrono::NaiveDateTime::parse_from_str(at, "%Y-%m-%dT%H:%M").map(|d| d.format("%-I:%M %p").to_string()).unwrap_or_default();
            let first = guest.split_whitespace().next().unwrap_or("").to_string();
            t.booking = Some(format!("{time} · {first} ({party})"));
        }
    }
    Ok(rows)
}

pub fn add_table(conn: &Connection, name: &str, area: &str, seats: i64) -> Res<()> {
    let name = name.trim();
    if name.is_empty() || name.len() > 12 {
        return Err("Table name is required (max 12 characters)".into());
    }
    let sort: i64 = conn.query_row("SELECT COALESCE(MAX(sort),0)+1 FROM hrc_tables", [], |r| r.get(0)).map_err(e)?;
    conn.execute(
        "INSERT INTO hrc_tables(uid, name, area, seats, qr_token, sort, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7)",
        params![uid(), name, area.trim(), seats.clamp(0, 50), new_token(), sort, now_iso()],
    )
    .map_err(|err| if err.to_string().contains("UNIQUE") { "A table with that name already exists".to_string() } else { err.to_string() })?;
    Ok(())
}

#[derive(Serialize, Debug, Clone)]
pub struct OrderLine {
    pub id: i64,
    pub item_id: i64,
    pub name: String,
    pub qty: i64,
    pub price: i64,
    pub gst: i64,
    pub note: String,
    pub source: String,
    pub kot_no: Option<i64>,
    /// chosen size / add-on ids ("3,7")
    pub opts: String,
}

#[derive(Serialize, Debug)]
pub struct OrderView {
    pub id: i64,
    pub table: Option<String>,
    pub room: Option<String>,
    pub guests: i64,
    pub customer: String,
    pub phone: String,
    pub opened_at: String,
    pub lines: Vec<OrderLine>,
}

fn open_order_for_table(tx: &Transaction, table_id: i64, guests: i64) -> Res<i64> {
    let existing: Option<i64> = tx
        .query_row("SELECT id FROM hrc_orders WHERE table_id=?1 AND status='open'", params![table_id], |r| r.get(0))
        .optional()
        .map_err(e)?;
    if let Some(id) = existing {
        return Ok(id);
    }
    let ok: i64 = tx.query_row("SELECT COUNT(*) FROM hrc_tables WHERE id=?1 AND deleted_at IS NULL", params![table_id], |r| r.get(0)).map_err(e)?;
    if ok == 0 {
        return Err("Table not found".into());
    }
    let now = now_iso();
    tx.execute(
        "INSERT INTO hrc_orders(uid, table_id, guests, opened_at, updated_at) VALUES (?1,?2,?3,?4,?4)",
        params![uid(), table_id, guests.clamp(1, 50), now],
    )
    .map_err(e)?;
    Ok(tx.last_insert_rowid())
}

pub fn open_table(conn: &mut Connection, table_id: i64, guests: i64) -> Res<i64> {
    let tx = conn.transaction().map_err(e)?;
    let id = open_order_for_table(&tx, table_id, guests)?;
    tx.commit().map_err(e)?;
    Ok(id)
}

pub fn get_order(conn: &Connection, order_id: i64) -> Res<OrderView> {
    let (guests, customer, phone, opened_at, table, room): (i64, String, String, String, Option<String>, Option<String>) = conn
        .query_row(
            "SELECT o.guests, o.customer, o.phone, o.opened_at, t.name, r.no
             FROM hrc_orders o LEFT JOIN hrc_tables t ON t.id=o.table_id
             LEFT JOIN hrc_stays s ON s.id=o.stay_id LEFT JOIN hrc_rooms r ON r.id=s.room_id
             WHERE o.id=?1",
            params![order_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
        )
        .map_err(|_| "Order not found".to_string())?;
    let lines = order_lines(conn, order_id)?;
    Ok(OrderView { id: order_id, table, room, guests, customer, phone, opened_at, lines })
}

pub fn order_lines(conn: &Connection, order_id: i64) -> Res<Vec<OrderLine>> {
    let mut st = conn
        .prepare(
            "SELECT l.id, l.item_id, l.name, l.qty, l.price, l.gst, l.note, l.source, k.no, l.opts
             FROM hrc_order_lines l LEFT JOIN hrc_kots k ON k.id=l.kot_id
             WHERE l.order_id=?1 AND l.void=0 ORDER BY l.id",
        )
        .map_err(e)?;
    let rows = st
        .query_map(params![order_id], |r| {
            Ok(OrderLine {
                id: r.get(0)?,
                item_id: r.get(1)?,
                name: r.get(2)?,
                qty: r.get(3)?,
                price: r.get(4)?,
                gst: r.get(5)?,
                note: r.get(6)?,
                source: r.get(7)?,
                kot_no: r.get(8)?,
                opts: r.get(9)?,
            })
        })
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    Ok(rows)
}

fn ensure_open(tx: &Connection, order_id: i64) -> Res<()> {
    let st: String = tx
        .query_row("SELECT status FROM hrc_orders WHERE id=?1", params![order_id], |r| r.get(0))
        .map_err(|_| "Order not found".to_string())?;
    if st != "open" {
        return Err("This order is already closed".into());
    }
    Ok(())
}

fn add_line(tx: &Transaction, order_id: i64, item_id: i64, qty: i64, note: &str, source: &str, opts: &[i64]) -> Res<()> {
    if qty <= 0 || qty > db::MAX_QTY {
        return Err("Quantity must be at least 1".into());
    }
    let item = get_item(tx, item_id)?;
    if item.kind == "service" {
        return Err("This item cannot be ordered".into());
    }
    if item.off {
        return Err(format!("{} is sold out", item.name));
    }
    let note: String = note.trim().chars().take(80).collect();
    let (name, price, key) = crate::options::priced(tx, &item, opts)?;
    // Same item, same options, same note and not yet sent to the kitchen → increase quantity instead of a new line
    let merged = tx
        .execute(
            "UPDATE hrc_order_lines SET qty = qty + ?1 WHERE order_id=?2 AND item_id=?3 AND note=?4 AND opts=?5 AND price=?6 AND kot_id IS NULL AND void=0",
            params![qty, order_id, item_id, note, key, price],
        )
        .map_err(e)?;
    if merged == 0 {
        tx.execute(
            "INSERT INTO hrc_order_lines(order_id, item_id, name, qty, price, gst, note, source, created_at, opts) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            params![order_id, item.id, name, qty, price, item.gst, note, source, now_iso(), key],
        )
        .map_err(e)?;
    }
    tx.execute("UPDATE hrc_orders SET updated_at=?1 WHERE id=?2", params![now_iso(), order_id]).map_err(e)?;
    Ok(())
}

pub fn add_item(conn: &mut Connection, order_id: i64, item_id: i64, qty: i64, note: &str, opts: &[i64]) -> Res<OrderView> {
    let tx = conn.transaction().map_err(e)?;
    ensure_open(&tx, order_id)?;
    add_line(&tx, order_id, item_id, qty, note, "pos", opts)?;
    tx.commit().map_err(e)?;
    get_order(conn, order_id)
}

/// Change quantity of a line not yet sent to the kitchen; qty 0 removes it. Lines already on a KOT are voided (kept for audit).
pub fn set_line_qty(conn: &mut Connection, line_id: i64, qty: i64) -> Res<OrderView> {
    let tx = conn.transaction().map_err(e)?;
    let (order_id, kot): (i64, Option<i64>) = tx
        .query_row("SELECT order_id, kot_id FROM hrc_order_lines WHERE id=?1 AND void=0", params![line_id], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(|_| "Line not found".to_string())?;
    ensure_open(&tx, order_id)?;
    if qty <= 0 {
        if kot.is_some() {
            crate::auth::can(&tx, "kot_cancel")?;
            tx.execute("UPDATE hrc_order_lines SET void=1 WHERE id=?1", params![line_id]).map_err(e)?;
            db::audit(&tx, "kot_item_cancelled", &format!("order {order_id} line {line_id}"))?;
        } else {
            tx.execute("DELETE FROM hrc_order_lines WHERE id=?1", params![line_id]).map_err(e)?;
        }
    } else {
        if kot.is_some() {
            return Err("Item already sent to kitchen. Add a new line instead.".into());
        }
        tx.execute("UPDATE hrc_order_lines SET qty=?1 WHERE id=?2", params![qty.min(db::MAX_QTY), line_id]).map_err(e)?;
    }
    tx.commit().map_err(e)?;
    get_order(conn, order_id)
}

pub fn set_order_customer(conn: &Connection, order_id: i64, customer: &str, phone: &str, guests: i64) -> Res<()> {
    conn.execute(
        "UPDATE hrc_orders SET customer=?1, phone=?2, guests=?3, updated_at=?4 WHERE id=?5 AND status='open'",
        params![customer.trim(), clean_phone(phone), guests.clamp(1, 50), now_iso(), order_id],
    )
    .map_err(e)?;
    Ok(())
}

#[derive(Serialize, Debug, Clone)]
pub struct Kot {
    pub no: i64,
    pub table: String,
    pub created_at: String,
    pub lines: Vec<(String, i64, String)>,
    /// kitchen station of each line (same order as `lines`)
    #[serde(default)]
    pub stations: Vec<String>,
}

/// A kitchen station (Kitchen, Bar, Tandoor…): its own KOT printer and the menu categories it makes.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Station {
    pub name: String,
    #[serde(default)]
    pub printer: String,
    #[serde(default)]
    pub cats: Vec<String>,
}

pub const MAIN_STATION: &str = "Kitchen";

/// Stations from Settings → Printing (`kot_stations`); empty = everything goes to one kitchen.
pub fn stations(s: &std::collections::HashMap<String, String>) -> Vec<Station> {
    s.get("kot_stations").and_then(|v| serde_json::from_str::<Vec<Station>>(v).ok()).unwrap_or_default().into_iter().filter(|x| !x.name.trim().is_empty()).collect()
}

/// The station that makes an item: the first station listing its category, else the main kitchen.
pub fn station_of(conn: &Connection, st: &[Station], item_id: i64) -> String {
    if st.is_empty() {
        return MAIN_STATION.into();
    }
    let cat: String = conn.query_row("SELECT cat FROM items WHERE id=?1", params![item_id], |r| r.get(0)).unwrap_or_default();
    st.iter().find(|s| s.cats.iter().any(|c| c.eq_ignore_ascii_case(&cat))).map(|s| s.name.trim().to_string()).unwrap_or_else(|| MAIN_STATION.into())
}

impl Kot {
    pub fn text(&self, shop: &str) -> String {
        let mut s = format!("*KOT #{}* · {}\n{}\n", self.no, self.table, shop);
        for (name, qty, note) in &self.lines {
            s.push_str(&format!("\n{} × {}", qty, name));
            if !note.is_empty() {
                s.push_str(&format!("\n   ↳ {}", note));
            }
        }
        s.push_str(&format!("\n\n{}", &self.created_at[11..16]));
        s
    }
}

pub fn next_seq(tx: &Transaction, key: &str) -> Res<i64> {
    let n: i64 = tx
        .query_row("SELECT value FROM settings WHERE key=?1", params![key], |r| r.get::<_, String>(0))
        .optional()
        .map_err(e)?
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
        + 1;
    tx.execute(
        "INSERT INTO settings(key,value) VALUES (?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        params![key, n.to_string()],
    )
    .map_err(e)?;
    Ok(n)
}

pub fn order_label(tx: &Connection, order_id: i64) -> Res<String> {
    tx.query_row(
        "SELECT COALESCE('Table ' || t.name, 'Room ' || r.no, 'Counter · ' || NULLIF(o.customer,''), 'Counter') FROM hrc_orders o
         LEFT JOIN hrc_tables t ON t.id=o.table_id LEFT JOIN hrc_stays s ON s.id=o.stay_id LEFT JOIN hrc_rooms r ON r.id=s.room_id
         WHERE o.id=?1",
        params![order_id],
        |r| r.get(0),
    )
    .map_err(e)
}

/// Sends all new lines of an order to the kitchen as one KOT. Returns None when nothing is new.
pub fn send_kot_tx(tx: &Transaction, order_id: i64) -> Res<Option<Kot>> {
    ensure_open(tx, order_id)?;
    let mut st = tx
        .prepare("SELECT id, name, qty, note, item_id FROM hrc_order_lines WHERE order_id=?1 AND kot_id IS NULL AND void=0 ORDER BY id")
        .map_err(e)?;
    let sts = stations(&db::get_settings(tx)?);
    let new: Vec<(i64, String, i64, String, String)> = st
        .query_map(params![order_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, kitchen_note(tx, r.get(4)?, &r.get::<_, String>(3)?), station_of(tx, &sts, r.get(4)?))))
        .map_err(e)?
        .collect::<Result<_, _>>()
        .map_err(e)?;
    drop(st);
    if new.is_empty() {
        return Ok(None);
    }
    let no = next_seq(tx, "kot_seq")?;
    let now = now_iso();
    tx.execute("INSERT INTO hrc_kots(no, order_id, created_at) VALUES (?1,?2,?3)", params![no, order_id, now]).map_err(e)?;
    let kot_id = tx.last_insert_rowid();
    for (id, ..) in &new {
        tx.execute("UPDATE hrc_order_lines SET kot_id=?1 WHERE id=?2", params![kot_id, id]).map_err(e)?;
    }
    let stations_of: Vec<String> = new.iter().map(|x| x.4.clone()).collect();
    let k = Kot { no, table: order_label(tx, order_id)?, created_at: now, lines: new.into_iter().map(|(_, n, q, note, _)| (n, q, note)).collect(), stations: stations_of };
    log_kot(tx, &k)?;
    Ok(Some(k))
}

/// The line note plus, for a combo, what goes in it ("Burger, Fries, Coke").
pub fn kitchen_note(conn: &Connection, item_id: i64, note: &str) -> String {
    let parts = crate::options::combo_note(conn, item_id);
    match (note.is_empty(), parts.is_empty()) {
        (_, true) => note.to_string(),
        (true, false) => parts,
        (false, false) => format!("{note} · {parts}"),
    }
}

pub fn send_kot(conn: &mut Connection, order_id: i64) -> Res<Option<Kot>> {
    let tx = conn.transaction().map_err(e)?;
    let kot = send_kot_tx(&tx, order_id)?;
    if let Some(k) = &kot {
        queue_kitchen_whatsapp(&tx, k)?;
    }
    tx.commit().map_err(e)?;
    Ok(kot)
}

/// Keeps every KOT (table, room and counter) for the KOT register.
pub fn log_kot(tx: &Connection, k: &Kot) -> Res<()> {
    let items = k.lines.iter().map(|(n, q, note)| if note.is_empty() { format!("{q} x {n}") } else { format!("{q} x {n} ({note})") }).collect::<Vec<_>>().join(", ");
    let qty: i64 = k.lines.iter().map(|l| l.1).sum();
    let lines: Vec<(String, i64, String, String)> =
        k.lines.iter().enumerate().map(|(i, (n, q, note))| (n.clone(), *q, note.clone(), k.stations.get(i).cloned().unwrap_or_else(|| MAIN_STATION.into()))).collect();
    tx.execute(
        "INSERT INTO kot_log(no, place, created_at, items, qty, user, lines) VALUES (?1,?2,?3,?4,?5,?6,?7)",
        params![k.no, k.table, k.created_at, items, qty, db::current_user(), serde_json::to_string(&lines).map_err(e)?],
    )
    .map_err(e)?;
    Ok(())
}

/// KOTs between two days, newest first: (no, place, time, items, qty, user).
pub fn list_kots(conn: &Connection, from: &str, to: &str) -> Res<Vec<(i64, String, String, String, i64, String)>> {
    let mut st = conn
        .prepare("SELECT no, place, created_at, items, qty, user FROM kot_log WHERE substr(created_at,1,10) BETWEEN ?1 AND ?2 ORDER BY id DESC LIMIT 1000")
        .map_err(e)?;
    let rows = st.query_map(params![from, to], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))).map_err(e)?.collect::<Result<Vec<_>, _>>().map_err(e)?;
    Ok(rows)
}

/// Queues a KOT for the kitchen WhatsApp number, if one is set.
pub fn queue_kitchen_whatsapp(tx: &Transaction, k: &Kot) -> Res<()> {
    let s = db::get_settings(tx)?;
    if let Some(num) = s.get("wa_kitchen").filter(|n| !n.is_empty()) {
        let shop = s.get("shop_name").cloned().unwrap_or_default();
        db::wa_queue(tx, &clean_phone(num), &k.text(&shop), "kot")?;
    }
    Ok(())
}

#[derive(Deserialize, Debug)]
pub struct BillOrderInput {
    pub order_id: i64,
    pub mode: String,
    pub discount: i64,
    pub customer: String,
    pub phone: String,
    #[serde(default)]
    pub split: Vec<db::Pay>,
    /// send the final bill to the customer's WhatsApp (when a number is given); default yes
    #[serde(default)]
    pub whatsapp: Option<bool>,
    /// loyalty points the customer uses (1 point = ₹1)
    #[serde(default)]
    pub redeem: i64,
}

/// Turns an open order into a final bill. Unsent lines are sent to the kitchen first.
pub fn bill_order(conn: &mut Connection, input: BillOrderInput) -> Res<BillSummary> {
    let tx = conn.transaction().map_err(e)?;
    ensure_open(&tx, input.order_id)?;
    if let Some(k) = send_kot_tx(&tx, input.order_id)? {
        queue_kitchen_whatsapp(&tx, &k)?;
    }
    let lines: Vec<PricedLine> = order_lines(&tx, input.order_id)?
        .into_iter()
        .map(|l| PricedLine { item_id: l.item_id, name: l.name, qty: l.qty, price: l.price, gst: l.gst, track_stock: false, opts: l.opts })
        .collect();
    let phone = clean_phone(&input.phone);
    let counter: bool = tx.query_row("SELECT table_id IS NULL AND stay_id IS NULL FROM hrc_orders WHERE id=?1", params![input.order_id], |r| r.get(0)).map_err(e)?;
    let (bill_id, bill) = db::insert_bill_points(&tx, &input.customer, &phone, &input.mode, if counter { "counter" } else { "table" }, &lines, input.discount, &input.split, input.redeem)?;
    tx.execute(
        "UPDATE hrc_orders SET status='billed', bill_id=?1, closed_at=?2, updated_at=?2, customer=?3, phone=?4 WHERE id=?5",
        params![bill_id, now_iso(), bill.customer, phone, input.order_id],
    )
    .map_err(e)?;
    if input.whatsapp.unwrap_or(true) {
        queue_bill_whatsapp(&tx, bill_id, &phone)?;
    }
    tx.commit().map_err(e)?;
    Ok(bill)
}

// ---------------------------------------------------------------- counter running bills

/// A counter customer who keeps eating: the cart becomes a running order (no table), more items are added
/// later and it is billed like a table. `sent` = quantities already sent to the kitchen on counter KOT `kot_no`.
pub fn open_counter_order(conn: &mut Connection, customer: &str, phone: &str, lines: &[db::NewLine], sent: &[db::NewLine], kot_no: Option<i64>) -> Res<i64> {
    crate::auth::can(conn, "billing")?;
    let tx = conn.transaction().map_err(e)?;
    let mut name: String = customer.trim().chars().take(40).collect();
    if name.is_empty() || name == "Walk-in Customer" {
        name = format!("Counter {}", next_seq(&tx, "counter_run_seq")?);
    }
    let now = now_iso();
    tx.execute(
        "INSERT INTO hrc_orders(uid, guests, customer, phone, opened_at, updated_at) VALUES (?1,1,?2,?3,?4,?4)",
        params![uid(), name, clean_phone(phone), now],
    )
    .map_err(e)?;
    let order_id = tx.last_insert_rowid();
    // lines already on a counter KOT: keep them marked as sent so the kitchen does not get them twice
    let sent_qty: i64 = sent.iter().map(|l| l.qty.max(0)).sum();
    let kot_id = if sent_qty > 0 {
        tx.execute("INSERT INTO hrc_kots(no, order_id, created_at) VALUES (?1,?2,?3)", params![kot_no.unwrap_or(0), order_id, now]).map_err(e)?;
        Some(tx.last_insert_rowid())
    } else {
        None
    };
    for l in lines {
        let same = |a: &[i64], b: &[i64]| {
            let (mut a, mut b) = (a.to_vec(), b.to_vec());
            a.sort_unstable();
            b.sort_unstable();
            a == b
        };
        let done = sent.iter().find(|s| s.item_id == l.item_id && same(&s.opts, &l.opts)).map(|s| s.qty.clamp(0, l.qty)).unwrap_or(0);
        if done > 0 {
            let item = get_item(&tx, l.item_id)?;
            let (name, price, key) = crate::options::priced(&tx, &item, &l.opts)?;
            tx.execute(
                "INSERT INTO hrc_order_lines(order_id, item_id, name, qty, price, gst, note, source, kot_id, created_at, opts) VALUES (?1,?2,?3,?4,?5,?6,'','pos',?7,?8,?9)",
                params![order_id, item.id, name, done, price, item.gst, kot_id, now, key],
            )
            .map_err(e)?;
        }
        if l.qty > done {
            add_line(&tx, order_id, l.item_id, l.qty - done, "", "pos", &l.opts)?;
        }
    }
    db::audit(&tx, "counter_running", &name)?;
    tx.commit().map_err(e)?;
    Ok(order_id)
}

#[derive(Serialize, Debug)]
pub struct RunningView {
    pub order_id: i64,
    /// table | counter | room
    pub kind: String,
    pub table_id: Option<i64>,
    pub name: String,
    pub amount: i64,
    pub unsent: i64,
    pub opened_at: String,
    pub pending_qr: i64,
}

/// Every open order: tables, counter customers and room service.
pub fn list_running(conn: &Connection) -> Res<Vec<RunningView>> {
    let mut st = conn
        .prepare(
            "SELECT o.id, CASE WHEN o.table_id IS NOT NULL THEN 'table' WHEN o.stay_id IS NOT NULL THEN 'room' ELSE 'counter' END,
                    o.table_id, COALESCE(t.name, 'Room ' || r.no, NULLIF(o.customer,''), 'Counter'),
                    COALESCE((SELECT SUM(l.qty*l.price) FROM hrc_order_lines l WHERE l.order_id=o.id AND l.void=0),0),
                    COALESCE((SELECT COUNT(*) FROM hrc_order_lines l WHERE l.order_id=o.id AND l.void=0 AND l.kot_id IS NULL),0),
                    o.opened_at,
                    CASE WHEN o.table_id IS NULL THEN 0 ELSE (SELECT COUNT(*) FROM hrc_qr_requests q WHERE q.table_id=o.table_id AND q.status='pending') END
             FROM hrc_orders o LEFT JOIN hrc_tables t ON t.id=o.table_id
             LEFT JOIN hrc_stays s ON s.id=o.stay_id LEFT JOIN hrc_rooms r ON r.id=s.room_id
             WHERE o.status='open' AND (o.stay_id IS NULL OR EXISTS (SELECT 1 FROM hrc_order_lines l WHERE l.order_id=o.id AND l.void=0))
             ORDER BY CASE WHEN o.table_id IS NOT NULL THEN 0 WHEN o.stay_id IS NULL THEN 1 ELSE 2 END, t.sort, o.opened_at",
        )
        .map_err(e)?;
    let rows = st
        .query_map([], |r| {
            Ok(RunningView { order_id: r.get(0)?, kind: r.get(1)?, table_id: r.get(2)?, name: r.get(3)?, amount: r.get(4)?, unsent: r.get(5)?, opened_at: r.get(6)?, pending_qr: r.get(7)? })
        })
        .map_err(e)?
        .collect::<Result<Vec<RunningView>, _>>()
        .map_err(e)?;
    // show what the bill will be (GST and round-off included), not the price before tax
    let mut rows = rows;
    for r in rows.iter_mut() {
        r.amount = order_total(conn, r.order_id)?;
    }
    Ok(rows)
}

/// What an open order's bill will be now: GST and round-off included, before any discount.
pub fn order_total(conn: &Connection, order_id: i64) -> Res<i64> {
    let ls: Vec<(i64, i64, i64)> = order_lines(conn, order_id)?.into_iter().map(|l| (l.price, l.qty, l.gst)).collect();
    Ok(db::compute_totals(&ls, 0).total)
}

#[derive(Serialize, Debug)]
pub struct KotEvent {
    pub id: i64,
    pub no: i64,
    pub place: String,
    pub items: String,
    pub qty: i64,
    pub user: String,
    pub created_at: String,
}

/// KOTs written after `after_id` (for the new-KOT popup). `after_id` 0 returns only the newest id.
pub fn kots_after(conn: &Connection, after_id: i64) -> Res<Vec<KotEvent>> {
    let sql = if after_id <= 0 {
        "SELECT id, no, place, items, qty, user, created_at FROM kot_log ORDER BY id DESC LIMIT 1"
    } else {
        "SELECT id, no, place, items, qty, user, created_at FROM kot_log WHERE id > ?1 ORDER BY id LIMIT 10"
    };
    let mut st = conn.prepare(sql).map_err(e)?;
    let map = |r: &rusqlite::Row| Ok(KotEvent { id: r.get(0)?, no: r.get(1)?, place: r.get(2)?, items: r.get(3)?, qty: r.get(4)?, user: r.get(5)?, created_at: r.get(6)? });
    let rows = if after_id <= 0 { st.query_map([], map) } else { st.query_map(params![after_id], map) }
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    Ok(rows)
}

pub fn cancel_order(conn: &mut Connection, order_id: i64, reason: &str) -> Res<()> {
    let tx = conn.transaction().map_err(e)?;
    crate::auth::can(&tx, "order_cancel")?;
    if reason.trim().len() < 3 {
        return Err("Write a reason for cancelling".into());
    }
    ensure_open(&tx, order_id)?;
    tx.execute("UPDATE hrc_orders SET status='cancelled', closed_at=?1, updated_at=?1 WHERE id=?2", params![now_iso(), order_id]).map_err(e)?;
    db::audit(&tx, "order_cancelled", &format!("order {order_id}: {}", reason.trim()))?;
    tx.commit().map_err(e)
}

/// Final bill text for WhatsApp.
pub fn bill_text(conn: &Connection, bill_id: i64) -> Res<String> {
    let s = db::get_settings(conn)?;
    let (no, customer, subtotal, discount, gst, round_off, total, mode, created): (String, String, i64, i64, i64, i64, i64, String, String) = conn
        .query_row(
            "SELECT no, customer, subtotal, discount, gst, round_off, total, mode, created_at FROM bills WHERE id=?1",
            params![bill_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?)),
        )
        .map_err(e)?;
    let mut t = format!("*{}*\n", s.get("shop_name").cloned().unwrap_or_default());
    if let Some(g) = s.get("gstin").filter(|g| !g.is_empty()) {
        t.push_str(&format!("GSTIN {g}\n"));
    }
    t.push_str(&format!("\nBill {no} · {} {}\n{customer}\n", &created[..10], &created[11..16]));
    let mut st = conn.prepare("SELECT name, qty, amount FROM bill_lines WHERE bill_id=?1 ORDER BY id").map_err(e)?;
    let rows: Vec<(String, i64, i64)> = st.query_map(params![bill_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    t.push('\n');
    for (n, q, a) in rows {
        t.push_str(&format!("{q} × {n}  ₹{}\n", rupees(a)));
    }
    t.push_str(&format!("\nSubtotal ₹{}\n", rupees(subtotal)));
    if discount > 0 {
        t.push_str(&format!("Discount −₹{}\n", rupees(discount)));
    }
    t.push_str(&format!("GST ₹{}\n", rupees(gst)));
    if round_off != 0 {
        t.push_str(&format!("Round off ₹{}\n", rupees(round_off)));
    }
    t.push_str(&format!("*Total ₹{}* · {}\n\nThank you for visiting!", rupees(total), pay_label(conn, bill_id, &mode)?));
    Ok(t)
}

/// "UPI" or "Cash ₹500 + Credit ₹500" for split bills.
pub fn pay_label(conn: &Connection, bill_id: i64, mode: &str) -> Res<String> {
    let mut st = conn.prepare("SELECT mode, amount FROM bill_payments WHERE bill_id=?1 ORDER BY amount DESC").map_err(e)?;
    let parts: Vec<(String, i64)> = st.query_map(params![bill_id], |r| Ok((r.get(0)?, r.get(1)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    if parts.is_empty() {
        return Ok(mode.to_string());
    }
    Ok(parts.iter().map(|(m, a)| format!("{} ₹{}", if m == "Credit" { "Due" } else { m.as_str() }, rupees(*a))).collect::<Vec<_>>().join(" + "))
}

pub fn queue_bill_whatsapp(tx: &Transaction, bill_id: i64, phone: &str) -> Res<()> {
    if phone.len() >= 10 {
        let text = bill_text(tx, bill_id)?;
        db::wa_queue(tx, phone, &text, "bill")?;
    }
    Ok(())
}

pub fn rupees(paise: i64) -> String {
    let neg = paise < 0;
    let p = paise.abs();
    let r = p / 100;
    let f = p % 100;
    // Indian grouping: 12,34,567
    let s = r.to_string();
    let grouped = if s.len() <= 3 {
        s
    } else {
        let (head, tail) = s.split_at(s.len() - 3);
        let mut parts: Vec<String> = Vec::new();
        let mut h = head.to_string();
        while h.len() > 2 {
            let cut = h.len() - 2;
            parts.insert(0, h[cut..].to_string());
            h.truncate(cut);
        }
        if !h.is_empty() {
            parts.insert(0, h);
        }
        format!("{},{}", parts.join(","), tail)
    };
    let out = if f == 0 { grouped } else { format!("{grouped}.{f:02}") };
    if neg { format!("-{out}") } else { out }
}

/// Keeps digits only and adds India's 91 prefix to 10-digit numbers.
pub fn clean_phone(p: &str) -> String {
    let d: String = p.chars().filter(|c| c.is_ascii_digit()).collect();
    match d.len() {
        10 => format!("91{d}"),
        11 if d.starts_with('0') => format!("91{}", &d[1..]),
        _ => d,
    }
}

// ---------------------------------------------------------------- QR orders

#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct QrLine {
    pub item_id: i64,
    pub qty: i64,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub opts: Vec<i64>,
}

#[derive(Serialize, Debug)]
pub struct QrRequest {
    pub id: i64,
    pub table: String,
    pub name: String,
    pub phone: String,
    pub created_at: String,
    pub lines: Vec<(String, i64, String, i64)>, // name, qty, note, price
}

pub struct TableInfo {
    pub id: i64,
    pub name: String,
}

pub fn table_by_token(conn: &Connection, token: &str) -> Res<TableInfo> {
    conn.query_row(
        "SELECT id, name FROM hrc_tables WHERE qr_token=?1 AND deleted_at IS NULL",
        params![token],
        |r| Ok(TableInfo { id: r.get(0)?, name: r.get(1)? }),
    )
    .map_err(|_| "This QR code is not valid any more".to_string())
}

/// A guest's order from the QR menu. Waits for staff approval before reaching the kitchen.
pub fn create_qr_request(conn: &Connection, token: &str, name: &str, phone: &str, lines: Vec<QrLine>) -> Res<String> {
    let t = table_by_token(conn, token)?;
    if lines.is_empty() || lines.len() > 30 {
        return Err("Add between 1 and 30 items".into());
    }
    for l in &lines {
        if l.qty <= 0 || l.qty > 20 {
            return Err("Quantity must be between 1 and 20".into());
        }
        let it = get_item(conn, l.item_id)?;
        if it.kind != "menu" {
            return Err("Item is not on the menu".into());
        }
        if it.off {
            return Err(format!("Sorry, {} is sold out", it.name));
        }
        crate::options::priced(conn, &it, &l.opts)?;
    }
    let pending: i64 = conn
        .query_row("SELECT COUNT(*) FROM hrc_qr_requests WHERE table_id=?1 AND status='pending'", params![t.id], |r| r.get(0))
        .map_err(e)?;
    if pending >= 5 {
        return Err("Your earlier orders are still waiting for staff. Please ask your waiter.".into());
    }
    let clean: Vec<QrLine> = lines
        .into_iter()
        .map(|l| QrLine { note: l.note.trim().chars().take(80).collect(), ..l })
        .collect();
    let id = uid();
    conn.execute(
        "INSERT INTO hrc_qr_requests(uid, table_id, name, phone, lines, created_at) VALUES (?1,?2,?3,?4,?5,?6)",
        params![
            id,
            t.id,
            name.trim().chars().take(60).collect::<String>(),
            clean_phone(phone),
            serde_json::to_string(&clean).map_err(e)?,
            now_iso()
        ],
    )
    .map_err(e)?;
    Ok(id)
}

pub fn list_qr_requests(conn: &Connection) -> Res<Vec<QrRequest>> {
    let mut st = conn
        .prepare(
            "SELECT q.id, t.name, q.name, q.phone, q.created_at, q.lines FROM hrc_qr_requests q
             JOIN hrc_tables t ON t.id=q.table_id WHERE q.status='pending' ORDER BY q.id",
        )
        .map_err(e)?;
    let raw: Vec<(i64, String, String, String, String, String)> = st
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))
        .map_err(e)?
        .collect::<Result<_, _>>()
        .map_err(e)?;
    let mut out = Vec::new();
    for (id, table, name, phone, created_at, lines) in raw {
        let ls: Vec<QrLine> = serde_json::from_str(&lines).unwrap_or_default();
        let mut view = Vec::new();
        for l in ls {
            if let Ok(it) = get_item(conn, l.item_id) {
                let (name, price) = crate::options::priced(conn, &it, &l.opts).map(|(n, p, _)| (n, p)).unwrap_or((it.name, it.price));
                view.push((name, l.qty, kitchen_note(conn, it.id, &l.note), price));
            }
        }
        out.push(QrRequest { id, table, name, phone, created_at, lines: view });
    }
    Ok(out)
}

/// Staff accepts a QR order: lines join the table's open order and go to the kitchen as a KOT.
pub fn accept_qr_request(conn: &mut Connection, id: i64) -> Res<Option<Kot>> {
    let tx = conn.transaction().map_err(e)?;
    let (table_id, name, phone, lines, status): (i64, String, String, String, String) = tx
        .query_row("SELECT table_id, name, phone, lines, status FROM hrc_qr_requests WHERE id=?1", params![id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })
        .map_err(|_| "Request not found".to_string())?;
    if status != "pending" {
        return Err("This request was already handled".into());
    }
    let order_id = open_order_for_table(&tx, table_id, 1)?;
    let ls: Vec<QrLine> = serde_json::from_str(&lines).map_err(e)?;
    for l in ls {
        add_line(&tx, order_id, l.item_id, l.qty, &l.note, "qr", &l.opts)?;
    }
    if !name.is_empty() || !phone.is_empty() {
        tx.execute(
            "UPDATE hrc_orders SET customer=CASE WHEN customer='' THEN ?1 ELSE customer END, phone=CASE WHEN phone='' THEN ?2 ELSE phone END WHERE id=?3",
            params![name, phone, order_id],
        )
        .map_err(e)?;
    }
    tx.execute("UPDATE hrc_qr_requests SET status='accepted', decided_at=?1 WHERE id=?2", params![now_iso(), id]).map_err(e)?;
    let kot = send_kot_tx(&tx, order_id)?;
    if let Some(k) = &kot {
        queue_kitchen_whatsapp(&tx, k)?;
    }
    tx.commit().map_err(e)?;
    Ok(kot)
}

pub fn reject_qr_request(conn: &Connection, id: i64) -> Res<()> {
    conn.execute("UPDATE hrc_qr_requests SET status='rejected', decided_at=?1 WHERE id=?2 AND status='pending'", params![now_iso(), id]).map_err(e)?;
    Ok(())
}

// ---------------------------------------------------------------- rooms

#[derive(Serialize, Debug)]
pub struct RoomView {
    pub id: i64,
    pub no: String,
    pub r#type: String,
    pub rate: i64,
    pub gst: i64,
    pub status: String, // ready | cleaning | blocked | occupied
    pub stay_id: Option<i64>,
    pub guest: Option<String>,
    pub phone: Option<String>,
    pub check_in: Option<String>,
    pub nights: Option<i64>,
    pub advance: Option<i64>,
    pub service_total: i64,
    pub floor: String,
    pub capacity: i64,
    /// agreed rate of the guest inside (0 = room rate)
    pub stay_rate: i64,
    pub id_proof: Option<String>,
    pub group: Option<String>,
    /// booking that has this room today and has not arrived
    pub arrival: Option<crate::pms::Bar>,
    /// the guest inside should leave today (or is past the planned nights)
    pub due_out: bool,
    pub overdue: bool,
}

pub fn list_rooms(conn: &Connection) -> Res<Vec<RoomView>> {
    let mut st = conn
        .prepare(
            "SELECT r.id, r.no, r.type, r.rate, r.gst, r.status, s.id, s.guest, s.phone, s.check_in, s.nights, s.advance,
                    COALESCE((SELECT SUM(l.qty*l.price) FROM hrc_orders o JOIN hrc_order_lines l ON l.order_id=o.id
                              WHERE o.stay_id=s.id AND o.status='open' AND l.void=0),0),
                    r.floor, r.capacity, COALESCE(s.rate,0), s.id_proof, s.group_name
             FROM hrc_rooms r LEFT JOIN hrc_stays s ON s.room_id=r.id AND s.status='in'
             WHERE r.deleted_at IS NULL ORDER BY r.no",
        )
        .map_err(e)?;
    let rows = st
        .query_map([], |r| {
            let stay: Option<i64> = r.get(6)?;
            let status: String = r.get(5)?;
            let no: String = r.get(1)?;
            let floor: String = r.get(13)?;
            Ok(RoomView {
                floor: if floor.is_empty() { crate::pms::floor_of(&no) } else { floor },
                capacity: r.get(14)?,
                stay_rate: r.get(15)?,
                id_proof: r.get(16)?,
                group: r.get(17)?,
                arrival: None,
                due_out: false,
                overdue: false,
                id: r.get(0)?,
                no,
                r#type: r.get(2)?,
                rate: r.get(3)?,
                gst: r.get(4)?,
                status: if stay.is_some() { "occupied".into() } else { status },
                stay_id: stay,
                guest: r.get(7)?,
                phone: r.get(8)?,
                check_in: r.get(9)?,
                nights: r.get(10)?,
                advance: r.get(11)?,
                service_total: r.get(12)?,
            })
        })
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    // today's arrivals and departures from the same picture the calendar uses
    let mut rows = rows;
    let t = chrono::Local::now().date_naive();
    let bars = crate::pms::bars(conn, t, t + chrono::Duration::days(1))?;
    for room in rows.iter_mut() {
        room.arrival = bars.iter().find(|b| b.kind == "resv" && b.room_id == room.id).cloned();
        if let Some(b) = bars.iter().find(|b| b.kind == "stay" && b.room_id == room.id) {
            room.overdue = b.overdue;
            let planned_end = room.check_in.as_deref().and_then(|c| chrono::NaiveDate::parse_from_str(c.get(..10).unwrap_or(""), "%Y-%m-%d").ok()).map(|d| d + chrono::Duration::days(room.nights.unwrap_or(1).max(1)));
            room.due_out = planned_end.is_some_and(|d| d <= t);
        }
    }
    Ok(rows)
}

#[derive(Deserialize, Debug)]
pub struct CheckIn {
    pub room_id: i64,
    pub guest: String,
    pub phone: String,
    /// ID number (or its last digits)
    pub id_proof: String,
    pub guests: i64,
    pub nights: i64,
    pub advance: i64,
    /// Aadhaar, Passport, Driving licence, Voter ID, PAN…
    #[serde(default)]
    pub id_type: String,
    #[serde(default)]
    pub address: String,
    /// the booking being checked in (marked arrived; its group and rate carry over)
    #[serde(default)]
    pub resv_id: Option<i64>,
    /// agreed rate per night (0 = room rate)
    #[serde(default)]
    pub rate: i64,
    /// police register / Form C details
    #[serde(default)]
    pub reg: Option<crate::register::GuestReg>,
}

pub fn check_in(conn: &mut Connection, c: CheckIn) -> Res<i64> {
    if c.guest.trim().is_empty() {
        return Err("Guest name is required".into());
    }
    if c.nights < 1 || c.nights > 365 {
        return Err("Nights must be between 1 and 365".into());
    }
    let reg = c.reg.as_ref().map(crate::register::clean);
    if let Some(r) = &reg {
        crate::register::check(r)?;
    }
    let tx = conn.transaction().map_err(e)?;
    let status: String = tx
        .query_row("SELECT status FROM hrc_rooms WHERE id=?1 AND deleted_at IS NULL", params![c.room_id], |r| r.get(0))
        .map_err(|_| "Room not found".to_string())?;
    if status != "ready" {
        return Err(format!("Room is {}", if status == "blocked" { "under maintenance" } else { &status }));
    }
    // the booking being checked in: its group and rate carry over; another guest's booking blocks the room
    let mut group = String::new();
    let mut agent: Option<i64> = None;
    let mut rate = c.rate.max(0);
    if let Some(rid) = c.resv_id {
        let (rroom, rstatus, rgroup, rrate, ragent): (Option<i64>, String, String, i64, Option<i64>) = tx
            .query_row("SELECT room_id, status, group_name, rate, agent_id FROM reservations WHERE id=?1", params![rid], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
            .map_err(|_| "Booking not found".to_string())?;
        if rstatus != "booked" {
            return Err("This booking is no longer open".into());
        }
        if rroom.is_some_and(|r| r != c.room_id) {
            tx.execute("UPDATE reservations SET room_id=?1 WHERE id=?2", params![c.room_id, rid]).map_err(e)?;
        }
        group = rgroup;
        agent = ragent;
        if rate == 0 {
            rate = rrate;
        }
    }
    let today = chrono::Local::now().date_naive();
    crate::pms::check_free(&tx, c.room_id, today, c.nights, c.resv_id.unwrap_or(0), 0)?;
    if let Some(rid) = c.resv_id {
        tx.execute("UPDATE reservations SET status='arrived', updated_at=?1 WHERE id=?2", params![now_iso(), rid]).map_err(e)?;
    }
    let id_type: String = c.id_type.trim().chars().take(30).collect();
    let address: String = c.address.trim().chars().take(200).collect();
    let now = now_iso();
    tx.execute(
        "INSERT INTO hrc_stays(uid, room_id, guest, phone, id_proof, guests, nights, advance, check_in, updated_at, id_type, address, resv_id, rate, group_name) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?9,?10,?11,?12,?13,?14)",
        params![uid(), c.room_id, c.guest.trim(), clean_phone(&c.phone), c.id_proof.trim(), c.guests.clamp(1, 20), c.nights, c.advance.max(0), now, id_type, address, c.resv_id, rate, group],
    )
    .map_err(|err| if err.to_string().contains("UNIQUE") { "Room is already occupied".to_string() } else { err.to_string() })?;
    let id = tx.last_insert_rowid();
    if agent.is_some() {
        tx.execute("UPDATE hrc_stays SET agent_id=?1 WHERE id=?2", params![agent, id]).map_err(e)?;
    }
    if let Some(r) = &reg {
        crate::register::save(&tx, id, r)?;
    }
    // the ID photo the guest sent with online check-in goes with the stay
    if let Some(rid) = c.resv_id {
        tx.execute("INSERT OR REPLACE INTO guest_ids(stay_id, file, data, at) SELECT ?1, 'id-' || ?1 || '.jpg', data, at FROM precheck_ids WHERE resv_id=?2", params![id, rid]).map_err(e)?;
        tx.execute("DELETE FROM precheck_ids WHERE resv_id=?1", params![rid]).map_err(e)?;
    }
    // welcome on WhatsApp (Wi-Fi, checkout time), when turned on; never stops the check-in
    let room_no: String = tx.query_row("SELECT no FROM hrc_rooms WHERE id=?1", params![c.room_id], |r| r.get(0)).unwrap_or_default();
    let _ = crate::auto::welcome(&tx, &c.guest, &c.phone, &room_no, c.nights.max(1));
    if !c.phone.trim().is_empty() {
        db::upsert_customer(&tx, &db::phone10(&c.phone), c.guest.trim())?;
    }
    db::audit(&tx, "check_in", &format!("stay {id}"))?;
    tx.commit().map_err(e)?;
    Ok(id)
}

/// Opens (or reuses) the room-service order of a stay.
pub fn room_service_order(conn: &mut Connection, stay_id: i64) -> Res<i64> {
    let tx = conn.transaction().map_err(e)?;
    let existing: Option<i64> = tx
        .query_row("SELECT id FROM hrc_orders WHERE stay_id=?1 AND status='open'", params![stay_id], |r| r.get(0))
        .optional()
        .map_err(e)?;
    let id = match existing {
        Some(id) => id,
        None => {
            let st: String = tx.query_row("SELECT status FROM hrc_stays WHERE id=?1", params![stay_id], |r| r.get(0)).map_err(|_| "Stay not found".to_string())?;
            if st != "in" {
                return Err("Guest has already checked out".into());
            }
            let now = now_iso();
            tx.execute("INSERT INTO hrc_orders(uid, stay_id, opened_at, updated_at) VALUES (?1,?2,?3,?3)", params![uid(), stay_id, now]).map_err(e)?;
            tx.last_insert_rowid()
        }
    };
    tx.commit().map_err(e)?;
    Ok(id)
}

#[derive(Deserialize, Debug)]
pub struct CheckOut {
    pub stay_id: i64,
    pub nights: i64,
    pub mode: String,
    pub discount: i64,
    #[serde(default)]
    pub split: Vec<db::Pay>,
}

/// Final hotel bill (see folio::check_out): the guest's bill (the first when a company also pays).
pub fn check_out(conn: &mut Connection, c: CheckOut) -> Res<BillSummary> {
    let bills = crate::folio::check_out(conn, crate::folio::CheckOutInput { stay_id: c.stay_id, nights: c.nights, mode: c.mode, split: c.split, discount: c.discount, company_mode: String::new() })?;
    bills.into_iter().next().ok_or_else(|| "Nothing to bill".to_string())
}

pub fn set_room_status(conn: &Connection, room_id: i64, status: &str) -> Res<()> {
    if !["ready", "cleaning", "blocked"].contains(&status) {
        return Err("Invalid room status".into());
    }
    conn.execute("UPDATE hrc_rooms SET status=?1, updated_at=?2 WHERE id=?3", params![status, now_iso(), room_id]).map_err(e)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> Connection {
        let mut c = Connection::open_in_memory().unwrap();
        db::migrate_for_tests(&c);
        seed(&mut c, true).unwrap();
        c
    }

    fn item(c: &Connection, code: &str) -> i64 {
        c.query_row("SELECT id FROM items WHERE code=?1", params![code], |r| r.get(0)).unwrap()
    }

    #[test]
    fn a_table_with_a_kot_shows_in_running() {
        let mut c = setup();
        let t: i64 = c.query_row("SELECT id FROM hrc_tables WHERE area != 'Parcel' ORDER BY sort LIMIT 1", [], |r| r.get(0)).unwrap();
        let id = open_table(&mut c, t, 2).unwrap();
        let m = item(&c, "M01");
        add_item(&mut c, id, m, 2, "", &[]).unwrap();
        send_kot(&mut c, id).unwrap().unwrap();
        let r = list_running(&c).unwrap();
        let x = r.iter().find(|r| r.order_id == id).expect("table order is running");
        assert_eq!((x.kind.as_str(), x.unsent), ("table", 0));
        assert!(x.amount > 0);
    }

    #[test]
    fn counter_running_order_and_delete_bill() {
        let mut c = setup();
        let m = item(&c, "M01");
        let b = item(&c, "B01");
        // 2 x M01 already on counter KOT 7, 3 x B01 not sent yet
        let id = open_counter_order(&mut c, "Ramesh", "9876543210", &[db::NewLine { item_id: m, qty: 2, opts: vec![] }, db::NewLine { item_id: b, qty: 3, opts: vec![] }], &[db::NewLine { item_id: m, qty: 2, opts: vec![] }], Some(7)).unwrap();
        let run = list_running(&c).unwrap();
        let r = run.iter().find(|r| r.order_id == id).unwrap();
        assert_eq!((r.kind.as_str(), r.name.as_str(), r.unsent), ("counter", "Ramesh", 1));
        add_item(&mut c, id, m, 1, "", &[]).unwrap();
        let k = send_kot(&mut c, id).unwrap().unwrap();
        assert_eq!(k.table, "Counter · Ramesh");
        assert_eq!(k.lines.iter().map(|l| l.1).sum::<i64>(), 4, "only the 3 new B01 and 1 new M01 go to the kitchen");
        assert!(kots_after(&c, 0).unwrap()[0].no == k.no);
        let bill = bill_order(&mut c, BillOrderInput { redeem: 0, order_id: id, mode: "Cash".into(), discount: 0, customer: "Ramesh".into(), phone: "".into(), split: vec![], whatsapp: Some(false) }).unwrap();
        let qty: i64 = c.query_row("SELECT SUM(qty) FROM bill_lines l JOIN bills b ON b.id=l.bill_id WHERE b.no=?1", params![bill.no], |r| r.get(0)).unwrap();
        assert_eq!(qty, 6);
        assert!(list_running(&c).unwrap().iter().all(|r| r.order_id != id));
        // auto name when no customer
        let id2 = open_counter_order(&mut c, "", "", &[db::NewLine { item_id: b, qty: 1, opts: vec![] }], &[], None).unwrap();
        assert_eq!(get_order(&c, id2).unwrap().customer, "Counter 1");
        // delete the wrong bill: gone from every list
        db::delete_bill(&mut c, &bill.no, "made by mistake").unwrap();
        let shown: i64 = c.query_row("SELECT COUNT(*) FROM bills WHERE no=?1 AND hidden=1 AND deleted_at IS NOT NULL", params![bill.no], |r| r.get(0)).unwrap();
        assert_eq!(shown, 1);
        assert!(db::delete_bill(&mut c, &bill.no, "again").is_err());
        // a second bill, then cancelled: the register shows each where it belongs
        let id3 = open_counter_order(&mut c, "Sita", "", &[db::NewLine { item_id: b, qty: 1, opts: vec![] }], &[], None).unwrap();
        let ok = bill_order(&mut c, BillOrderInput { redeem: 0, order_id: id3, mode: "UPI".into(), discount: 0, customer: "Sita".into(), phone: "".into(), split: vec![], whatsapp: Some(false) }).unwrap();
        let id4 = open_counter_order(&mut c, "Gita", "", &[db::NewLine { item_id: b, qty: 2, opts: vec![] }], &[], None).unwrap();
        let gone = bill_order(&mut c, BillOrderInput { redeem: 0, order_id: id4, mode: "Cash".into(), discount: 0, customer: "Gita".into(), phone: "".into(), split: vec![], whatsapp: Some(false) }).unwrap();
        db::cancel_bill(&mut c, &gone.no, "guest left").unwrap();
        let d = db::today();
        let nos = |mode: &str| crate::reports::bill_register(&c, &d, &d, "", mode, "", 100, 0).unwrap().into_iter().map(|r| (r.no, r.mode)).collect::<Vec<_>>();
        assert_eq!(nos("").len(), 3, "all modes: valid, cancelled and deleted");
        assert_eq!(nos("Bills"), vec![(ok.no.clone(), "UPI".to_string())], "only valid bills");
        let cx = nos("Cancelled");
        assert!(cx.contains(&(gone.no.clone(), "Cancelled".into())) && cx.contains(&(bill.no.clone(), "Deleted".into())));
        assert!(nos("Cash").is_empty(), "a cancelled cash bill is not a cash sale");
        let sum = crate::reports::register_summary(&c, &d, &d, "", "", "").unwrap();
        assert_eq!((sum.bills, sum.total, sum.cancelled.0, sum.deleted.0), (1, ok.total, 1, 1));
        // a bill dated yesterday and cancelled today shows under today's Cancelled
        c.execute("UPDATE bills SET day='2000-01-01' WHERE no=?1", params![gone.no]).unwrap();
        assert!(nos("Cancelled").iter().any(|r| r.0 == gone.no));
    }

    #[test]
    fn table_flow_kot_and_bill() {
        let mut c = setup();
        db::save_settings(&mut c, [("wa_kitchen".to_string(), "9876543210".to_string()), ("shop_name".to_string(), "Cafe".to_string())].into()).unwrap();
        let t1: i64 = c.query_row("SELECT id FROM hrc_tables WHERE name='T1'", [], |r| r.get(0)).unwrap();
        let o = open_table(&mut c, t1, 2).unwrap();
        assert_eq!(open_table(&mut c, t1, 2).unwrap(), o, "one open order per table");
        let it_m01 = item(&c, "M01"); add_item(&mut c, o, it_m01, 1, "", &[]).unwrap();
        let it_b01 = item(&c, "B01"); add_item(&mut c, o, it_b01, 2, "", &[]).unwrap();
        let it_b01 = item(&c, "B01"); add_item(&mut c, o, it_b01, 2, "", &[]).unwrap(); // merges
        let v = get_order(&c, o).unwrap();
        assert_eq!(v.lines.len(), 2);
        assert_eq!(v.lines[1].qty, 4);
        let k = send_kot(&mut c, o).unwrap().unwrap();
        assert_eq!(k.no, 1);
        assert!(send_kot(&mut c, o).unwrap().is_none(), "nothing new to send");
        // sent line cannot be edited, only voided
        assert!(set_line_qty(&mut c, v.lines[0].id, 3).is_err());
        let it_c01 = item(&c, "C01"); add_item(&mut c, o, it_c01, 2, "less sugar", &[]).unwrap();
        let bill = bill_order(&mut c, BillOrderInput { redeem: 0, order_id: o, mode: "UPI".into(), discount: 0, customer: "".into(), phone: "98765 43210".into(), split: vec![], whatsapp: None }).unwrap();
        // 240 + 4×40 + 2×20 = 440, GST 5% = 22 → 462
        assert_eq!(bill.total, 46200);
        let kots: i64 = c.query_row("SELECT COUNT(*) FROM hrc_kots", [], |r| r.get(0)).unwrap();
        assert_eq!(kots, 2, "unsent chai went to kitchen before billing");
        let wa: Vec<(String, String)> = {
            let mut st = c.prepare("SELECT kind, to_number FROM wa_outbox ORDER BY id").unwrap();
            st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(|x| x.unwrap()).collect()
        };
        assert_eq!(wa, vec![("kot".into(), "919876543210".into()), ("kot".into(), "919876543210".into()), ("bill".into(), "919876543210".into())]);
        let it_c = item(&c, "C01");
        assert!(add_item(&mut c, o, it_c, 1, "", &[]).is_err(), "billed order is closed");
        let free = list_tables(&c).unwrap().into_iter().find(|t| t.id == t1).unwrap();
        assert!(free.order_id.is_none());
    }

    #[test]
    fn qr_request_accept() {
        let mut c = setup();
        let token: String = c.query_row("SELECT qr_token FROM hrc_tables WHERE name='T3'", [], |r| r.get(0)).unwrap();
        assert!(create_qr_request(&c, "bad", "", "", vec![QrLine { item_id: item(&c, "C01"), qty: 1, note: "".into(), opts: vec![] }]).is_err());
        assert!(create_qr_request(&c, &token, "", "", vec![QrLine { item_id: item(&c, "ROOM"), qty: 1, note: "".into(), opts: vec![] }]).is_err());
        create_qr_request(&c, &token, "Asha", "9000000001", vec![QrLine { item_id: item(&c, "S01"), qty: 2, note: "no onion".into(), opts: vec![] }]).unwrap();
        let reqs = list_qr_requests(&c).unwrap();
        assert_eq!(reqs.len(), 1);
        let k = accept_qr_request(&mut c, reqs[0].id).unwrap().unwrap();
        assert_eq!(k.table, "Table T3");
        assert_eq!(k.lines[0], ("Veg Sandwich".to_string(), 2, "no onion".to_string()));
        assert!(accept_qr_request(&mut c, reqs[0].id).is_err());
        assert!(list_qr_requests(&c).unwrap().is_empty());
    }

    #[test]
    fn hotel_stay_with_room_service() {
        let mut c = setup();
        let r101: i64 = c.query_row("SELECT id FROM hrc_rooms WHERE no='101'", [], |r| r.get(0)).unwrap();
        let s = check_in(&mut c, CheckIn { room_id: r101, guest: "Dr. Saxena".into(), phone: "9415033671".into(), id_proof: "Aadhaar 4821".into(), guests: 2, nights: 2, advance: 300000, id_type: String::new(), address: String::new(), resv_id: None, rate: 0, reg: None }).unwrap();
        assert!(check_in(&mut c, CheckIn { room_id: r101, guest: "X".into(), phone: "".into(), id_proof: "".into(), guests: 1, nights: 1, advance: 0, id_type: String::new(), address: String::new(), resv_id: None, rate: 0, reg: None }).is_err());
        let o = room_service_order(&mut c, s).unwrap();
        let it_c02 = item(&c, "C02"); add_item(&mut c, o, it_c02, 2, "", &[]).unwrap();
        let bill = check_out(&mut c, CheckOut { stay_id: s, nights: 2, mode: "Card".into(), discount: 0, split: vec![] }).unwrap();
        // 2 × 2200 + 2 × 90 = 4580, GST 5% = 229 → 4809
        assert_eq!(bill.total, 480900);
        let room = list_rooms(&c).unwrap().into_iter().find(|r| r.id == r101).unwrap();
        assert_eq!(room.status, "cleaning");
    }

    #[test]
    fn indian_number_format() {
        assert_eq!(rupees(123456789), "12,34,567.89");
        assert_eq!(rupees(46200), "462");
        assert_eq!(clean_phone("98765 43210"), "919876543210");
    }
}

/// KOT for a counter / takeaway order (no table): numbered with the other KOTs, sent to the kitchen
/// WhatsApp; the caller prints it. Returns the KOT and its print data.
pub fn counter_kot(conn: &mut Connection, lines: &[db::NewLine], customer: &str) -> Res<(Kot, Vec<(String, Vec<u8>, usize)>)> {
    let lines: Vec<&db::NewLine> = lines.iter().filter(|l| l.qty > 0).collect();
    if lines.is_empty() {
        return Err("Nothing new to send to the kitchen".into());
    }
    let tx = conn.transaction().map_err(e)?;
    let sts = stations(&db::get_settings(&tx)?);
    let mut rows = vec![];
    let mut at = vec![];
    for l in &lines {
        let item = get_item(&tx, l.item_id)?;
        let (name, ..) = crate::options::priced(&tx, &item, &l.opts)?;
        rows.push((name, l.qty, kitchen_note(&tx, l.item_id, "")));
        at.push(station_of(&tx, &sts, l.item_id));
    }
    let no = next_seq(&tx, "kot_seq")?;
    let customer = customer.trim();
    let place = if customer.is_empty() || customer == "Walk-in Customer" { "Counter".to_string() } else { format!("Counter - {customer}") };
    let k = Kot { no, table: place.clone(), created_at: now_iso(), lines: rows.clone(), stations: at };
    queue_kitchen_whatsapp(&tx, &k)?;
    log_kot(&tx, &k)?;
    db::audit(&tx, "counter_kot", &format!("#{no}"))?;
    tx.commit().map_err(e)?;
    let jobs = crate::print::kot_jobs(conn, no)?;
    Ok((k, jobs))
}

// ---------------------------------------------------------------- kitchen display

#[derive(Serialize, Debug)]
pub struct KdsLine {
    pub name: String,
    pub qty: i64,
    pub note: String,
    pub station: String,
}

#[derive(Serialize, Debug)]
pub struct KdsKot {
    pub no: i64,
    pub place: String,
    pub at: String,
    pub user: String,
    pub lines: Vec<KdsLine>,
    /// station → ready | served (a station not listed is still cooking)
    pub status: std::collections::BTreeMap<String, String>,
}

/// Lines of a logged KOT with their station (older KOTs, logged before stations, are all "Kitchen").
pub fn kot_log_lines(items: &str, lines: &str) -> Vec<KdsLine> {
    if let Ok(v) = serde_json::from_str::<Vec<(String, i64, String, String)>>(lines) {
        return v.into_iter().map(|(name, qty, note, station)| KdsLine { name, qty, note, station }).collect();
    }
    items
        .split(", ")
        .filter_map(|p| p.split_once(" x ").map(|(q, n)| KdsLine { name: n.to_string(), qty: q.trim().parse().unwrap_or(1), note: String::new(), station: MAIN_STATION.into() }))
        .collect()
}

/// KOTs of a period for the kitchen display, newest first, with what each station has done.
pub fn kds(conn: &Connection, from: &str, to: &str) -> Res<Vec<KdsKot>> {
    let mut st = conn
        .prepare("SELECT no, place, created_at, items, user, lines FROM kot_log WHERE substr(created_at,1,10) BETWEEN ?1 AND ?2 ORDER BY id DESC LIMIT 500")
        .map_err(e)?;
    let raw: Vec<(i64, String, String, String, String, String)> =
        st.query_map(params![from, to], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    drop(st);
    let mut out = vec![];
    let mut ss = conn.prepare("SELECT station, status FROM kot_status WHERE no=?1").map_err(e)?;
    for (no, place, at, items, user, lines) in raw {
        let status = ss.query_map(params![no], |r| Ok((r.get(0)?, r.get(1)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
        out.push(KdsKot { no, place, at, user, lines: kot_log_lines(&items, &lines), status });
    }
    Ok(out)
}

/// Kitchen display: a station marks its part of a KOT ready, served, or back to cooking ("").
pub fn set_kot_status(conn: &Connection, no: i64, station: &str, status: &str) -> Res<()> {
    let station = station.trim();
    if station.is_empty() || station.len() > 40 {
        return Err("Choose the station".into());
    }
    match status {
        "" => {
            conn.execute("DELETE FROM kot_status WHERE no=?1 AND station=?2", params![no, station]).map_err(e)?;
        }
        "ready" | "served" => {
            conn.execute(
                "INSERT INTO kot_status(no, station, status, at) VALUES (?1,?2,?3,?4) ON CONFLICT(no, station) DO UPDATE SET status=excluded.status, at=excluded.at",
                params![no, station, status, now_iso()],
            )
            .map_err(e)?;
        }
        _ => return Err("Unknown KOT status".into()),
    }
    Ok(())
}

#[cfg(test)]
mod station_tests {
    use super::*;


    /// Kitchen stations: a KOT prints one slip per station on its printer; the kitchen display marks ready / served.
    #[test]
    fn stations_split_kot() {
        let mut c = Connection::open_in_memory().unwrap();
        db::migrate_for_tests(&c);
        seed(&mut c, false).unwrap();
        let bev: i64 = c.query_row("SELECT id FROM items WHERE cat='Beverages' AND kind='menu' LIMIT 1", [], |r| r.get(0)).unwrap();
        let food: i64 = c.query_row("SELECT id FROM items WHERE cat!='Beverages' AND kind='menu' LIMIT 1", [], |r| r.get(0)).unwrap();
        let t: i64 = c.query_row("SELECT id FROM hrc_tables LIMIT 1", [], |r| r.get(0)).unwrap();
        let o = open_table(&mut c, t, 2).unwrap();
        add_item(&mut c, o, bev, 1, "", &[]).unwrap();
        add_item(&mut c, o, food, 2, "", &[]).unwrap();
        let k = send_kot(&mut c, o).unwrap().unwrap();
        assert_eq!(crate::print::kot_jobs(&c, k.no).unwrap().len(), 1, "no stations: one slip");
        db::save_settings(&mut c, [("kot_stations".to_string(), r#"[{"name":"Bar","printer":"IP:10.0.0.9","cats":["beverages"]}]"#.to_string())].into()).unwrap();
        let jobs = crate::print::kot_jobs(&c, k.no).unwrap();
        assert_eq!(jobs.len(), 2);
        assert!(jobs.iter().any(|j| j.0 == "IP:10.0.0.9"));
        let (k2, jobs2) = counter_kot(&mut c, &[db::NewLine { item_id: bev, qty: 1, opts: vec![] }, db::NewLine { item_id: food, qty: 1, opts: vec![] }], "").unwrap();
        assert_eq!(jobs2.len(), 2);
        assert_eq!(k2.stations, vec!["Bar".to_string(), MAIN_STATION.to_string()]);
        let day = db::today();
        let list = kds(&c, &day, &day).unwrap();
        assert_eq!(list[0].no, k2.no);
        assert_eq!(list[0].lines[0].station, "Bar");
        set_kot_status(&c, k2.no, "Bar", "ready").unwrap();
        assert!(set_kot_status(&c, k2.no, "Bar", "eaten").is_err());
        assert_eq!(kds(&c, &day, &day).unwrap()[0].status.get("Bar").map(String::as_str), Some("ready"));
        set_kot_status(&c, k2.no, "Bar", "").unwrap();
        assert!(kds(&c, &day, &day).unwrap()[0].status.is_empty());
    }
}
