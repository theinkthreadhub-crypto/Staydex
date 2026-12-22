//! Hotel PMS, phase 1: rooms (floor, type, rate, capacity), the live room board, the reservation
//! calendar, group bookings, double-booking prevention, stay extension and room transfer / upgrade.
//!
//! A room is busy on a night when a *booked* reservation or an *in-house* stay covers it. A stay covers
//! its check-in day for `nights` nights, and keeps covering today while the guest has not checked out.

use chrono::{Duration, NaiveDate};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::db::{self, e, now_iso, uid, Res};

/// id, room, start, nights, guest, phone, group, advance
type BarRow = (i64, i64, String, i64, String, String, String, i64);

pub const GST_RATES: [i64; 5] = [0, 5, 12, 18, 28];

fn day(s: &str) -> Res<NaiveDate> {
    NaiveDate::parse_from_str(s.get(..10).unwrap_or(""), "%Y-%m-%d").map_err(|_| "Choose a valid date".to_string())
}

fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

/// "101" → "1", "1203" → "12", "G4" → "G"; the floor the room board groups by when none is set.
pub fn floor_of(no: &str) -> String {
    let digits: String = no.chars().filter(|c| c.is_ascii_digit()).collect();
    if no.chars().all(|c| c.is_ascii_digit()) && digits.len() >= 3 {
        return digits[..digits.len() - 2].to_string();
    }
    no.chars().take_while(|c| c.is_ascii_alphabetic()).collect::<String>().to_uppercase()
}

// ---------------------------------------------------------------- rooms

#[derive(Deserialize, Debug)]
pub struct RoomInput {
    #[serde(default)]
    pub id: Option<i64>,
    pub no: String,
    pub r#type: String,
    #[serde(default)]
    pub floor: String,
    /// paise per night, before GST
    pub rate: i64,
    pub gst: i64,
    #[serde(default)]
    pub capacity: i64,
}

pub fn save_room(conn: &Connection, r: RoomInput) -> Res<i64> {
    let no = r.no.trim().to_uppercase();
    if no.is_empty() || no.chars().count() > 10 {
        return Err("Room number is required (max 10 characters)".into());
    }
    let ty = r.r#type.trim();
    if ty.is_empty() {
        return Err("Room type is required (Deluxe, Standard…)".into());
    }
    if r.rate <= 0 || r.rate > 10_000_000 {
        return Err("Enter the room rate per night".into());
    }
    if !GST_RATES.contains(&r.gst) {
        return Err("GST must be 0, 5, 12, 18 or 28%".into());
    }
    let cap = if r.capacity <= 0 { 2 } else { r.capacity.min(20) };
    let floor = r.floor.trim().chars().take(20).collect::<String>();
    let clash: Option<i64> = conn
        .query_row("SELECT id FROM hrc_rooms WHERE no=?1 AND deleted_at IS NULL AND id != ?2", params![no, r.id.unwrap_or(0)], |x| x.get(0))
        .optional()
        .map_err(e)?;
    if clash.is_some() {
        return Err(format!("Room {no} already exists"));
    }
    let now = now_iso();
    let id = match r.id {
        Some(id) => {
            let n = conn
                .execute(
                    "UPDATE hrc_rooms SET no=?1, type=?2, floor=?3, rate=?4, gst=?5, capacity=?6, updated_at=?7 WHERE id=?8 AND deleted_at IS NULL",
                    params![no, ty, floor, r.rate, r.gst, cap, now, id],
                )
                .map_err(e)?;
            if n == 0 {
                return Err("Room not found".into());
            }
            id
        }
        None => {
            conn.execute(
                "INSERT INTO hrc_rooms(uid, no, type, floor, rate, gst, capacity, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
                params![uid(), no, ty, floor, r.rate, r.gst, cap, now],
            )
            .map_err(e)?;
            conn.last_insert_rowid()
        }
    };
    db::audit(conn, "room_saved", &format!("{no} · {ty} · ₹{}", r.rate / 100))?;
    Ok(id)
}

