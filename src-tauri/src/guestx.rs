//! Guest QR extras and staff attendance by QR.
//!
//! * Guests see their table's running order (until the bill is made), can order more, and can call the waiter,
//!   ask for water or ask for the bill. The owner can switch QR ordering off (settings `qr_on` = "0").
//! * Staff mark IN / OUT by scanning the attendance QR shown on the counter PC. The QR link changes every day
//!   (code made from the date and a secret kept on this PC), works only on the shop's Wi-Fi, and needs the staff
//!   member's mobile number and attendance PIN. The first IN of the day marks them present for salary.

use crate::db::{self, e, now_iso, today, Res};
use crate::horeca;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use sha2::{Digest, Sha256};

// ---------------------------------------------------------------- QR on / off

pub fn qr_on(conn: &Connection) -> bool {
    conn.query_row("SELECT value FROM settings WHERE key='qr_on'", [], |r| r.get::<_, String>(0)).optional().ok().flatten().as_deref() != Some("0")
}

pub fn need_qr_on(conn: &Connection) -> Res<()> {
    if qr_on(conn) {
        Ok(())
    } else {
        Err("Ordering by QR is closed right now. Please ask your waiter.".into())
    }
}

// ---------------------------------------------------------------- guest view of the table

#[derive(Serialize)]
pub struct GuestLine {
    pub name: String,
    pub qty: i64,
    pub amount: i64,
    /// kitchen (sent on a KOT) | added (with the waiter, not yet sent) | waiting (QR order not yet accepted)
    pub status: String,
}

#[derive(Serialize)]
pub struct GuestStatus {
    pub table: String,
    pub lines: Vec<GuestLine>,
    pub total: i64,
    pub calls: Vec<String>,
}

