//! Customers, reservations, cash book (other income and expenses) and staff with salary.

use crate::db::{self, e, now_iso, phone10, today, uid, Res};
use crate::horeca::{clean_phone, rupees};
use chrono::{Datelike, NaiveDate};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

fn valid_day(d: &str) -> bool {
    NaiveDate::parse_from_str(d, "%Y-%m-%d").is_ok()
}

fn like(s: &str) -> String {
    format!("%{}%", s.trim().replace(['%', '_'], ""))
}

// ================================================================ customers

#[derive(Serialize, Debug)]
pub struct Customer {
    pub id: i64,
    pub phone: String,
    pub name: String,
    pub address: String,
    pub gstin: String,
    pub birthday: String,
    pub anniversary: String,
    pub notes: String,
    pub visits: i64,
    pub spent: i64,
    pub last_visit: Option<String>,
    pub due: i64,
    /// loyalty points (1 point = ₹1)
    pub points: i64,
}

const CUSTOMER_SQL: &str = "SELECT c.id, CASE WHEN c.phone LIKE '~%' THEN '' ELSE c.phone END, c.name, c.address, c.gstin, c.birthday, c.anniversary, c.notes,
        CASE WHEN c.phone LIKE '~%'
             THEN (SELECT COUNT(*) FROM bills b WHERE b.phone='' AND b.customer=c.name AND b.deleted_at IS NULL)
             ELSE (SELECT COUNT(*) FROM bills b WHERE b.phone=c.phone AND b.deleted_at IS NULL) END,
        CASE WHEN c.phone LIKE '~%'
             THEN (SELECT COALESCE(SUM(total),0) FROM bills b WHERE b.phone='' AND b.customer=c.name AND b.deleted_at IS NULL)
             ELSE (SELECT COALESCE(SUM(total),0) FROM bills b WHERE b.phone=c.phone AND b.deleted_at IS NULL) END,
        CASE WHEN c.phone LIKE '~%'
             THEN (SELECT MAX(day) FROM bills b WHERE b.phone='' AND b.customer=c.name AND b.deleted_at IS NULL)
             ELSE (SELECT MAX(day) FROM bills b WHERE b.phone=c.phone AND b.deleted_at IS NULL) END,
        COALESCE((SELECT amount FROM credit_balances cb WHERE cb.customer=c.name AND c.name != ''),0),
        COALESCE((SELECT SUM(points) FROM loyalty_points lp WHERE lp.phone=c.phone),0)
     FROM customers c";

fn customer_row(r: &rusqlite::Row) -> rusqlite::Result<Customer> {
    Ok(Customer {
        id: r.get(0)?,
        phone: r.get(1)?,
        name: r.get(2)?,
        address: r.get(3)?,
        gstin: r.get(4)?,
        birthday: r.get(5)?,
        anniversary: r.get(6)?,
        notes: r.get(7)?,
        visits: r.get(8)?,
        spent: r.get(9)?,
        last_visit: r.get(10)?,
        due: r.get(11)?,
        points: r.get(12)?,
    })
}

pub fn list_customers(conn: &Connection, search: &str, limit: i64, offset: i64) -> Res<Vec<Customer>> {
    let mut st = conn
        .prepare(&format!(
            // the page of customers is picked first, then visits and spend are counted for those rows only
            "{} ORDER BY c.updated_at DESC",
            CUSTOMER_SQL.replace(
                "FROM customers c",
                "FROM (SELECT * FROM customers WHERE deleted_at IS NULL AND (name LIKE ?1 OR phone LIKE ?1) ORDER BY updated_at DESC LIMIT ?2 OFFSET ?3) c"
            )
        ))
        .map_err(e)?;
    let rows = st
        .query_map(params![like(search), limit.clamp(1, 500), offset.max(0)], customer_row)
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    Ok(rows)
}

pub fn find_customer(conn: &Connection, phone: &str) -> Res<Option<Customer>> {
    let p = phone10(phone);
    if p.is_empty() {
        return Ok(None);
    }
    conn.query_row(&format!("{CUSTOMER_SQL} WHERE c.phone=?1 AND c.deleted_at IS NULL"), params![p], customer_row).optional().map_err(e)
}

#[derive(Deserialize, Debug)]
pub struct CustomerInput {
    pub phone: String,
    pub name: String,
    #[serde(default)]
    pub address: String,
    #[serde(default)]
    pub gstin: String,
    #[serde(default)]
    pub birthday: String,
    #[serde(default)]
    pub anniversary: String,
    #[serde(default)]
    pub notes: String,
}

pub fn save_customer(conn: &Connection, c: CustomerInput) -> Res<()> {
    let phone = phone10(&c.phone);
    let phone = if !phone.is_empty() {
        phone
    } else if !c.name.trim().is_empty() {
        db::name_key(&c.name) // no mobile number: kept by name
    } else {
        return Err("Enter a name or a 10-digit mobile number".into());
    };
    let md = |v: &str| -> Res<String> {
        let v = v.trim();
        if v.is_empty() || NaiveDate::parse_from_str(&format!("2000-{v}"), "%Y-%m-%d").is_ok() {
            Ok(v.to_string())
        } else {
            Err("Dates must be like 08-15 (month-day)".into())
        }
    };
    let now = now_iso();
    conn.execute(
        "INSERT INTO customers(uid, phone, name, address, gstin, birthday, anniversary, notes, created_at, updated_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?9)
         ON CONFLICT(phone) DO UPDATE SET name=excluded.name, address=excluded.address, gstin=excluded.gstin, birthday=excluded.birthday,
              anniversary=excluded.anniversary, notes=excluded.notes, updated_at=excluded.updated_at, deleted_at=NULL",
        params![uid(), phone, c.name.trim(), c.address.trim(), c.gstin.trim().to_uppercase(), md(&c.birthday)?, md(&c.anniversary)?, c.notes.trim(), now],
    )
    .map_err(e)?;
    Ok(())
}

#[derive(Serialize, Debug)]
pub struct CustomerBill {
    pub no: String,
    pub day: String,
    pub total: i64,
    pub mode: String,
}

pub fn customer_bills(conn: &Connection, phone: &str, name: &str) -> Res<Vec<CustomerBill>> {
    let p = phone10(phone);
    if p.is_empty() && name.trim().is_empty() {
        return Ok(vec![]);
    }
    // with a mobile number: bills on that number; without: bills with this name and no number
    // two plain queries (not one with CASE) so each uses its index on a 10-year database
    let mut st = conn
        .prepare(if p.is_empty() {
            "SELECT no, day, total, CASE WHEN split=1 THEN 'Split' ELSE mode END FROM bills
             WHERE phone='' AND customer=?2 AND ?1='' AND deleted_at IS NULL ORDER BY id DESC LIMIT 30"
        } else {
            "SELECT no, day, total, CASE WHEN split=1 THEN 'Split' ELSE mode END FROM bills
             WHERE phone=?1 AND ?2=?2 AND deleted_at IS NULL ORDER BY id DESC LIMIT 30"
        })
        .map_err(e)?;
    let rows = st
        .query_map(params![p, name.trim()], |r| Ok(CustomerBill { no: r.get(0)?, day: r.get(1)?, total: r.get(2)?, mode: r.get(3)? }))
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    Ok(rows)
}

