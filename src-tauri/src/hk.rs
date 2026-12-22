//! Hotel operations (PMS phase 3) and night audit with hotel reports (phase 4).
//!
//! Housekeeping: rooms to clean (after check-out or a transfer) and rooms with a guest to service,
//! who is on it, mark clean. Maintenance: tickets per room, an urgent one can take the room out of
//! sale until it is fixed. Lost & found: what was found, where, and who got it back.
//! Night audit: closes a business day — posts that night's room charge to every in-house guest,
//! marks bookings that never arrived as no-show, and records the day's figures.

use chrono::{Duration, NaiveDate};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use crate::db::{self, e, now_iso, Res};

// ---------------------------------------------------------------- housekeeping

#[derive(Serialize, Debug)]
pub struct HkRoom {
    pub id: i64,
    pub no: String,
    pub r#type: String,
    pub floor: String,
    /// dirty (to clean after a guest left) | stayover (guest inside) | clean | maintenance
    pub state: String,
    pub by: String,
    pub guest: String,
    /// a booking arrives today: clean this one first
    pub arrival: bool,
    pub tickets: i64,
}

pub fn board(conn: &Connection) -> Res<Vec<HkRoom>> {
    let t = chrono::Local::now().date_naive();
    let bars = crate::pms::bars(conn, t, t + Duration::days(1))?;
    let mut st = conn
        .prepare(
            "SELECT r.id, r.no, r.type, r.floor, r.status, r.hk_by, COALESCE(s.guest,''),
                    (SELECT COUNT(*) FROM maint_tickets m WHERE m.room_id=r.id AND m.status='open')
             FROM hrc_rooms r LEFT JOIN hrc_stays s ON s.room_id=r.id AND s.status='in' WHERE r.deleted_at IS NULL ORDER BY r.no",
        )
        .map_err(e)?;
    let rows = st
        .query_map([], |r| {
            let id: i64 = r.get(0)?;
            let no: String = r.get(1)?;
            let floor: String = r.get(3)?;
            let status: String = r.get(4)?;
            let guest: String = r.get(6)?;
            Ok(HkRoom {
                id,
                floor: if floor.is_empty() { crate::pms::floor_of(&no) } else { floor },
                no,
                r#type: r.get(2)?,
                state: if !guest.is_empty() { "stayover".into() } else if status == "cleaning" { "dirty".into() } else if status == "blocked" { "maintenance".into() } else { "clean".into() },
                by: r.get(5)?,
                guest,
                arrival: bars.iter().any(|b| b.kind == "resv" && b.room_id == id),
                tickets: r.get(7)?,
            })
        })
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    Ok(rows)
}

/// Who cleans the room ('' = nobody yet).
pub fn assign(conn: &Connection, room_id: i64, by: &str) -> Res<()> {
    let by: String = by.trim().chars().take(40).collect();
    let n = conn.execute("UPDATE hrc_rooms SET hk_by=?1, updated_at=?2 WHERE id=?3 AND deleted_at IS NULL", params![by, now_iso(), room_id]).map_err(e)?;
    if n == 0 {
        return Err("Room not found".into());
    }
    Ok(())
}

