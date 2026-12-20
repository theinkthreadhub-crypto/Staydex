//! Report engine and Day Book.
//! A report = one dimension (group by) over a date range, with optional filters.
//! Dimensions and filters come from fixed lists, so no user text ever reaches SQL.

use crate::db::{self, e, Res};
use crate::horeca::rupees;
use rusqlite::{params_from_iter, Connection};
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Debug)]
pub struct ReportQuery {
    pub level: String, // "bill" | "line"
    pub dim: String,
    pub from: String, // YYYY-MM-DD
    pub to: String,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
}

#[derive(Serialize, Debug)]
pub struct ReportRow {
    pub key: String,
    pub bills: i64,
    pub qty: i64,
    pub sales: i64,
    pub avg: i64,
    pub discount: i64,
    pub gst: i64,
}

fn valid_date(d: &str) -> bool {
    d.len() == 10 && chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").is_ok()
}

fn bill_dim(dim: &str) -> Option<&'static str> {
    Some(match dim {
        "day" => "b.day",
        "month" => "substr(b.day,1,7)",
        "weekday" => "strftime('%w', b.day)",
        "hour" => "substr(b.created_at,12,2)",
        "mode" => "b.mode",
        "source" => "b.source",
        "customer" => "b.customer",
        "cashier" => "CASE WHEN b.user='' THEN '(not recorded)' ELSE b.user END",
        "table" => "COALESCE((SELECT t.name FROM hrc_orders o JOIN hrc_tables t ON t.id=o.table_id WHERE o.bill_id=b.id LIMIT 1),'(no table)')",
        "room" => "COALESCE((SELECT r.no FROM hrc_stays s JOIN hrc_rooms r ON r.id=s.room_id WHERE s.bill_id=b.id LIMIT 1),'(no room)')",
        "bill" => "b.no",
        _ => return None,
    })
}

fn line_dim(dim: &str) -> Option<&'static str> {
    Some(match dim {
        "item" => "l.name",
        "category" => "COALESCE(NULLIF(i.cat,''),'(none)')",
        "gst_rate" => "l.gst || '%'",
        "veg" => "CASE WHEN i.kind='menu' AND i.veg=0 THEN 'Non-veg' WHEN i.kind='menu' THEN 'Veg' ELSE 'Goods' END",
        "day" => "b.day",
        "month" => "substr(b.day,1,7)",
        "mode" => "CASE WHEN b.split=1 THEN 'Split' ELSE b.mode END",
        "source" => "b.source",
        _ => return None,
    })
}

fn is_time_dim(dim: &str) -> bool {
    matches!(dim, "day" | "month" | "weekday" | "hour" | "bill")
}

