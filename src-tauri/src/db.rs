//! Database layer — SQLite, software ke andar.
//! Niyam: paisa hamesha integer paise mein. Har table mein uid (UUID v7), updated_at, deleted_at — cloud sync ke liye.

use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

pub type Res<T> = Result<T, String>;

fn e<E: std::fmt::Display>(err: E) -> String {
    err.to_string()
}

/// Database kholta hai aur tez + surakshit settings lagata hai.
pub fn open(path: &Path) -> Res<Connection> {
    let conn = Connection::open(path).map_err(e)?;
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;      -- save karte waqt bhi padhna chalta rahe
         PRAGMA synchronous = NORMAL;    -- WAL ke saath surakshit aur tez
         PRAGMA foreign_keys = ON;
         PRAGMA busy_timeout = 5000;
         PRAGMA temp_store = MEMORY;
         PRAGMA cache_size = -16000;     -- ~16 MB cache",
    )
    .map_err(e)?;
    migrate(&conn)?;
    Ok(conn)
}

/// Versioned migrations. Purana data kabhi nahi tootega: sirf naye steps aage judte hain.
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
        price      INTEGER NOT NULL CHECK (price >= 0),   -- paise, GST se pehle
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
        day        TEXT NOT NULL,      -- YYYY-MM-DD (local), reports ke liye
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
     -- Udhaar ka chalta khaata: har customer ki ek line. 1 crore bills ho, dashboard turant khulta hai.
     CREATE TABLE credit_balances (
        customer   TEXT PRIMARY KEY,
        amount     INTEGER NOT NULL DEFAULT 0,
        updated_at TEXT NOT NULL
     );
     -- 1 crore bills par bhi tez search ke liye indexes
     -- (day, mode, total) = covering index: din/mahine ki report table chhue bina ban jaati hai
     CREATE INDEX idx_bills_day      ON bills(day, mode, total) WHERE deleted_at IS NULL;
     CREATE INDEX idx_bills_customer ON bills(customer);
     CREATE INDEX idx_bills_unsynced ON bills(synced) WHERE synced = 0;
     CREATE INDEX idx_lines_bill     ON bill_lines(bill_id);
     CREATE INDEX idx_lines_item     ON bill_lines(item_id);
     CREATE INDEX idx_items_name     ON items(name);",
];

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

fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

fn uid() -> String {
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
}

pub fn list_items(conn: &Connection) -> Res<Vec<Item>> {
    let mut st = conn
        .prepare("SELECT id, code, name, hsn, cat, price, gst, stock FROM items WHERE deleted_at IS NULL ORDER BY name")
        .map_err(e)?;
    let items = st
        .query_map([], |r| {
            Ok(Item {
                id: r.get(0)?,
                code: r.get(1)?,
                name: r.get(2)?,
                hsn: r.get(3)?,
                cat: r.get(4)?,
                price: r.get(5)?,
                gst: r.get(6)?,
                stock: r.get(7)?,
            })
        })
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    Ok(items)
}

/// Pehli baar chalane par shuruaati items (client baad mein apne items daalega).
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

/// Bill ka hisaab. Discount GST se pehle lagta hai (taxable value ghatti hai). Total nearest rupee par.
/// (price paise, qty, gst%) ki list leta hai.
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