/// Room cleaned: a free room becomes ready to sell (a room with a guest stays occupied).
pub fn mark_clean(conn: &Connection, room_id: i64) -> Res<()> {
    let (no, status, by): (String, String, String) = conn
        .query_row("SELECT no, status, hk_by FROM hrc_rooms WHERE id=?1 AND deleted_at IS NULL", params![room_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .map_err(|_| "Room not found".to_string())?;
    if status == "blocked" {
        return Err(format!("Room {no} is under maintenance. Close its ticket first."));
    }
    conn.execute("UPDATE hrc_rooms SET status='ready', hk_by='', updated_at=?1 WHERE id=?2", params![now_iso(), room_id]).map_err(e)?;
    db::audit(conn, "room_cleaned", &format!("{no}{}", if by.is_empty() { String::new() } else { format!(" · {by}") }))
}

// ---------------------------------------------------------------- maintenance

#[derive(Serialize, Debug)]
pub struct Ticket {
    pub id: i64,
    pub room_id: Option<i64>,
    pub room: String,
    pub issue: String,
    pub priority: String,
    pub status: String,
    pub block: bool,
    pub note: String,
    pub created_at: String,
    pub done_at: Option<String>,
    pub user: String,
}

pub fn tickets(conn: &Connection, open_only: bool) -> Res<Vec<Ticket>> {
    let mut st = conn
        .prepare(
            "SELECT m.id, m.room_id, COALESCE(r.no,'Common area'), m.issue, m.priority, m.status, m.block, m.note, m.created_at, m.done_at, m.user
             FROM maint_tickets m LEFT JOIN hrc_rooms r ON r.id=m.room_id
             WHERE (?1=0 OR m.status='open') ORDER BY m.status='done', CASE m.priority WHEN 'urgent' THEN 0 WHEN 'normal' THEN 1 ELSE 2 END, m.id DESC LIMIT 300",
        )
        .map_err(e)?;
    let rows = st
        .query_map(params![open_only as i64], |r| {
            Ok(Ticket {
                id: r.get(0)?,
                room_id: r.get(1)?,
                room: r.get(2)?,
                issue: r.get(3)?,
                priority: r.get(4)?,
                status: r.get(5)?,
                block: r.get::<_, i64>(6)? != 0,
                note: r.get(7)?,
                created_at: r.get(8)?,
                done_at: r.get(9)?,
                user: r.get(10)?,
            })
        })
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    Ok(rows)
}

/// New maintenance ticket. `block`: take a free room out of sale (Maintenance) until the ticket is done.
pub fn add_ticket(conn: &Connection, room_id: Option<i64>, issue: &str, priority: &str, block: bool) -> Res<i64> {
    let issue = issue.trim();
    if issue.is_empty() || issue.chars().count() > 160 {
        return Err("Describe the problem (max 160 characters)".into());
    }
    if !["low", "normal", "urgent"].contains(&priority) {
        return Err("Choose the priority".into());
    }
    let now = now_iso();
    if let Some(r) = room_id {
        let (no, status): (String, String) = conn
            .query_row("SELECT no, status FROM hrc_rooms WHERE id=?1 AND deleted_at IS NULL", params![r], |x| Ok((x.get(0)?, x.get(1)?)))
            .map_err(|_| "Room not found".to_string())?;
        if block {
            let inside: i64 = conn.query_row("SELECT COUNT(*) FROM hrc_stays WHERE room_id=?1 AND status='in'", params![r], |x| x.get(0)).map_err(e)?;
            if inside > 0 {
                return Err(format!("Room {no} has a guest. Move the guest first, or save without taking the room out of sale."));
            }
            if status != "blocked" {
                conn.execute("UPDATE hrc_rooms SET status='blocked', updated_at=?1 WHERE id=?2", params![now, r]).map_err(e)?;
            }
        }
    }
    conn.execute(
        "INSERT INTO maint_tickets(room_id, issue, priority, block, created_at, user) VALUES (?1,?2,?3,?4,?5,?6)",
        params![room_id, issue, priority, (block && room_id.is_some()) as i64, now, db::current_user()],
    )
    .map_err(e)?;
    let id = conn.last_insert_rowid();
    db::audit(conn, "maintenance_ticket", &format!("#{id} {issue}"))?;
    Ok(id)
}

/// Ticket fixed. A room it took out of sale goes to cleaning (unless another ticket still blocks it).
pub fn close_ticket(conn: &Connection, id: i64, note: &str) -> Res<()> {
    let (room, status, block): (Option<i64>, String, i64) = conn
        .query_row("SELECT room_id, status, block FROM maint_tickets WHERE id=?1", params![id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .map_err(|_| "Ticket not found".to_string())?;
    if status == "done" {
        return Err("Ticket already closed".into());
    }
    let now = now_iso();
    conn.execute("UPDATE maint_tickets SET status='done', done_at=?1, note=?2 WHERE id=?3", params![now, note.trim().chars().take(160).collect::<String>(), id]).map_err(e)?;
    if let (Some(r), 1) = (room, block) {
        let others: i64 = conn.query_row("SELECT COUNT(*) FROM maint_tickets WHERE room_id=?1 AND status='open' AND block=1", params![r], |x| x.get(0)).map_err(e)?;
        if others == 0 {
            conn.execute("UPDATE hrc_rooms SET status='cleaning', updated_at=?1 WHERE id=?2 AND status='blocked'", params![now, r]).map_err(e)?;
        }
    }
    db::audit(conn, "maintenance_done", &format!("#{id}"))
}

// ---------------------------------------------------------------- lost & found

#[derive(Serialize, Debug)]
pub struct Found {
    pub id: i64,
    pub room: String,
    pub item: String,
    pub found_by: String,
    pub found_at: String,
    pub status: String,
    pub returned_to: String,
    pub done_at: Option<String>,
}

pub fn lost_found(conn: &Connection) -> Res<Vec<Found>> {
    let mut st = conn
        .prepare(
            "SELECT f.id, COALESCE(r.no,''), f.item, f.found_by, f.found_at, f.status, f.returned_to, f.done_at
             FROM lost_found f LEFT JOIN hrc_rooms r ON r.id=f.room_id ORDER BY f.status!='kept', f.id DESC LIMIT 300",
        )
        .map_err(e)?;
    let rows = st
        .query_map([], |r| Ok(Found { id: r.get(0)?, room: r.get(1)?, item: r.get(2)?, found_by: r.get(3)?, found_at: r.get(4)?, status: r.get(5)?, returned_to: r.get(6)?, done_at: r.get(7)? }))
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    Ok(rows)
}

pub fn add_found(conn: &Connection, room_id: Option<i64>, item: &str, found_by: &str) -> Res<i64> {
    let item = item.trim();
    if item.is_empty() || item.chars().count() > 120 {
        return Err("Describe what was found".into());
    }
    conn.execute(
        "INSERT INTO lost_found(room_id, item, found_by, found_at) VALUES (?1,?2,?3,?4)",
        params![room_id, item, found_by.trim().chars().take(40).collect::<String>(), now_iso()],
    )
    .map_err(e)?;
    Ok(conn.last_insert_rowid())
}

/// Given back to its owner (`returned`, with to whom) or `disposed`.
pub fn close_found(conn: &Connection, id: i64, status: &str, to: &str) -> Res<()> {
    if !["returned", "disposed"].contains(&status) {
        return Err("Choose returned or disposed".into());
    }
    if status == "returned" && to.trim().is_empty() {
        return Err("Whom was it given to?".into());
    }
    let n = conn
        .execute("UPDATE lost_found SET status=?1, returned_to=?2, done_at=?3 WHERE id=?4 AND status='kept'", params![status, to.trim(), now_iso(), id])
        .map_err(e)?;
    if n == 0 {
        return Err("Item not found".into());
    }
    db::audit(conn, "lost_found", &format!("#{id} {status}"))
}

// ---------------------------------------------------------------- night audit

#[derive(Serialize, Debug)]
pub struct AuditDay {
    pub day: String,
    pub at: String,
    pub user: String,
    pub rooms: i64,
    pub occupied: i64,
    pub room_revenue: i64,
    pub posted: i64,
    pub no_shows: i64,
    pub sales: i64,
    pub cash: i64,
    pub online: i64,
}

/// The business day the night audit will close next: the day after the last audit, else yesterday.
pub fn next_audit_day(conn: &Connection) -> Res<NaiveDate> {
    let last: Option<String> = conn.query_row("SELECT MAX(day) FROM night_audits", [], |r| r.get(0)).optional().map_err(e)?.flatten();
    let today = chrono::Local::now().date_naive();
    Ok(match last.and_then(|d| NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok()) {
        Some(d) => d + Duration::days(1),
        None => today - Duration::days(1),
    })
}

/// Closes `day`: posts the night's room charge to every guest in house that night, marks room
/// bookings of the day that never arrived as no-show, and saves the day's figures. A day closes once;
/// days close in order and never in the future.
pub fn night_audit(conn: &mut Connection, day: &str, no_shows: bool) -> Res<AuditDay> {
    let d = NaiveDate::parse_from_str(day, "%Y-%m-%d").map_err(|_| "Choose a valid day".to_string())?;
    let today = chrono::Local::now().date_naive();
    if d > today {
        return Err("A day can be closed only once it has started".into());
    }
    let done: i64 = conn.query_row("SELECT COUNT(*) FROM night_audits WHERE day=?1", params![day], |r| r.get(0)).map_err(e)?;
    if done > 0 {
        return Err(format!("{} is already closed", d.format("%d %b %Y")));
    }
    let next = next_audit_day(conn)?;
    let has_any: i64 = conn.query_row("SELECT COUNT(*) FROM night_audits", [], |r| r.get(0)).map_err(e)?;
    if has_any > 0 && d != next {
        return Err(format!("Close {} first (days close in order)", next.format("%d %b %Y")));
    }
    let tx = conn.transaction().map_err(e)?;
    let now = now_iso();
    let user = db::current_user();
    // guests in house that night: checked in on or before the day and still inside
    let mut st = tx
        .prepare(
            "SELECT s.id, r.no, r.type, COALESCE(NULLIF(s.rate,0), r.rate), r.gst, s.company_pays FROM hrc_stays s JOIN hrc_rooms r ON r.id=s.room_id
             WHERE s.status='in' AND substr(s.check_in,1,10) <= ?1",
        )
        .map_err(e)?;
    let stays: Vec<(i64, String, String, i64, i64, String)> =
        st.query_map(params![day], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    drop(st);
    let mut posted = 0;
    let mut room_revenue = 0;
    for (sid, no, ty, rate, gst, company) in &stays {
        let folio = if company.is_empty() { "guest" } else { "company" };
        let n = tx
            .execute(
                "INSERT OR IGNORE INTO folio_items(stay_id, kind, name, qty, price, gst, night, folio, at, user) VALUES (?1,'room',?2,1,?3,?4,?5,?6,?7,?8)",
                params![sid, format!("Room {no} · {ty} · night of {}", d.format("%d %b")), rate, gst, day, folio, now, user],
            )
            .map_err(e)?;
        posted += n as i64;
        room_revenue += rate;
    }
    // bookings for that day that never came
    let mut ns = 0;
    if no_shows {
        ns = tx
            .execute("UPDATE reservations SET status='no_show', updated_at=?1 WHERE kind='room' AND status='booked' AND substr(start_at,1,10) <= ?2", params![now, day])
            .map_err(e)? as i64;
    }
    let rooms: i64 = tx.query_row("SELECT COUNT(*) FROM hrc_rooms WHERE deleted_at IS NULL", [], |r| r.get(0)).map_err(e)?;
    let (sales, cash, online): (i64, i64, i64) = tx
        .query_row(
            "SELECT COALESCE(SUM(total),0),
                    COALESCE(SUM(CASE WHEN mode='Cash' THEN total ELSE 0 END),0),
                    COALESCE(SUM(CASE WHEN mode IN ('UPI','Card') THEN total ELSE 0 END),0)
             FROM bills WHERE day=?1 AND deleted_at IS NULL AND hidden=0",
            params![day],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(e)?;
    let a = AuditDay { day: day.into(), at: now.clone(), user: user.clone(), rooms, occupied: stays.len() as i64, room_revenue, posted, no_shows: ns, sales, cash, online };
    tx.execute(
        "INSERT INTO night_audits(day, at, user, rooms, occupied, room_revenue, posted, no_shows, sales, cash, online) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
        params![a.day, a.at, a.user, a.rooms, a.occupied, a.room_revenue, a.posted, a.no_shows, a.sales, a.cash, a.online],
    )
    .map_err(e)?;
    db::audit(&tx, "night_audit", &format!("{day} · {} of {} rooms · {posted} nights posted · {ns} no-shows", a.occupied, a.rooms))?;
    tx.commit().map_err(e)?;
    Ok(a)
}

pub fn audits(conn: &Connection, limit: i64) -> Res<Vec<AuditDay>> {
    let mut st = conn
        .prepare("SELECT day, at, user, rooms, occupied, room_revenue, posted, no_shows, sales, cash, online FROM night_audits ORDER BY day DESC LIMIT ?1")
        .map_err(e)?;
    let rows = st
        .query_map(params![limit.clamp(1, 400)], |r| {
            Ok(AuditDay { day: r.get(0)?, at: r.get(1)?, user: r.get(2)?, rooms: r.get(3)?, occupied: r.get(4)?, room_revenue: r.get(5)?, posted: r.get(6)?, no_shows: r.get(7)?, sales: r.get(8)?, cash: r.get(9)?, online: r.get(10)? })
        })
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    Ok(rows)
}

/// Rooms at a glance for the owner (phone app, owner link): None when the business has no rooms.
pub fn hotel_brief(conn: &Connection) -> Option<serde_json::Value> {
    let rooms = crate::horeca::list_rooms(conn).ok()?;
    if rooms.is_empty() {
        return None;
    }
    let n = |f: &dyn Fn(&crate::horeca::RoomView) -> bool| rooms.iter().filter(|r| f(r)).count();
    let occupied = n(&|r| r.status == "occupied");
    let tonight: i64 = rooms.iter().filter(|r| r.status == "occupied").map(|r| if r.stay_rate > 0 { r.stay_rate } else { r.rate }).sum();
    Some(serde_json::json!({
        "rooms": rooms.len(),
        "occupied": occupied,
        "available": n(&|r| r.status == "ready" && r.arrival.is_none()),
        "arrivals": n(&|r| r.arrival.is_some()),
        "departures": n(&|r| r.due_out),
        "cleaning": n(&|r| r.status == "cleaning"),
        "maintenance": n(&|r| r.status == "blocked"),
        "tonight": tonight,
    }))
}

// ---------------------------------------------------------------- hotel report

#[derive(Serialize, Debug, Default)]
pub struct HotelDay {
    pub day: String,
    pub occupied: i64,
    pub rooms: i64,
    pub room_revenue: i64,
}

#[derive(Serialize, Debug, Default)]
pub struct HotelReport {
    pub days: Vec<HotelDay>,
    pub rooms: i64,
    pub room_nights: i64,
    pub room_revenue: i64,
    /// occupied room nights ÷ available room nights, percent ×100 (7550 = 75.50%)
    pub occupancy_bp: i64,
    /// average daily rate: room revenue ÷ occupied room nights (paise)
    pub adr: i64,
    /// revenue per available room: room revenue ÷ available room nights (paise)
    pub revpar: i64,
    /// bookings by source in the period: (source, bookings, room nights)
    pub sources: Vec<(String, i64, i64)>,
    pub arrivals: i64,
    pub departures: i64,
    pub no_shows: i64,
    pub cancellations: i64,
}

/// Occupancy, ADR, RevPAR and booking sources for a period, from the stays (each night a guest was in
/// a room at its agreed rate, before GST).
pub fn hotel_report(conn: &Connection, from: &str, to: &str) -> Res<HotelReport> {
    let f = NaiveDate::parse_from_str(from, "%Y-%m-%d").map_err(|_| "Choose a valid period".to_string())?;
    let t = NaiveDate::parse_from_str(to, "%Y-%m-%d").map_err(|_| "Choose a valid period".to_string())?;
    if t < f || (t - f).num_days() > 400 {
        return Err("Choose a period of up to 400 days".into());
    }
    let rooms: i64 = conn.query_row("SELECT COUNT(*) FROM hrc_rooms WHERE deleted_at IS NULL", [], |r| r.get(0)).map_err(e)?;
    let today = chrono::Local::now().date_naive();
    let mut st = conn
        .prepare("SELECT s.check_in, s.check_out, s.nights, s.status, COALESCE(NULLIF(s.rate,0), r.rate) FROM hrc_stays s JOIN hrc_rooms r ON r.id=s.room_id")
        .map_err(e)?;
    let stays: Vec<(String, Option<String>, i64, String, i64)> =
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    let n = (t - f).num_days() + 1;
    let mut days: Vec<HotelDay> = (0..n).map(|i| HotelDay { day: (f + Duration::days(i)).to_string(), rooms, ..Default::default() }).collect();
    let (mut arrivals, mut departures) = (0, 0);
    for (ci, _co, nights, status, rate) in &stays {
        let Ok(start) = NaiveDate::parse_from_str(ci.get(..10).unwrap_or(""), "%Y-%m-%d") else { continue };
        // nights actually spent: billed nights once out, else up to tonight
        let end = if status == "out" { start + Duration::days((*nights).max(1)) } else { today + Duration::days(1) };
        if start >= f && start <= t {
            arrivals += 1;
        }
        let out_day = start + Duration::days((*nights).max(1));
        if status == "out" && out_day >= f && out_day <= t {
            departures += 1;
        }
        let mut d = start.max(f);
        while d < end && d <= t {
            let i = (d - f).num_days() as usize;
            days[i].occupied += 1;
            days[i].room_revenue += rate;
            d += Duration::days(1);
        }
    }
    let room_nights: i64 = days.iter().map(|d| d.occupied).sum();
    let room_revenue: i64 = days.iter().map(|d| d.room_revenue).sum();
    let avail = rooms * n;
    let mut st = conn
        .prepare("SELECT CASE WHEN source='' THEN 'Not set' ELSE source END, COUNT(*), SUM(nights) FROM reservations WHERE kind='room' AND status IN ('booked','arrived') AND substr(start_at,1,10) BETWEEN ?1 AND ?2 GROUP BY 1 ORDER BY 2 DESC")
        .map_err(e)?;
    let sources = st.query_map(params![from, to], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(e)?.collect::<Result<Vec<_>, _>>().map_err(e)?;
    let count = |status: &str| -> Res<i64> {
        conn.query_row("SELECT COUNT(*) FROM reservations WHERE kind='room' AND status=?1 AND substr(start_at,1,10) BETWEEN ?2 AND ?3", params![status, from, to], |r| r.get(0)).map_err(e)
    };
    Ok(HotelReport {
        rooms,
        room_nights,
        room_revenue,
        occupancy_bp: if avail > 0 { room_nights * 10000 / avail } else { 0 },
        adr: if room_nights > 0 { room_revenue / room_nights } else { 0 },
        revpar: if avail > 0 { room_revenue / avail } else { 0 },
        sources,
        arrivals,
        departures,
        no_shows: count("no_show")?,
        cancellations: count("cancelled")?,
        days,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (Connection, Vec<i64>) {
        let mut c = Connection::open_in_memory().unwrap();
        db::migrate_for_tests(&c);
        crate::horeca::seed(&mut c, true).unwrap();
        let ids: Vec<i64> = c.prepare("SELECT id FROM hrc_rooms ORDER BY no").unwrap().query_map([], |r| r.get(0)).unwrap().flatten().collect();
        (c, ids)
    }

    fn checkin(c: &mut Connection, room: i64, guest: &str) -> i64 {
        crate::horeca::check_in(c, crate::horeca::CheckIn { room_id: room, guest: guest.into(), phone: String::new(), id_proof: String::new(), guests: 1, nights: 2, advance: 0, id_type: String::new(), address: String::new(), resv_id: None, rate: 0, reg: None }).unwrap()
    }

    #[test]
    fn housekeeping_maintenance_lost_found() {
        let (mut c, ids) = setup();
        let s = checkin(&mut c, ids[0], "A");
        crate::folio::check_out(&mut c, crate::folio::CheckOutInput { stay_id: s, nights: 1, mode: "Cash".into(), split: vec![], discount: 0, company_mode: String::new() }).unwrap();
        let b = board(&c).unwrap();
        assert_eq!(b[0].state, "dirty");
        assign(&c, ids[0], "Sunita").unwrap();
        assert_eq!(board(&c).unwrap()[0].by, "Sunita");
        mark_clean(&c, ids[0]).unwrap();
        assert_eq!(board(&c).unwrap()[0].state, "clean");
        // an urgent ticket takes the room out of sale until it is fixed
        let t = add_ticket(&c, Some(ids[1]), "AC not cooling", "urgent", true).unwrap();
        assert_eq!(board(&c).unwrap()[1].state, "maintenance");
        assert!(mark_clean(&c, ids[1]).is_err());
        close_ticket(&c, t, "Gas refilled").unwrap();
        assert_eq!(board(&c).unwrap()[1].state, "dirty", "fixed rooms are cleaned before sale");
        // a room with a guest cannot be blocked
        checkin(&mut c, ids[2], "B");
        assert!(add_ticket(&c, Some(ids[2]), "Tap leaking", "normal", true).is_err());
        add_ticket(&c, Some(ids[2]), "Tap leaking", "normal", false).unwrap();
        assert_eq!(tickets(&c, true).unwrap().len(), 1);
        let f = add_found(&c, Some(ids[0]), "Black wallet", "Sunita").unwrap();
        assert!(close_found(&c, f, "returned", "").is_err());
        close_found(&c, f, "returned", "Mr. A, 9000000000").unwrap();
        assert_eq!(lost_found(&c).unwrap()[0].status, "returned");
    }

    #[test]
    fn night_audit_posts_once_in_order() {
        let (mut c, ids) = setup();
        let s = checkin(&mut c, ids[0], "A");
        checkin(&mut c, ids[1], "B");
        let today = chrono::Local::now().date_naive();
        let d = today.to_string();
        // no audit yet: the first one may close today (the guests checked in today)
        let a = night_audit(&mut c, &d, true).unwrap();
        assert_eq!((a.occupied, a.posted), (2, 2));
        assert!(night_audit(&mut c, &d, true).unwrap_err().contains("already closed"));
        assert!(night_audit(&mut c, &(today + Duration::days(1)).to_string(), true).unwrap_err().contains("only once"));
        // the posted night counts at check-out: 2 nights = 1 posted + 1 more
        let f = crate::folio::folio(&c, s, Some(2)).unwrap();
        assert_eq!(f.lines.iter().filter(|l| l.kind == "room" && !l.void).map(|l| l.qty).sum::<i64>(), 2);
        let bills = crate::folio::check_out(&mut c, crate::folio::CheckOutInput { stay_id: s, nights: 2, mode: "Cash".into(), split: vec![], discount: 0, company_mode: String::new() }).unwrap();
        let q: i64 = c.query_row("SELECT SUM(qty) FROM bill_lines l JOIN bills b ON b.id=l.bill_id WHERE b.no=?1", params![bills[0].no], |r| r.get(0)).unwrap();
        assert_eq!(q, 2);
        let r = hotel_report(&c, &d, &d).unwrap();
        assert_eq!(r.room_nights, 2);
        assert_eq!(r.occupancy_bp, 2 * 10000 / r.rooms);
        assert!(r.adr > 0 && r.revpar > 0);
    }
}
