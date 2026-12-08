//! Database layer — SQLite bundled inside the app.
//! Rules: money is always integer paise. Every table has uid (UUID v7), updated_at, deleted_at for cloud sync.

use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

pub type Res<T> = Result<T, String>;

pub fn e<E: std::fmt::Display>(err: E) -> String {
    err.to_string()
}

/// Opens the database with fast and safe settings.
pub fn open(path: &Path) -> Res<Connection> {
    let conn = Connection::open(path).map_err(e)?;
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;      -- readers keep working while a bill is saved
         PRAGMA synchronous = NORMAL;    -- safe and fast with WAL
         PRAGMA foreign_keys = ON;
         PRAGMA busy_timeout = 5000;
         PRAGMA temp_store = MEMORY;
         PRAGMA cache_size = -16000;     -- ~16 MB cache",
    )
    .map_err(e)?;
    migrate(&conn)?;
    Ok(conn)
}

/// Versioned migrations. Existing data is never broken: new steps are only appended.
const MIGRATIONS: &[&str] = &[
    // v1 — base schema
    "CREATE TABLE settings (
        key   TEXT PRIMARY KEY,
        value TEXT NOT NULL
     );
     CREATE TABLE items (
        id         INTEGER PRIMARY KEY,
        uid        TEXT NOT NULL UNIQUE,
        code       TEXT NOT NULL UNIQUE,
        name       TEXT NOT NULL,
        hsn        TEXT NOT NULL DEFAULT '',
        cat        TEXT NOT NULL DEFAULT 'Grocery',
        price      INTEGER NOT NULL CHECK (price >= 0),   -- paise, before GST
        gst        INTEGER NOT NULL DEFAULT 0,            -- percent
        stock      INTEGER NOT NULL DEFAULT 0,
        updated_at TEXT NOT NULL,
        deleted_at TEXT
     );
     CREATE TABLE bills (
        id         INTEGER PRIMARY KEY,
        uid        TEXT NOT NULL UNIQUE,
        no         TEXT NOT NULL UNIQUE,
        customer   TEXT NOT NULL,
        mode       TEXT NOT NULL CHECK (mode IN ('Cash','UPI','Card','Credit')),
        subtotal   INTEGER NOT NULL,
        discount   INTEGER NOT NULL DEFAULT 0,
        gst        INTEGER NOT NULL DEFAULT 0,
        round_off  INTEGER NOT NULL DEFAULT 0,
        total      INTEGER NOT NULL,
        day        TEXT NOT NULL,      -- YYYY-MM-DD (local), for reports
        created_at TEXT NOT NULL,      -- ISO time
        synced     INTEGER NOT NULL DEFAULT 0,
        updated_at TEXT NOT NULL,
        deleted_at TEXT
     );
     CREATE TABLE bill_lines (
        id      INTEGER PRIMARY KEY,
        bill_id INTEGER NOT NULL REFERENCES bills(id),
        item_id INTEGER NOT NULL REFERENCES items(id),
        name    TEXT NOT NULL,
        qty     INTEGER NOT NULL CHECK (qty > 0),
        price   INTEGER NOT NULL,
        gst     INTEGER NOT NULL,
        amount  INTEGER NOT NULL
     );
     -- Running credit balance: one row per customer, so the dashboard stays instant even at 1 crore bills.
     CREATE TABLE credit_balances (
        customer   TEXT PRIMARY KEY,
        amount     INTEGER NOT NULL DEFAULT 0,
        updated_at TEXT NOT NULL
     );
     -- indexes keep search fast even at 1 crore bills
     -- (day, mode, total) covering index: day/month reports never touch the table
     CREATE INDEX idx_bills_day      ON bills(day, mode, total) WHERE deleted_at IS NULL;
     CREATE INDEX idx_bills_customer ON bills(customer);
     CREATE INDEX idx_bills_unsynced ON bills(synced) WHERE synced = 0;
     CREATE INDEX idx_lines_bill     ON bill_lines(bill_id);
     CREATE INDEX idx_lines_item     ON bill_lines(item_id);
     CREATE INDEX idx_items_name     ON items(name);",
    // v2 — HoReCa: menu flags, tables, orders, KOTs, QR requests, rooms, stays, WhatsApp outbox
    "ALTER TABLE items ADD COLUMN kind TEXT NOT NULL DEFAULT 'goods';       -- goods | menu | service
     ALTER TABLE items ADD COLUMN veg INTEGER NOT NULL DEFAULT 1;
     ALTER TABLE items ADD COLUMN track_stock INTEGER NOT NULL DEFAULT 1;
     ALTER TABLE bills ADD COLUMN phone TEXT NOT NULL DEFAULT '';
     ALTER TABLE bills ADD COLUMN source TEXT NOT NULL DEFAULT 'counter';   -- counter | table | room
     ALTER TABLE bills ADD COLUMN user TEXT NOT NULL DEFAULT '';           -- cashier who saved it
     CREATE TABLE hrc_tables (
        id         INTEGER PRIMARY KEY,
        uid        TEXT NOT NULL UNIQUE,
        name       TEXT NOT NULL UNIQUE,
        area       TEXT NOT NULL DEFAULT 'Ground',
        seats      INTEGER NOT NULL DEFAULT 4,
        qr_token   TEXT NOT NULL UNIQUE,
        sort       INTEGER NOT NULL DEFAULT 0,
        updated_at TEXT NOT NULL,
        deleted_at TEXT
     );
     CREATE TABLE hrc_rooms (
        id         INTEGER PRIMARY KEY,
        uid        TEXT NOT NULL UNIQUE,
        no         TEXT NOT NULL UNIQUE,
        type       TEXT NOT NULL,
        rate       INTEGER NOT NULL,              -- paise per night, before GST
        gst        INTEGER NOT NULL DEFAULT 5,
        status     TEXT NOT NULL DEFAULT 'ready' CHECK (status IN ('ready','cleaning','blocked')),
        updated_at TEXT NOT NULL,
        deleted_at TEXT
     );
     CREATE TABLE hrc_stays (
        id          INTEGER PRIMARY KEY,
        uid         TEXT NOT NULL UNIQUE,
        room_id     INTEGER NOT NULL REFERENCES hrc_rooms(id),
        guest       TEXT NOT NULL,
        phone       TEXT NOT NULL DEFAULT '',
        id_proof    TEXT NOT NULL DEFAULT '',
        guests      INTEGER NOT NULL DEFAULT 1,
        nights      INTEGER NOT NULL DEFAULT 1,
        advance     INTEGER NOT NULL DEFAULT 0,
        check_in    TEXT NOT NULL,
        check_out   TEXT,
        status      TEXT NOT NULL DEFAULT 'in' CHECK (status IN ('in','out')),
        bill_id     INTEGER REFERENCES bills(id),
        updated_at  TEXT NOT NULL
     );
     CREATE UNIQUE INDEX idx_one_stay_per_room ON hrc_stays(room_id) WHERE status = 'in';
     CREATE TABLE hrc_orders (
        id         INTEGER PRIMARY KEY,
        uid        TEXT NOT NULL UNIQUE,
        table_id   INTEGER REFERENCES hrc_tables(id),
        stay_id    INTEGER REFERENCES hrc_stays(id),
        status     TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open','billed','cancelled')),
        guests     INTEGER NOT NULL DEFAULT 1,
        customer   TEXT NOT NULL DEFAULT '',
        phone      TEXT NOT NULL DEFAULT '',
        bill_id    INTEGER REFERENCES bills(id),
        opened_at  TEXT NOT NULL,
        closed_at  TEXT,
        updated_at TEXT NOT NULL,
        CHECK ((table_id IS NULL) <> (stay_id IS NULL))
     );
     CREATE UNIQUE INDEX idx_one_open_order_per_table ON hrc_orders(table_id) WHERE status = 'open' AND table_id IS NOT NULL;
     CREATE INDEX idx_orders_stay ON hrc_orders(stay_id) WHERE stay_id IS NOT NULL;
     CREATE TABLE hrc_kots (
        id         INTEGER PRIMARY KEY,
        no         INTEGER NOT NULL,
        order_id   INTEGER NOT NULL REFERENCES hrc_orders(id),
        created_at TEXT NOT NULL
     );
     CREATE TABLE hrc_order_lines (
        id         INTEGER PRIMARY KEY,
        order_id   INTEGER NOT NULL REFERENCES hrc_orders(id),
        item_id    INTEGER NOT NULL REFERENCES items(id),
        name       TEXT NOT NULL,
        qty        INTEGER NOT NULL CHECK (qty > 0),
        price      INTEGER NOT NULL,
        gst        INTEGER NOT NULL,
        note       TEXT NOT NULL DEFAULT '',
        source     TEXT NOT NULL DEFAULT 'pos',   -- pos | qr
        kot_id     INTEGER REFERENCES hrc_kots(id),
        void       INTEGER NOT NULL DEFAULT 0,
        created_at TEXT NOT NULL
     );
     CREATE INDEX idx_order_lines_order ON hrc_order_lines(order_id);
     CREATE TABLE hrc_qr_requests (
        id         INTEGER PRIMARY KEY,
        uid        TEXT NOT NULL UNIQUE,
        table_id   INTEGER NOT NULL REFERENCES hrc_tables(id),
        name       TEXT NOT NULL DEFAULT '',
        phone      TEXT NOT NULL DEFAULT '',
        lines      TEXT NOT NULL,                 -- JSON [{item_id, qty, note}]
        status     TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending','accepted','rejected')),
        created_at TEXT NOT NULL,
        decided_at TEXT
     );
     CREATE INDEX idx_qr_pending ON hrc_qr_requests(status) WHERE status = 'pending';
     CREATE TABLE wa_outbox (
        id         INTEGER PRIMARY KEY,
        to_number  TEXT NOT NULL,
        body       TEXT NOT NULL,
        kind       TEXT NOT NULL,                 -- kot | bill | test
        status     TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending','sent','failed')),
        attempts   INTEGER NOT NULL DEFAULT 0,
        last_error TEXT NOT NULL DEFAULT '',
        created_at TEXT NOT NULL,
        sent_at    TEXT
     );
     CREATE INDEX idx_wa_pending ON wa_outbox(status) WHERE status = 'pending';
     CREATE TABLE audit_log (
        id     INTEGER PRIMARY KEY,
        at     TEXT NOT NULL,
        action TEXT NOT NULL,
        detail TEXT NOT NULL DEFAULT '',
        user   TEXT NOT NULL DEFAULT ''
     );
     CREATE TABLE users (
        id         INTEGER PRIMARY KEY,
        uid        TEXT NOT NULL UNIQUE,
        phone      TEXT NOT NULL UNIQUE,          -- login id = mobile number
        name       TEXT NOT NULL,
        role       TEXT NOT NULL CHECK (role IN ('owner','manager','cashier')),
        pin_hash   TEXT NOT NULL,
        active     INTEGER NOT NULL DEFAULT 1,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL
     );",
];