pub fn run(conn: &Connection, q: &ReportQuery) -> Res<Vec<ReportRow>> {
    if !valid_date(&q.from) || !valid_date(&q.to) || q.from > q.to {
        return Err("Choose a valid date range".into());
    }
    let mut args: Vec<String> = vec![q.from.clone(), q.to.clone()];
    let mut filt = String::new();
    if let Some(m) = q.mode.as_deref().filter(|m| ["Cash", "UPI", "Card", "Credit"].contains(m)) {
        args.push(m.into());
        let n = args.len();
        filt.push_str(&format!(" AND (b.mode=?{n} OR (b.split=1 AND EXISTS(SELECT 1 FROM bill_payments p WHERE p.bill_id=b.id AND p.mode=?{n})))"));
    }
    if let Some(s) = q.source.as_deref().filter(|s| ["counter", "table", "room"].contains(s)) {
        args.push(s.into());
        filt.push_str(&format!(" AND b.source=?{}", args.len()));
    }
    let order = if is_time_dim(&q.dim) { "k" } else { "sales DESC" };
    let sql = match q.level.as_str() {
        // payment mode: split bills count once in each mode they were paid with
        "bill" if q.dim == "mode" => format!(
            "SELECT k, COUNT(DISTINCT bid), 0, SUM(amt) AS sales, CAST(SUM(amt)/COUNT(*) AS INTEGER), SUM(d), SUM(g) FROM (
                SELECT b.id AS bid, b.mode AS k, b.total AS amt, b.discount AS d, b.gst AS g FROM bills b
                  WHERE b.deleted_at IS NULL AND b.split=0 AND b.day BETWEEN ?1 AND ?2{filt}
                UNION ALL
                SELECT b.id, p.mode, p.amount, 0, 0 FROM bill_payments p JOIN bills b ON b.id=p.bill_id
                  WHERE b.deleted_at IS NULL AND b.split=1 AND b.day BETWEEN ?1 AND ?2{filt}
             ) GROUP BY k ORDER BY sales DESC"
        ),
        "bill" => {
            let d = bill_dim(&q.dim).ok_or("Unknown report")?;
            format!(
                "SELECT {d} AS k, COUNT(*), 0, COALESCE(SUM(b.total),0) AS sales, CAST(COALESCE(AVG(b.total),0) AS INTEGER),
                        COALESCE(SUM(b.discount),0), COALESCE(SUM(b.gst),0)
                 FROM bills b WHERE b.deleted_at IS NULL AND b.day BETWEEN ?1 AND ?2{filt}
                 GROUP BY k ORDER BY {order} LIMIT 2000"
            )
        }
        "line" => {
            let d = line_dim(&q.dim).ok_or("Unknown report")?;
            format!(
                "SELECT {d} AS k, COUNT(DISTINCT b.id), COALESCE(SUM(l.qty),0),
                        CAST(ROUND(COALESCE(SUM(l.amount * (CASE WHEN b.subtotal>0 THEN (b.subtotal-b.discount)*1.0/b.subtotal ELSE 1 END)),0)) AS INTEGER) AS sales,
                        0, 0,
                        CAST(ROUND(COALESCE(SUM(l.amount*l.gst/100.0 * (CASE WHEN b.subtotal>0 THEN (b.subtotal-b.discount)*1.0/b.subtotal ELSE 1 END)),0)) AS INTEGER)
                 FROM bill_lines l JOIN bills b ON b.id=l.bill_id LEFT JOIN items i ON i.id=l.item_id
                 WHERE b.deleted_at IS NULL AND b.day BETWEEN ?1 AND ?2{filt}
                 GROUP BY k ORDER BY {order} LIMIT 2000"
            )
        }
        _ => return Err("Unknown report".into()),
    };
    let mut st = conn.prepare(&sql).map_err(e)?;
    let rows = st
        .query_map(params_from_iter(args.iter()), |r| {
            let key: String = r.get::<_, Option<String>>(0)?.unwrap_or_default();
            Ok(ReportRow { key, bills: r.get(1)?, qty: r.get(2)?, sales: r.get(3)?, avg: r.get(4)?, discount: r.get(5)?, gst: r.get(6)? })
        })
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    Ok(rows)
}

// ---------------------------------------------------------------- Day Book

#[derive(Serialize, Debug, Default)]
pub struct DayBook {
    pub from: String,
    pub to: String,
    pub bills: i64,
    pub sales: i64,
    pub taxable: i64,
    pub gst: i64,
    pub discount: i64,
    pub by_mode: Vec<(String, i64, i64)>,   // mode, bills, amount
    pub by_source: Vec<(String, i64, i64)>, // counter/table/room
    pub top_items: Vec<(String, i64, i64)>, // name, qty, amount
    pub first_bill: Option<String>,
    pub last_bill: Option<String>,
    pub kots: i64,
    pub cancelled_items: i64,
    pub cancelled_orders: i64,
    pub qr_accepted: i64,
    pub qr_rejected: i64,
    pub check_ins: i64,
    pub check_outs: i64,
    pub open_tables: i64,
    pub credit_outstanding: i64,
    pub income: i64,
    pub expense: i64,
    pub income_by: Vec<(String, i64, i64)>,
    pub expense_by: Vec<(String, i64, i64)>,
    pub cash_in_hand: i64,
    pub net: i64, // money received: sales − credit given + other income − expenses
    pub reservations: i64,
    /// cancelled bills (still listed, not in sales): count, amount
    pub cancelled_bills: (i64, i64),
    /// deleted wrong bills (kept as a record only): count, amount
    pub deleted_bills: (i64, i64),
}