/// Everyone who owes money (credit given on bills).
pub fn list_dues(conn: &Connection) -> Res<Vec<(String, i64)>> {
    let mut st = conn.prepare("SELECT customer, amount FROM credit_balances WHERE amount > 0 ORDER BY amount DESC").map_err(e)?;
    let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map_err(e)?.collect::<Result<Vec<_>, _>>().map_err(e)?;
    Ok(rows)
}

/// Customer pays back part or all of their due. Recorded in the cash book as "Due received".
pub fn receive_due(conn: &mut Connection, customer: &str, amount: i64, mode: &str) -> Res<i64> {
    let tx = conn.transaction().map_err(e)?;
    let due: i64 = tx
        .query_row("SELECT amount FROM credit_balances WHERE customer=?1", params![customer], |r| r.get(0))
        .optional()
        .map_err(e)?
        .unwrap_or(0);
    if amount <= 0 || amount > due {
        return Err(format!("Amount must be between ₹1 and ₹{}", rupees(due)));
    }
    tx.execute("UPDATE credit_balances SET amount=amount-?1, updated_at=?2 WHERE customer=?3", params![amount, now_iso(), customer]).map_err(e)?;
    add_cash_tx(&tx, &CashInput { kind: "income".into(), category: "Due received".into(), amount, mode: mode.into(), note: customer.into(), day: None }, "due")?;
    tx.commit().map_err(e)?;
    Ok(due - amount)
}

// ================================================================ reservations

#[derive(Deserialize, Debug)]
pub struct ResvInput {
    pub id: Option<i64>,
    pub kind: String, // table | room
    pub guest: String,
    #[serde(default)]
    pub phone: String,
    #[serde(default)]
    pub party: i64,
    pub table_id: Option<i64>,
    pub room_id: Option<i64>,
    pub start_at: String, // YYYY-MM-DDTHH:MM
    #[serde(default)]
    pub nights: i64,
    #[serde(default)]
    pub advance: i64,
    #[serde(default)]
    pub note: String,
    /// group booking name (several rooms for one party)
    #[serde(default)]
    pub group: String,
    /// walk-in, phone, website, OTA, agent
    #[serde(default)]
    pub source: String,
    /// agreed rate per night (0 = the room's rate)
    #[serde(default)]
    pub rate: i64,
    /// travel agent the booking came through
    #[serde(default)]
    pub agent_id: Option<i64>,
}

#[derive(Serialize, Debug)]
pub struct Reservation {
    pub id: i64,
    pub kind: String,
    pub guest: String,
    pub phone: String,
    pub party: i64,
    pub table_id: Option<i64>,
    pub room_id: Option<i64>,
    pub place: String,
    pub start_at: String,
    pub nights: i64,
    pub advance: i64,
    pub note: String,
    pub status: String,
    pub group: String,
    pub source: String,
    pub rate: i64,
    pub agent_id: Option<i64>,
    /// online check-in: link sent, and when the guest's details came in ('' = not yet)
    pub ci_sent: bool,
    pub ci_at: String,
}

fn day_of(start: &str) -> Res<NaiveDate> {
    NaiveDate::parse_from_str(start.get(..10).unwrap_or(""), "%Y-%m-%d").map_err(|_| "Choose a valid date and time".to_string())
}

/// Minutes one table booking holds the table (Settings → `table_slot_min`, 30–480, default 120).
pub fn table_slot(conn: &Connection) -> i64 {
    conn.query_row("SELECT value FROM settings WHERE key='table_slot_min'", [], |r| r.get::<_, String>(0))
        .ok()
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(120)
        .clamp(30, 480)
}

/// Err when another open booking of this table starts less than one sitting before or after `start_at`.
pub fn table_free(conn: &Connection, table_id: i64, start_at: &str, except: i64) -> Res<()> {
    let at = chrono::NaiveDateTime::parse_from_str(start_at, "%Y-%m-%dT%H:%M").map_err(|_| "Choose a valid date and time".to_string())?;
    let slot = table_slot(conn);
    let mut st = conn
        .prepare("SELECT r.guest, r.start_at, t.name FROM reservations r JOIN hrc_tables t ON t.id = r.table_id WHERE r.kind='table' AND r.table_id=?1 AND r.status='booked' AND r.id != ?2 AND substr(r.start_at,1,10) BETWEEN ?3 AND ?4")
        .map_err(e)?;
    let (d0, d1) = ((at - chrono::Duration::days(1)).format("%Y-%m-%d").to_string(), (at + chrono::Duration::days(1)).format("%Y-%m-%d").to_string());
    let rows = st.query_map(params![table_id, except, d0, d1], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))).map_err(e)?;
    for (guest, s, name) in rows.flatten() {
        if let Ok(other) = chrono::NaiveDateTime::parse_from_str(&s, "%Y-%m-%dT%H:%M") {
            if (other - at).num_minutes().abs() < slot {
                return Err(format!("Table {name} is already booked for {guest} at {}. Choose another table or time.", other.format("%-I:%M %p")));
            }
        }
    }
    Ok(())
}

/// WhatsApp reminders (needs WhatsApp connected; each booking once): a table booking about 2 hours before,
/// a room booking on the morning of arrival. Not for a booking made in the last 3 hours (it just got its confirmation).
pub fn queue_reminders(conn: &Connection) -> Res<usize> {
    if !crate::licence::on(conn, "whatsapp") || db::get_settings(conn)?.get("booking_reminders").map(String::as_str) == Some("0") {
        return Ok(0);
    }
    let now = chrono::Local::now().naive_local();
    let shop = db::get_settings(conn)?.get("shop_name").cloned().unwrap_or_default();
    let mut st = conn
        .prepare("SELECT r.id, r.kind, r.guest, r.phone, r.party, r.start_at, r.created_at, COALESCE(t.name, ''), r.nights FROM reservations r LEFT JOIN hrc_tables t ON t.id = r.table_id
                  WHERE r.status='booked' AND r.reminded=0 AND r.phone != '' AND substr(r.start_at,1,10) BETWEEN ?1 AND ?2")
        .map_err(e)?;
    let rows: Vec<(i64, String, String, String, i64, String, String, String, i64)> = st
        .query_map(params![now.format("%Y-%m-%d").to_string(), (now + chrono::Duration::days(1)).format("%Y-%m-%d").to_string()], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?))
        })
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    let mut n = 0;
    for (id, kind, guest, phone, party, start, created, table, nights) in rows {
        let Ok(at) = chrono::NaiveDateTime::parse_from_str(&start, "%Y-%m-%dT%H:%M") else { continue };
        let made = chrono::DateTime::parse_from_rfc3339(&created).map(|d| d.naive_local()).unwrap_or(now);
        let due = if kind == "table" { at - chrono::Duration::hours(2) } else { at.date().and_hms_opt(9, 0, 0).unwrap_or(at) };
        if now < due || now >= at {
            continue;
        }
        let fresh = (at - made).num_minutes() < 180;
        if !fresh && phone10(&phone).len() == 10 {
            let text = if kind == "table" {
                format!("*Reminder · {shop}*\n\nDear {guest}, your table{} for {party} is ready for you today at {}.\nRunning late or need a change? Just reply to this message.", if table.is_empty() { String::new() } else { format!(" ({table})") }, at.format("%-I:%M %p"))
            } else {
                format!("*Reminder · {shop}*\n\nDear {guest}, we look forward to welcoming you today. Check-in from {} · {nights} night(s).\nNeed directions or a change? Just reply to this message.", at.format("%-I:%M %p"))
            };
            db::wa_queue(conn, &clean_phone(&phone), &text, "reminder")?;
            n += 1;
        }
        conn.execute("UPDATE reservations SET reminded=1 WHERE id=?1", params![id]).map_err(e)?;
    }
    Ok(n)
}

