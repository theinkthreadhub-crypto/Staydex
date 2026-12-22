//! Banquet & events, travel agents with commission, and guest ID photos.
//!
//! Banquet: halls (capacity, rate, GST); events go enquiry → tentative → confirmed → done (billed) or
//! cancelled. A hall cannot hold two tentative / confirmed events at overlapping times. Advances are
//! taken on the event; the bill (hall rent, food per plate, extras) uses them as payment.
//! Agents: a booking or stay can come through a travel agent; at check-out the agent earns its
//! commission (a % of the room rent before GST), paid later from the cash book.

use chrono::NaiveDate;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::db::{self, e, now_iso, Pay, PricedLine, Res};

pub const KINDS: [&str; 7] = ["Wedding", "Reception", "Birthday", "Engagement", "Meeting", "Conference", "Other"];

fn valid_day(d: &str) -> bool {
    NaiveDate::parse_from_str(d, "%Y-%m-%d").is_ok()
}

fn valid_time(t: &str) -> bool {
    chrono::NaiveTime::parse_from_str(t, "%H:%M").is_ok()
}

// ---------------------------------------------------------------- halls

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Hall {
    #[serde(default)]
    pub id: i64,
    pub name: String,
    pub capacity: i64,
    /// paise per event, before GST
    pub rate: i64,
    pub gst: i64,
}

pub fn halls(conn: &Connection) -> Res<Vec<Hall>> {
    let mut st = conn.prepare("SELECT id, name, capacity, rate, gst FROM halls WHERE deleted_at IS NULL ORDER BY name").map_err(e)?;
    let rows = st
        .query_map([], |r| Ok(Hall { id: r.get(0)?, name: r.get(1)?, capacity: r.get(2)?, rate: r.get(3)?, gst: r.get(4)? }))
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    Ok(rows)
}

pub fn save_hall(conn: &Connection, h: Hall) -> Res<i64> {
    let name = h.name.trim();
    if name.is_empty() || name.chars().count() > 40 {
        return Err("Hall name is required (max 40 characters)".into());
    }
    if !crate::pms::GST_RATES.contains(&h.gst) || h.rate < 0 || h.capacity < 1 || h.capacity > 10000 {
        return Err("Check the capacity, rate and GST".into());
    }
    let clash: Option<i64> = conn
        .query_row("SELECT id FROM halls WHERE lower(name)=lower(?1) AND deleted_at IS NULL AND id != ?2", params![name, h.id], |r| r.get(0))
        .optional()
        .map_err(e)?;
    if clash.is_some() {
        return Err(format!("{name} already exists"));
    }
    if h.id > 0 {
        conn.execute("UPDATE halls SET name=?1, capacity=?2, rate=?3, gst=?4 WHERE id=?5 AND deleted_at IS NULL", params![name, h.capacity, h.rate, h.gst, h.id]).map_err(e)?;
        db::audit(conn, "hall_saved", name)?;
        return Ok(h.id);
    }
    conn.execute("INSERT INTO halls(name, capacity, rate, gst) VALUES (?1,?2,?3,?4)", params![name, h.capacity, h.rate, h.gst]).map_err(e)?;
    db::audit(conn, "hall_saved", name)?;
    Ok(conn.last_insert_rowid())
}

pub fn delete_hall(conn: &Connection, id: i64) -> Res<()> {
    let ahead: i64 = conn
        .query_row("SELECT COUNT(*) FROM events WHERE hall_id=?1 AND status IN ('enquiry','tentative','confirmed') AND day >= ?2", params![id, db::today()], |r| r.get(0))
        .map_err(e)?;
    if ahead > 0 {
        return Err(format!("This hall has {ahead} event(s) ahead. Move or cancel them first."));
    }
    conn.execute("UPDATE halls SET deleted_at=?1 WHERE id=?2", params![now_iso(), id]).map_err(e)?;
    db::audit(conn, "hall_deleted", &id.to_string())
}