pub fn day_book(conn: &Connection, from: &str, to: &str) -> Res<DayBook> {
    if !valid_date(from) || !valid_date(to) || from > to {
        return Err("Choose a valid date range".into());
    }
    let p = [from, to];
    let one = |sql: &str| -> Res<i64> { conn.query_row(sql, p, |r| r.get::<_, Option<i64>>(0)).map(|v| v.unwrap_or(0)).map_err(e) };
    let mut d = DayBook { from: from.into(), to: to.into(), ..Default::default() };
    let w = "deleted_at IS NULL AND day BETWEEN ?1 AND ?2";
    d.bills = one(&format!("SELECT COUNT(*) FROM bills WHERE {w}"))?;
    let two = |sql: &str| -> Res<(i64, i64)> { conn.query_row(sql, p, |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?.unwrap_or(0)))).map_err(e) };
    d.cancelled_bills = two("SELECT COUNT(*), SUM(total) FROM bills WHERE deleted_at IS NOT NULL AND hidden=0 AND day BETWEEN ?1 AND ?2")?;
    d.deleted_bills = two("SELECT COUNT(*), SUM(total) FROM bills WHERE hidden=1 AND day BETWEEN ?1 AND ?2")?;
    d.sales = one(&format!("SELECT SUM(total) FROM bills WHERE {w}"))?;
    d.gst = one(&format!("SELECT SUM(gst) FROM bills WHERE {w}"))?;
    d.discount = one(&format!("SELECT SUM(discount) FROM bills WHERE {w}"))?;
    d.taxable = one(&format!("SELECT SUM(subtotal - discount) FROM bills WHERE {w}"))?;
    let three = |sql: &str| -> Res<Vec<(String, i64, i64)>> {
        let mut st = conn.prepare(sql).map_err(e)?;
        let v = st.query_map(p, |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(e)?.collect::<Result<Vec<_>, _>>().map_err(e)?;
        Ok(v)
    };
    d.by_mode = three(&format!(
        "SELECT k, COUNT(DISTINCT bid), SUM(amt) FROM (
            SELECT id AS bid, mode AS k, total AS amt FROM bills WHERE {w} AND split=0
            UNION ALL
            SELECT b.id, p.mode, p.amount FROM bill_payments p JOIN bills b ON b.id=p.bill_id WHERE b.deleted_at IS NULL AND b.split=1 AND b.day BETWEEN ?1 AND ?2
         ) GROUP BY k ORDER BY 3 DESC"
    ))?;
    let cb = "deleted_at IS NULL AND day BETWEEN ?1 AND ?2";
    d.income = one(&format!("SELECT SUM(amount) FROM cashbook WHERE {cb} AND kind='income'"))?;
    d.expense = one(&format!("SELECT SUM(amount) FROM cashbook WHERE {cb} AND kind='expense'"))?;
    d.income_by = three(&format!("SELECT category, COUNT(*), SUM(amount) FROM cashbook WHERE {cb} AND kind='income' GROUP BY category ORDER BY 3 DESC"))?;
    d.expense_by = three(&format!("SELECT category, COUNT(*), SUM(amount) FROM cashbook WHERE {cb} AND kind='expense' GROUP BY category ORDER BY 3 DESC"))?;
    let cash_sales = d.by_mode.iter().find(|m| m.0 == "Cash").map(|m| m.2).unwrap_or(0);
    let cash_in = one(&format!("SELECT SUM(amount) FROM cashbook WHERE {cb} AND kind='income' AND mode='Cash'"))?;
    let cash_out = one(&format!("SELECT SUM(amount) FROM cashbook WHERE {cb} AND kind='expense' AND mode='Cash'"))?;
    d.cash_in_hand = cash_sales + cash_in - cash_out;
    d.net = d.sales + d.income - d.expense - d.by_mode.iter().find(|m| m.0 == "Credit").map(|m| m.2).unwrap_or(0);
    d.reservations = one("SELECT COUNT(*) FROM reservations WHERE substr(start_at,1,10) BETWEEN ?1 AND ?2 AND status IN ('booked','arrived')")?;
    d.by_source = three(&format!("SELECT source, COUNT(*), SUM(total) FROM bills WHERE {w} GROUP BY source ORDER BY 3 DESC"))?;
    d.top_items = three(
        "SELECT l.name, SUM(l.qty), SUM(l.amount) FROM bill_lines l JOIN bills b ON b.id=l.bill_id
         WHERE b.deleted_at IS NULL AND b.day BETWEEN ?1 AND ?2 AND l.name NOT LIKE 'Room %' GROUP BY l.name ORDER BY 3 DESC LIMIT 5",
    )?;
    let times: (Option<String>, Option<String>) = conn
        .query_row(&format!("SELECT MIN(created_at), MAX(created_at) FROM bills WHERE {w}"), p, |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(e)?;
    d.first_bill = times.0.map(|t| t[11..16].to_string());
    d.last_bill = times.1.map(|t| t[11..16].to_string());
    d.kots = one("SELECT COUNT(*) FROM hrc_kots WHERE created_at >= ?1 AND created_at < date(?2, '+1 day')")?;
    d.cancelled_items = one("SELECT COUNT(*) FROM audit_log WHERE action='kot_item_cancelled' AND at >= ?1 AND at < date(?2, '+1 day')")?;
    d.cancelled_orders = one("SELECT COUNT(*) FROM audit_log WHERE action='order_cancelled' AND at >= ?1 AND at < date(?2, '+1 day')")?;
    d.qr_accepted = one("SELECT COUNT(*) FROM hrc_qr_requests WHERE status='accepted' AND created_at >= ?1 AND created_at < date(?2, '+1 day')")?;
    d.qr_rejected = one("SELECT COUNT(*) FROM hrc_qr_requests WHERE status='rejected' AND created_at >= ?1 AND created_at < date(?2, '+1 day')")?;
    d.check_ins = one("SELECT COUNT(*) FROM hrc_stays WHERE substr(check_in,1,10) BETWEEN ?1 AND ?2")?;
    d.check_outs = one("SELECT COUNT(*) FROM hrc_stays WHERE substr(check_out,1,10) BETWEEN ?1 AND ?2")?;
    d.open_tables = conn.query_row("SELECT COUNT(*) FROM hrc_orders WHERE status='open' AND table_id IS NOT NULL", [], |r| r.get(0)).map_err(e)?;
    d.credit_outstanding = conn.query_row("SELECT COALESCE(SUM(amount),0) FROM credit_balances WHERE amount>0", [], |r| r.get(0)).map_err(e)?;
    Ok(d)
}