fn hhmm(conn: &Connection, key: &str, default: &str) -> chrono::NaiveTime {
    let v: String = conn.query_row("SELECT value FROM settings WHERE key=?1", params![key], |r| r.get(0)).unwrap_or_default();
    chrono::NaiveTime::parse_from_str(v.trim(), "%H:%M").unwrap_or_else(|_| chrono::NaiveTime::parse_from_str(default, "%H:%M").unwrap())
}

/// Opening and last booking time for tables (Settings `table_open`, `table_close`; last booking 1 hour before close).
pub fn table_hours(conn: &Connection) -> (chrono::NaiveTime, chrono::NaiveTime) {
    (hhmm(conn, "table_open", "12:00"), hhmm(conn, "table_close", "23:00"))
}

/// Times a guest can book (every 30 minutes) from `from`, for `days` days: for each day, for each time, the most
/// seats of one free table (0 = full). Past times today (and the next hour) are 0.
pub fn table_availability(conn: &Connection, from: NaiveDate, days: i64) -> Res<(Vec<String>, Vec<Vec<i64>>)> {
    let (open, close) = table_hours(conn);
    let last = close - chrono::Duration::hours(1);
    let mut times = vec![];
    let mut t = open;
    while t <= last && times.len() < 48 {
        times.push(t);
        t += chrono::Duration::minutes(30);
    }
    let slot = table_slot(conn);
    let tables: Vec<(i64, i64)> = {
        let mut st = conn.prepare("SELECT id, seats FROM hrc_tables WHERE deleted_at IS NULL").map_err(e)?;
        let v = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map_err(e)?.collect::<Result<Vec<_>, _>>().map_err(e)?;
        v
    };
    let to = from + chrono::Duration::days(days);
    let booked: Vec<(i64, chrono::NaiveDateTime)> = {
        let mut st = conn
            .prepare("SELECT table_id, start_at FROM reservations WHERE kind='table' AND status='booked' AND table_id IS NOT NULL AND substr(start_at,1,10) BETWEEN ?1 AND ?2")
            .map_err(e)?;
        let v = st
            .query_map(params![(from - chrono::Duration::days(1)).to_string(), to.to_string()], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
            .map_err(e)?
            .filter_map(|x| x.ok())
            .filter_map(|(t, s)| chrono::NaiveDateTime::parse_from_str(&s, "%Y-%m-%dT%H:%M").ok().map(|d| (t, d)))
            .collect();
        v
    };
    let soon = chrono::Local::now().naive_local() + chrono::Duration::hours(1);
    let mut out = vec![];
    for d in 0..days {
        let day = from + chrono::Duration::days(d);
        out.push(
            times
                .iter()
                .map(|t| {
                    let at = day.and_time(*t);
                    if at < soon {
                        return 0;
                    }
                    tables.iter().filter(|(id, _)| !booked.iter().any(|(b, s)| b == id && (*s - at).num_minutes().abs() < slot)).map(|(_, seats)| *seats).max().unwrap_or(0)
                })
                .collect(),
        );
    }
    Ok((times.iter().map(|t| t.format("%H:%M").to_string()).collect(), out))
}

/// The smallest free table that seats the party at that time (online table booking).
pub fn pick_table(conn: &Connection, start_at: &str, party: i64) -> Res<i64> {
    let mut st = conn.prepare("SELECT id FROM hrc_tables WHERE deleted_at IS NULL AND seats >= ?1 ORDER BY seats, sort, id").map_err(e)?;
    let ids: Vec<i64> = st.query_map(params![party], |r| r.get(0)).map_err(e)?.collect::<Result<Vec<_>, _>>().map_err(e)?;
    if ids.is_empty() {
        return Err(format!("Sorry, we have no table for {party}. Please call us for a large group."));
    }
    ids.into_iter().find(|t| table_free(conn, *t, start_at, 0).is_ok()).ok_or_else(|| "Sorry, every table that fits is booked at that time. Please choose another time.".to_string())
}

pub fn save_reservation(conn: &Connection, r: ResvInput) -> Res<i64> {
    let guest = r.guest.trim();
    if guest.is_empty() {
        return Err("Guest name is required".into());
    }
    if !["table", "room"].contains(&r.kind.as_str()) {
        return Err("Choose table or room".into());
    }
    if r.start_at.len() != 16 || chrono::NaiveDateTime::parse_from_str(&r.start_at, "%Y-%m-%dT%H:%M").is_err() {
        return Err("Choose a valid date and time".into());
    }
    if r.advance < 0 {
        return Err("Advance cannot be negative".into());
    }
    let (table_id, room_id) = if r.kind == "room" { (None, r.room_id) } else { (r.table_id, None) };
    if r.kind == "room" && room_id.is_none() {
        return Err("Choose a room".into());
    }
    let nights = if r.kind == "room" { r.nights.clamp(1, 60) } else { 1 };
    let phone = phone10(&r.phone);
    // a room cannot be booked twice for the same night (bookings and guests in house)
    if let Some(room) = room_id {
        crate::pms::check_free(conn, room, day_of(&r.start_at)?, nights, r.id.unwrap_or(0), 0)?;
    }
    // a table cannot be booked twice within one sitting (Settings: table_slot_min, default 2 hours)
    if let Some(t) = table_id {
        table_free(conn, t, &r.start_at, r.id.unwrap_or(0))?;
    }
    if r.rate < 0 {
        return Err("Rate cannot be negative".into());
    }
    let group: String = r.group.trim().chars().take(60).collect();
    let source: String = r.source.trim().chars().take(30).collect();
    let now = now_iso();
    let id = match r.id {
        Some(id) => {
            conn.execute(
                "UPDATE reservations SET kind=?1, guest=?2, phone=?3, party=?4, table_id=?5, room_id=?6, reminded = CASE WHEN start_at = ?7 THEN reminded ELSE 0 END, start_at=?7, nights=?8, advance=?9, note=?10, updated_at=?11, group_name=?13, source=?14, rate=?15, agent_id=?16 WHERE id=?12",
                params![r.kind, guest, phone, r.party.max(1), table_id, room_id, r.start_at, nights, r.advance, r.note.trim(), now, id, group, source, r.rate, r.agent_id],
            )
            .map_err(e)?;
            id
        }
        None => {
            conn.execute(
                "INSERT INTO reservations(uid, kind, guest, phone, party, table_id, room_id, start_at, nights, advance, note, created_at, updated_at, group_name, source, rate, agent_id)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?12,?13,?14,?15,?16)",
                params![uid(), r.kind, guest, phone, r.party.max(1), table_id, room_id, r.start_at, nights, r.advance, r.note.trim(), now, group, source, r.rate, r.agent_id],
            )
            .map_err(e)?;
            let id = conn.last_insert_rowid();
            if !phone.is_empty() {
                db::upsert_customer(conn, &phone, guest)?;
                let s = db::get_settings(conn)?;
                let shop = s.get("shop_name").cloned().unwrap_or_default();
                let when = chrono::NaiveDateTime::parse_from_str(&r.start_at, "%Y-%m-%dT%H:%M").map_err(e)?;
                let mut text = format!("*Booking confirmed · {shop}*\n\nDear {guest},\n");
                if r.kind == "room" {
                    text.push_str(&format!("Room booked from {} for {nights} night(s).", when.format("%d %b %Y")));
                } else {
                    text.push_str(&format!("Table for {} on {} at {}.", r.party.max(1), when.format("%d %b %Y"), when.format("%I:%M %p")));
                }
                if r.advance > 0 {
                    text.push_str(&format!("\nAdvance received: ₹{}", rupees(r.advance)));
                }
                text.push_str("\n\nWe look forward to welcoming you!");
                db::wa_queue(conn, &clean_phone(&phone), &text, "booking")?;
            }
            id
        }
    };
    Ok(id)
}

pub fn list_reservations(conn: &Connection, from: &str, to: &str) -> Res<Vec<Reservation>> {
    if !valid_day(from) || !valid_day(to) {
        return Err("Choose a valid date range".into());
    }
    let mut st = conn
        .prepare(
            "SELECT r.id, r.kind, r.guest, r.phone, r.party, r.table_id, r.room_id,
                    COALESCE('Table ' || t.name, 'Room ' || m.no, 'Any table'), r.start_at, r.nights, r.advance, r.note, r.status, r.group_name, r.source, r.rate, r.agent_id, r.ci_token != '', r.ci_at
             FROM reservations r LEFT JOIN hrc_tables t ON t.id=r.table_id LEFT JOIN hrc_rooms m ON m.id=r.room_id
             WHERE substr(r.start_at,1,10) BETWEEN ?1 AND ?2 ORDER BY r.start_at",
        )
        .map_err(e)?;
    let rows = st
        .query_map(params![from, to], |r| {
            Ok(Reservation {
                id: r.get(0)?,
                kind: r.get(1)?,
                guest: r.get(2)?,
                phone: r.get(3)?,
                party: r.get(4)?,
                table_id: r.get(5)?,
                room_id: r.get(6)?,
                place: r.get(7)?,
                start_at: r.get(8)?,
                nights: r.get(9)?,
                advance: r.get(10)?,
                note: r.get(11)?,
                status: r.get(12)?,
                group: r.get(13)?,
                source: r.get(14)?,
                rate: r.get(15)?,
                agent_id: r.get(16)?,
                ci_sent: r.get(17)?,
                ci_at: r.get(18)?,
            })
        })
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    Ok(rows)
}

pub fn set_reservation_status(conn: &Connection, id: i64, status: &str) -> Res<()> {
    if !["booked", "arrived", "cancelled", "no_show"].contains(&status) {
        return Err("Invalid status".into());
    }
    conn.execute("UPDATE reservations SET status=?1, updated_at=?2 WHERE id=?3", params![status, now_iso(), id]).map_err(e)?;
    db::audit(conn, "reservation_status", &format!("{id} → {status}"))
}

// ================================================================ cash book

#[derive(Deserialize, Debug)]
pub struct CashInput {
    pub kind: String, // income | expense
    pub category: String,
    pub amount: i64,
    pub mode: String, // Cash | UPI | Card | Bank
    #[serde(default)]
    pub note: String,
    pub day: Option<String>,
}

#[derive(Serialize, Debug)]
pub struct CashEntry {
    pub id: i64,
    pub day: String,
    pub kind: String,
    pub category: String,
    pub amount: i64,
    pub mode: String,
    pub note: String,
    pub user: String,
    pub created_at: String,
    pub auto: bool, // made by salary / advance / due — delete from its own screen
}

pub(crate) fn add_cash_tx(conn: &Connection, c: &CashInput, reference: &str) -> Res<i64> {
    if !["income", "expense"].contains(&c.kind.as_str()) {
        return Err("Choose income or expense".into());
    }
    let category = c.category.trim();
    if category.is_empty() || category.len() > 60 {
        return Err("Choose a category".into());
    }
    if c.amount <= 0 || c.amount > 10_000_000_000 {
        return Err("Enter an amount".into());
    }
    if !["Cash", "UPI", "Card", "Bank"].contains(&c.mode.as_str()) {
        return Err("Invalid payment mode".into());
    }
    let day = c.day.clone().filter(|d| valid_day(d)).unwrap_or_else(today);
    let now = now_iso();
    conn.execute(
        "INSERT INTO cashbook(uid, day, kind, category, amount, mode, note, ref, user, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
        params![uid(), day, c.kind, category, c.amount, c.mode, c.note.trim(), reference, db::current_user(), now],
    )
    .map_err(e)?;
    Ok(conn.last_insert_rowid())
}

pub fn add_cash(conn: &Connection, c: CashInput) -> Res<i64> {
    add_cash_tx(conn, &c, "")
}

pub fn list_cash(conn: &Connection, from: &str, to: &str) -> Res<Vec<CashEntry>> {
    if !valid_day(from) || !valid_day(to) {
        return Err("Choose a valid date range".into());
    }
    let mut st = conn
        .prepare(
            "SELECT id, day, kind, category, amount, mode, note, user, created_at, ref FROM cashbook
             WHERE deleted_at IS NULL AND day BETWEEN ?1 AND ?2 ORDER BY day DESC, id DESC LIMIT 2000",
        )
        .map_err(e)?;
    let rows = st
        .query_map(params![from, to], |r| {
            Ok(CashEntry {
                id: r.get(0)?,
                day: r.get(1)?,
                kind: r.get(2)?,
                category: r.get(3)?,
                amount: r.get(4)?,
                mode: r.get(5)?,
                note: r.get(6)?,
                user: r.get(7)?,
                created_at: r.get(8)?,
                auto: !r.get::<_, String>(9)?.is_empty(),
            })
        })
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    Ok(rows)
}

pub fn delete_cash(conn: &Connection, id: i64) -> Res<()> {
    let reference: String = conn.query_row("SELECT ref FROM cashbook WHERE id=?1", params![id], |r| r.get(0)).map_err(|_| "Entry not found".to_string())?;
    if !reference.is_empty() {
        return Err("This entry was made automatically (salary, advance or due). Change it from its own screen.".into());
    }
    conn.execute("UPDATE cashbook SET deleted_at=?1 WHERE id=?2", params![now_iso(), id]).map_err(e)?;
    db::audit(conn, "cashbook_deleted", &id.to_string())
}

// ================================================================ staff, attendance, salary

#[derive(Serialize, Deserialize, Debug)]
pub struct Employee {
    pub id: Option<i64>,
    pub name: String,
    #[serde(default)]
    pub phone: String,
    #[serde(default)]
    pub job: String,
    pub pay_type: String, // monthly | daily
    pub salary: i64,      // paise per month or per day
    #[serde(default)]
    pub joined: String,
    #[serde(default = "yes")]
    pub active: bool,
}

fn yes() -> bool {
    true
}

pub fn save_employee(conn: &Connection, x: Employee) -> Res<i64> {
    let name = x.name.trim();
    if name.is_empty() {
        return Err("Name is required".into());
    }
    if !["monthly", "daily"].contains(&x.pay_type.as_str()) {
        return Err("Choose monthly or daily pay".into());
    }
    if x.salary < 0 || x.salary > 1_000_000_000 {
        return Err("Salary is out of range".into());
    }
    let joined = if x.joined.is_empty() || valid_day(&x.joined) { x.joined.clone() } else { return Err("Invalid joining date".into()) };
    let now = now_iso();
    match x.id {
        Some(id) => {
            conn.execute(
                "UPDATE employees SET name=?1, phone=?2, job=?3, pay_type=?4, salary=?5, joined=?6, active=?7, updated_at=?8 WHERE id=?9",
                params![name, phone10(&x.phone), x.job.trim(), x.pay_type, x.salary, joined, x.active as i64, now, id],
            )
            .map_err(e)?;
            Ok(id)
        }
        None => {
            conn.execute(
                "INSERT INTO employees(uid, name, phone, job, pay_type, salary, joined, active, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,1,?8,?8)",
                params![uid(), name, phone10(&x.phone), x.job.trim(), x.pay_type, x.salary, joined, now],
            )
            .map_err(e)?;
            Ok(conn.last_insert_rowid())
        }
    }
}

pub fn list_employees(conn: &Connection) -> Res<Vec<Employee>> {
    let mut st = conn
        .prepare("SELECT id, name, phone, job, pay_type, salary, joined, active FROM employees ORDER BY active DESC, name")
        .map_err(e)?;
    let rows = st
        .query_map([], |r| {
            Ok(Employee {
                id: r.get(0)?,
                name: r.get(1)?,
                phone: r.get(2)?,
                job: r.get(3)?,
                pay_type: r.get(4)?,
                salary: r.get(5)?,
                joined: r.get(6)?,
                active: r.get::<_, i64>(7)? == 1,
            })
        })
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    Ok(rows)
}

pub fn get_attendance(conn: &Connection, day: &str) -> Res<Vec<(i64, String)>> {
    let mut st = conn.prepare("SELECT employee_id, status FROM attendance WHERE day=?1").map_err(e)?;
    let rows = st.query_map(params![day], |r| Ok((r.get(0)?, r.get(1)?))).map_err(e)?.collect::<Result<Vec<_>, _>>().map_err(e)?;
    Ok(rows)
}

/// Saves attendance for one day. Status "" removes the mark.
pub fn mark_attendance(conn: &mut Connection, day: &str, marks: Vec<(i64, String)>) -> Res<()> {
    if !valid_day(day) {
        return Err("Invalid date".into());
    }
    let tx = conn.transaction().map_err(e)?;
    for (emp, status) in marks {
        if status.is_empty() {
            tx.execute("DELETE FROM attendance WHERE employee_id=?1 AND day=?2", params![emp, day]).map_err(e)?;
        } else if ["P", "A", "H", "L"].contains(&status.as_str()) {
            tx.execute(
                "INSERT INTO attendance(employee_id, day, status) VALUES (?1,?2,?3) ON CONFLICT(employee_id, day) DO UPDATE SET status=excluded.status",
                params![emp, day, status],
            )
            .map_err(e)?;
        } else {
            return Err("Invalid attendance status".into());
        }
    }
    tx.commit().map_err(e)
}

/// Salary advance — paid now, deducted from that month's salary. Also written to the cash book as an expense.
pub fn add_advance(conn: &mut Connection, employee_id: i64, amount: i64, mode: &str, note: &str) -> Res<()> {
    if amount <= 0 {
        return Err("Enter an amount".into());
    }
    let tx = conn.transaction().map_err(e)?;
    let name: String = tx.query_row("SELECT name FROM employees WHERE id=?1", params![employee_id], |r| r.get(0)).map_err(|_| "Employee not found".to_string())?;
    let day = today();
    tx.execute("INSERT INTO emp_advances(employee_id, day, amount, note, created_at) VALUES (?1,?2,?3,?4,?5)", params![employee_id, day, amount, note.trim(), now_iso()])
        .map_err(e)?;
    let id = tx.last_insert_rowid();
    add_cash_tx(&tx, &CashInput { kind: "expense".into(), category: "Staff advance".into(), amount, mode: mode.into(), note: name, day: None }, &format!("advance:{id}"))?;
    tx.commit().map_err(e)
}

#[derive(Serialize, Debug)]
pub struct SalaryRow {
    pub employee_id: i64,
    pub name: String,
    pub phone: String,
    pub pay_type: String,
    pub rate: i64,
    pub days_in_month: i64,
    pub present: i64,
    pub absent: i64,
    pub half: i64,
    pub leave: i64,
    pub unmarked: i64,
    pub paid_days: f64,
    pub gross: i64,
    pub advance: i64,
    pub paid: Option<(i64, String)>, // net, paid_at — when already paid
}

fn month_bounds(month: &str) -> Res<(NaiveDate, NaiveDate, i64)> {
    let first = NaiveDate::parse_from_str(&format!("{month}-01"), "%Y-%m-%d").map_err(|_| "Choose a valid month".to_string())?;
    let next = if first.month() == 12 { NaiveDate::from_ymd_opt(first.year() + 1, 1, 1) } else { NaiveDate::from_ymd_opt(first.year(), first.month() + 1, 1) }
        .ok_or("Invalid month")?;
    let last = next.pred_opt().ok_or("Invalid month")?;
    Ok((first, last, (next - first).num_days()))
}

/// Salary for a month.
/// Monthly pay: full salary minus absent days (half day = ½). Days not marked count as present.
/// Daily pay: rate × (present + paid leave + ½ half days).
pub fn salary_sheet(conn: &Connection, month: &str) -> Res<Vec<SalaryRow>> {
    let (first, last, dim) = month_bounds(month)?;
    let (f, l) = (first.format("%Y-%m-%d").to_string(), last.format("%Y-%m-%d").to_string());
    let mut out = vec![];
    for emp in list_employees(conn)? {
        let id = emp.id.unwrap_or(0);
        let paid: Option<(i64, String)> = conn
            .query_row("SELECT net, paid_at FROM salaries WHERE employee_id=?1 AND month=?2", params![id, month], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()
            .map_err(e)?;
        if !emp.active && paid.is_none() {
            continue;
        }
        let count = |s: &str| -> Res<i64> {
            conn.query_row("SELECT COUNT(*) FROM attendance WHERE employee_id=?1 AND status=?2 AND day BETWEEN ?3 AND ?4", params![id, s, f, l], |r| r.get(0)).map_err(e)
        };
        let (p, a, h, lv) = (count("P")?, count("A")?, count("H")?, count("L")?);
        let unmarked = (dim - p - a - h - lv).max(0);
        let (first, last) = (first, last);
        // joined during this month: days before joining are not paid
        let before_join = NaiveDate::parse_from_str(&emp.joined, "%Y-%m-%d")
            .ok()
            .filter(|j| *j > first && *j <= last)
            .map(|j| (j - first).num_days())
            .unwrap_or(0);
        let (paid_days, gross) = if emp.pay_type == "monthly" {
            let pd = (dim - before_join) as f64 - a as f64 - 0.5 * h as f64;
            (pd, (emp.salary as f64 * pd / dim as f64).round() as i64)
        } else {
            let pd = p as f64 + lv as f64 + 0.5 * h as f64;
            (pd, (emp.salary as f64 * pd).round() as i64)
        };
        let advance: i64 = conn
            .query_row("SELECT COALESCE(SUM(amount),0) FROM emp_advances WHERE employee_id=?1 AND day BETWEEN ?2 AND ?3", params![id, f, l], |r| r.get(0))
            .map_err(e)?;
        out.push(SalaryRow {
            employee_id: id,
            name: emp.name,
            phone: emp.phone,
            pay_type: emp.pay_type,
            rate: emp.salary,
            days_in_month: dim,
            present: p,
            absent: a,
            half: h,
            leave: lv,
            unmarked,
            paid_days,
            gross,
            advance,
            paid,
        });
    }
    Ok(out)
}

/// Pays one month's salary: saved in salaries, written to the cash book, slip queued on WhatsApp.
/// `days` = present days typed by hand (instead of the attendance count), when given.
pub fn pay_salary(conn: &mut Connection, employee_id: i64, month: &str, bonus: i64, deduction: i64, mode: &str, days: Option<f64>) -> Res<i64> {
    if bonus < 0 || deduction < 0 {
        return Err("Bonus and deduction cannot be negative".into());
    }
    let mut row = salary_sheet(conn, month)?.into_iter().find(|r| r.employee_id == employee_id).ok_or("Employee not found")?;
    if let Some(d) = days {
        if !(0.0..=row.days_in_month as f64).contains(&d) || (d * 2.0).fract() != 0.0 {
            return Err(format!("Days must be between 0 and {} (half days allowed)", row.days_in_month));
        }
        row.paid_days = d;
        row.gross = if row.pay_type == "monthly" { (row.rate as f64 * d / row.days_in_month as f64).round() as i64 } else { (row.rate as f64 * d).round() as i64 };
        db::audit(conn, "salary_days_manual", &format!("{} {month}: {d} days", row.name))?;
    }
    if row.paid.is_some() {
        return Err(format!("{}'s salary for {month} is already paid", row.name));
    }
    let net = (row.gross + bonus - deduction - row.advance).max(0);
    let tx = conn.transaction().map_err(e)?;
    let now = now_iso();
    tx.execute(
        "INSERT INTO salaries(employee_id, month, paid_days, gross, bonus, deduction, advance, net, mode, paid_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
        params![employee_id, month, row.paid_days, row.gross, bonus, deduction, row.advance, net, mode, now],
    )
    .map_err(e)?;
    if net > 0 {
        add_cash_tx(&tx, &CashInput { kind: "expense".into(), category: "Salary".into(), amount: net, mode: mode.into(), note: format!("{} · {month}", row.name), day: None }, &format!("salary:{employee_id}:{month}"))?;
    }
    if !row.phone.is_empty() {
        let shop = db::get_settings(&tx)?.get("shop_name").cloned().unwrap_or_default();
        let mut t = format!("*Salary slip · {shop}*\n{} · {month}\n\n", row.name);
        t.push_str(&format!("Paid days: {} of {}\n", row.paid_days, row.days_in_month));
        t.push_str(&format!("Earned: ₹{}\n", rupees(row.gross)));
        if bonus > 0 {
            t.push_str(&format!("Bonus: ₹{}\n", rupees(bonus)));
        }
        if row.advance > 0 {
            t.push_str(&format!("Advance: −₹{}\n", rupees(row.advance)));
        }
        if deduction > 0 {
            t.push_str(&format!("Other deduction: −₹{}\n", rupees(deduction)));
        }
        t.push_str(&format!("*Net paid: ₹{}* ({mode})", rupees(net)));
        db::wa_queue(&tx, &clean_phone(&row.phone), &t, "salary")?;
    }
    tx.commit().map_err(e)?;
    Ok(net)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conn() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        db::migrate_for_tests(&c);
        c
    }

    #[test]
    fn salary_monthly_and_daily() {
        let mut c = conn();
        let a = save_employee(&c, Employee { id: None, name: "Ravi".into(), phone: "9000000011".into(), job: "Cook".into(), pay_type: "monthly".into(), salary: 3_000_000, joined: "".into(), active: true }).unwrap();
        let b = save_employee(&c, Employee { id: None, name: "Mohan".into(), phone: "".into(), job: "Helper".into(), pay_type: "daily".into(), salary: 50_000, joined: "".into(), active: true }).unwrap();
        mark_attendance(&mut c, "2026-11-02", vec![(a, "A".into()), (b, "P".into())]).unwrap();
        mark_attendance(&mut c, "2026-11-03", vec![(a, "H".into()), (b, "H".into())]).unwrap();
        c.execute("INSERT INTO emp_advances(employee_id, day, amount, created_at) VALUES (?1,'2026-11-10',200000,'x')", params![a]).unwrap();
        let s = salary_sheet(&c, "2026-11").unwrap();
        let ra = s.iter().find(|r| r.employee_id == a).unwrap();
        assert_eq!(ra.days_in_month, 30);
        assert_eq!(ra.paid_days, 28.5);
        assert_eq!(ra.gross, 2_850_000); // 30,000 × 28.5 / 30
        assert_eq!(ra.advance, 200_000);
        let rb = s.iter().find(|r| r.employee_id == b).unwrap();
        assert_eq!(rb.gross, 75_000); // 500 × 1.5
        let net = pay_salary(&mut c, a, "2026-11", 100_000, 0, "Cash", None).unwrap();
        assert_eq!(net, 2_750_000);
        assert!(pay_salary(&mut c, a, "2026-11", 0, 0, "Cash", None).is_err());
        // joined on the 16th: paid for 15 of 30 days
        let j = save_employee(&c, Employee { id: None, name: "New".into(), phone: "".into(), job: "".into(), pay_type: "monthly".into(), salary: 3_000_000, joined: "2026-11-16".into(), active: true }).unwrap();
        let rj = salary_sheet(&c, "2026-11").unwrap().into_iter().find(|r| r.employee_id == j).unwrap();
        assert_eq!((rj.paid_days, rj.gross), (15.0, 1_500_000));
        let exp: i64 = c.query_row("SELECT SUM(amount) FROM cashbook WHERE kind='expense'", [], |r| r.get(0)).unwrap();
        assert_eq!(exp, 2_750_000);
    }

    #[test]
    fn name_only_customer_and_counter_kot() {
        let mut c = conn();
        crate::horeca::seed(&mut c, false).unwrap();
        let id: i64 = c.query_row("SELECT id FROM items WHERE kind='menu' ORDER BY id LIMIT 1", [], |r| r.get(0)).unwrap();
        for _ in 0..2 {
            db::save_bill(&mut c, db::NewBill { redeem: 0, customer: "Ramesh Ji".into(), phone: None, mode: "Cash".into(), discount: 0, lines: vec![db::NewLine { item_id: id, qty: 1, opts: vec![] }], whatsapp: None, split: vec![], channel: None, day: None }).unwrap();
        }
        let list = list_customers(&c, "ramesh", 10, 0).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!((list[0].name.as_str(), list[0].phone.as_str(), list[0].visits), ("Ramesh Ji", "", 2));
        save_customer(&c, CustomerInput { phone: "".into(), name: "Ramesh Ji".into(), address: "Orai".into(), gstin: "".into(), birthday: "".into(), anniversary: "".into(), notes: "".into() }).unwrap();
        assert_eq!(list_customers(&c, "ramesh", 10, 0).unwrap()[0].address, "Orai");
        let (k, jobs) = crate::horeca::counter_kot(&mut c, &[db::NewLine { item_id: id, qty: 2, opts: vec![] }], "Ramesh Ji").unwrap();
        assert_eq!(k.table, "Counter - Ramesh Ji");
        assert!(jobs.len() == 1 && jobs[0].1.len() > 20);
        let (k2, ..) = crate::horeca::counter_kot(&mut c, &[db::NewLine { item_id: id, qty: 1, opts: vec![] }], "").unwrap();
        assert_eq!(k2.no, k.no + 1);
    }

    #[test]
    fn room_double_booking_blocked() {
        let mut c = conn();
        crate::horeca::seed(&mut c, true).unwrap();
        let room: i64 = c.query_row("SELECT id FROM hrc_rooms WHERE no='101'", [], |r| r.get(0)).unwrap();
        let mk = |start: &str, nights: i64| ResvInput { id: None, kind: "room".into(), guest: "A".into(), phone: "".into(), party: 2, table_id: None, room_id: Some(room), start_at: start.into(), nights, advance: 0, note: "".into(), group: String::new(), source: String::new(), rate: 0, agent_id: None };
        save_reservation(&c, mk("2026-12-20T12:00", 3)).unwrap();
        assert!(save_reservation(&c, mk("2026-12-22T12:00", 1)).is_err());
        save_reservation(&c, mk("2026-12-23T12:00", 2)).unwrap();
    }

    #[test]
    fn due_receive_and_customer() {
        let mut c = conn();
        db::seed_items(&mut c).unwrap();
        let id: i64 = c.query_row("SELECT id FROM items WHERE code='R101'", [], |r| r.get(0)).unwrap();
        // ₹567 bill: ₹300 cash + ₹267 due
        let b = db::save_bill(
            &mut c,
            db::NewBill {
                redeem: 0,
                customer: "Asha".into(),
                phone: Some("+91 90000 00001".into()),
                mode: "Cash".into(),
                discount: 0,
                lines: vec![db::NewLine { item_id: id, qty: 1, opts: vec![] }],
                whatsapp: None, split: vec![db::Pay { mode: "Cash".into(), amount: 30000 }, db::Pay { mode: "Credit".into(), amount: 26700 }], channel: None, day: None },
        )
        .unwrap();
        assert_eq!(b.mode, "Split");
        let cu = find_customer(&c, "9000000001").unwrap().unwrap();
        assert_eq!((cu.name.as_str(), cu.visits, cu.spent, cu.due), ("Asha", 1, 56700, 26700));
        assert_eq!(receive_due(&mut c, "Asha", 20000, "UPI").unwrap(), 6700);
        assert!(receive_due(&mut c, "Asha", 9999999, "UPI").is_err());
        let d = crate::reports::day_book(&c, &today(), &today()).unwrap();
        assert_eq!(d.by_mode.iter().find(|m| m.0 == "Cash").unwrap().2, 30000);
        assert_eq!(d.by_mode.iter().find(|m| m.0 == "Credit").unwrap().2, 26700);
        assert_eq!(d.income, 20000);
        assert_eq!(d.cash_in_hand, 30000);
        // split total must match
        let bad = db::save_bill(
            &mut c,
            db::NewBill { redeem: 0, customer: "".into(), phone: None, mode: "Cash".into(), discount: 0, lines: vec![db::NewLine { item_id: id, qty: 1, opts: vec![] }], whatsapp: None, split: vec![db::Pay { mode: "Cash".into(), amount: 99_999_999 }, db::Pay { mode: "UPI".into(), amount: 0 }], channel: None, day: None },
        );
        assert!(bad.is_err());
    }
}

// ---------------------------------------------------------------- offers to customers (CRM)

/// Customers with a mobile number for an offer. `kind`: all | birthday (this month) | anniversary (this month)
/// | inactive (no bill in 30 days) | top (20 who spent most) | regular (5+ visits).
pub fn crm_audience(conn: &Connection, kind: &str) -> Res<Vec<Customer>> {
    let month = chrono::Local::now().format("%m").to_string();
    let since = (chrono::Local::now() - chrono::Duration::days(30)).format("%Y-%m-%d").to_string();
    let all: Vec<Customer> = {
        let mut st = conn.prepare(&format!("{CUSTOMER_SQL} WHERE c.deleted_at IS NULL AND c.phone NOT LIKE '~%' AND length(c.phone) >= 10")).map_err(e)?;
        let rows = st.query_map([], customer_row).map_err(e)?.collect::<Result<Vec<_>, _>>().map_err(e)?;
        rows
    };
    // birthday / anniversary are kept as MM-DD (older entries may be YYYY-MM-DD)
    let in_month = |d: &str| -> bool {
        let p: Vec<&str> = d.trim().split(['-', '/', '.']).collect();
        match p.as_slice() {
            [y, m, _] if y.len() == 4 => format!("{:0>2}", m) == month,
            [m, _] => format!("{:0>2}", m) == month,
            _ => false,
        }
    };
    let mut out: Vec<Customer> = match kind {
        "birthday" => all.into_iter().filter(|c| in_month(&c.birthday)).collect(),
        "anniversary" => all.into_iter().filter(|c| in_month(&c.anniversary)).collect(),
        "inactive" => all.into_iter().filter(|c| c.visits > 0 && c.last_visit.as_deref().unwrap_or("") < since.as_str()).collect(),
        "regular" => all.into_iter().filter(|c| c.visits >= 5).collect(),
        "top" => {
            let mut v = all;
            v.sort_by(|a, b| b.spent.cmp(&a.spent));
            v.truncate(20);
            v
        }
        _ => all,
    };
    out.truncate(1000);
    Ok(out)
}

/// Queues an offer on WhatsApp for each number; {name} becomes the customer's name. At most 200 at a time
/// (WhatsApp may block a number that sends too much).
pub fn send_offer(conn: &Connection, phones: &[String], message: &str) -> Res<usize> {
    crate::licence::need(conn, "whatsapp")?;
    let msg = message.trim();
    if msg.len() < 5 {
        return Err("Write the offer message".into());
    }
    if phones.is_empty() || phones.len() > 200 {
        return Err("Choose between 1 and 200 customers".into());
    }
    let shop: String = conn.query_row("SELECT value FROM settings WHERE key='shop_name'", [], |r| r.get(0)).unwrap_or_default();
    let mut n = 0;
    for p in phones {
        let name: String = conn.query_row("SELECT name FROM customers WHERE phone=?1", params![p], |r| r.get(0)).unwrap_or_default();
        let first = name.split_whitespace().next().unwrap_or("").to_string();
        let body = msg.replace("{name}", if first.is_empty() { "there" } else { &first }).replace("{shop}", &shop);
        let to = crate::horeca::clean_phone(p);
        if to.len() >= 12 {
            db::wa_queue(conn, &to, &body, "offer")?;
            n += 1;
        }
    }
    db::audit(conn, "offer_sent", &format!("{n} customers"))?;
    Ok(n)
}

#[cfg(test)]
mod crm_tests {
    use super::*;

    #[test]
    fn audience_and_offer() {
        let c = Connection::open_in_memory().unwrap();
        db::migrate_for_tests(&c);
        let m = chrono::Local::now().format("%m").to_string();
        c.execute("INSERT INTO customers(uid, phone, name, birthday, created_at, updated_at) VALUES ('a','919876543210','Asha Verma',?1,'x','x')", params![format!("{m}-05")]).unwrap();
        c.execute("INSERT INTO customers(uid, phone, name, birthday, created_at, updated_at) VALUES ('b','919999999999','Ravi','','x','x')", []).unwrap();
        assert_eq!(crm_audience(&c, "all").unwrap().len(), 2);
        let b = crm_audience(&c, "birthday").unwrap();
        assert_eq!(b.len(), 1);
        assert_eq!(send_offer(&c, &[b[0].phone.clone()], "Hi {name}, 10% off at {shop} today").unwrap(), 1);
        let body: String = c.query_row("SELECT body FROM wa_outbox WHERE kind='offer'", [], |r| r.get(0)).unwrap();
        assert!(body.starts_with("Hi Asha, 10% off"));
    }
}

#[cfg(test)]
mod table_booking_tests {
    use super::*;

    fn setup() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        db::migrate_for_tests(&c);
        let now = now_iso();
        for (n, seats) in [("T1", 2), ("T2", 4), ("T3", 6)] {
            c.execute("INSERT INTO hrc_tables(uid,name,seats,qr_token,updated_at) VALUES (?1,?1,?2,?1,?3)", params![n, seats, now]).unwrap();
        }
        c
    }
    fn book(c: &Connection, table: i64, at: &str, party: i64) -> Res<i64> {
        save_reservation(c, ResvInput { id: None, kind: "table".into(), guest: format!("G{table}{at}"), phone: String::new(), party, table_id: Some(table), room_id: None, start_at: at.into(), nights: 1, advance: 0, note: String::new(), group: String::new(), source: "Phone".into(), rate: 0, agent_id: None })
    }

    #[test]
    fn a_table_is_not_booked_twice_within_a_sitting() {
        let c = setup();
        let d = (chrono::Local::now().date_naive() + chrono::Duration::days(3)).to_string();
        let first = book(&c, 2, &format!("{d}T20:00"), 4).unwrap();
        assert!(book(&c, 2, &format!("{d}T21:30"), 2).unwrap_err().contains("already booked"));
        assert!(book(&c, 2, &format!("{d}T18:30"), 2).unwrap_err().contains("already booked"));
        book(&c, 2, &format!("{d}T22:00"), 2).unwrap(); // 2 hours later: free
        book(&c, 1, &format!("{d}T20:00"), 2).unwrap(); // another table: free
        // moving the first booking keeps its own slot; a shorter sitting frees 21:30
        save_reservation(&c, ResvInput { id: Some(first), kind: "table".into(), guest: "Moved".into(), phone: String::new(), party: 4, table_id: Some(2), room_id: None, start_at: format!("{d}T19:45"), nights: 1, advance: 0, note: String::new(), group: String::new(), source: "Phone".into(), rate: 0, agent_id: None }).unwrap();
        c.execute("INSERT INTO settings(key,value) VALUES ('table_slot_min','90')", []).unwrap();
        book(&c, 3, &format!("{d}T20:00"), 6).unwrap();
        assert!(table_free(&c, 3, &format!("{d}T21:00"), 0).is_err());
        table_free(&c, 3, &format!("{d}T21:30"), 0).unwrap();
        // the online page: smallest free table that seats the party
        assert_eq!(pick_table(&c, &format!("{d}T13:00"), 3).unwrap(), 2);
        assert_eq!(pick_table(&c, &format!("{d}T20:00"), 2).unwrap_err().contains("every table"), true);
        assert!(pick_table(&c, &format!("{d}T13:00"), 9).unwrap_err().contains("no table for 9"));
        let (times, free) = table_availability(&c, chrono::NaiveDate::parse_from_str(&d, "%Y-%m-%d").unwrap(), 1).unwrap();
        assert_eq!((times.first().map(String::as_str), times.last().map(String::as_str)), (Some("12:00"), Some("22:00")));
        let at = |t: &str| free[0][times.iter().position(|x| x == t).unwrap()];
        assert_eq!((at("13:00"), at("20:00")), (6, 0));
    }

    #[test]
    fn a_table_booked_soon_shows_on_the_tables_screen() {
        let c = setup();
        let soon = (chrono::Local::now().naive_local() + chrono::Duration::minutes(60)).format("%Y-%m-%dT%H:%M").to_string();
        let later = (chrono::Local::now().naive_local() + chrono::Duration::hours(5)).format("%Y-%m-%dT%H:%M").to_string();
        save_reservation(&c, ResvInput { id: None, kind: "table".into(), guest: "Ravi Kumar".into(), phone: String::new(), party: 4, table_id: Some(2), room_id: None, start_at: soon.clone(), nights: 1, advance: 0, note: String::new(), group: String::new(), source: "Phone".into(), rate: 0, agent_id: None }).unwrap();
        save_reservation(&c, ResvInput { id: None, kind: "table".into(), guest: "Late".into(), phone: String::new(), party: 2, table_id: Some(1), room_id: None, start_at: later, nights: 1, advance: 0, note: String::new(), group: String::new(), source: "Phone".into(), rate: 0, agent_id: None }).unwrap();
        let t = crate::horeca::list_tables(&c).unwrap();
        let b = |n: &str| t.iter().find(|x| x.name == n).unwrap().booking.clone();
        let time = chrono::NaiveDateTime::parse_from_str(&soon, "%Y-%m-%dT%H:%M").unwrap().format("%-I:%M %p").to_string();
        assert_eq!(b("T2"), Some(format!("{time} · Ravi (4)")));
        assert_eq!((b("T1"), b("T3")), (None, None));
    }

    #[test]
    fn reminders_go_once_and_not_right_after_booking() {
        let c = setup();
        c.execute("INSERT INTO settings(key,value) VALUES ('feature_mask','32767') ON CONFLICT(key) DO UPDATE SET value=excluded.value", []).unwrap();
        let soon = (chrono::Local::now().naive_local() + chrono::Duration::minutes(90)).format("%Y-%m-%dT%H:%M").to_string();
        let id = save_reservation(&c, ResvInput { id: None, kind: "table".into(), guest: "Asha".into(), phone: "9876543210".into(), party: 2, table_id: Some(1), room_id: None, start_at: soon.clone(), nights: 1, advance: 0, note: String::new(), group: String::new(), source: "Phone".into(), rate: 0, agent_id: None }).unwrap();
        // booked just now: no reminder (the confirmation went), but it is marked done
        assert_eq!(queue_reminders(&c).unwrap(), 0);
        // booked yesterday: one reminder, once
        c.execute("UPDATE reservations SET reminded=0, created_at=?1 WHERE id=?2", params![(chrono::Local::now() - chrono::Duration::days(1)).to_rfc3339(), id]).unwrap();
        assert_eq!(queue_reminders(&c).unwrap(), 1);
        assert_eq!(queue_reminders(&c).unwrap(), 0);
        let body: String = c.query_row("SELECT body FROM wa_outbox WHERE kind='reminder'", [], |r| r.get(0)).unwrap();
        assert!(body.contains("Asha") && body.contains("table (T1) for 2"), "{body}");
    }
}