#[cfg(test)]
pub fn migrate_for_tests(conn: &Connection) {
    migrate(conn).unwrap();
}

fn migrate(conn: &Connection) -> Res<()> {
    let current: usize = conn
        .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
        .map_err(e)? as usize;
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(current) {
        let tx = conn.unchecked_transaction().map_err(e)?;
        tx.execute_batch(sql).map_err(e)?;
        tx.execute_batch(&format!("PRAGMA user_version = {}", i + 1)).map_err(e)?;
        tx.commit().map_err(e)?;
    }
    Ok(())
}

pub fn now_iso() -> String {
    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%.3f%:z").to_string()
}

pub fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

pub fn uid() -> String {
    uuid::Uuid::now_v7().to_string()
}

// ---------------------------------------------------------------- settings

pub fn get_settings(conn: &Connection) -> Res<HashMap<String, String>> {
    let mut st = conn.prepare("SELECT key, value FROM settings").map_err(e)?;
    let rows = st
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(e)?
        .collect::<Result<HashMap<String, String>, _>>()
        .map_err(e)?;
    Ok(rows)
}

pub fn save_settings(conn: &mut Connection, values: HashMap<String, String>) -> Res<()> {
    let tx = conn.transaction().map_err(e)?;
    for (k, v) in values {
        tx.execute(
            "INSERT INTO settings(key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![k, v],
        )
        .map_err(e)?;
    }
    tx.commit().map_err(e)
}