pub fn day_book_text(conn: &Connection, d: &DayBook) -> Res<String> {
    let s = db::get_settings(conn)?;
    let period = if d.from == d.to { d.from.clone() } else { format!("{} to {}", d.from, d.to) };
    let mut t = format!("*Day Book · {}*\n{}\n\n", s.get("shop_name").cloned().unwrap_or_default(), period);
    t.push_str(&format!("*Sales ₹{}* · {} bills\n", rupees(d.sales), d.bills));
    t.push_str(&format!("Taxable ₹{} · GST ₹{} · Discount ₹{}\n", rupees(d.taxable), rupees(d.gst), rupees(d.discount)));
    if d.cancelled_bills.0 + d.deleted_bills.0 > 0 {
        t.push_str(&format!(
            "Billed ₹{} · Cancelled ₹{} ({}) · Deleted ₹{} ({})\n",
            rupees(d.sales + d.cancelled_bills.1 + d.deleted_bills.1),
            rupees(d.cancelled_bills.1),
            d.cancelled_bills.0,
            rupees(d.deleted_bills.1),
            d.deleted_bills.0
        ));
    }
    if let (Some(a), Some(b)) = (&d.first_bill, &d.last_bill) {
        t.push_str(&format!("First bill {a} · Last bill {b}\n"));
    }
    if !d.by_mode.is_empty() {
        t.push_str("\n*Payments*\n");
        for (m, n, a) in &d.by_mode {
            t.push_str(&format!("{}: ₹{} ({n})\n", if m == "Credit" { "Due" } else { m.as_str() }, rupees(*a)));
        }
    }
    if d.income > 0 || d.expense > 0 {
        t.push_str(&format!("\n*Other income ₹{}*\n", rupees(d.income)));
        for (c, _, a) in &d.income_by {
            t.push_str(&format!("{c}: ₹{}\n", rupees(*a)));
        }
        t.push_str(&format!("*Expenses ₹{}*\n", rupees(d.expense)));
        for (c, _, a) in &d.expense_by {
            t.push_str(&format!("{c}: ₹{}\n", rupees(*a)));
        }
    }
    let signed = |v: i64| if v < 0 { format!("−₹{}", rupees(-v)) } else { format!("₹{}", rupees(v)) };
    t.push_str(&format!("\n*Cash in hand {}*\nNet received {}\n", signed(d.cash_in_hand), signed(d.net)));
    if !d.by_source.is_empty() {
        t.push_str("\n*Where*\n");
        for (m, n, a) in &d.by_source {
            let label = match m.as_str() { "table" => "Tables", "room" => "Rooms", _ => "Counter" };
            t.push_str(&format!("{label}: ₹{} ({n})\n", rupees(*a)));
        }
    }
    if !d.top_items.is_empty() {
        t.push_str("\n*Top items*\n");
        for (n, q, a) in &d.top_items {
            t.push_str(&format!("{q} × {n} · ₹{}\n", rupees(*a)));
        }
    }
    t.push_str(&format!(
        "\nKOTs {} · QR orders {} accepted, {} rejected\nCancelled: {} items, {} orders\nCheck-ins {} · Check-outs {}\nOpen tables now {}\nDue outstanding ₹{}",
        d.kots, d.qr_accepted, d.qr_rejected, d.cancelled_items, d.cancelled_orders, d.check_ins, d.check_outs, d.open_tables, rupees(d.credit_outstanding)
    ));
    Ok(t)
}