fn next_no(tx: &Transaction) -> Res<String> {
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

/// Ek bill ek hi transaction mein: bill + lines + stock. Beech mein bijli gayi to kuch bhi aadha save nahi hoga.
pub fn save_bill(conn: &mut Connection, input: NewBill) -> Res<BillSummary> {
    if input.lines.is_empty() {
        return Err("Bill mein koi item nahi hai".into());
    }
    if !["Cash", "UPI", "Card", "Credit"].contains(&input.mode.as_str()) {
        return Err("Galat payment mode".into());
    }
    let tx = conn.transaction().map_err(e)?;

    // Item ki keemat database se lete hain, screen se nahi — taaki koi galat rate na ghus sake
    let mut priced: Vec<(Item, i64)> = Vec::with_capacity(input.lines.len());
    for l in &input.lines {
        if l.qty <= 0 {
            return Err("Quantity 1 ya zyada honi chahiye".into());
        }
        let item = tx
            .query_row(
                "SELECT id, code, name, hsn, cat, price, gst, stock FROM items WHERE id = ?1 AND deleted_at IS NULL",
                params![l.item_id],
                |r| {
                    Ok(Item {
                        id: r.get(0)?,
                        code: r.get(1)?,
                        name: r.get(2)?,
                        hsn: r.get(3)?,
                        cat: r.get(4)?,
                        price: r.get(5)?,
                        gst: r.get(6)?,
                        stock: r.get(7)?,
                    })
                },
            )
            .map_err(|_| format!("Item {} nahi mila", l.item_id))?;
        priced.push((item, l.qty));
    }

    let t = compute_totals(
        &priced.iter().map(|(i, q)| (i.price, *q, i.gst)).collect::<Vec<_>>(),
        input.discount,
    );
    let no = next_no(&tx)?;
    let now = now_iso();
    let customer = if input.customer.trim().is_empty() { "Walk-in Customer".to_string() } else { input.customer.trim().to_string() };

    tx.execute(
        "INSERT INTO bills(uid, no, customer, mode, subtotal, discount, gst, round_off, total, day, created_at, updated_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?11)",
        params![uid(), no, customer, input.mode, t.subtotal, t.discount, t.gst, t.round_off, t.total, today(), now],
    )
    .map_err(e)?;
    let bill_id = tx.last_insert_rowid();

    for (item, qty) in &priced {
        tx.execute(
            "INSERT INTO bill_lines(bill_id, item_id, name, qty, price, gst, amount) VALUES (?1,?2,?3,?4,?5,?6,?7)",
            params![bill_id, item.id, item.name, qty, item.price, item.gst, item.price * qty],
        )
        .map_err(e)?;
        tx.execute(
            "UPDATE items SET stock = stock - ?1, updated_at = ?2 WHERE id = ?3",
            params![qty, now, item.id],
        )
        .map_err(e)?;
    }
    if input.mode == "Credit" {
        tx.execute(
            "INSERT INTO credit_balances(customer, amount, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(customer) DO UPDATE SET amount = amount + excluded.amount, updated_at = excluded.updated_at",
            params![customer, t.total, now],
        )
        .map_err(e)?;
    }
    tx.commit().map_err(e)?;

    Ok(BillSummary { no, customer, mode: input.mode, total: t.total, created_at: now, synced: false })
}

/// Recent bills — hamesha pages mein (limit/offset), kabhi saare ek saath nahi.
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

/// Demo: cloud sync. Asli sync server banne par yahan API call aayegi.
pub fn mark_all_synced(conn: &Connection) -> Res<i64> {
    let n = conn.execute("UPDATE bills SET synced = 1 WHERE synced = 0", []).map_err(e)?;
    Ok(n as i64)
}

/// Kitne roz ke backup rakhne hain. Bade data (1 crore bills ≈ 4 GB) par disk na bhare, isliye 7.
pub const KEEP_BACKUPS: usize = 7;

/// Roz ka backup — software chalte hue bhi (SQLite online backup API). Background thread mein chalta hai.
pub fn daily_backup(conn: &Connection, dir: &Path) -> Res<Option<String>> {
    std::fs::create_dir_all(dir).map_err(e)?;
    let name = format!("setu-{}.db", today());
    let target = dir.join(&name);
    if !target.exists() {
        // pehle .part file mein, poora hone par hi asli naam — aadha backup kabhi nahi bachega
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
    // purane backups hatao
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn totals_match_ui() {
        // 2× Basmati (540, 5%) + Ghee (620, 12%) + 1× Surf (398, 18%) + 1× Basmati more → 3× basmati
        let lines = [(54000, 3, 5), (62000, 1, 12), (39800, 1, 18)];
        let t = compute_totals(&lines, 5000);
        assert_eq!(t.subtotal, 263800);
        assert_eq!(t.discount, 5000);
        assert_eq!(t.gst, 22274);
        assert_eq!(t.total, 281100); // ₹2,811 — demo screen jaisa hi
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
            NewBill { customer: "".into(), mode: "UPI".into(), discount: 0, lines: vec![NewLine { item_id: id, qty: 2 }] },
        )
        .unwrap();
        assert_eq!(b.no, "INV-00001");
        assert_eq!(b.customer, "Walk-in Customer");
        let after: i64 = conn.query_row("SELECT stock FROM items WHERE code='R101'", [], |r| r.get(0)).unwrap();
        assert_eq!(after, before - 2);
        // galat item → kuch bhi save nahi
        let err = save_bill(
            &mut conn,
            NewBill { customer: "X".into(), mode: "UPI".into(), discount: 0, lines: vec![NewLine { item_id: 99999, qty: 1 }] },
        );
        assert!(err.is_err());
        let bills: i64 = conn.query_row("SELECT COUNT(*) FROM bills", [], |r| r.get(0)).unwrap();
        assert_eq!(bills, 1);
        assert_eq!(peek_next_no(&conn).unwrap(), "INV-00002");
        // udhaar bill → credit_balances mein judta hai
        save_bill(&mut conn, NewBill { customer: "Sharma Traders".into(), mode: "Credit".into(), discount: 0, lines: vec![NewLine { item_id: id, qty: 1 }] }).unwrap();
        let st = stats(&conn).unwrap();
        assert_eq!(st.credit_total, 56700); // 540 + 5% GST = 567
        assert_eq!(st.credit_customers, 1);
    }
}