// ---------------------------------------------------------------- items

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Item {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub hsn: String,
    pub cat: String,
    pub price: i64,
    pub gst: i64,
    pub stock: i64,
    pub kind: String,
    pub veg: bool,
    pub track_stock: bool,
}

pub const ITEM_COLS: &str = "id, code, name, hsn, cat, price, gst, stock, kind, veg, track_stock";

pub fn item_from_row(r: &rusqlite::Row) -> rusqlite::Result<Item> {
    Ok(Item {
        id: r.get(0)?,
        code: r.get(1)?,
        name: r.get(2)?,
        hsn: r.get(3)?,
        cat: r.get(4)?,
        price: r.get(5)?,
        gst: r.get(6)?,
        stock: r.get(7)?,
        kind: r.get(8)?,
        veg: r.get::<_, i64>(9)? == 1,
        track_stock: r.get::<_, i64>(10)? == 1,
    })
}

/// Sellable items (goods and menu). Hidden service items such as room charges are excluded.
pub fn list_items(conn: &Connection) -> Res<Vec<Item>> {
    let mut st = conn
        .prepare(&format!("SELECT {ITEM_COLS} FROM items WHERE deleted_at IS NULL AND kind != 'service' ORDER BY cat, name"))
        .map_err(e)?;
    let items = st.query_map([], item_from_row).map_err(e)?.collect::<Result<Vec<_>, _>>().map_err(e)?;
    Ok(items)
}