/// Queues the Day Book to the owner's WhatsApp (the owner's login mobile number).
pub fn send_day_book(conn: &Connection, from: &str, to: &str) -> Res<String> {
    let d = day_book(conn, from, to)?;
    let text = day_book_text(conn, &d)?;
    let owner: String = conn
        .query_row("SELECT phone FROM users WHERE role='owner' AND active=1 ORDER BY id LIMIT 1", [], |r| r.get(0))
        .map_err(|_| "No owner mobile number found".to_string())?;
    db::wa_queue(conn, &format!("91{owner}"), &text, "daybook")?;
    Ok(owner)
}

#[derive(Serialize, Debug)]
pub struct BillListRow {
    pub no: String,
    pub created_at: String,
    pub customer: String,
    pub phone: String,
    pub mode: String,
    pub source: String,
    pub user: String,
    pub discount: i64,
    pub gst: i64,
    pub total: i64,
}

/// The bill register's filter, shared by the list and its totals.
/// `mode`: '' = every bill, cancelled and deleted included (marked); 'Bills' = only valid bills;
/// Cash / UPI / Card / Credit = valid bills paid that way (parts of split bills too);
/// 'Cancelled' = cancelled and deleted bills, by bill date or by the day they were cancelled.
/// `source` is counter / table / room ('' = all).
/// The bill register's filter. Written so the date range can use an index (fast on millions of bills):
/// "Cancelled" lists bills dated in the range or cancelled in it; every other choice lists bills dated in the range.
fn register_where(mode: &str) -> &'static str {
    if mode == "Cancelled" {
        "deleted_at IS NOT NULL AND (day BETWEEN ?1 AND ?2 OR substr(deleted_at,1,10) BETWEEN ?1 AND ?2) AND ?4 = 'Cancelled'
         AND (no LIKE ?3 OR customer LIKE ?3 OR phone LIKE ?3) AND (?5 = '' OR source = ?5)"
    } else {
        "day BETWEEN ?1 AND ?2 AND (?4 = '' OR (deleted_at IS NULL AND hidden = 0 AND (?4 = 'Bills' OR mode = ?4
              OR (split = 1 AND EXISTS (SELECT 1 FROM bill_payments p WHERE p.bill_id = bills.id AND p.mode = ?4)))))
         AND (no LIKE ?3 OR customer LIKE ?3 OR phone LIKE ?3) AND (?5 = '' OR source = ?5)"
    }
}

fn register_args(from: &str, to: &str, search: &str, mode: &str, source: &str) -> Res<[String; 5]> {
    if !valid_date(from) || !valid_date(to) || from > to {
        return Err("Choose a valid date range".into());
    }
    let mode = if ["", "Bills", "Cash", "UPI", "Card", "Credit", "Cancelled"].contains(&mode) { mode } else { "" };
    let source = if ["", "counter", "table", "room"].contains(&source) { source } else { "" };
    Ok([from.into(), to.into(), format!("%{}%", search.trim().replace(['%', '_'], "")), mode.into(), source.into()])
}