// ---------------------------------------------------------------- events

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Extra {
    pub name: String,
    /// paise before GST
    pub amount: i64,
    pub gst: i64,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct EventInput {
    #[serde(default)]
    pub id: i64,
    pub hall_id: i64,
    pub title: String,
    #[serde(default)]
    pub kind: String,
    pub client: String,
    #[serde(default)]
    pub phone: String,
    #[serde(default)]
    pub company: String,
    #[serde(default)]
    pub gstin: String,
    pub day: String,
    pub start_time: String,
    pub end_time: String,
    #[serde(default)]
    pub guests: i64,
    #[serde(default)]
    pub status: String,
    /// paise before GST; 0 = the hall's rate (new events)
    #[serde(default)]
    pub hall_rate: i64,
    #[serde(default)]
    pub plate_rate: i64,
    #[serde(default)]
    pub plate_gst: i64,
    #[serde(default)]
    pub plates: i64,
    #[serde(default)]
    pub extras: Vec<Extra>,
    #[serde(default)]
    pub menu: String,
    #[serde(default)]
    pub notes: String,
}

#[derive(Serialize, Debug)]
pub struct EventView {
    pub id: i64,
    pub hall_id: i64,
    pub hall: String,
    pub title: String,
    pub kind: String,
    pub client: String,
    pub phone: String,
    pub company: String,
    pub gstin: String,
    pub day: String,
    pub start_time: String,
    pub end_time: String,
    pub guests: i64,
    pub status: String,
    pub hall_rate: i64,
    pub hall_gst: i64,
    pub plate_rate: i64,
    pub plate_gst: i64,
    pub plates: i64,
    pub extras: Vec<Extra>,
    pub menu: String,
    pub notes: String,
    pub bill_no: Option<String>,
    /// with GST
    pub total: i64,
    /// advances − refunds
    pub paid: i64,
}

fn lines_of(v: &EventView, hall_item: i64) -> Vec<PricedLine> {
    let mut out = vec![];
    if v.hall_rate > 0 {
        out.push(PricedLine { item_id: hall_item, name: format!("{} · {} ({})", v.hall, v.title, v.day), qty: 1, price: v.hall_rate, gst: v.hall_gst, track_stock: false, opts: String::new() });
    }
    if v.plate_rate > 0 && v.plates > 0 {
        out.push(PricedLine { item_id: hall_item, name: "Food per plate".into(), qty: v.plates, price: v.plate_rate, gst: v.plate_gst, track_stock: false, opts: String::new() });
    }
    for x in &v.extras {
        if x.amount > 0 {
            out.push(PricedLine { item_id: hall_item, name: x.name.clone(), qty: 1, price: x.amount, gst: x.gst, track_stock: false, opts: String::new() });
        }
    }
    out
}

fn total_of(v: &EventView) -> i64 {
    let l = lines_of(v, 0);
    if l.is_empty() {
        0
    } else {
        db::compute_totals(&l.iter().map(|x| (x.price, x.qty, x.gst)).collect::<Vec<_>>(), 0).total
    }
}

pub fn events(conn: &Connection, from: &str, to: &str) -> Res<Vec<EventView>> {
    if !valid_day(from) || !valid_day(to) {
        return Err("Choose a valid date range".into());
    }
    let mut st = conn
        .prepare(
            "SELECT e.id, e.hall_id, h.name, e.title, e.kind, e.client, e.phone, e.company, e.gstin, e.day, e.start_time, e.end_time, e.guests, e.status,
                    e.hall_rate, e.hall_gst, e.plate_rate, e.plate_gst, e.plates, e.extras, e.menu, e.notes, b.no,
                    COALESCE((SELECT SUM(CASE WHEN p.kind='refund' THEN -p.amount ELSE p.amount END) FROM event_payments p WHERE p.event_id=e.id),0)
             FROM events e JOIN halls h ON h.id=e.hall_id LEFT JOIN bills b ON b.id=e.bill_id
             WHERE e.day BETWEEN ?1 AND ?2 ORDER BY e.day, e.start_time",
        )
        .map_err(e)?;
    let rows = st
        .query_map(params![from, to], |r| {
            let extras: String = r.get(19)?;
            Ok(EventView {
                id: r.get(0)?,
                hall_id: r.get(1)?,
                hall: r.get(2)?,
                title: r.get(3)?,
                kind: r.get(4)?,
                client: r.get(5)?,
                phone: r.get(6)?,
                company: r.get(7)?,
                gstin: r.get(8)?,
                day: r.get(9)?,
                start_time: r.get(10)?,
                end_time: r.get(11)?,
                guests: r.get(12)?,
                status: r.get(13)?,
                hall_rate: r.get(14)?,
                hall_gst: r.get(15)?,
                plate_rate: r.get(16)?,
                plate_gst: r.get(17)?,
                plates: r.get(18)?,
                extras: serde_json::from_str(&extras).unwrap_or_default(),
                menu: r.get(20)?,
                notes: r.get(21)?,
                bill_no: r.get(22)?,
                total: 0,
                paid: r.get(23)?,
            })
        })
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    Ok(rows.into_iter().map(|mut v| { v.total = total_of(&v); v }).collect())
}

fn event(conn: &Connection, id: i64) -> Res<EventView> {
    let day: String = conn.query_row("SELECT day FROM events WHERE id=?1", params![id], |r| r.get(0)).map_err(|_| "Event not found".to_string())?;
    events(conn, &day, &day)?.into_iter().find(|v| v.id == id).ok_or_else(|| "Event not found".to_string())
}

/// No two tentative / confirmed events in one hall at overlapping times on a day.
fn check_hall(conn: &Connection, hall: i64, day: &str, start: &str, end: &str, skip: i64) -> Res<()> {
    let mut st = conn
        .prepare("SELECT title, client, start_time, end_time FROM events WHERE hall_id=?1 AND day=?2 AND status IN ('tentative','confirmed') AND id != ?3")
        .map_err(e)?;
    let rows: Vec<(String, String, String, String)> = st.query_map(params![hall, day, skip], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    for (title, client, s, en) in rows {
        if start < en.as_str() && s.as_str() < end {
            return Err(format!("The hall is booked {s}–{en} for {title} ({client})"));
        }
    }
    Ok(())
}

pub fn save_event(conn: &Connection, v: EventInput) -> Res<i64> {
    let title = v.title.trim();
    let client = v.client.trim();
    if title.is_empty() || client.is_empty() {
        return Err("Event name and client name are required".into());
    }
    if !valid_day(&v.day) || !valid_time(&v.start_time) || !valid_time(&v.end_time) || v.start_time >= v.end_time {
        return Err("Choose the date, and a start time before the end time".into());
    }
    let status = if v.status.is_empty() { "enquiry" } else { v.status.as_str() };
    if !["enquiry", "tentative", "confirmed"].contains(&status) {
        return Err("Choose enquiry, tentative or confirmed".into());
    }
    let kind = if KINDS.contains(&v.kind.as_str()) { v.kind.as_str() } else { "Other" };
    let (hall_rate, hall_gst, cap): (i64, i64, i64) = conn
        .query_row("SELECT rate, gst, capacity FROM halls WHERE id=?1 AND deleted_at IS NULL", params![v.hall_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .map_err(|_| "Choose a hall".to_string())?;
    if v.guests > cap {
        return Err(format!("The hall holds {cap} guests"));
    }
    let plate_gst = if crate::pms::GST_RATES.contains(&v.plate_gst) && v.plate_gst > 0 { v.plate_gst } else { 5 };
    if v.plate_rate < 0 || v.plates < 0 || v.hall_rate < 0 || v.extras.len() > 20 {
        return Err("Check the rates".into());
    }
    for x in &v.extras {
        if x.name.trim().is_empty() || x.amount < 0 || !crate::pms::GST_RATES.contains(&x.gst) {
            return Err("Each extra needs a name, an amount and a GST rate".into());
        }
    }
    let gstin = v.gstin.trim().to_uppercase();
    if !gstin.is_empty() && gstin.len() != 15 {
        return Err("GSTIN must be 15 letters and digits".into());
    }
    if status != "enquiry" {
        check_hall(conn, v.hall_id, &v.day, &v.start_time, &v.end_time, v.id)?;
    }
    let rate = if v.hall_rate > 0 { v.hall_rate } else if v.id == 0 { hall_rate } else { 0 };
    let extras = serde_json::to_string(&v.extras).map_err(e)?;
    let now = now_iso();
    let phone = db::phone10(&v.phone);
    if v.id > 0 {
        let (st, bill): (String, Option<i64>) = conn.query_row("SELECT status, bill_id FROM events WHERE id=?1", params![v.id], |r| Ok((r.get(0)?, r.get(1)?))).map_err(|_| "Event not found".to_string())?;
        if bill.is_some() || st == "done" || st == "cancelled" {
            return Err("A billed or cancelled event cannot be changed".into());
        }
        conn.execute(
            "UPDATE events SET hall_id=?1, title=?2, kind=?3, client=?4, phone=?5, company=?6, gstin=?7, day=?8, start_time=?9, end_time=?10, guests=?11, status=?12,
                    hall_rate=?13, hall_gst=?14, plate_rate=?15, plate_gst=?16, plates=?17, extras=?18, menu=?19, notes=?20, updated_at=?21 WHERE id=?22",
            params![v.hall_id, title, kind, client, phone, v.company.trim(), gstin, v.day, v.start_time, v.end_time, v.guests.max(0), status, rate, hall_gst, v.plate_rate, plate_gst, v.plates, extras, v.menu.trim(), v.notes.trim(), now, v.id],
        )
        .map_err(e)?;
        db::audit(conn, "event_saved", &format!("{title} · {}", v.day))?;
        return Ok(v.id);
    }
    conn.execute(
        "INSERT INTO events(hall_id, title, kind, client, phone, company, gstin, day, start_time, end_time, guests, status, hall_rate, hall_gst, plate_rate, plate_gst, plates, extras, menu, notes, created_at, updated_at, user)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?21,?22)",
        params![v.hall_id, title, kind, client, phone, v.company.trim(), gstin, v.day, v.start_time, v.end_time, v.guests.max(0), status, rate, hall_gst, v.plate_rate, plate_gst, v.plates, extras, v.menu.trim(), v.notes.trim(), now, db::current_user()],
    )
    .map_err(e)?;
    let id = conn.last_insert_rowid();
    if !phone.is_empty() {
        db::upsert_customer(conn, &phone, client)?;
    }
    db::audit(conn, "event_saved", &format!("{title} · {}", v.day))?;
    Ok(id)
}

/// Change the stage: enquiry, tentative, confirmed or cancelled (a confirmed event gets a WhatsApp confirmation).
pub fn set_event_status(conn: &Connection, id: i64, status: &str) -> Res<()> {
    let v = event(conn, id)?;
    if v.bill_no.is_some() || v.status == "done" {
        return Err("This event is already billed".into());
    }
    if !["enquiry", "tentative", "confirmed", "cancelled"].contains(&status) {
        return Err("Unknown stage".into());
    }
    if status == "tentative" || status == "confirmed" {
        check_hall(conn, v.hall_id, &v.day, &v.start_time, &v.end_time, id)?;
    }
    if status == "cancelled" && v.paid > 0 {
        return Err(format!("₹{} advance is with you. Give it back first (Payment → Refund).", v.paid / 100));
    }
    conn.execute("UPDATE events SET status=?1, updated_at=?2 WHERE id=?3", params![status, now_iso(), id]).map_err(e)?;
    if status == "confirmed" && !v.phone.is_empty() {
        let s = db::get_settings(conn)?;
        let shop = s.get("shop_name").cloned().unwrap_or_default();
        let d = NaiveDate::parse_from_str(&v.day, "%Y-%m-%d").map_err(e)?;
        let text = format!(
            "*Event confirmed · {shop}*\n\nDear {},\n{} at {} on {}, {}–{}{}.\n\nWe look forward to hosting you!",
            v.client,
            v.title,
            v.hall,
            d.format("%d %b %Y"),
            v.start_time,
            v.end_time,
            if v.paid > 0 { format!("\nAdvance received: ₹{}", v.paid / 100) } else { String::new() }
        );
        db::wa_queue(conn, &crate::horeca::clean_phone(&v.phone), &text, "booking")?;
    }
    db::audit(conn, "event_status", &format!("{} → {status}", v.title))
}

pub fn event_payment(conn: &Connection, id: i64, kind: &str, mode: &str, amount: i64) -> Res<()> {
    let v = event(conn, id)?;
    if v.bill_no.is_some() {
        return Err("This event is already billed".into());
    }
    if !["advance", "refund"].contains(&kind) || !crate::folio::PAY_MODES.contains(&mode) || amount <= 0 {
        return Err("Enter the amount and choose Cash, UPI or Card".into());
    }
    if kind == "refund" && amount > v.paid {
        return Err(format!("Only ₹{} has been paid", v.paid / 100));
    }
    conn.execute("INSERT INTO event_payments(event_id, kind, mode, amount, at, user) VALUES (?1,?2,?3,?4,?5,?6)", params![id, kind, mode, amount, now_iso(), db::current_user()]).map_err(e)?;
    db::audit(conn, &format!("event_{kind}"), &format!("{} · {mode} ₹{}", v.title, amount / 100))
}

fn hall_item(tx: &rusqlite::Transaction) -> Res<i64> {
    if let Some(id) = tx.query_row("SELECT id FROM items WHERE code='BANQUET'", [], |r| r.get(0)).optional().map_err(e)? {
        return Ok(id);
    }
    tx.execute(
        "INSERT INTO items(uid, code, name, cat, price, gst, stock, kind, veg, track_stock, updated_at) VALUES (?1,'BANQUET','Banquet','Banquet',0,18,0,'service',1,0,?2)",
        params![db::uid(), now_iso()],
    )
    .map_err(e)?;
    Ok(tx.last_insert_rowid())
}

/// The event's bill: hall rent, food per plate, extras; advances are its first payment, the rest by `mode`.
pub fn bill_event(conn: &mut Connection, id: i64, mode: &str, discount: i64, split: &[Pay]) -> Res<db::BillSummary> {
    let v = event(conn, id)?;
    if v.bill_no.is_some() || v.status == "done" {
        return Err("This event is already billed".into());
    }
    if v.status == "cancelled" {
        return Err("This event is cancelled".into());
    }
    let tx = conn.transaction().map_err(e)?;
    let item = hall_item(&tx)?;
    let lines = lines_of(&v, item);
    if lines.is_empty() {
        return Err("Add the hall rent, plates or extras first".into());
    }
    let t = db::compute_totals(&lines.iter().map(|l| (l.price, l.qty, l.gst)).collect::<Vec<_>>(), discount);
    // advances by mode (refunds taken out of the largest)
    let mut st = tx.prepare("SELECT kind, mode, amount FROM event_payments WHERE event_id=?1").map_err(e)?;
    let rows: Vec<(String, String, i64)> = st.query_map(params![id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    drop(st);
    let mut paid: Vec<Pay> = vec![];
    let mut owed = 0;
    for (k, m, a) in rows {
        if k == "refund" {
            owed += a;
            continue;
        }
        match paid.iter_mut().find(|p| p.mode == m) {
            Some(p) => p.amount += a,
            None => paid.push(Pay { mode: m, amount: a }),
        }
    }
    paid.sort_by_key(|p| std::cmp::Reverse(p.amount));
    for p in paid.iter_mut() {
        let cut = p.amount.min(owed);
        p.amount -= cut;
        owed -= cut;
    }
    paid.retain(|p| p.amount > 0);
    let pre: i64 = paid.iter().map(|p| p.amount).sum();
    if pre > t.total {
        return Err(format!("₹{} more was paid than the bill. Give it back first (Payment → Refund).", (pre - t.total) / 100));
    }
    let mut parts = paid;
    if t.total > pre {
        if split.len() > 1 {
            parts.extend(split.iter().cloned());
        } else {
            parts.push(Pay { mode: split.first().map(|p| p.mode.clone()).unwrap_or_else(|| mode.to_string()), amount: t.total - pre });
        }
    }
    let (m, parts) = match parts.len() {
        0 => (mode.to_string(), vec![]),
        1 => (parts[0].mode.clone(), vec![]),
        _ => (mode.to_string(), parts),
    };
    let customer = if v.company.is_empty() { v.client.clone() } else { v.company.clone() };
    if !v.company.is_empty() && !v.gstin.is_empty() {
        let key = db::name_key(&v.company);
        db::upsert_customer(&tx, &key, &v.company)?;
        tx.execute("UPDATE customers SET gstin=?1 WHERE phone=?2", params![v.gstin, key]).map_err(e)?;
    }
    let phone = if v.company.is_empty() { v.phone.clone() } else { String::new() };
    let (bill_id, b) = db::insert_bill(&tx, &customer, &phone, &m, "banquet", &lines, discount, &parts)?;
    tx.execute("UPDATE events SET status='done', bill_id=?1, updated_at=?2 WHERE id=?3", params![bill_id, now_iso(), id]).map_err(e)?;
    if !v.phone.is_empty() {
        crate::horeca::queue_bill_whatsapp(&tx, bill_id, &v.phone)?;
    }
    tx.commit().map_err(e)?;
    Ok(b)
}

// ---------------------------------------------------------------- travel agents

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Agent {
    #[serde(default)]
    pub id: i64,
    pub name: String,
    #[serde(default)]
    pub phone: String,
    #[serde(default)]
    pub gstin: String,
    pub pct: i64,
    /// commission still to pay (paise)
    #[serde(default)]
    pub due: i64,
}

pub fn agents(conn: &Connection) -> Res<Vec<Agent>> {
    let mut st = conn
        .prepare("SELECT a.id, a.name, a.phone, a.gstin, a.pct, COALESCE((SELECT SUM(amount) FROM agent_commissions c WHERE c.agent_id=a.id AND c.status='due'),0) FROM agents a WHERE a.deleted_at IS NULL ORDER BY a.name")
        .map_err(e)?;
    let rows = st
        .query_map([], |r| Ok(Agent { id: r.get(0)?, name: r.get(1)?, phone: r.get(2)?, gstin: r.get(3)?, pct: r.get(4)?, due: r.get(5)? }))
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    Ok(rows)
}

pub fn save_agent(conn: &Connection, a: Agent) -> Res<i64> {
    let name = a.name.trim();
    if name.is_empty() || !(0..=50).contains(&a.pct) {
        return Err("Agent name and a commission between 0 and 50% are required".into());
    }
    let phone = db::phone10(&a.phone);
    if a.id > 0 {
        conn.execute("UPDATE agents SET name=?1, phone=?2, gstin=?3, pct=?4 WHERE id=?5 AND deleted_at IS NULL", params![name, phone, a.gstin.trim().to_uppercase(), a.pct, a.id]).map_err(e)?;
        db::audit(conn, "agent_saved", name)?;
        return Ok(a.id);
    }
    conn.execute("INSERT INTO agents(name, phone, gstin, pct) VALUES (?1,?2,?3,?4)", params![name, phone, a.gstin.trim().to_uppercase(), a.pct]).map_err(e)?;
    db::audit(conn, "agent_saved", name)?;
    Ok(conn.last_insert_rowid())
}

pub fn delete_agent(conn: &Connection, id: i64) -> Res<()> {
    let due: i64 = conn.query_row("SELECT COUNT(*) FROM agent_commissions WHERE agent_id=?1 AND status='due'", params![id], |r| r.get(0)).map_err(e)?;
    if due > 0 {
        return Err("This agent still has commission due. Pay it first.".into());
    }
    conn.execute("UPDATE agents SET deleted_at=?1 WHERE id=?2", params![now_iso(), id]).map_err(e)?;
    db::audit(conn, "agent_deleted", &id.to_string())
}

/// Booking or guest in house came through this agent (None = direct).
pub fn set_agent(conn: &Connection, kind: &str, id: i64, agent: Option<i64>) -> Res<()> {
    if let Some(a) = agent {
        let ok: i64 = conn.query_row("SELECT COUNT(*) FROM agents WHERE id=?1 AND deleted_at IS NULL", params![a], |r| r.get(0)).map_err(e)?;
        if ok == 0 {
            return Err("Agent not found".into());
        }
    }
    let n = match kind {
        "booking" => conn.execute("UPDATE reservations SET agent_id=?1 WHERE id=?2", params![agent, id]).map_err(e)?,
        "stay" => conn.execute("UPDATE hrc_stays SET agent_id=?1 WHERE id=?2 AND status='in'", params![agent, id]).map_err(e)?,
        _ => return Err("Unknown".into()),
    };
    if n == 0 {
        return Err("Not found".into());
    }
    Ok(())
}

/// At check-out: the agent's commission on the room rent (before GST) billed for this stay.
pub fn record_commission(tx: &Connection, stay_id: i64) -> Res<()> {
    let row: Option<(i64, String, i64)> = tx
        .query_row(
            "SELECT s.agent_id, s.guest, a.pct FROM hrc_stays s JOIN agents a ON a.id=s.agent_id WHERE s.id=?1",
            params![stay_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(e)?;
    let Some((agent, guest, pct)) = row else { return Ok(()) };
    let (bill_id, base): (Option<i64>, i64) = tx
        .query_row(
            "SELECT s.bill_id, COALESCE((SELECT SUM(l.amount) FROM bill_lines l JOIN items i ON i.id=l.item_id WHERE i.code='ROOM' AND l.bill_id IN (s.bill_id, s.company_bill_id)),0)
             FROM hrc_stays s WHERE s.id=?1",
            params![stay_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(e)?;
    if base <= 0 || pct <= 0 {
        return Ok(());
    }
    tx.execute(
        "INSERT OR IGNORE INTO agent_commissions(agent_id, stay_id, bill_id, guest, base, pct, amount, at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
        params![agent, stay_id, bill_id, guest, base, pct, base * pct / 100, now_iso()],
    )
    .map_err(e)?;
    Ok(())
}

#[derive(Serialize, Debug)]
pub struct Commission {
    pub id: i64,
    pub agent: String,
    pub guest: String,
    pub bill_no: Option<String>,
    pub base: i64,
    pub pct: i64,
    pub amount: i64,
    pub status: String,
    pub at: String,
    pub paid_at: Option<String>,
    pub mode: String,
}

pub fn commissions(conn: &Connection, only_due: bool) -> Res<Vec<Commission>> {
    let mut st = conn
        .prepare(
            "SELECT c.id, a.name, c.guest, b.no, c.base, c.pct, c.amount, c.status, c.at, c.paid_at, c.mode
             FROM agent_commissions c JOIN agents a ON a.id=c.agent_id LEFT JOIN bills b ON b.id=c.bill_id
             WHERE (?1=0 OR c.status='due') ORDER BY c.status='paid', c.id DESC LIMIT 500",
        )
        .map_err(e)?;
    let rows = st
        .query_map(params![only_due as i64], |r| {
            Ok(Commission { id: r.get(0)?, agent: r.get(1)?, guest: r.get(2)?, bill_no: r.get(3)?, base: r.get(4)?, pct: r.get(5)?, amount: r.get(6)?, status: r.get(7)?, at: r.get(8)?, paid_at: r.get(9)?, mode: r.get(10)? })
        })
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    Ok(rows)
}

/// Pays an agent all its due commission; the payment goes in the cash book as an expense.
pub fn pay_agent(conn: &mut Connection, agent_id: i64, mode: &str) -> Res<i64> {
    if !["Cash", "UPI", "Card", "Bank"].contains(&mode) {
        return Err("Choose how you paid".into());
    }
    let tx = conn.transaction().map_err(e)?;
    let (name, due): (String, i64) = tx
        .query_row("SELECT a.name, COALESCE((SELECT SUM(amount) FROM agent_commissions c WHERE c.agent_id=a.id AND c.status='due'),0) FROM agents a WHERE a.id=?1", params![agent_id], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(|_| "Agent not found".to_string())?;
    if due <= 0 {
        return Err("Nothing is due to this agent".into());
    }
    let now = now_iso();
    tx.execute("UPDATE agent_commissions SET status='paid', paid_at=?1, mode=?2 WHERE agent_id=?3 AND status='due'", params![now, mode, agent_id]).map_err(e)?;
    crate::biz::add_cash(&tx, crate::biz::CashInput { kind: "expense".into(), category: "Agent commission".into(), amount: due, mode: mode.into(), note: name.clone(), day: None })?;
    db::audit(&tx, "agent_paid", &format!("{name} · ₹{}", due / 100))?;
    tx.commit().map_err(e)?;
    Ok(due)
}

// ---------------------------------------------------------------- guest ID photos

/// Photo or scan of the guest's ID, kept with the stay (in the database, so backups carry it). Max 3 MB.
pub fn save_id_photo(conn: &Connection, stay_id: i64, file: &str, data: &[u8]) -> Res<()> {
    let ext = file.rsplit('.').next().unwrap_or("").to_lowercase();
    if !["jpg", "jpeg", "png", "webp", "pdf"].contains(&ext.as_str()) {
        return Err("Choose a photo (JPG, PNG) or a PDF".into());
    }
    if data.is_empty() || data.len() > 3 * 1024 * 1024 {
        return Err("The file must be under 3 MB".into());
    }
    let ok: i64 = conn.query_row("SELECT COUNT(*) FROM hrc_stays WHERE id=?1", params![stay_id], |r| r.get(0)).map_err(e)?;
    if ok == 0 {
        return Err("Stay not found".into());
    }
    conn.execute(
        "INSERT INTO guest_ids(stay_id, file, data, at) VALUES (?1,?2,?3,?4) ON CONFLICT(stay_id) DO UPDATE SET file=excluded.file, data=excluded.data, at=excluded.at",
        params![stay_id, format!("id-{stay_id}.{ext}"), data, now_iso()],
    )
    .map_err(e)?;
    db::audit(conn, "guest_id_saved", &format!("stay {stay_id}"))
}

pub fn id_photo(conn: &Connection, stay_id: i64) -> Res<(String, Vec<u8>)> {
    conn.query_row("SELECT file, data FROM guest_ids WHERE stay_id=?1", params![stay_id], |r| Ok((r.get(0)?, r.get(1)?))).map_err(|_| "No ID photo for this guest".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> Connection {
        let mut c = Connection::open_in_memory().unwrap();
        db::migrate_for_tests(&c);
        crate::horeca::seed(&mut c, true).unwrap();
        c
    }

    fn ev(hall: i64, day: &str, s: &str, en: &str, status: &str) -> EventInput {
        EventInput {
            id: 0, hall_id: hall, title: "Sharma Wedding".into(), kind: "Wedding".into(), client: "R. Sharma".into(), phone: "9000000066".into(), company: String::new(), gstin: String::new(),
            day: day.into(), start_time: s.into(), end_time: en.into(), guests: 200, status: status.into(), hall_rate: 0, plate_rate: 45000, plate_gst: 5, plates: 200,
            extras: vec![Extra { name: "Decoration".into(), amount: 2000000, gst: 18 }], menu: "Veg thali".into(), notes: String::new(),
        }
    }

    #[test]
    fn banquet_flow() {
        let mut c = setup();
        let hall = save_hall(&c, Hall { id: 0, name: "Grand Hall".into(), capacity: 300, rate: 5000000, gst: 18 }).unwrap();
        assert!(save_hall(&c, Hall { id: 0, name: "grand hall".into(), capacity: 10, rate: 0, gst: 18 }).is_err());
        let d = (chrono::Local::now().date_naive() + chrono::Duration::days(10)).to_string();
        let a = save_event(&c, ev(hall, &d, "18:00", "23:00", "confirmed")).unwrap();
        // an enquiry for the same time is fine; confirming it is not
        let b = save_event(&c, ev(hall, &d, "20:00", "22:00", "enquiry")).unwrap();
        assert!(set_event_status(&c, b, "confirmed").unwrap_err().contains("booked"));
        save_event(&c, ev(hall, &d, "10:00", "14:00", "tentative")).unwrap();
        assert!(save_event(&c, EventInput { guests: 500, ..ev(hall, &d, "08:00", "09:00", "enquiry") }).is_err());
        event_payment(&c, a, "advance", "UPI", 10000000).unwrap();
        assert!(event_payment(&c, a, "refund", "Cash", 999999999).is_err());
        assert!(set_event_status(&c, a, "cancelled").is_err(), "advance must be returned first");
        let v = event(&c, a).unwrap();
        assert_eq!(v.hall_rate, 5000000);
        assert_eq!(v.paid, 10000000);
        let bill = bill_event(&mut c, a, "Cash", 0, &[]).unwrap();
        assert_eq!(bill.total, v.total);
        let parts: Vec<(String, i64)> = c.prepare("SELECT p.mode, p.amount FROM bill_payments p JOIN bills b ON b.id=p.bill_id WHERE b.no=?1 ORDER BY p.amount").unwrap()
            .query_map(params![bill.no], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().flatten().collect();
        assert!(parts.iter().any(|p| p.0 == "UPI" && p.1 == 10000000), "{parts:?}");
        assert!(bill_event(&mut c, a, "Cash", 0, &[]).is_err());
        assert!(save_event(&c, EventInput { id: a, ..ev(hall, &d, "18:00", "23:00", "confirmed") }).is_err(), "billed events are locked");
        assert!(delete_hall(&c, hall).is_err());
    }

    #[test]
    fn agent_commission_on_checkout() {
        let mut c = setup();
        let ag = save_agent(&c, Agent { id: 0, name: "Yatra Travels".into(), phone: "9000000077".into(), gstin: String::new(), pct: 10, due: 0 }).unwrap();
        let room: i64 = c.query_row("SELECT id FROM hrc_rooms WHERE no='101'", [], |r| r.get(0)).unwrap();
        let s = crate::horeca::check_in(&mut c, crate::horeca::CheckIn { room_id: room, guest: "Agent Guest".into(), phone: String::new(), id_proof: String::new(), guests: 1, nights: 2, advance: 0, id_type: String::new(), address: String::new(), resv_id: None, rate: 200000, reg: None }).unwrap();
        set_agent(&c, "stay", s, Some(ag)).unwrap();
        crate::folio::post_charge(&c, crate::folio::ChargeInput { stay_id: s, kind: "laundry".into(), name: "Laundry".into(), qty: 1, price: 10000, gst: 18, gst_incl: false, folio: String::new() }).unwrap();
        crate::folio::check_out(&mut c, crate::folio::CheckOutInput { stay_id: s, nights: 2, mode: "Cash".into(), split: vec![], discount: 0, company_mode: String::new() }).unwrap();
        let list = commissions(&c, true).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!((list[0].base, list[0].amount), (400000, 40000), "10% of room rent only, not laundry");
        assert_eq!(agents(&c).unwrap()[0].due, 40000);
        assert!(delete_agent(&c, ag).is_err());
        assert_eq!(pay_agent(&mut c, ag, "UPI").unwrap(), 40000);
        let exp: i64 = c.query_row("SELECT COUNT(*) FROM cashbook WHERE category='Agent commission' AND amount=40000", [], |r| r.get(0)).unwrap();
        assert_eq!(exp, 1);
        // guest ID photo
        assert!(save_id_photo(&c, s, "id.exe", b"x").is_err());
        save_id_photo(&c, s, "aadhaar.jpg", b"jpegdata").unwrap();
        assert_eq!(id_photo(&c, s).unwrap().1, b"jpegdata");
    }
}