/// What this table has ordered so far. Empty again once the bill is made.
pub fn guest_status(conn: &Connection, token: &str) -> Res<GuestStatus> {
    let t = horeca::table_by_token(conn, token)?;
    let mut lines = vec![];
    let order: Option<i64> = conn.query_row("SELECT id FROM hrc_orders WHERE table_id=?1 AND status='open'", params![t.id], |r| r.get(0)).optional().map_err(e)?;
    if let Some(o) = order {
        let mut st = conn
            .prepare(
                "SELECT l.name, SUM(l.qty), SUM(CASE WHEN COALESCE(i.gst_incl,0)=1 THEN l.qty*l.price ELSE l.qty*l.price*(100+l.gst)/100 END), MAX(l.kot_id IS NOT NULL)
                 FROM hrc_order_lines l LEFT JOIN items i ON i.id=l.item_id WHERE l.order_id=?1 AND l.void=0 GROUP BY l.name, l.kot_id IS NOT NULL ORDER BY MIN(l.id)",
            )
            .map_err(e)?;
        let rows = st
            .query_map(params![o], |r| Ok(GuestLine { name: r.get(0)?, qty: r.get(1)?, amount: r.get(2)?, status: if r.get::<_, i64>(3)? == 1 { "kitchen".into() } else { "added".into() } }))
            .map_err(e)?;
        for r in rows {
            lines.push(r.map_err(e)?);
        }
    }
    let mut st = conn.prepare("SELECT lines FROM hrc_qr_requests WHERE table_id=?1 AND status='pending' ORDER BY id").map_err(e)?;
    let pending: Vec<String> = st.query_map(params![t.id], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    for p in pending {
        let ls: Vec<horeca::QrLine> = serde_json::from_str(&p).unwrap_or_default();
        for l in ls {
            if let Ok(it) = db::get_item(conn, l.item_id) {
                let unit = if it.gst_incl { it.price } else { it.price * (100 + it.gst) / 100 };
                lines.push(GuestLine { name: it.name, qty: l.qty, amount: l.qty * unit, status: "waiting".into() });
            }
        }
    }
    let total = lines.iter().map(|l| l.amount).sum();
    let mut st = conn.prepare("SELECT kind FROM hrc_calls WHERE table_id=?1 AND status='open' ORDER BY id").map_err(e)?;
    let calls: Vec<String> = st.query_map(params![t.id], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    Ok(GuestStatus { table: t.name, lines, total, calls })
}

/// Guest asks for the waiter, water or the bill. One open call of each kind per table.
pub fn guest_call(conn: &Connection, token: &str, kind: &str) -> Res<()> {
    need_qr_on(conn)?;
    let t = horeca::table_by_token(conn, token)?;
    if !["waiter", "water", "bill"].contains(&kind) {
        return Err("Unknown request".into());
    }
    conn.execute(
        "INSERT INTO hrc_calls(table_id, kind, created_at) SELECT ?1, ?2, ?3 WHERE NOT EXISTS (SELECT 1 FROM hrc_calls WHERE table_id=?1 AND kind=?2 AND status='open')",
        params![t.id, kind, now_iso()],
    )
    .map_err(e)?;
    Ok(())
}

#[derive(Serialize)]
pub struct Call {
    pub id: i64,
    pub table: String,
    pub kind: String,
    pub created_at: String,
}

pub fn list_calls(conn: &Connection) -> Res<Vec<Call>> {
    let mut st = conn
        .prepare("SELECT c.id, t.name, c.kind, c.created_at FROM hrc_calls c JOIN hrc_tables t ON t.id=c.table_id WHERE c.status='open' ORDER BY c.id")
        .map_err(e)?;
    let rows = st.query_map([], |r| Ok(Call { id: r.get(0)?, table: r.get(1)?, kind: r.get(2)?, created_at: r.get(3)? })).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    Ok(rows)
}

pub fn done_call(conn: &Connection, id: i64) -> Res<()> {
    conn.execute("UPDATE hrc_calls SET status='done', done_at=?1 WHERE id=?2", params![now_iso(), id]).map_err(e)?;
    Ok(())
}

// ---------------------------------------------------------------- attendance by QR

fn secret(conn: &Connection) -> Res<String> {
    if let Some(s) = conn.query_row("SELECT value FROM settings WHERE key='att_secret'", [], |r| r.get::<_, String>(0)).optional().map_err(e)? {
        if s.len() >= 16 {
            return Ok(s);
        }
    }
    let s = db::uid().replace('-', "");
    conn.execute("INSERT INTO settings(key,value) VALUES ('att_secret',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![s]).map_err(e)?;
    Ok(s)
}

/// Today's attendance code (changes every day; yesterday's QR photo stops working).
pub fn day_code(conn: &Connection, day: &str) -> Res<String> {
    let h = Sha256::digest(format!("{}|{day}|attendance", secret(conn)?).as_bytes());
    Ok(hex::encode(&h[..8]))
}

pub fn check_code(conn: &Connection, code: &str) -> Res<String> {
    let day = today();
    if code.len() == 16 && code == day_code(conn, &day)? {
        Ok(day)
    } else {
        Err("This attendance QR is old. Scan today's QR on the counter screen.".into())
    }
}

pub fn pin_hash(emp_id: i64, pin: &str) -> String {
    hex::encode(Sha256::digest(format!("att|{emp_id}|{pin}").as_bytes()))
}

/// Owner sets (or clears with "") a staff member's 4-digit attendance PIN.
pub fn set_att_pin(conn: &Connection, emp_id: i64, pin: &str) -> Res<()> {
    let v = if pin.is_empty() {
        String::new()
    } else if pin.len() == 4 && pin.chars().all(|c| c.is_ascii_digit()) {
        pin_hash(emp_id, pin)
    } else {
        return Err("The attendance PIN must be 4 digits".into());
    };
    conn.execute("UPDATE employees SET att_pin=?1 WHERE id=?2", params![v, emp_id]).map_err(e)?;
    Ok(())
}

#[derive(Serialize)]
pub struct Punch {
    pub name: String,
    pub kind: String,
    pub at: String,
    pub day_ins: i64,
}

/// Staff member marks IN or OUT from their phone. `kind` = "in" | "out".
pub fn punch(conn: &mut Connection, code: &str, phone: &str, pin: &str, kind: &str) -> Res<Punch> {
    let day = check_code(conn, code)?;
    if kind != "in" && kind != "out" {
        return Err("Choose IN or OUT".into());
    }
    let digits: String = phone.chars().filter(|c| c.is_ascii_digit()).collect();
    let ten = if digits.len() >= 10 { &digits[digits.len() - 10..] } else { "" };
    if ten.is_empty() {
        return Err("Enter your 10-digit mobile number".into());
    }
    let (id, name, hash): (i64, String, String) = conn
        .query_row(
            "SELECT id, name, att_pin FROM employees WHERE active=1 AND substr(replace(replace(phone,' ',''),'+',''), -10)=?1",
            params![ten],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(|_| "This mobile number is not in the staff list. Ask the owner to add it.".to_string())?;
    if hash.is_empty() {
        return Err("No attendance PIN yet. Ask the owner to set one in Staff.".into());
    }
    // 5 wrong PINs in 15 minutes lock this staff member out for a while
    let wrong: i64 = conn
        .query_row("SELECT COUNT(*) FROM att_punches WHERE employee_id=?1 AND kind='bad' AND at > ?2", params![id, (chrono::Local::now() - chrono::Duration::minutes(15)).format("%Y-%m-%dT%H:%M:%S").to_string()], |r| r.get(0))
        .map_err(e)?;
    if wrong >= 5 {
        return Err("Too many wrong PINs. Try again after 15 minutes.".into());
    }
    let now = now_iso();
    if pin_hash(id, pin) != hash {
        conn.execute("INSERT INTO att_punches(employee_id, day, kind, at) VALUES (?1,?2,'bad',?3)", params![id, day, now]).map_err(e)?;
        return Err("Wrong PIN".into());
    }
    let last: Option<(String, String)> = conn
        .query_row("SELECT kind, at FROM att_punches WHERE employee_id=?1 AND day=?2 AND kind IN ('in','out') ORDER BY id DESC LIMIT 1", params![id, day], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()
        .map_err(e)?;
    if let Some((k, at)) = &last {
        if k == kind {
            let t = at.get(11..16).unwrap_or("");
            return Err(format!("Already marked {} at {t}", kind.to_uppercase()));
        }
    } else if kind == "out" {
        return Err("Mark IN first".into());
    }
    let tx = conn.transaction().map_err(e)?;
    tx.execute("INSERT INTO att_punches(employee_id, day, kind, at) VALUES (?1,?2,?3,?4)", params![id, day, kind, now]).map_err(e)?;
    if kind == "in" {
        tx.execute(
            "INSERT INTO attendance(employee_id, day, status) VALUES (?1,?2,'P') ON CONFLICT(employee_id, day) DO UPDATE SET status=CASE WHEN status IN ('A','') THEN 'P' ELSE status END",
            params![id, day],
        )
        .map_err(e)?;
    }
    let ins: i64 = tx.query_row("SELECT COUNT(*) FROM att_punches WHERE employee_id=?1 AND day=?2 AND kind='in'", params![id, day], |r| r.get(0)).map_err(e)?;
    tx.commit().map_err(e)?;
    Ok(Punch { name, kind: kind.into(), at: now, day_ins: ins })
}

#[derive(Serialize)]
pub struct PunchRow {
    pub employee_id: i64,
    pub name: String,
    pub first_in: Option<String>,
    pub last_out: Option<String>,
    pub inside: bool,
}

/// Today's IN / OUT for every staff member (for the Staff page).
pub fn punches(conn: &Connection, day: &str) -> Res<Vec<PunchRow>> {
    let mut st = conn
        .prepare(
            "SELECT e.id, e.name,
                    (SELECT MIN(at) FROM att_punches p WHERE p.employee_id=e.id AND p.day=?1 AND p.kind='in'),
                    (SELECT MAX(at) FROM att_punches p WHERE p.employee_id=e.id AND p.day=?1 AND p.kind='out'),
                    (SELECT kind FROM att_punches p WHERE p.employee_id=e.id AND p.day=?1 AND p.kind IN ('in','out') ORDER BY p.id DESC LIMIT 1)
             FROM employees e WHERE e.active=1 ORDER BY e.name",
        )
        .map_err(e)?;
    let rows = st
        .query_map(params![day], |r| Ok(PunchRow { employee_id: r.get(0)?, name: r.get(1)?, first_in: r.get(2)?, last_out: r.get(3)?, inside: r.get::<_, Option<String>>(4)?.as_deref() == Some("in") }))
        .map_err(e)?
        .collect::<Result<_, _>>()
        .map_err(e)?;
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> Connection {
        let mut c = Connection::open_in_memory().unwrap();
        db::migrate_for_tests(&c);
        horeca::seed(&mut c, false).unwrap();
        c
    }

    #[test]
    fn guest_calls_status_and_qr_off() {
        let mut c = setup();
        let (tid, token): (i64, String) = c.query_row("SELECT id, qr_token FROM hrc_tables LIMIT 1", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        let item: i64 = c.query_row("SELECT id FROM items WHERE kind='menu' LIMIT 1", [], |r| r.get(0)).unwrap();
        horeca::create_qr_request(&c, &token, "", "", vec![horeca::QrLine { item_id: item, qty: 2, note: String::new() }]).unwrap();
        let o = horeca::open_table(&mut c, tid, 2).unwrap();
        horeca::add_item(&mut c, o, item, 1, "").unwrap();
        horeca::send_kot(&mut c, o).unwrap();
        let s = guest_status(&c, &token).unwrap();
        assert_eq!(s.lines.len(), 2);
        assert!(s.lines.iter().any(|l| l.status == "kitchen" && l.qty == 1));
        assert!(s.lines.iter().any(|l| l.status == "waiting" && l.qty == 2));
        guest_call(&c, &token, "water").unwrap();
        guest_call(&c, &token, "water").unwrap();
        assert_eq!(list_calls(&c).unwrap().len(), 1, "one open call per kind");
        done_call(&c, list_calls(&c).unwrap()[0].id).unwrap();
        assert!(list_calls(&c).unwrap().is_empty());
        c.execute("INSERT INTO settings(key,value) VALUES ('qr_on','0')", []).unwrap();
        assert!(guest_call(&c, &token, "waiter").is_err());
    }

    #[test]
    fn attendance_in_out_with_daily_code() {
        let mut c = setup();
        c.execute("INSERT INTO employees(uid, name, phone, job, pay_type, salary, joined, active, created_at, updated_at) VALUES ('e1','Ravi','98765 43210','Waiter','monthly',900000,'2026-01-01',1,'x','x')", []).unwrap();
        let id = c.last_insert_rowid();
        set_att_pin(&c, id, "4821").unwrap();
        let code = day_code(&c, &today()).unwrap();
        assert!(punch(&mut c, "0000000000000000", "9876543210", "4821", "in").is_err(), "old QR");
        assert!(punch(&mut c, &code, "9876543210", "1111", "in").is_err(), "wrong PIN");
        assert!(punch(&mut c, &code, "9876543210", "4821", "out").is_err(), "IN first");
        let p = punch(&mut c, &code, "+91 98765 43210", "4821", "in").unwrap();
        assert_eq!(p.name, "Ravi");
        assert!(punch(&mut c, &code, "9876543210", "4821", "in").is_err(), "twice");
        punch(&mut c, &code, "9876543210", "4821", "out").unwrap();
        let st: String = c.query_row("SELECT status FROM attendance WHERE employee_id=?1 AND day=?2", params![id, today()], |r| r.get(0)).unwrap();
        assert_eq!(st, "P");
        let rows = punches(&c, &today()).unwrap();
        assert!(rows[0].first_in.is_some() && rows[0].last_out.is_some() && !rows[0].inside);
        assert_ne!(day_code(&c, "2026-01-01").unwrap(), code);
    }
}