pub fn bill_register(conn: &Connection, from: &str, to: &str, search: &str, mode: &str, source: &str, limit: i64, offset: i64) -> Res<Vec<BillListRow>> {
    let [a1, a2, a3, a4, a5] = register_args(from, to, search, mode, source)?;
    let sql = format!(
        "SELECT no, created_at, customer, phone,
                CASE WHEN hidden=1 THEN 'Deleted' WHEN deleted_at IS NOT NULL THEN 'Cancelled' WHEN split=1 THEN (SELECT group_concat(p.mode || ' ' || printf('%.2f', p.amount/100.0), ' + ') FROM bill_payments p WHERE p.bill_id=bills.id) ELSE mode END,
                source, user, discount, gst, total FROM bills
         WHERE {} ORDER BY id DESC LIMIT ?6 OFFSET ?7",
        register_where(&a4)
    );
    let mut st = conn.prepare(&sql).map_err(e)?;
    let rows = st
        .query_map(rusqlite::params![a1, a2, a3, a4, a5, limit.clamp(1, 1000), offset.max(0)], |r| {
            Ok(BillListRow {
                no: r.get(0)?,
                created_at: r.get(1)?,
                customer: r.get(2)?,
                phone: r.get(3)?,
                mode: r.get(4)?,
                source: r.get(5)?,
                user: r.get(6)?,
                discount: r.get(7)?,
                gst: r.get(8)?,
                total: r.get(9)?,
            })
        })
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    Ok(rows)
}

/// Totals of everything the register filter matches (all pages): valid bills count in the sale,
/// cancelled and deleted bills are counted apart.
#[derive(Serialize, Debug, Default, PartialEq)]
pub struct RegisterSummary {
    pub bills: i64,
    pub total: i64,
    pub gst: i64,
    pub discount: i64,
    pub cancelled: (i64, i64),
    pub deleted: (i64, i64),
}

pub fn register_summary(conn: &Connection, from: &str, to: &str, search: &str, mode: &str, source: &str) -> Res<RegisterSummary> {
    let [a1, a2, a3, a4, a5] = register_args(from, to, search, mode, source)?;
    let sql = format!(
        "SELECT COALESCE(SUM(deleted_at IS NULL),0), COALESCE(SUM(CASE WHEN deleted_at IS NULL THEN total END),0),
                COALESCE(SUM(CASE WHEN deleted_at IS NULL THEN gst END),0), COALESCE(SUM(CASE WHEN deleted_at IS NULL THEN discount END),0),
                COALESCE(SUM(deleted_at IS NOT NULL AND hidden=0),0), COALESCE(SUM(CASE WHEN deleted_at IS NOT NULL AND hidden=0 THEN total END),0),
                COALESCE(SUM(hidden=1),0), COALESCE(SUM(CASE WHEN hidden=1 THEN total END),0)
         FROM bills WHERE {}",
        register_where(&a4)
    );
    conn.query_row(&sql, rusqlite::params![a1, a2, a3, a4, a5], |r| {
        Ok(RegisterSummary { bills: r.get(0)?, total: r.get(1)?, gst: r.get(2)?, discount: r.get(3)?, cancelled: (r.get(4)?, r.get(5)?), deleted: (r.get(6)?, r.get(7)?) })
    })
    .map_err(e)
}