pub fn get_item(conn: &Connection, id: i64) -> Res<Item> {
    conn.query_row(&format!("SELECT {ITEM_COLS} FROM items WHERE id = ?1 AND deleted_at IS NULL"), params![id], item_from_row)
        .map_err(|_| format!("Item {id} not found"))
}

#[derive(Deserialize, Debug)]
pub struct ItemInput {
    pub id: Option<i64>,
    pub name: String,
    pub cat: String,
    pub price: i64,
    pub gst: i64,
    pub veg: bool,
    pub kind: String,
    pub code: Option<String>,
}

/// Add or edit an item (used by the Menu screen).
pub fn save_item(conn: &Connection, it: ItemInput) -> Res<Item> {
    let name = it.name.trim();
    if name.is_empty() || name.len() > 80 {
        return Err("Item name is required (max 80 characters)".into());
    }
    if it.price < 0 || it.price > 100_000_000 {
        return Err("Price is out of range".into());
    }
    if ![0, 5, 12, 18, 28].contains(&it.gst) {
        return Err("GST must be 0, 5, 12, 18 or 28".into());
    }
    let kind = if it.kind == "menu" { "menu" } else { "goods" };
    let track = if kind == "menu" { 0 } else { 1 };
    let now = now_iso();
    match it.id {
        Some(id) => {
            conn.execute(
                "UPDATE items SET name=?1, cat=?2, price=?3, gst=?4, veg=?5, updated_at=?6 WHERE id=?7 AND deleted_at IS NULL",
                params![name, it.cat.trim(), it.price, it.gst, it.veg as i64, now, id],
            )
            .map_err(e)?;
            get_item(conn, id)
        }
        None => {
            let code = it.code.filter(|c| !c.trim().is_empty()).unwrap_or_else(|| format!("M{}", &uid()[24..32]));
            conn.execute(
                "INSERT INTO items(uid, code, name, cat, price, gst, stock, kind, veg, track_stock, updated_at) VALUES (?1,?2,?3,?4,?5,?6,0,?7,?8,?9,?10)",
                params![uid(), code.trim(), name, it.cat.trim(), it.price, it.gst, kind, it.veg as i64, track, now],
            )
            .map_err(|err| if err.to_string().contains("UNIQUE") { "That code is already used".to_string() } else { err.to_string() })?;
            get_item(conn, conn.last_insert_rowid())
        }
    }
}

pub fn delete_item(conn: &Connection, id: i64) -> Res<()> {
    conn.execute("UPDATE items SET deleted_at = ?1, updated_at = ?1 WHERE id = ?2", params![now_iso(), id]).map_err(e)?;
    Ok(())
}

/// Starter items on first run (the client adds their own items later).
pub fn seed_items(conn: &mut Connection) -> Res<()> {
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM items", [], |r| r.get(0)).map_err(e)?;
    if count > 0 {
        return Ok(());
    }
    let rows: &[(&str, &str, &str, &str, i64, i64, i64)] = &[
        ("R101", "Basmati Rice 5kg", "1006", "Grocery", 54000, 5, 42),
        ("G201", "Amul Ghee 1L", "0405", "Dairy", 62000, 12, 18),
        ("S301", "Tata Salt 1kg", "2501", "Grocery", 2800, 0, 120),
        ("D401", "Surf Excel 2kg", "3402", "Home Care", 39800, 18, 6),
        ("B501", "Parle-G Family Pack", "1905", "Snacks", 8500, 18, 64),
        ("O601", "Fortune Mustard Oil 1L", "1514", "Grocery", 17500, 5, 3),
        ("T701", "Tata Tea Gold 500g", "0902", "Grocery", 31000, 5, 25),
        ("A801", "Aashirvaad Atta 10kg", "1101", "Grocery", 46500, 0, 14),
        ("C901", "Colgate Strong Teeth 200g", "3306", "Personal", 11800, 18, 2),
        ("M110", "Maggi Noodles 12 Pack", "1902", "Snacks", 16800, 12, 30),
    ];
    let tx = conn.transaction().map_err(e)?;
    let now = now_iso();
    for (code, name, hsn, cat, price, gst, stock) in rows {
        tx.execute(
            "INSERT INTO items(uid, code, name, hsn, cat, price, gst, stock, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![uid(), code, name, hsn, cat, price, gst, stock, now],
        )
        .map_err(e)?;
    }
    tx.commit().map_err(e)
}