/// Removes a room that has no guest and no booking ahead (old bills keep its name).
pub fn delete_room(conn: &Connection, id: i64) -> Res<()> {
    let no: String = conn.query_row("SELECT no FROM hrc_rooms WHERE id=?1 AND deleted_at IS NULL", params![id], |r| r.get(0)).map_err(|_| "Room not found".to_string())?;
    let inside: i64 = conn.query_row("SELECT COUNT(*) FROM hrc_stays WHERE room_id=?1 AND status='in'", params![id], |r| r.get(0)).map_err(e)?;
    if inside > 0 {
        return Err(format!("Room {no} has a guest. Check out first."));
    }
    let ahead: i64 = conn
        .query_row("SELECT COUNT(*) FROM reservations WHERE room_id=?1 AND status='booked' AND substr(start_at,1,10) >= ?2", params![id, db::today()], |r| r.get(0))
        .map_err(e)?;
    if ahead > 0 {
        return Err(format!("Room {no} has {ahead} booking(s) ahead. Move or cancel them first."));
    }
    // the number becomes free for a new room
    conn.execute("UPDATE hrc_rooms SET deleted_at=?1, no=no || '~' || id, updated_at=?1 WHERE id=?2", params![now_iso(), id]).map_err(e)?;
    db::audit(conn, "room_deleted", &no)
}

// ---------------------------------------------------------------- who has the room when

#[derive(Serialize, Debug, Clone)]
pub struct Bar {
    /// `resv` (booked, not arrived) or `stay` (in house)
    pub kind: String,
    pub id: i64,
    pub room_id: i64,
    pub start: String,
    pub nights: i64,
    pub guest: String,
    pub phone: String,
    pub group: String,
    pub advance: i64,
    /// stay past its check-out day and not checked out
    pub overdue: bool,
}

/// Bookings and in-house stays that touch the nights `from .. to` (to exclusive).
pub fn bars(conn: &Connection, from: NaiveDate, to: NaiveDate) -> Res<Vec<Bar>> {
    let mut out = vec![];
    let mut st = conn
        .prepare("SELECT id, room_id, start_at, nights, guest, phone, group_name, advance FROM reservations WHERE kind='room' AND status='booked' AND room_id IS NOT NULL")
        .map_err(e)?;
    let rows: Vec<BarRow> = st
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?)))
        .map_err(e)?
        .collect::<Result<_, _>>()
        .map_err(e)?;
    for (id, room, s, n, guest, phone, group, advance) in rows {
        let d = day(&s)?;
        if d < to && d + Duration::days(n.max(1)) > from {
            out.push(Bar { kind: "resv".into(), id, room_id: room, start: d.to_string(), nights: n.max(1), guest, phone, group, advance, overdue: false });
        }
    }
    let mut st = conn.prepare("SELECT id, room_id, check_in, nights, guest, phone, group_name, advance FROM hrc_stays WHERE status='in'").map_err(e)?;
    let rows: Vec<BarRow> = st
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?)))
        .map_err(e)?
        .collect::<Result<_, _>>()
        .map_err(e)?;
    let t = today();
    for (id, room, s, n, guest, phone, group, advance) in rows {
        let d = day(&s)?;
        let planned = d + Duration::days(n.max(1));
        // a guest still inside keeps the room at least until tomorrow
        let end = planned.max(t + Duration::days(1));
        if d < to && end > from {
            out.push(Bar { kind: "stay".into(), id, room_id: room, start: d.to_string(), nights: (end - d).num_days(), guest, phone, group, advance, overdue: planned < t });
        }
    }
    Ok(out)
}