/// The bills behind one row of a report (drill-down): same filters as the report, plus `key` on its dimension.
pub fn report_bills(conn: &Connection, q: &ReportQuery, key: &str) -> Res<Vec<BillListRow>> {
    if !valid_date(&q.from) || !valid_date(&q.to) || q.from > q.to {
        return Err("Choose a valid date range".into());
    }
    let mut args: Vec<String> = vec![q.from.clone(), q.to.clone(), key.to_string()];
    let mut filt = String::new();
    if let Some(m) = q.mode.as_deref().filter(|m| ["Cash", "UPI", "Card", "Credit"].contains(m)) {
        args.push(m.into());
        let n = args.len();
        filt.push_str(&format!(" AND (b.mode=?{n} OR (b.split=1 AND EXISTS(SELECT 1 FROM bill_payments p WHERE p.bill_id=b.id AND p.mode=?{n})))"));
    }
    if let Some(s) = q.source.as_deref().filter(|s| ["counter", "table", "room"].contains(s)) {
        args.push(s.into());
        filt.push_str(&format!(" AND b.source=?{}", args.len()));
    }
    let cond = if q.dim == "mode" {
        "(CASE WHEN b.split=1 THEN EXISTS(SELECT 1 FROM bill_payments p WHERE p.bill_id=b.id AND p.mode=?3) OR ?3='Split' ELSE b.mode=?3 END)".to_string()
    } else if q.level == "line" {
        let d = line_dim(&q.dim).ok_or("Unknown report")?;
        format!("EXISTS (SELECT 1 FROM bill_lines l LEFT JOIN items i ON i.id=l.item_id WHERE l.bill_id=b.id AND {d} = ?3)")
    } else {
        let d = bill_dim(&q.dim).ok_or("Unknown report")?;
        format!("{d} = ?3")
    };
    let sql = format!(
        "SELECT b.no, b.created_at, b.customer, b.phone,
                CASE WHEN b.split=1 THEN (SELECT group_concat(p.mode || ' ' || printf('%.2f', p.amount/100.0), ' + ') FROM bill_payments p WHERE p.bill_id=b.id) ELSE b.mode END,
                b.source, b.user, b.discount, b.gst, b.total
         FROM bills b WHERE b.deleted_at IS NULL AND b.day BETWEEN ?1 AND ?2 AND {cond}{filt}
         ORDER BY b.id DESC LIMIT 1000"
    );
    let mut st = conn.prepare(&sql).map_err(e)?;
    let rows = st
        .query_map(params_from_iter(args.iter()), |r| {
            Ok(BillListRow { no: r.get(0)?, created_at: r.get(1)?, customer: r.get(2)?, phone: r.get(3)?, mode: r.get(4)?, source: r.get(5)?, user: r.get(6)?, discount: r.get(7)?, gst: r.get(8)?, total: r.get(9)? })
        })
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::horeca;

    #[test]
    fn reports_and_day_book() {
        let mut c = Connection::open_in_memory().unwrap();
        db::migrate_for_tests(&c);
        horeca::seed(&mut c, true).unwrap();
        crate::auth::create_user(&c, "9876543210", "Owner", "owner", "1234").unwrap();
        let tea: i64 = c.query_row("SELECT id FROM items WHERE code='C01'", [], |r| r.get(0)).unwrap();
        for mode in ["Cash", "UPI", "UPI"] {
            db::save_bill(&mut c, db::NewBill { redeem: 0, customer: "".into(), phone: None, mode: mode.into(), discount: 0, lines: vec![db::NewLine { item_id: tea, qty: 5, opts: vec![] }], whatsapp: None, split: vec![], channel: None, day: None }).unwrap();
        }
        let today = db::today();
        let r = run(&c, &ReportQuery { level: "bill".into(), dim: "mode".into(), from: today.clone(), to: today.clone(), mode: None, source: None }).unwrap();
        assert_eq!(r[0].key, "UPI");
        assert_eq!(r[0].bills, 2);
        assert_eq!(r[0].sales, 21000); // 2 × (100 + 5) rupees
        let r = run(&c, &ReportQuery { level: "line".into(), dim: "item".into(), from: today.clone(), to: today.clone(), mode: Some("Cash".into()), source: None }).unwrap();
        assert_eq!((r[0].key.as_str(), r[0].qty), ("Masala Chai", 5));
        assert!(run(&c, &ReportQuery { level: "bill".into(), dim: "x; DROP TABLE bills".into(), from: today.clone(), to: today.clone(), mode: None, source: None }).is_err());
        assert!(run(&c, &ReportQuery { level: "bill".into(), dim: "day".into(), from: "2026-12-31".into(), to: "2026-01-01".into(), mode: None, source: None }).is_err());
        let d = day_book(&c, &today, &today).unwrap();
        assert_eq!((d.bills, d.sales), (3, 31500));
        let to = send_day_book(&c, &today, &today).unwrap();
        assert_eq!(to, "9876543210");
        let msg: String = c.query_row("SELECT body FROM wa_outbox WHERE kind='daybook'", [], |r| r.get(0)).unwrap();
        assert!(msg.contains("Sales ₹315"));
        let reg = bill_register(&c, &today, &today, "INV-00002", "", "", 50, 0).unwrap();
        assert_eq!(reg.len(), 1);
    }
}