// ---------------------------------------------------------------- bills

#[derive(Serialize, Clone, Debug)]
pub struct BillSummary {
    pub no: String,
    pub customer: String,
    pub mode: String,
    pub total: i64,
    pub created_at: String,
    pub synced: bool,
}

#[derive(Deserialize, Debug)]
pub struct NewLine {
    pub item_id: i64,
    pub qty: i64,
}

#[derive(Deserialize, Debug)]
pub struct NewBill {
    pub customer: String,
    #[serde(default)]
    pub phone: Option<String>,
    pub mode: String,
    pub discount: i64, // paise
    pub lines: Vec<NewLine>,
}

#[derive(Debug, PartialEq)]
pub struct Totals {
    pub subtotal: i64,
    pub discount: i64,
    pub gst: i64,
    pub round_off: i64,
    pub total: i64,
}

/// Bill totals. Discount applies before GST (it reduces taxable value). Total rounds to the nearest rupee.
/// Takes a list of (price paise, qty, gst%).
pub fn compute_totals(lines: &[(i64, i64, i64)], discount: i64) -> Totals {
    let subtotal: i64 = lines.iter().map(|(p, q, _)| p * q).sum();
    let discount = discount.clamp(0, subtotal);
    let factor = if subtotal > 0 { (subtotal - discount) as f64 / subtotal as f64 } else { 0.0 };
    let gst_raw: f64 = lines.iter().map(|(p, q, g)| (p * q) as f64 * *g as f64 / 100.0).sum();
    let gst = (gst_raw * factor).round() as i64;
    let raw = subtotal - discount + gst;
    let total = ((raw as f64) / 100.0).round() as i64 * 100;
    Totals { subtotal, discount, gst, round_off: total - raw, total }
}

pub fn next_no(tx: &Transaction) -> Res<String> {
    let last: Option<String> = tx
        .query_row("SELECT value FROM settings WHERE key = 'bill_seq'", [], |r| r.get(0))
        .optional()
        .map_err(e)?;
    let n = last.and_then(|v| v.parse::<i64>().ok()).unwrap_or(0) + 1;
    tx.execute(
        "INSERT INTO settings(key, value) VALUES ('bill_seq', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![n.to_string()],
    )
    .map_err(e)?;
    Ok(format!("INV-{:05}", n))
}

pub fn peek_next_no(conn: &Connection) -> Res<String> {
    let last: Option<String> = conn
        .query_row("SELECT value FROM settings WHERE key = 'bill_seq'", [], |r| r.get(0))
        .optional()
        .map_err(e)?;
    let n = last.and_then(|v| v.parse::<i64>().ok()).unwrap_or(0) + 1;
    Ok(format!("INV-{:05}", n))
}

/// A priced bill line. Price and GST always come from the database, never from the screen.
#[derive(Debug, Clone)]
pub struct PricedLine {
    pub item_id: i64,
    pub name: String,
    pub qty: i64,
    pub price: i64,
    pub gst: i64,
    pub track_stock: bool,
}

/// Writes one bill inside an existing transaction: bill + lines + stock + credit ledger.
pub fn insert_bill(
    tx: &Transaction,
    customer: &str,
    phone: &str,
    mode: &str,
    source: &str,
    lines: &[PricedLine],
    discount: i64,
) -> Res<(i64, BillSummary)> {
    if lines.is_empty() {
        return Err("The bill has no items".into());
    }
    if !["Cash", "UPI", "Card", "Credit"].contains(&mode) {
        return Err("Invalid payment mode".into());
    }
    let t = compute_totals(&lines.iter().map(|l| (l.price, l.qty, l.gst)).collect::<Vec<_>>(), discount);
    let no = next_no(tx)?;
    let now = now_iso();
    let customer = if customer.trim().is_empty() { "Walk-in Customer".to_string() } else { customer.trim().to_string() };
    tx.execute(
        "INSERT INTO bills(uid, no, customer, mode, subtotal, discount, gst, round_off, total, day, created_at, updated_at, phone, source, user)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?11,?12,?13,?14)",
        params![uid(), no, customer, mode, t.subtotal, t.discount, t.gst, t.round_off, t.total, today(), now, phone.trim(), source, current_user()],
    )
    .map_err(e)?;
    let bill_id = tx.last_insert_rowid();
    for l in lines {
        tx.execute(
            "INSERT INTO bill_lines(bill_id, item_id, name, qty, price, gst, amount) VALUES (?1,?2,?3,?4,?5,?6,?7)",
            params![bill_id, l.item_id, l.name, l.qty, l.price, l.gst, l.price * l.qty],
        )
        .map_err(e)?;
        if l.track_stock {
            tx.execute("UPDATE items SET stock = stock - ?1, updated_at = ?2 WHERE id = ?3", params![l.qty, now, l.item_id])
                .map_err(e)?;
        }
    }
    if mode == "Credit" {
        tx.execute(
            "INSERT INTO credit_balances(customer, amount, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(customer) DO UPDATE SET amount = amount + excluded.amount, updated_at = excluded.updated_at",
            params![customer, t.total, now],
        )
        .map_err(e)?;
    }
    Ok((bill_id, BillSummary { no, customer, mode: mode.to_string(), total: t.total, created_at: now, synced: false }))
}