/// Refuses a double booking: the room must be free every night from `start` for `nights` nights.
pub fn check_free(conn: &Connection, room_id: i64, start: NaiveDate, nights: i64, skip_resv: i64, skip_stay: i64) -> Res<()> {
    let end = start + Duration::days(nights.max(1));
    for b in bars(conn, start, end)? {
        if b.room_id != room_id || (b.kind == "resv" && b.id == skip_resv) || (b.kind == "stay" && b.id == skip_stay) {
            continue;
        }
        let bs = day(&b.start)?;
        let be = bs + Duration::days(b.nights);
        if bs < end && start < be {
            let no: String = conn.query_row("SELECT no FROM hrc_rooms WHERE id=?1", params![room_id], |r| r.get(0)).unwrap_or_default();
            return Err(if b.kind == "stay" {
                format!("Room {no} has {} in house until {}", b.guest, be.format("%d %b"))
            } else {
                format!("Room {no} is already booked for {} from {} ({} night{})", b.guest, bs.format("%d %b"), b.nights, if b.nights == 1 { "" } else { "s" })
            });
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- calendar

#[derive(Serialize, Debug)]
pub struct CalRoom {
    pub id: i64,
    pub no: String,
    pub r#type: String,
    pub floor: String,
    pub rate: i64,
    pub status: String,
}

#[derive(Serialize, Debug)]
pub struct Calendar {
    pub days: Vec<String>,
    pub rooms: Vec<CalRoom>,
    pub bars: Vec<Bar>,
}

pub fn calendar(conn: &Connection, from: &str, days: i64) -> Res<Calendar> {
    let f = day(from)?;
    let n = days.clamp(1, 62);
    let mut st = conn.prepare("SELECT id, no, type, floor, rate, status FROM hrc_rooms WHERE deleted_at IS NULL ORDER BY no").map_err(e)?;
    let rooms = st
        .query_map([], |r| {
            let no: String = r.get(1)?;
            let floor: String = r.get(3)?;
            Ok(CalRoom { id: r.get(0)?, floor: if floor.is_empty() { floor_of(&no) } else { floor }, no, r#type: r.get(2)?, rate: r.get(4)?, status: r.get(5)? })
        })
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    Ok(Calendar { days: (0..n).map(|i| (f + Duration::days(i)).to_string()).collect(), rooms, bars: bars(conn, f, f + Duration::days(n))? })
}

/// Drag-and-drop on the calendar: a booking to another room and / or check-in day (same time of day).
pub fn move_booking(conn: &Connection, id: i64, room_id: i64, start: &str) -> Res<()> {
    let (s, nights, guest, status): (String, i64, String, String) = conn
        .query_row("SELECT start_at, nights, guest, status FROM reservations WHERE id=?1 AND kind='room'", params![id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .map_err(|_| "Booking not found".to_string())?;
    if status != "booked" {
        return Err("Only a booking that has not arrived can be moved".into());
    }
    let d = day(start)?;
    if d < today() {
        return Err("A booking cannot move to a past day".into());
    }
    let ok: i64 = conn.query_row("SELECT COUNT(*) FROM hrc_rooms WHERE id=?1 AND deleted_at IS NULL", params![room_id], |r| r.get(0)).map_err(e)?;
    if ok == 0 {
        return Err("Room not found".into());
    }
    check_free(conn, room_id, d, nights, id, 0)?;
    let time = s.get(10..16).unwrap_or("T12:00");
    conn.execute("UPDATE reservations SET room_id=?1, start_at=?2, updated_at=?3 WHERE id=?4", params![room_id, format!("{d}{time}"), now_iso(), id]).map_err(e)?;
    db::audit(conn, "booking_moved", &format!("{guest} → room {room_id} from {d}"))
}

// ---------------------------------------------------------------- group booking

#[derive(Deserialize, Debug)]
pub struct GroupInput {
    pub guest: String,
    #[serde(default)]
    pub phone: String,
    /// YYYY-MM-DDTHH:MM
    pub start_at: String,
    pub nights: i64,
    pub rooms: Vec<i64>,
    #[serde(default)]
    pub advance: i64,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub group: String,
    #[serde(default)]
    pub source: String,
    /// agreed rate per night for every room (0 = each room's own rate)
    #[serde(default)]
    pub rate: i64,
    #[serde(default)]
    pub agent_id: Option<i64>,
}

/// Several rooms for one party in one go: all or none (each room checked for double booking).
pub fn save_group(conn: &mut Connection, g: GroupInput) -> Res<Vec<i64>> {
    let guest = g.guest.trim().to_string();
    if guest.is_empty() {
        return Err("Guest / group name is required".into());
    }
    let mut rooms = g.rooms.clone();
    rooms.sort_unstable();
    rooms.dedup();
    if rooms.is_empty() {
        return Err("Choose the rooms".into());
    }
    if rooms.len() > 60 {
        return Err("At most 60 rooms in one group".into());
    }
    let d = day(&g.start_at)?;
    let nights = g.nights.clamp(1, 60);
    let group = if g.group.trim().is_empty() { guest.clone() } else { g.group.trim().chars().take(60).collect() };
    let tx = conn.transaction().map_err(e)?;
    for r in &rooms {
        check_free(&tx, *r, d, nights, 0, 0)?;
    }
    let mut ids = vec![];
    for (i, r) in rooms.iter().enumerate() {
        let id = crate::biz::save_reservation(
            &tx,
            crate::biz::ResvInput {
                id: None,
                kind: "room".into(),
                guest: guest.clone(),
                // one WhatsApp confirmation for the group (on the first room)
                phone: if i == 0 { g.phone.clone() } else { String::new() },
                party: 1,
                table_id: None,
                room_id: Some(*r),
                start_at: g.start_at.clone(),
                nights,
                advance: if i == 0 { g.advance.max(0) } else { 0 },
                note: g.note.clone(),
                group: group.clone(),
                source: g.source.clone(),
                rate: g.rate.max(0),
                agent_id: g.agent_id,
            },
        )?;
        if i > 0 && !g.phone.trim().is_empty() {
            tx.execute("UPDATE reservations SET phone=?1 WHERE id=?2", params![db::phone10(&g.phone), id]).map_err(e)?;
        }
        ids.push(id);
    }
    db::audit(&tx, "group_booking", &format!("{group} · {} rooms from {d}", ids.len()))?;
    tx.commit().map_err(e)?;
    Ok(ids)
}

// ---------------------------------------------------------------- in-house guests

/// Changes how many nights a guest stays (longer or shorter), if the room is free.
pub fn extend_stay(conn: &Connection, stay_id: i64, nights: i64) -> Res<()> {
    let (room, s, status, guest): (i64, String, String, String) = conn
        .query_row("SELECT room_id, check_in, status, guest FROM hrc_stays WHERE id=?1", params![stay_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .map_err(|_| "Stay not found".to_string())?;
    if status != "in" {
        return Err("Guest has already checked out".into());
    }
    if !(1..=365).contains(&nights) {
        return Err("Nights must be between 1 and 365".into());
    }
    check_free(conn, room, day(&s)?, nights, 0, stay_id)?;
    conn.execute("UPDATE hrc_stays SET nights=?1, updated_at=?2 WHERE id=?3", params![nights, now_iso(), stay_id]).map_err(e)?;
    db::audit(conn, "stay_extended", &format!("{guest} · {nights} nights"))
}

/// Moves an in-house guest to another room. `keep_rate`: the guest keeps paying the old room's rate
/// (a free upgrade or a fault in the old room); otherwise the new room's rate applies to the stay.
pub fn transfer_room(conn: &mut Connection, stay_id: i64, to_room: i64, reason: &str, keep_rate: bool) -> Res<()> {
    let tx = conn.transaction().map_err(e)?;
    let (from, s, nights, status, guest, rate, old_rate, old_no): (i64, String, i64, String, String, i64, i64, String) = tx
        .query_row(
            "SELECT s.room_id, s.check_in, s.nights, s.status, s.guest, s.rate, r.rate, r.no FROM hrc_stays s JOIN hrc_rooms r ON r.id=s.room_id WHERE s.id=?1",
            params![stay_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?)),
        )
        .map_err(|_| "Stay not found".to_string())?;
    if status != "in" {
        return Err("Guest has already checked out".into());
    }
    if from == to_room {
        return Err("Choose a different room".into());
    }
    let (to_no, to_status): (String, String) = tx
        .query_row("SELECT no, status FROM hrc_rooms WHERE id=?1 AND deleted_at IS NULL", params![to_room], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(|_| "Room not found".to_string())?;
    if to_status != "ready" {
        return Err(format!("Room {to_no} is not ready ({})", if to_status == "blocked" { "maintenance" } else { &to_status }));
    }
    // the new room must be free from today to the end of the stay
    let t = today();
    let end = (day(&s)? + Duration::days(nights.max(1))).max(t + Duration::days(1));
    check_free(&tx, to_room, t, (end - t).num_days(), 0, stay_id)?;
    let new_rate = if keep_rate { if rate > 0 { rate } else { old_rate } } else { 0 };
    let now = now_iso();
    tx.execute("UPDATE hrc_stays SET room_id=?1, rate=?2, updated_at=?3 WHERE id=?4", params![to_room, new_rate, now, stay_id])
        .map_err(|err| if err.to_string().contains("UNIQUE") { format!("Room {to_no} already has a guest") } else { err.to_string() })?;
    tx.execute("UPDATE hrc_rooms SET status='cleaning', updated_at=?1 WHERE id=?2", params![now, from]).map_err(e)?;
    tx.execute(
        "INSERT INTO room_moves(stay_id, from_room, to_room, reason, keep_rate, at, user) VALUES (?1,?2,?3,?4,?5,?6,?7)",
        params![stay_id, from, to_room, reason.trim().chars().take(120).collect::<String>(), keep_rate as i64, now, db::current_user()],
    )
    .map_err(e)?;
    db::audit(&tx, "room_transfer", &format!("{guest}: {old_no} → {to_no}{}", if keep_rate { " (old rate)" } else { "" }))?;
    tx.commit().map_err(e)
}

// ---------------------------------------------------------------- dynamic pricing (phase 8)

/// Rate rules (Settings key `rate_rules`, edited in Rooms → Manage rooms): weekend nights, busy nights
/// and seasons raise (or lower) the room rate. All in percent; the result is rounded to the rupee.
#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct RateRules {
    /// Friday and Saturday nights
    #[serde(default)]
    pub weekend_pct: i64,
    /// when this share of rooms is already sold for the night…
    #[serde(default)]
    pub busy_at: i64,
    /// …the rate goes up by this much
    #[serde(default)]
    pub busy_pct: i64,
    #[serde(default)]
    pub seasons: Vec<Season>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Season {
    pub name: String,
    /// MM-DD, both days included; a season may run over the new year (12-20 → 01-05)
    pub from: String,
    pub to: String,
    pub pct: i64,
}

pub fn rate_rules(conn: &Connection) -> RateRules {
    db::get_settings(conn).ok().and_then(|s| s.get("rate_rules").and_then(|v| serde_json::from_str(v).ok())).unwrap_or_default()
}

pub fn save_rate_rules(conn: &Connection, r: &RateRules) -> Res<()> {
    let ok = |p: i64| (-90..=300).contains(&p);
    if !ok(r.weekend_pct) || !ok(r.busy_pct) || !(0..=100).contains(&r.busy_at) || r.seasons.len() > 20 {
        return Err("Percentages must be between -90 and 300".into());
    }
    for x in &r.seasons {
        let md = |v: &str| NaiveDate::parse_from_str(&format!("2024-{v}"), "%Y-%m-%d").is_ok();
        if x.name.trim().is_empty() || !md(&x.from) || !md(&x.to) || !ok(x.pct) {
            return Err("Each season needs a name, from and to (MM-DD) and a percentage".into());
        }
    }
    conn.execute(
        "INSERT INTO settings(key,value) VALUES ('rate_rules',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        params![serde_json::to_string(r).map_err(e)?],
    )
    .map_err(e)?;
    db::audit(conn, "rate_rules", "saved")
}

fn in_season(x: &Season, d: NaiveDate) -> bool {
    let md = d.format("%m-%d").to_string();
    if x.from <= x.to {
        md >= x.from && md <= x.to
    } else {
        md >= x.from || md <= x.to
    }
}

/// Rate for one night: base × (100 + weekend + season + busy) / 100, never below 10% of base.
pub fn night_rate(rules: &RateRules, base: i64, d: NaiveDate, sold_pct: i64) -> i64 {
    use chrono::Datelike;
    let mut pct = 0;
    if matches!(d.weekday(), chrono::Weekday::Fri | chrono::Weekday::Sat) {
        pct += rules.weekend_pct;
    }
    if let Some(x) = rules.seasons.iter().find(|x| in_season(x, d)) {
        pct += x.pct;
    }
    if rules.busy_pct != 0 && rules.busy_at > 0 && sold_pct >= rules.busy_at {
        pct += rules.busy_pct;
    }
    let r = base * (100 + pct).max(10) / 100;
    (r + 50) / 100 * 100
}

/// Share of rooms already taken on each night from `from` for `days` nights (percent).
pub fn sold_pct(conn: &Connection, from: NaiveDate, days: i64) -> Res<Vec<i64>> {
    let rooms: i64 = conn.query_row("SELECT COUNT(*) FROM hrc_rooms WHERE deleted_at IS NULL", [], |r| r.get(0)).map_err(e)?;
    let mut taken = vec![0i64; days.max(0) as usize];
    for b in bars(conn, from, from + Duration::days(days))? {
        let s = day(&b.start)?;
        for i in 0..b.nights {
            let k = (s + Duration::days(i) - from).num_days();
            if (0..days).contains(&k) {
                taken[k as usize] += 1;
            }
        }
    }
    Ok(taken.into_iter().map(|t| if rooms > 0 { t * 100 / rooms } else { 0 }).collect())
}

/// Suggested rate per night (before GST) for a room and dates: the rules applied night by night.
/// Returns (average per night, total).
pub fn suggest_rate(conn: &Connection, room_id: i64, start: &str, nights: i64) -> Res<(i64, i64)> {
    let base: i64 = conn.query_row("SELECT rate FROM hrc_rooms WHERE id=?1 AND deleted_at IS NULL", params![room_id], |r| r.get(0)).map_err(|_| "Room not found".to_string())?;
    let d = day(start)?;
    let n = nights.clamp(1, 60);
    let rules = rate_rules(conn);
    let sold = sold_pct(conn, d, n)?;
    let total: i64 = (0..n).map(|i| night_rate(&rules, base, d + Duration::days(i), sold[i as usize])).sum();
    Ok((total / n, total))
}

/// For the online booking page: each room type with its rate per night and how many rooms are free,
/// for `days` nights from `from`.
#[derive(Serialize, Debug)]
pub struct TypeAvail {
    pub r#type: String,
    pub capacity: i64,
    pub gst: i64,
    pub rooms: i64,
    /// rooms free each night
    pub free: Vec<i64>,
    /// rate per night before GST, each night (rules applied)
    pub rates: Vec<i64>,
}

pub fn availability(conn: &Connection, from: NaiveDate, days: i64) -> Res<Vec<TypeAvail>> {
    let mut st = conn.prepare("SELECT id, type, rate, gst, capacity, status FROM hrc_rooms WHERE deleted_at IS NULL ORDER BY rate").map_err(e)?;
    let rooms: Vec<(i64, String, i64, i64, i64, String)> =
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    let bars = bars(conn, from, from + Duration::days(days))?;
    let sold = sold_pct(conn, from, days)?;
    let rules = rate_rules(conn);
    let mut out: Vec<TypeAvail> = vec![];
    for (id, ty, rate, gst, cap, status) in rooms {
        let mut busy = vec![false; days as usize];
        for b in bars.iter().filter(|b| b.room_id == id) {
            let s = day(&b.start)?;
            for i in 0..b.nights {
                let k = (s + Duration::days(i) - from).num_days();
                if (0..days).contains(&k) {
                    busy[k as usize] = true;
                }
            }
        }
        // a room under maintenance is not sold online
        let blocked = status == "blocked";
        let t = match out.iter_mut().find(|t| t.r#type == ty) {
            Some(t) => t,
            None => {
                out.push(TypeAvail {
                    r#type: ty.clone(),
                    capacity: cap,
                    gst,
                    rooms: 0,
                    free: vec![0; days as usize],
                    rates: (0..days).map(|i| night_rate(&rules, rate, from + Duration::days(i), sold[i as usize])).collect(),
                });
                out.last_mut().unwrap()
            }
        };
        t.rooms += 1;
        t.capacity = t.capacity.max(cap);
        for (k, b) in busy.iter().enumerate() {
            if !b && !blocked {
                t.free[k] += 1;
            }
        }
    }
    Ok(out)
}

/// A booking request from the online booking page: the free rooms of that type for every night, or none.
pub fn free_rooms_of_type(conn: &Connection, ty: &str, start: NaiveDate, nights: i64) -> Res<Vec<i64>> {
    let mut st = conn.prepare("SELECT id FROM hrc_rooms WHERE deleted_at IS NULL AND status != 'blocked' AND type=?1 ORDER BY no").map_err(e)?;
    let ids: Vec<i64> = st.query_map(params![ty], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    Ok(ids.into_iter().filter(|id| check_free(conn, *id, start, nights, 0, 0).is_ok()).collect())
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

    fn resv(c: &Connection, room: i64, start: NaiveDate, nights: i64, guest: &str) -> Res<i64> {
        crate::biz::save_reservation(
            c,
            crate::biz::ResvInput { id: None, kind: "room".into(), guest: guest.into(), phone: String::new(), party: 2, table_id: None, room_id: Some(room), start_at: format!("{start}T12:00"), nights, advance: 0, note: String::new(), group: String::new(), source: String::new(), rate: 0, agent_id: None },
        )
    }

    #[test]
    fn rooms_crud_and_floor() {
        let (c, ids) = setup();
        assert_eq!(floor_of("101"), "1");
        assert_eq!(floor_of("1203"), "12");
        assert_eq!(floor_of("G4"), "G");
        assert!(save_room(&c, RoomInput { id: None, no: "101".into(), r#type: "Deluxe".into(), floor: String::new(), rate: 100000, gst: 5, capacity: 2 }).is_err(), "duplicate number");
        let id = save_room(&c, RoomInput { id: None, no: "301".into(), r#type: "Suite".into(), floor: "Top".into(), rate: 500000, gst: 18, capacity: 4 }).unwrap();
        assert!(save_room(&c, RoomInput { id: Some(id), no: "301".into(), r#type: "Suite".into(), floor: String::new(), rate: 500000, gst: 7, capacity: 4 }).is_err(), "bad GST");
        let t = today();
        resv(&c, id, t + Duration::days(3), 2, "Mehta").unwrap();
        assert!(delete_room(&c, id).unwrap_err().contains("booking"));
        delete_room(&c, ids[0]).unwrap();
        // the number of a removed room can be used again
        save_room(&c, RoomInput { id: None, no: "101".into(), r#type: "Deluxe".into(), floor: String::new(), rate: 100000, gst: 5, capacity: 2 }).unwrap();
    }

    #[test]
    fn no_double_booking_move_group_extend_transfer() {
        let (mut c, ids) = setup();
        let (r1, r2, r3) = (ids[0], ids[1], ids[2]);
        let t = today();
        let a = resv(&c, r1, t + Duration::days(2), 3, "Asha").unwrap();
        assert!(resv(&c, r1, t + Duration::days(4), 1, "Bina").unwrap_err().contains("already booked"));
        resv(&c, r1, t + Duration::days(5), 1, "Bina").unwrap();
        resv(&c, r1, t, 2, "Chetan").unwrap();
        // move Asha to room 2, then try to drop her onto Bina's night
        move_booking(&c, a, r2, &(t + Duration::days(2)).to_string()).unwrap();
        assert!(move_booking(&c, a, r1, &(t + Duration::days(4)).to_string()).is_err());
        // group: 2 rooms, one already taken → nothing is saved
        let g = |rooms: Vec<i64>| GroupInput { guest: "Sharma Wedding".into(), phone: "9000000044".into(), start_at: format!("{}T12:00", t + Duration::days(2)), nights: 2, rooms, advance: 500000, note: String::new(), group: String::new(), source: "phone".into(), rate: 0, agent_id: None };
        assert!(save_group(&mut c, g(vec![r2, r3])).is_err());
        let before: i64 = c.query_row("SELECT COUNT(*) FROM reservations", [], |r| r.get(0)).unwrap();
        let ids2 = save_group(&mut c, g(vec![r3, ids[3]])).unwrap();
        assert_eq!(ids2.len(), 2);
        let after: i64 = c.query_row("SELECT COUNT(*) FROM reservations WHERE group_name='Sharma Wedding'", [], |r| r.get(0)).unwrap();
        assert_eq!(after, 2);
        assert_eq!(before + 2, c.query_row::<i64, _, _>("SELECT COUNT(*) FROM reservations", [], |r| r.get(0)).unwrap());
        // walk-in to room 1 today is refused: Chetan has it
        let walk = |c: &mut Connection, room: i64, resv_id: Option<i64>| {
            crate::horeca::check_in(c, crate::horeca::CheckIn { room_id: room, guest: "Walk In".into(), phone: String::new(), id_proof: "1234".into(), guests: 1, nights: 1, advance: 0, id_type: "Aadhaar".into(), address: String::new(), resv_id, rate: 0, reg: None })
        };
        assert!(walk(&mut c, r1, None).unwrap_err().contains("Chetan"));
        // room 6 is free: walk-in, then extend into nobody's booking
        let s = walk(&mut c, ids[5], None).unwrap();
        extend_stay(&c, s, 4).unwrap();
        resv(&c, ids[5], t + Duration::days(4), 1, "Late").unwrap();
        assert!(extend_stay(&c, s, 6).is_err(), "would run into Late's booking");
        // transfer to room 5 keeping the old rate; the old room goes to cleaning
        let old_rate: i64 = c.query_row("SELECT rate FROM hrc_rooms WHERE id=?1", params![ids[5]], |r| r.get(0)).unwrap();
        transfer_room(&mut c, s, ids[4], "AC not working", true).unwrap();
        let (room, rate): (i64, i64) = c.query_row("SELECT room_id, rate FROM hrc_stays WHERE id=?1", params![s], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((room, rate), (ids[4], old_rate));
        let st: String = c.query_row("SELECT status FROM hrc_rooms WHERE id=?1", params![ids[5]], |r| r.get(0)).unwrap();
        assert_eq!(st, "cleaning");
        // calendar shows the stay and the bookings
        let cal = calendar(&c, &t.to_string(), 14).unwrap();
        assert!(cal.bars.iter().any(|b| b.kind == "stay" && b.room_id == ids[4]));
        assert_eq!(cal.days.len(), 14);
        // checking in Chetan's own booking works and marks it arrived
        let chetan: i64 = c.query_row("SELECT id FROM reservations WHERE guest='Chetan'", [], |r| r.get(0)).unwrap();
        walk(&mut c, r1, Some(chetan)).unwrap();
        let s2: String = c.query_row("SELECT status FROM reservations WHERE id=?1", params![chetan], |r| r.get(0)).unwrap();
        assert_eq!(s2, "arrived");
    }

    #[test]
    fn rate_rules_and_availability() {
        let (c, ids) = setup();
        let fri = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(); // a Friday, inside a new-year season
        let mon = NaiveDate::from_ymd_opt(2027, 3, 8).unwrap();
        let r = RateRules { weekend_pct: 20, busy_at: 50, busy_pct: 10, seasons: vec![Season { name: "New year".into(), from: "12-25".into(), to: "01-05".into(), pct: 30 }] };
        assert_eq!(night_rate(&r, 200000, mon, 0), 200000);
        assert_eq!(night_rate(&r, 200000, fri, 0), 300000, "weekend + season");
        assert_eq!(night_rate(&r, 200000, mon, 60), 220000, "busy night");
        assert!(save_rate_rules(&c, &RateRules { weekend_pct: 500, ..Default::default() }).is_err());
        save_rate_rules(&c, &r).unwrap();
        let (avg, total) = suggest_rate(&c, ids[0], &mon.to_string(), 2).unwrap();
        assert_eq!(total, avg * 2);
        let t = today();
        resv(&c, ids[0], t, 2, "X").unwrap();
        let a = availability(&c, t, 3).unwrap();
        let deluxe = a.iter().find(|x| x.r#type == "Deluxe").unwrap();
        assert_eq!(deluxe.rooms, 3);
        assert_eq!(deluxe.free, vec![2, 2, 3]);
        assert_eq!(free_rooms_of_type(&c, "Deluxe", t, 2).unwrap().len(), 2);
    }
}