/// Counter bill. One bill = one transaction: bill + lines + stock + credit. A power cut never leaves a half-saved bill.
pub fn save_bill(conn: &mut Connection, input: NewBill) -> Res<BillSummary> {
    if input.lines.is_empty() {
        return Err("The bill has no items".into());
    }
    let tx = conn.transaction().map_err(e)?;
    let mut lines = Vec::with_capacity(input.lines.len());
    for l in &input.lines {
        if l.qty <= 0 || l.qty > 10_000 {
            return Err("Quantity must be between 1 and 10,000".into());
        }
        let item = get_item(&tx, l.item_id)?;
        lines.push(PricedLine { item_id: item.id, name: item.name, qty: l.qty, price: item.price, gst: item.gst, track_stock: item.track_stock });
    }
    let (_, bill) = insert_bill(&tx, &input.customer, input.phone.as_deref().unwrap_or(""), &input.mode, "counter", &lines, input.discount)?;
    tx.commit().map_err(e)?;
    Ok(bill)
}

/// Recent bills — always paged (limit/offset), never all at once.
pub fn list_bills(conn: &Connection, limit: i64, offset: i64) -> Res<Vec<BillSummary>> {
    let mut st = conn
        .prepare(
            "SELECT no, customer, mode, total, created_at, synced FROM bills
             WHERE deleted_at IS NULL ORDER BY id DESC LIMIT ?1 OFFSET ?2",
        )
        .map_err(e)?;
    let rows = st
        .query_map(params![limit.clamp(1, 500), offset.max(0)], |r| {
            Ok(BillSummary {
                no: r.get(0)?,
                customer: r.get(1)?,
                mode: r.get(2)?,
                total: r.get(3)?,
                created_at: r.get(4)?,
                synced: r.get::<_, i64>(5)? == 1,
            })
        })
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    Ok(rows)
}

#[derive(Serialize, Debug)]
pub struct DayTotal {
    pub day: String,
    pub amount: i64,
}

#[derive(Serialize, Debug)]
pub struct Stats {
    pub today_sales: i64,
    pub today_bills: i64,
    pub yesterday_sales: i64,
    pub credit_total: i64,
    pub credit_customers: i64,
    pub low_stock: Vec<String>,
    pub pending_sync: i64,
    pub week: Vec<DayTotal>,
    pub mix: HashMap<String, i64>,
}

pub fn stats(conn: &Connection) -> Res<Stats> {
    let today = today();
    let yesterday = (chrono::Local::now() - chrono::Duration::days(1)).format("%Y-%m-%d").to_string();
    let (today_sales, today_bills): (i64, i64) = conn
        .query_row(
            "SELECT COALESCE(SUM(total),0), COUNT(*) FROM bills WHERE day = ?1 AND deleted_at IS NULL",
            params![today],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(e)?;
    let yesterday_sales: i64 = conn
        .query_row("SELECT COALESCE(SUM(total),0) FROM bills WHERE day = ?1 AND deleted_at IS NULL", params![yesterday], |r| r.get(0))
        .map_err(e)?;
    let (credit_total, credit_customers): (i64, i64) = conn
        .query_row(
            "SELECT COALESCE(SUM(amount),0), COUNT(*) FROM credit_balances WHERE amount > 0",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(e)?;
    let pending_sync: i64 = conn
        .query_row("SELECT COUNT(*) FROM bills WHERE synced = 0", [], |r| r.get(0))
        .map_err(e)?;

    let mut st = conn
        .prepare("SELECT name FROM items WHERE stock <= 6 AND deleted_at IS NULL ORDER BY stock")
        .map_err(e)?;
    let low_stock = st.query_map([], |r| r.get(0)).map_err(e)?.collect::<Result<Vec<String>, _>>().map_err(e)?;

    let mut week = Vec::with_capacity(7);
    let mut st = conn
        .prepare("SELECT COALESCE(SUM(total),0) FROM bills WHERE day = ?1 AND deleted_at IS NULL")
        .map_err(e)?;
    for back in (0..7).rev() {
        let d = (chrono::Local::now() - chrono::Duration::days(back)).format("%Y-%m-%d").to_string();
        let amount: i64 = st.query_row(params![d], |r| r.get(0)).map_err(e)?;
        week.push(DayTotal { day: d, amount });
    }

    let mut st = conn
        .prepare("SELECT mode, COALESCE(SUM(total),0) FROM bills WHERE day >= ?1 AND deleted_at IS NULL GROUP BY mode")
        .map_err(e)?;
    let from = (chrono::Local::now() - chrono::Duration::days(29)).format("%Y-%m-%d").to_string();
    let mix = st
        .query_map(params![from], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(e)?
        .collect::<Result<HashMap<String, i64>, _>>()
        .map_err(e)?;

    Ok(Stats { today_sales, today_bills, yesterday_sales, credit_total, credit_customers, low_stock, pending_sync, week, mix })
}

/// Demo: cloud sync. The real sync server call goes here in phase 2.
pub fn mark_all_synced(conn: &Connection) -> Res<i64> {
    let n = conn.execute("UPDATE bills SET synced = 1 WHERE synced = 0", []).map_err(e)?;
    Ok(n as i64)
}

/// Number of daily backups kept. Limited so large data (1 crore bills ≈ 4 GB) does not fill the disk.
pub const KEEP_BACKUPS: usize = 7;

/// Daily backup while the app runs (SQLite online backup API). Runs on a background thread.
pub fn daily_backup(conn: &Connection, dir: &Path) -> Res<Option<String>> {
    std::fs::create_dir_all(dir).map_err(e)?;
    let name = format!("setu-{}.db", today());
    let target = dir.join(&name);
    if !target.exists() {
        // write to a .part file first and rename when complete, so a half backup never remains
        let part = dir.join(format!("{name}.part"));
        let _ = std::fs::remove_file(&part);
        let mut dst = Connection::open(&part).map_err(e)?;
        let backup = rusqlite::backup::Backup::new(conn, &mut dst).map_err(e)?;
        backup
            .run_to_completion(1024, std::time::Duration::from_millis(2), None)
            .map_err(e)?;
        drop(backup);
        drop(dst);
        std::fs::rename(&part, &target).map_err(e)?;
    }
    // remove old backups
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .map_err(e)?
        .filter_map(|f| f.ok())
        .filter(|f| {
            let n = f.file_name().to_string_lossy().to_string();
            n.starts_with("setu-") && n.ends_with(".db")
        })
        .collect();
    files.sort_by_key(|f| f.file_name());
    while files.len() > KEEP_BACKUPS {
        let old = files.remove(0);
        let _ = std::fs::remove_file(old.path());
    }
    Ok(Some(target.to_string_lossy().to_string()))
}

/// Append-only audit log for sensitive actions.
pub fn audit(conn: &Connection, action: &str, detail: &str) -> Res<()> {
    let user = current_user();
    conn.execute("INSERT INTO audit_log(at, action, detail, user) VALUES (?1,?2,?3,?4)", params![now_iso(), action, detail, user]).map_err(e)?;
    Ok(())
}

/// Name of the signed-in user, recorded on bills and in the audit log.
pub static CURRENT_USER: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

pub fn current_user() -> String {
    CURRENT_USER.lock().map(|u| u.clone()).unwrap_or_default()
}

// ---------------------------------------------------------------- WhatsApp outbox

/// Queues a WhatsApp message. The bridge sends it when WhatsApp is linked and online.
pub fn wa_queue(conn: &Connection, to: &str, body: &str, kind: &str) -> Res<()> {
    let to: String = to.chars().filter(|c| c.is_ascii_digit()).collect();
    if to.len() < 10 {
        return Err("Invalid WhatsApp number".into());
    }
    conn.execute("INSERT INTO wa_outbox(to_number, body, kind, created_at) VALUES (?1,?2,?3,?4)", params![to, body, kind, now_iso()]).map_err(e)?;
    Ok(())
}

#[derive(Serialize, Debug, Clone)]
pub struct WaMsg {
    pub id: i64,
    pub to_number: String,
    pub body: String,
    pub kind: String,
    pub status: String,
    pub attempts: i64,
    pub last_error: String,
    pub created_at: String,
}

pub fn wa_pending(conn: &Connection, limit: i64) -> Res<Vec<WaMsg>> {
    wa_list(conn, "WHERE status='pending' ORDER BY id LIMIT ?1", limit)
}

pub fn wa_recent(conn: &Connection, limit: i64) -> Res<Vec<WaMsg>> {
    wa_list(conn, "ORDER BY id DESC LIMIT ?1", limit)
}

fn wa_list(conn: &Connection, tail: &str, limit: i64) -> Res<Vec<WaMsg>> {
    let mut st = conn
        .prepare(&format!("SELECT id, to_number, body, kind, status, attempts, last_error, created_at FROM wa_outbox {tail}"))
        .map_err(e)?;
    let rows = st
        .query_map(params![limit], |r| {
            Ok(WaMsg {
                id: r.get(0)?,
                to_number: r.get(1)?,
                body: r.get(2)?,
                kind: r.get(3)?,
                status: r.get(4)?,
                attempts: r.get(5)?,
                last_error: r.get(6)?,
                created_at: r.get(7)?,
            })
        })
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    Ok(rows)
}

/// Records a send attempt. After 5 failures a message is marked failed and stops retrying.
pub fn wa_mark(conn: &Connection, id: i64, ok: bool, err: &str) -> Res<()> {
    if ok {
        conn.execute("UPDATE wa_outbox SET status='sent', sent_at=?1, attempts=attempts+1 WHERE id=?2", params![now_iso(), id]).map_err(e)?;
    } else {
        conn.execute(
            "UPDATE wa_outbox SET attempts=attempts+1, last_error=?1, status=CASE WHEN attempts+1>=5 THEN 'failed' ELSE 'pending' END WHERE id=?2",
            params![err, id],
        )
        .map_err(e)?;
    }
    Ok(())
}

pub fn wa_retry(conn: &Connection, id: i64) -> Res<()> {
    conn.execute("UPDATE wa_outbox SET status='pending', attempts=0 WHERE id=?1 AND status='failed'", params![id]).map_err(e)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn totals_match_ui() {
        // 3× Basmati (540, 5%) + Ghee (620, 12%) + Surf (398, 18%)
        let lines = [(54000, 3, 5), (62000, 1, 12), (39800, 1, 18)];
        let t = compute_totals(&lines, 5000);
        assert_eq!(t.subtotal, 263800);
        assert_eq!(t.discount, 5000);
        assert_eq!(t.gst, 22274);
        assert_eq!(t.total, 281100); // ₹2,811 — same as the demo screen
        assert_eq!(t.round_off, 26);
    }

    #[test]
    fn save_bill_updates_stock_atomically() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&conn).unwrap();
        seed_items(&mut conn).unwrap();
        let before: i64 = conn.query_row("SELECT stock FROM items WHERE code='R101'", [], |r| r.get(0)).unwrap();
        let id: i64 = conn.query_row("SELECT id FROM items WHERE code='R101'", [], |r| r.get(0)).unwrap();
        let b = save_bill(
            &mut conn,
            NewBill { customer: "".into(), phone: None, mode: "UPI".into(), discount: 0, lines: vec![NewLine { item_id: id, qty: 2 }] },
        )
        .unwrap();
        assert_eq!(b.no, "INV-00001");
        assert_eq!(b.customer, "Walk-in Customer");
        let after: i64 = conn.query_row("SELECT stock FROM items WHERE code='R101'", [], |r| r.get(0)).unwrap();
        assert_eq!(after, before - 2);
        // unknown item → nothing is saved
        let err = save_bill(
            &mut conn,
            NewBill { customer: "X".into(), phone: None, mode: "UPI".into(), discount: 0, lines: vec![NewLine { item_id: 99999, qty: 1 }] },
        );
        assert!(err.is_err());
        let bills: i64 = conn.query_row("SELECT COUNT(*) FROM bills", [], |r| r.get(0)).unwrap();
        assert_eq!(bills, 1);
        assert_eq!(peek_next_no(&conn).unwrap(), "INV-00002");
        // credit bill → added to credit_balances
        save_bill(&mut conn, NewBill { customer: "Sharma Traders".into(), phone: None, mode: "Credit".into(), discount: 0, lines: vec![NewLine { item_id: id, qty: 1 }] }).unwrap();
        let st = stats(&conn).unwrap();
        assert_eq!(st.credit_total, 56700); // 540 + 5% GST = 567
        assert_eq!(st.credit_customers, 1);
    }
}
