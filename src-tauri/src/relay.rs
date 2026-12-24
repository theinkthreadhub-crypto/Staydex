//! QR ordering over the internet (guest's own mobile data) through the HoReCa One cloud.
//!
//! The PC publishes the menu and table QR codes to the cloud. A guest scans the table QR
//! (https://<cloud>/o/<HOTEL>/<table token>), sees the menu, orders, and calls the waiter. Every few seconds the PC
//! pulls new orders and calls from the cloud (they then pop up like Wi-Fi QR orders) and sends back what each table
//! has ordered, so the guest's phone shows it. Billing never waits for any of this.

use crate::cloud::{self, Config};
use crate::db::{self, e, Res};
use crate::{guestx, horeca};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

fn setting(conn: &Connection, key: &str) -> String {
    conn.query_row("SELECT value FROM settings WHERE key=?1", params![key], |r| r.get::<_, String>(0)).unwrap_or_default()
}

fn put(conn: &Connection, key: &str, v: &str) -> Res<()> {
    conn.execute("INSERT INTO settings(key,value) VALUES (?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![key, v]).map_err(e)?;
    Ok(())
}

/// QR codes point to the cloud when the cloud is connected and the owner has not chosen "Wi-Fi only".
pub fn enabled(conn: &Connection) -> bool {
    let c = cloud::config(conn);
    c.on && !c.hotel.is_empty() && !c.key.is_empty() && setting(conn, "qr_cloud") != "0" && crate::licence::on(conn, "qr")
}

/// Guest link for a table's QR when ordering over the internet is on.
/// Only after the cloud has taken the menu once (an older cloud without cloud QR keeps the Wi-Fi links).
pub fn guest_url(conn: &Connection, token: &str) -> Option<String> {
    if !enabled(conn) || setting(conn, "qr_cloud_ok") != "1" {
        return None;
    }
    let c = cloud::config(conn);
    Some(format!("{}/o/{}/{token}", c.url, c.hotel))
}

fn menu_doc(conn: &Connection) -> Res<Value> {
    let s = db::get_settings(conn)?;
    let mut st = conn.prepare("SELECT qr_token, name FROM hrc_tables WHERE deleted_at IS NULL ORDER BY sort, name").map_err(e)?;
    let tables: Vec<Value> = st.query_map([], |r| Ok(json!({ "token": r.get::<_, String>(0)?, "name": r.get::<_, String>(1)? }))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    let items: Vec<Value> = db::list_items(conn)?
        .into_iter()
        .filter(|i| i.kind == "menu" && !i.off)
        // guests see the price they pay (GST included)
        .map(|i| json!({ "id": i.id, "name": i.name, "cat": i.cat, "price": db::with_gst(i.price, i.gst), "gst": 0, "veg": i.veg }))
        .collect();
    Ok(json!({ "shop": s.get("shop_name").cloned().unwrap_or_default(), "on": guestx::qr_on(conn), "tables": tables, "items": items }))
}

fn call(cfg: &Config, path: &str, body: &Value) -> Res<Value> {
    let r = ureq::post(&format!("{}{path}", cfg.url))
        .set("X-Setu-Hotel", &cfg.hotel)
        .set("X-Setu-Sync", &cfg.key)
        .set("User-Agent", "HoReCa-One-Desktop/1.0")
        .timeout(std::time::Duration::from_secs(15))
        .send_json(body.clone());
    match r {
        Ok(resp) => resp.into_json().map_err(e),
        Err(ureq::Error::Status(code, resp)) => {
            let v: Value = resp.into_json().unwrap_or(Value::Null);
            Err(format!("Cloud QR ({code}): {}", v["error"].as_str().unwrap_or("error")))
        }
        Err(_) => Err("No internet".into()),
    }
}

/// One round: publish the menu when it changed (or every 10 minutes), take new orders and calls, send table status.
pub fn tick(conn: &mut Connection, last_publish: &mut std::time::Instant) -> Res<usize> {
    if !enabled(conn) {
        return Ok(0);
    }
    // an older cloud without cloud QR: ask again only every 10 minutes
    if setting(conn, "qr_cloud_ok") == "0" && last_publish.elapsed().as_secs() < 600 {
        return Ok(0);
    }
    let cfg = cloud::config(conn);
    let doc = menu_doc(conn)?;
    let hash = hex::encode(Sha256::digest(doc.to_string().as_bytes()));
    if hash != setting(conn, "qr_cloud_hash") || last_publish.elapsed().as_secs() > 600 {
        if let Err(m) = call(&cfg, "/api/relay/publish", &doc) {
            if m.contains("(404)") {
                put(conn, "qr_cloud_ok", "0")?; // this cloud has no cloud QR yet: QR codes stay on Wi-Fi
                *last_publish = std::time::Instant::now();
            }
            return Err(m);
        }
        put(conn, "qr_cloud_ok", "1")?;
        put(conn, "qr_cloud_hash", &hash)?;
        *last_publish = std::time::Instant::now();
    }
    let got = call(&cfg, "/api/relay/pull", &json!({}))?;
    let mut done = vec![];
    for it in got["items"].as_array().cloned().unwrap_or_default() {
        let id = it["id"].as_str().unwrap_or("").to_string();
        let token = it["token"].as_str().unwrap_or("");
        let body: Value = serde_json::from_str(it["body"].as_str().unwrap_or("{}")).unwrap_or(Value::Null);
        let res = if it["kind"] == "order" {
            let lines: Vec<horeca::QrLine> = serde_json::from_value(body["lines"].clone()).unwrap_or_default();
            horeca::create_qr_request(conn, token, body["name"].as_str().unwrap_or(""), body["phone"].as_str().unwrap_or(""), lines).map(|_| ())
        } else {
            guestx::guest_call(conn, token, it["kind"].as_str().unwrap_or("waiter"))
        };
        if let Err(m) = res {
            db::log_error(conn, "cloud QR", &m, &format!("{} from table token {token}", it["kind"]));
        }
        done.push(id);
    }
    if !done.is_empty() {
        call(&cfg, "/api/relay/ack", &json!({ "ids": done }))?;
    }
    // what each table has ordered so far (empty once billed), so the guest's phone shows it
    let mut st = conn.prepare("SELECT qr_token FROM hrc_tables WHERE deleted_at IS NULL").map_err(e)?;
    let tokens: Vec<String> = st.query_map([], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    drop(st);
    let mut map = serde_json::Map::new();
    for t in tokens {
        if let Ok(s) = guestx::guest_status(conn, &t) {
            if !s.lines.is_empty() || !s.calls.is_empty() {
                map.insert(t, serde_json::to_value(&s).map_err(e)?);
            }
        }
    }
    let status = Value::Object(map);
    let sh = hex::encode(Sha256::digest(status.to_string().as_bytes()));
    if sh != setting(conn, "qr_cloud_status_hash") {
        call(&cfg, "/api/relay/status", &json!({ "tables": status }))?;
        put(conn, "qr_cloud_status_hash", &sh)?;
    }
    Ok(done.len())
}

/// The owner's "from anywhere" view: while at least one owner / manager phone has opened the link, the PC sends
/// the cloud a snapshot of today's numbers (when they change, at least every minute) with the hashes of the open
/// links. When the last link is closed it sends an empty list once, so the cloud stops showing the numbers.
pub fn owner_tick(conn: &mut Connection, last: &mut std::time::Instant) -> Res<()> {
    let cfg = cloud::config(conn);
    if !cfg.on || cfg.hotel.is_empty() || cfg.key.is_empty() {
        return Ok(());
    }
    // the vendor's plan key sent from Super Admin (features + business type), checked every 10 minutes
    if let Err(m) = plan_key(conn, &cfg) {
        if m != "No internet" {
            db::log_error(conn, "plan key", &m, "");
        }
    }
    // first: bills the owner made in the app while this PC was off
    pull_app_bills(conn, &cfg)?;
    // hotel: rooms and rates for the online booking page, and the bookings guests made there
    if let Err(m) = web_booking(conn, &cfg) {
        if m != "No internet" {
            db::log_error(conn, "online booking", &m, "");
        }
    }
    // restaurant: free tables for the online table booking page, and the table bookings guests made there
    if let Err(m) = web_table(conn, &cfg) {
        if m != "No internet" {
            db::log_error(conn, "online table booking", &m, "");
        }
    }
    // ratings customers gave on the feedback page (only while a link waits)
    if let Err(m) = crate::auto::pull_feedback(conn) {
        if m != "No internet" {
            db::log_error(conn, "feedback", &m, "");
        }
    }
    // hotel: online check-in details guests sent from their phones (only while a link is waiting)
    if let Err(m) = crate::precheck::pull(conn) {
        if m != "No internet" {
            db::log_error(conn, "online check-in", &m, "");
        }
    }
    // staff mobile numbers, so the phone app finds this shop from the number alone (sent when they change)
    let anywhere = crate::licence::on(conn, "phone");
    let phones = if anywhere { staff_phones(conn) } else { vec![] };
    let ph = hex::encode(Sha256::digest(phones.join(",").as_bytes()));
    if ph != setting(conn, "staff_phones_hash") && call(&cfg, "/api/relay/phones", &json!({ "phones": phones })).is_ok() {
        put(conn, "staff_phones_hash", &ph)?;
    }
    // phone app and owner view from anywhere are part of the plan ("phone")
    let keys = if anywhere { crate::mobile::remote_keys(conn) } else { vec![] };
    let sessions = if anywhere { crate::mobile::cloud_sessions(conn) } else { vec![] };
    if keys.is_empty() && sessions.is_empty() {
        if setting(conn, "owner_snap_hash").is_empty() {
            return Ok(());
        }
        call(&cfg, "/api/relay/owner", &json!({ "keys": [], "sessions": [], "snap": null }))?;
        put(conn, "owner_snap_hash", "")?;
        return Ok(());
    }
    // the phone page itself, so the app still opens while this PC is off (sent again with each new version)
    let ver = env!("CARGO_PKG_VERSION");
    if setting(conn, "phone_page_ver") != ver {
        call(&cfg, "/api/relay/page", &json!({ "version": ver, "html": crate::mobile::PAGE }))?;
        put(conn, "phone_page_ver", ver)?;
    }
    let mut snap = crate::mobile::owner_snapshot(conn)?;
    snap["menu"] = json!(crate::mobile::cloud_menu(conn));
    let body = json!({ "keys": keys, "sessions": sessions, "snap": snap });
    let hash = hex::encode(Sha256::digest(body.to_string().as_bytes()));
    if hash == setting(conn, "owner_snap_hash") && last.elapsed().as_secs() < 60 {
        return Ok(());
    }
    let mut body = body;
    body["at"] = json!(db::now_iso());
    call(&cfg, "/api/relay/owner", &body)?;
    put(conn, "owner_snap_hash", &hash)?;
    *last = std::time::Instant::now();
    Ok(())
}

/// Online booking page (`/book/<HOTEL>`): publishes room types, free rooms and rates for the next 120 nights
/// when they change (or every 30 minutes), then books the requests guests sent — free rooms of that type
/// for every night, or a polite "sold out". The guest gets the WhatsApp confirmation like any booking.
/// Mobile numbers of active users (owner, managers, staff) that can sign in to the phone app.
pub fn staff_phones(conn: &Connection) -> Vec<String> {
    let mut out: Vec<String> = conn
        .prepare("SELECT phone FROM users WHERE active=1 AND length(phone) >= 10")
        .and_then(|mut st| st.query_map([], |r| r.get::<_, String>(0)).map(|rows| rows.flatten().map(|p| db::phone10(&p)).filter(|p| p.len() == 10).collect()))
        .unwrap_or_default();
    out.sort();
    out.dedup();
    out
}

/// Applies the plan key the vendor made in Super Admin for this hotel (only when it is new and genuine).
/// Checked every 2 minutes; the result goes back to the cloud once, so Super Admin shows "applied" or the reason.
pub fn plan_key(conn: &mut Connection, cfg: &Config) -> Res<()> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let last: u64 = setting(conn, "plan_key_checked").parse().unwrap_or(0);
    if now.saturating_sub(last) < 120 {
        return Ok(());
    }
    match plan_key_now(conn, cfg) {
        // a key that cannot apply here (another business…) is logged once, not every 2 minutes
        Err(m) if setting(conn, "plan_key_reported").ends_with(&format!("|{m}")) && setting(conn, "plan_key_logged") == m => Ok(()),
        Err(m) => {
            put(conn, "plan_key_logged", &m)?;
            Err(m)
        }
        Ok(_) => Ok(()),
    }
}

/// What a plan key check found (Settings → Plan & features → Check for a new key).
#[derive(Debug, PartialEq)]
pub enum PlanCheck {
    NoKey,
    UpToDate,
    Applied,
}

pub fn plan_key_now(conn: &mut Connection, cfg: &Config) -> Res<PlanCheck> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    put(conn, "plan_key_checked", &now.to_string())?;
    let r = call(cfg, "/api/relay/plan", &json!({}))?;
    // Super Admin's Lock / Warning / Suspend (an older cloud sends none: nothing changes)
    if r.get("lock").is_some() {
        let lv = r["lock"]["lv"].as_i64().unwrap_or(0).clamp(0, 2).to_string();
        let msg: String = r["lock"]["msg"].as_str().unwrap_or("").chars().take(300).collect();
        for (k, v) in [("vendor_lock", lv), ("vendor_lock_msg", msg), ("vendor_status", r["status"].as_str().unwrap_or("active").to_string())] {
            if setting(conn, k) != v {
                put(conn, k, &v)?;
                db::audit(conn, "vendor_lock", &format!("{k}={v}"))?;
            }
        }
    }
    let key = r["key"].as_str().unwrap_or("").trim().to_string();
    if key.is_empty() {
        return Ok(PlanCheck::NoKey);
    }
    let res = crate::licence::apply_from_cloud(conn, &key);
    // tell Super Admin once per key and result: applied, or why not (wrong business, not genuine…)
    let outcome = match &res { Ok(_) => "ok".to_string(), Err(m) => m.clone() };
    let tag = format!("{}|{}", &key[key.len().saturating_sub(12)..], outcome);
    if setting(conn, "plan_key_reported") != tag {
        let rep = json!({ "report": { "keyEnd": &key[key.len().saturating_sub(12)..], "ok": res.is_ok(), "error": if res.is_ok() { String::new() } else { outcome.clone() }, "business": crate::licence::business_id(conn).unwrap_or_default() } });
        if call(cfg, "/api/relay/plan", &rep).is_ok() {
            put(conn, "plan_key_reported", &tag)?;
        }
    }
    match res? {
        true => {
            db::audit(conn, "plan_key_from_cloud", "features and business type from HoReCa One support")?;
            Ok(PlanCheck::Applied)
        }
        false => Ok(PlanCheck::UpToDate),
    }
}

pub fn web_booking(conn: &mut Connection, cfg: &Config) -> Res<()> {
    let on = setting(conn, "web_booking_on") == "1";
    if !on {
        if !setting(conn, "web_book_hash").is_empty() {
            call(cfg, "/api/relay/book/publish", &json!({ "info": { "on": false } }))?;
            put(conn, "web_book_hash", "")?;
        }
        return Ok(());
    }
    let s = db::get_settings(conn)?;
    let today = chrono::Local::now().date_naive();
    let types = crate::pms::availability(conn, today, 120)?;
    let info = json!({
        "on": true,
        "shop": s.get("shop_name").cloned().unwrap_or_default(),
        "phone": s.get("phone").cloned().unwrap_or_default(),
        "address": s.get("address").cloned().unwrap_or_default(),
        "checkin": s.get("checkin_time").cloned().unwrap_or_else(|| "12:00".into()),
        "note": s.get("web_booking_note").cloned().unwrap_or_default(),
        "from": today.to_string(),
        "types": types,
    });
    let hash = hex::encode(Sha256::digest(info.to_string().as_bytes()));
    let at: i64 = setting(conn, "web_book_at").parse().unwrap_or(0);
    let now = chrono::Utc::now().timestamp();
    if hash != setting(conn, "web_book_hash") || now - at > 1800 {
        call(cfg, "/api/relay/book/publish", &json!({ "info": info }))?;
        put(conn, "web_book_hash", &hash)?;
        put(conn, "web_book_at", &now.to_string())?;
    }
    let got = call(cfg, "/api/relay/book/pending", &json!({}))?;
    let items = got["items"].as_array().cloned().unwrap_or_default();
    if items.is_empty() {
        return Ok(());
    }
    let mut done = vec![];
    for it in items {
        let id = it["id"].as_str().unwrap_or("").to_string();
        let r = book_request(conn, &it);
        match r {
            Ok((rooms, total)) => done.push(json!({ "id": id, "status": "confirmed", "rooms": rooms, "total": total })),
            Err(m) => done.push(json!({ "id": id, "status": "declined", "msg": m })),
        }
    }
    call(cfg, "/api/relay/book/done", &json!({ "items": done }))?;
    // the room picture changed: publish it again on the next round
    put(conn, "web_book_hash", "")?;
    Ok(())
}

/// Online table booking: publishes opening times and free seats for 30 days (when they change, at least every
/// 30 minutes), books what guests asked for on the smallest free table that fits, and answers each request.
pub fn web_table(conn: &mut Connection, cfg: &Config) -> Res<()> {
    if setting(conn, "web_table_on") != "1" {
        if !setting(conn, "web_table_hash").is_empty() {
            call(cfg, "/api/relay/table/publish", &json!({ "info": { "on": false } }))?;
            put(conn, "web_table_hash", "")?;
        }
        return Ok(());
    }
    let s = db::get_settings(conn)?;
    let today = chrono::Local::now().date_naive();
    let (times, free) = crate::biz::table_availability(conn, today, 30)?;
    let info = json!({
        "on": true,
        "shop": s.get("shop_name").cloned().unwrap_or_default(),
        "phone": s.get("phone").cloned().unwrap_or_default(),
        "address": s.get("address").cloned().unwrap_or_default(),
        "note": s.get("web_table_note").cloned().unwrap_or_default(),
        "from": today.to_string(),
        "times": times,
        "free": free,
    });
    let hash = hex::encode(Sha256::digest(info.to_string().as_bytes()));
    let at: i64 = setting(conn, "web_table_at").parse().unwrap_or(0);
    let now = chrono::Utc::now().timestamp();
    if hash != setting(conn, "web_table_hash") || now - at > 1800 {
        call(cfg, "/api/relay/table/publish", &json!({ "info": info }))?;
        put(conn, "web_table_hash", &hash)?;
        put(conn, "web_table_at", &now.to_string())?;
    }
    let got = call(cfg, "/api/relay/table/pending", &json!({}))?;
    let items = got["items"].as_array().cloned().unwrap_or_default();
    if items.is_empty() {
        return Ok(());
    }
    let mut done = vec![];
    for it in items {
        let id = it["id"].as_str().unwrap_or("").to_string();
        match table_request(conn, &it) {
            Ok(table) => done.push(json!({ "id": id, "status": "confirmed", "rooms": [table], "total": 0 })),
            Err(m) => done.push(json!({ "id": id, "status": "declined", "msg": m })),
        }
    }
    call(cfg, "/api/relay/book/done", &json!({ "items": done }))?;
    put(conn, "web_table_hash", "")?;
    Ok(())
}

/// One online table request → a table reservation (source Website) with the guest's WhatsApp confirmation.
fn table_request(conn: &mut Connection, it: &Value) -> Res<String> {
    let day = chrono::NaiveDate::parse_from_str(it["day"].as_str().unwrap_or(""), "%Y-%m-%d").map_err(|_| "Choose a valid date".to_string())?;
    let time = chrono::NaiveTime::parse_from_str(it["time"].as_str().unwrap_or(""), "%H:%M").map_err(|_| "Choose a time".to_string())?;
    let party = it["party"].as_i64().unwrap_or(0);
    let guest = it["guest"].as_str().unwrap_or("").trim().to_string();
    let phone = db::phone10(it["phone"].as_str().unwrap_or(""));
    let at = day.and_time(time);
    if at < chrono::Local::now().naive_local() || !(1..=50).contains(&party) || guest.is_empty() || phone.len() != 10 {
        return Err("The booking details are not complete".into());
    }
    let (open, close) = crate::biz::table_hours(conn);
    if time < open || time > close - chrono::Duration::hours(1) {
        return Err(format!("We take table bookings from {} to {}", open.format("%-I:%M %p"), (close - chrono::Duration::hours(1)).format("%-I:%M %p")));
    }
    let start_at = at.format("%Y-%m-%dT%H:%M").to_string();
    let table = crate::biz::pick_table(conn, &start_at, party)?;
    let note = format!("Online booking{}", it["note"].as_str().filter(|n| !n.trim().is_empty()).map(|n| format!(" · {}", n.trim().chars().take(120).collect::<String>())).unwrap_or_default());
    crate::biz::save_reservation(
        conn,
        crate::biz::ResvInput { id: None, kind: "table".into(), guest: guest.clone(), phone, party, table_id: Some(table), room_id: None, start_at, nights: 1, advance: 0, note, group: String::new(), source: "Website".into(), rate: 0, agent_id: None },
    )?;
    let name: String = conn.query_row("SELECT name FROM hrc_tables WHERE id=?1", params![table], |r| r.get(0)).map_err(db::e)?;
    db::audit(conn, "online_table_booking", &format!("{guest} · {party} people · {} · table {name}", at.format("%d %b %I:%M %p")))?;
    Ok(name)
}

/// One online booking request → reservations (source Website) at the rate shown on the page.
fn book_request(conn: &mut Connection, it: &Value) -> Res<(Vec<String>, i64)> {
    let ty = it["type"].as_str().unwrap_or("").to_string();
    let start = chrono::NaiveDate::parse_from_str(it["start"].as_str().unwrap_or(""), "%Y-%m-%d").map_err(|_| "Choose a valid date".to_string())?;
    let nights = it["nights"].as_i64().unwrap_or(1);
    let count = it["rooms"].as_i64().unwrap_or(1);
    let guest = it["guest"].as_str().unwrap_or("").trim().to_string();
    let phone = db::phone10(it["phone"].as_str().unwrap_or(""));
    if start < chrono::Local::now().date_naive() || !(1..=30).contains(&nights) || !(1..=10).contains(&count) || guest.is_empty() || phone.is_empty() {
        return Err("The booking details are not complete".into());
    }
    let free = crate::pms::free_rooms_of_type(conn, &ty, start, nights)?;
    if (free.len() as i64) < count {
        return Err(if free.is_empty() { format!("Sorry, no {ty} room is free for these dates") } else { format!("Sorry, only {} {ty} room(s) are free for these dates", free.len()) });
    }
    let rooms: Vec<i64> = free.into_iter().take(count as usize).collect();
    let (avg, total) = crate::pms::suggest_rate(conn, rooms[0], &start.to_string(), nights)?;
    let checkin = setting(conn, "checkin_time");
    let time = if checkin.len() == 5 { checkin } else { "12:00".into() };
    let note = format!("Online booking{}{}", if it["guests"].as_i64().unwrap_or(0) > 0 { format!(" · {} guests", it["guests"]) } else { String::new() }, it["note"].as_str().filter(|n| !n.trim().is_empty()).map(|n| format!(" · {}", n.trim().chars().take(120).collect::<String>())).unwrap_or_default());
    if rooms.len() == 1 {
        crate::biz::save_reservation(
            conn,
            crate::biz::ResvInput { id: None, kind: "room".into(), guest: guest.clone(), phone: phone.clone(), party: it["guests"].as_i64().unwrap_or(2).clamp(1, 20), table_id: None, room_id: Some(rooms[0]), start_at: format!("{start}T{time}"), nights, advance: 0, note, group: String::new(), source: "Website".into(), rate: avg, agent_id: None },
        )?;
    } else {
        crate::pms::save_group(conn, crate::pms::GroupInput { guest: guest.clone(), phone, start_at: format!("{start}T{time}"), nights, rooms: rooms.clone(), advance: 0, note, group: String::new(), source: "Website".into(), rate: avg, agent_id: None })?;
    }
    let nos: Vec<String> = rooms.iter().filter_map(|r| conn.query_row("SELECT no FROM hrc_rooms WHERE id=?1", params![r], |x| x.get(0)).ok()).collect();
    db::audit(conn, "online_booking", &format!("{guest} · {count} × {ty} from {start} · {nights} nights"))?;
    let gst: i64 = conn.query_row("SELECT gst FROM hrc_rooms WHERE id=?1", params![rooms[0]], |r| r.get(0)).unwrap_or(0);
    Ok((nos, db::with_gst(total, gst) * count))
}

/// Adds the app bills waiting at the cloud (each once) and tells the cloud which are done.
fn pull_app_bills(conn: &mut Connection, cfg: &Config) -> Res<()> {
    let got = call(cfg, "/api/relay/c/pending", &json!({}))?;
    let items = got["items"].as_array().cloned().unwrap_or_default();
    if items.is_empty() {
        return Ok(());
    }
    let mut done = vec![];
    for it in items {
        let id = it["id"].as_str().unwrap_or("").to_string();
        let res = serde_json::from_value::<db::AppBill>(it.clone()).map_err(|err| format!("App bill could not be read: {err}")).and_then(|b| db::import_app_bill(conn, &b));
        match res {
            Ok(no) => done.push(json!({ "id": id, "no": no })),
            Err(m) => {
                db::log_error(conn, "app bill", &m, &id);
                done.push(json!({ "id": id, "error": m }));
            }
        }
    }
    call(cfg, "/api/relay/c/done", &json!({ "items": done }))?;
    Ok(())
}

/// Phone app over the internet: while the cloud is connected, a thread waits at the cloud for phone-app requests
/// (the cloud holds the phone's request until this PC answers), runs each one on this PC's own phone-app server
/// (http://127.0.0.1:8787, so sign-in, permissions and audit are exactly as on the Wi-Fi) and sends the answer back.
/// Off when the owner turns "Phone app over the internet" off (setting phone_cloud = 0).
pub fn phone_on(conn: &Connection) -> bool {
    let c = cloud::config(conn);
    c.on && !c.hotel.is_empty() && !c.key.is_empty() && setting(conn, "phone_cloud") != "0" && crate::licence::on(conn, "phone")
}

fn forward(item: &Value) -> (u16, String, String) {
    let path = item["path"].as_str().unwrap_or("");
    let method = item["method"].as_str().unwrap_or("GET");
    // remote support commands (Setu Pro Admin, only inside a session this shop opened)
    if let Some(cmd) = path.strip_prefix("/support/") {
        let (status, body) = crate::support::handle(item["token"].as_str().unwrap_or(""), cmd, item["body"].as_str().unwrap_or("{}"));
        return (status, body, "application/json".into());
    }
    // only the phone app's own page and calls, never anything else on this PC
    if !(path == "/m" || path.starts_with("/m/api/")) || path.contains("..") {
        return (404, r#"{"error":"not found"}"#.into(), "application/json".into());
    }
    let url = format!("http://127.0.0.1:{}{path}", crate::lan::PORT);
    let token = item["token"].as_str().unwrap_or("");
    let req = if method == "POST" { ureq::post(&url) } else { ureq::get(&url) }
        .set("X-Setu-Token", token)
        .set("X-Setu-Via", "cloud")
        .set("Content-Type", "application/json")
        .timeout(std::time::Duration::from_secs(20));
    let res = if method == "POST" { req.send_string(item["body"].as_str().unwrap_or("")) } else { req.call() };
    let read = |r: ureq::Response| {
        let status = r.status();
        let ctype = r.header("content-type").unwrap_or("application/json").to_string();
        (status, r.into_string().unwrap_or_default(), ctype)
    };
    match res {
        Ok(r) => read(r),
        Err(ureq::Error::Status(_, r)) => read(r),
        Err(_) => (502, r#"{"error":"The shop PC could not run this. Please try again."}"#.into(), "application/json".into()),
    }
}

pub fn start_phone(db_path: std::path::PathBuf) {
    std::thread::spawn(move || {
        let conn = match db::open(&db_path) {
            Ok(c) => c,
            Err(err) => return eprintln!("phone over internet: {err}"),
        };
        let mut last_err = String::new();
        loop {
            if !phone_on(&conn) {
                std::thread::sleep(std::time::Duration::from_secs(30));
                continue;
            }
            match wait_once(&conn) {
                Ok(()) => last_err.clear(),
                Err(m) => {
                    if m != last_err && m != "No internet" {
                        db::log_error(&conn, "phone over internet", &m, "");
                    }
                    last_err = m;
                    std::thread::sleep(std::time::Duration::from_secs(15));
                }
            }
        }
    });
}

/// Waits once (up to ~20 s) on the cloud for requests for this PC (phone app over the internet, remote support)
/// and answers each on its own thread.
pub fn wait_once(conn: &Connection) -> Res<()> {
    let cfg = cloud::config(conn);
    let r = ureq::post(&format!("{}/api/relay/rpc/wait", cfg.url))
        .set("X-Setu-Hotel", &cfg.hotel)
        .set("X-Setu-Sync", &cfg.key)
        .set("User-Agent", "HoReCa-One-Desktop/1.0")
        .timeout(std::time::Duration::from_secs(35))
        .send_json(json!({}));
    let items = match r {
        Ok(resp) => resp.into_json::<Value>().map(|v| v["items"].as_array().cloned().unwrap_or_default()).unwrap_or_default(),
        Err(ureq::Error::Status(code, _)) => return Err(format!("Phone app over the internet: cloud answered {code}")),
        Err(_) => return Err("No internet".into()),
    };
    for item in items {
        let cfg = cloud::config(conn);
        std::thread::spawn(move || {
            let (status, body, ctype) = forward(&item);
            let _ = ureq::post(&format!("{}/api/relay/rpc/reply", cfg.url))
                .set("X-Setu-Hotel", &cfg.hotel)
                .set("X-Setu-Sync", &cfg.key)
                .set("User-Agent", "HoReCa-One-Desktop/1.0")
                .timeout(std::time::Duration::from_secs(20))
                .send_json(json!({ "id": item["id"], "status": status, "body": body, "ctype": ctype }));
        });
    }
    Ok(())
}

/// Background thread: every 8 seconds while the cloud is connected.
pub fn start(db_path: std::path::PathBuf) {
    std::thread::spawn(move || {
        let mut conn = match db::open(&db_path) {
            Ok(c) => c,
            Err(err) => return eprintln!("cloud QR: {err}"),
        };
        let mut last = std::time::Instant::now() - std::time::Duration::from_secs(3600);
        let mut last_err = String::new();
        let mut last_owner = std::time::Instant::now() - std::time::Duration::from_secs(3600);
        let mut owner_err = String::new();
        let mut owner_wait = 0u32;
        loop {
            // the owner's snapshot about every 24 s (every third round)
            owner_wait = owner_wait.saturating_sub(1);
            if owner_wait == 0 {
                owner_wait = 3;
                match owner_tick(&mut conn, &mut last_owner) {
                    Ok(()) => owner_err.clear(),
                    Err(m) => {
                        if m != owner_err && m != "No internet" {
                            db::log_error(&conn, "owner view (cloud)", &m, "");
                        }
                        owner_err = m;
                    }
                }
            }
            match tick(&mut conn, &mut last) {
                Ok(_) => last_err.clear(),
                Err(m) => {
                    if m != last_err && m != "No internet" {
                        db::log_error(&conn, "cloud QR", &m, "");
                    }
                    last_err = m;
                }
            }
            let busy = enabled(&conn) || !crate::mobile::remote_keys(&conn).is_empty() || !crate::mobile::cloud_sessions(&conn).is_empty();
            std::thread::sleep(std::time::Duration::from_secs(if busy { 8 } else { 30 }));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Against a local cloud: link, publish, guest order + call through the cloud, pull, status back.
    #[test]
    #[ignore]
    fn live_relay_round_trip() {
        let (url, hotel, pw, npw) = (std::env::var("CLOUD_TEST_URL").unwrap(), std::env::var("CLOUD_TEST_HOTEL").unwrap(), std::env::var("CLOUD_TEST_PW").unwrap(), std::env::var("CLOUD_TEST_NEWPW").unwrap_or_default());
        let mut c = Connection::open_in_memory().unwrap();
        db::migrate_for_tests(&c);
        horeca::seed(&mut c, false).unwrap();
        let e = cloud::link(&c, &url, &hotel, &pw, "").err();
        println!("first link: {e:?}");
        cloud::link(&c, &url, &hotel, &pw, &npw).or_else(|_| cloud::link(&c, &url, &hotel, &npw, "")).unwrap();
        let mut last = std::time::Instant::now() - std::time::Duration::from_secs(3600);
        assert_eq!(tick(&mut c, &mut last).unwrap(), 0);
        let token: String = c.query_row("SELECT qr_token FROM hrc_tables ORDER BY sort LIMIT 1", [], |r| r.get(0)).unwrap();
        let item: i64 = c.query_row("SELECT id FROM items WHERE kind='menu' LIMIT 1", [], |r| r.get(0)).unwrap();
        println!("guest url: {}", guest_url(&c, &token).unwrap());
        let g = |path: &str, body: Value| ureq::post(&format!("{url}{path}")).set("X-Setu-Hotel", &hotel).send_json(body).map(|r| r.into_string().unwrap()).unwrap_or_else(|e| format!("{e}"));
        println!("order: {}", g("/api/relay/g/order", json!({ "t": token, "cid": "testorder1", "lines": [{ "item_id": item, "qty": 2 }] })));
        println!("call: {}", g("/api/relay/g/call", json!({ "t": token, "kind": "water" })));
        assert_eq!(tick(&mut c, &mut last).unwrap(), 2);
        assert_eq!(horeca::list_qr_requests(&c).unwrap().len(), 1);
        assert_eq!(guestx::list_calls(&c).unwrap().len(), 1);
        let st = ureq::get(&format!("{url}/api/relay/g/status?t={token}")).set("X-Setu-Hotel", &hotel).call().unwrap().into_string().unwrap();
        println!("status: {st}");
        assert!(st.contains("waiting"));
    }

    /// Against a local cloud: online booking page — publish rooms, a guest books, the PC books the room, the guest sees it.
    #[test]
    #[ignore]
    fn live_web_booking() {
        let (url, hotel, pw, npw) = (std::env::var("CLOUD_TEST_URL").unwrap(), std::env::var("CLOUD_TEST_HOTEL").unwrap(), std::env::var("CLOUD_TEST_PW").unwrap(), std::env::var("CLOUD_TEST_NEWPW").unwrap_or_default());
        let mut c = Connection::open_in_memory().unwrap();
        db::migrate_for_tests(&c);
        horeca::seed(&mut c, true).unwrap();
        cloud::link(&c, &url, &hotel, &pw, &npw).or_else(|_| cloud::link(&c, &url, &hotel, &npw, "")).unwrap();
        put(&c, "web_booking_on", "1").unwrap();
        put(&c, "shop_name", "Hotel Shubh").unwrap();
        let cfg = cloud::config(&c);
        web_booking(&mut c, &cfg).unwrap();
        let info = ureq::get(&format!("{url}/api/relay/b/info")).set("X-Setu-Hotel", &hotel).call().unwrap().into_string().unwrap();
        assert!(info.contains("Deluxe") && info.contains("Hotel Shubh"), "{info}");
        let page = ureq::get(&format!("{url}/book/{hotel}")).call().unwrap().into_string().unwrap();
        assert!(page.contains("Send booking request"));
        let start = (chrono::Local::now().date_naive() + chrono::Duration::days(3)).to_string();
        let ask = |cid: &str, rooms: i64| {
            ureq::post(&format!("{url}/api/relay/b/request"))
                .set("X-Setu-Hotel", &hotel)
                .send_json(json!({ "cid": cid, "type": "Deluxe", "start": start, "nights": 2, "rooms": rooms, "guests": 2, "guest": "Neha Gupta", "phone": "9876500099" }))
                .map(|r| r.into_json::<Value>().unwrap())
                .unwrap()
        };
        let r1 = ask("webtest1", 2);
        let r2 = ask("webtest2", 3);
        web_booking(&mut c, &cfg).unwrap();
        let n: i64 = c.query_row("SELECT COUNT(*) FROM reservations WHERE source='Website' AND status='booked'", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 2, "two Deluxe rooms booked, the second request (3 more) does not fit");
        let st = |id: &Value| ureq::get(&format!("{url}/api/relay/b/status?id={}", id.as_str().unwrap())).set("X-Setu-Hotel", &hotel).call().unwrap().into_string().unwrap();
        let s1 = st(&r1["id"]);
        let s2 = st(&r2["id"]);
        println!("{s1}\n{s2}");
        assert!(s1.contains("confirmed") && s2.contains("declined"));
        // closing the page takes it down once
        put(&c, "web_booking_on", "0").unwrap();
        put(&c, "web_book_hash", "off").unwrap();
        web_booking(&mut c, &cfg).unwrap();
        let info = ureq::get(&format!("{url}/api/relay/b/info")).set("X-Setu-Hotel", &hotel).call().unwrap().into_string().unwrap();
        assert!(info.contains("\"on\":false"));
    }

    /// Against a local cloud (signing with a test key): the plan key made in Super Admin reaches the PC by itself and
    /// sets the features and the business type; the owner can no longer change the type.
    #[test]
    #[ignore]
    fn live_plan_key() {
        let (url, hotel, pw, npw) = (std::env::var("CLOUD_TEST_URL").unwrap(), std::env::var("CLOUD_TEST_HOTEL").unwrap(), std::env::var("CLOUD_TEST_PW").unwrap(), std::env::var("CLOUD_TEST_NEWPW").unwrap_or_default());
        let mut c = Connection::open_in_memory().unwrap();
        db::migrate_for_tests(&c);
        c.execute("DELETE FROM settings WHERE key IN ('feature_key', 'feature_mask')", []).unwrap();
        crate::ops::set_edition(&mut c, "restaurant").unwrap();
        crate::auth::create_user(&c, "9876543210", "Ravi", "owner", "1234").unwrap();
        assert!(!crate::licence::on(&c, "whatsapp"));
        cloud::link(&c, &url, &hotel, &pw, &npw).or_else(|_| cloud::link(&c, &url, &hotel, &npw, "")).unwrap();
        let cfg = cloud::config(&c);
        plan_key(&mut c, &cfg).unwrap();
        let i = crate::licence::info(&c).unwrap();
        assert_eq!(setting(&c, "edition"), "hotel");
        assert!(i.edition_locked && i.edition == "hotel");
        for f in ["whatsapp", "inventory", "phone", "agents", "bookings"] {
            assert!(crate::licence::on(&c, f), "{f}");
        }
        for f in ["staff", "accounts", "banquet", "tally"] {
            assert!(!crate::licence::on(&c, f), "{f}");
        }
        assert!(crate::ops::set_edition(&mut c, "retail").is_err());
        // checked again only after 10 minutes; the same key is not applied twice
        plan_key(&mut c, &cfg).unwrap();
    }

    /// Against a local cloud: staff numbers are published and the phone app finds the hotel from a number alone.
    #[test]
    #[ignore]
    fn live_phone_find() {
        let (url, hotel, pw, npw) = (std::env::var("CLOUD_TEST_URL").unwrap(), std::env::var("CLOUD_TEST_HOTEL").unwrap(), std::env::var("CLOUD_TEST_PW").unwrap(), std::env::var("CLOUD_TEST_NEWPW").unwrap_or_default());
        let mut c = Connection::open_in_memory().unwrap();
        db::migrate_for_tests(&c);
        horeca::seed(&mut c, true).unwrap();
        cloud::link(&c, &url, &hotel, &pw, &npw).or_else(|_| cloud::link(&c, &url, &hotel, &npw, "")).unwrap();
        crate::auth::create_user(&c, "9000022222", "Ramesh", "cashier", "4321").unwrap();
        assert!(staff_phones(&c).contains(&"9000022222".to_string()));
        let mut last = std::time::Instant::now() - std::time::Duration::from_secs(3600);
        owner_tick(&mut c, &mut last).unwrap();
        let find = |p: &str| ureq::post(&format!("{url}/api/app/find")).send_string(&json!({ "phone": p }).to_string()).unwrap().into_string().unwrap();
        let r = find("9000022222");
        assert!(r.contains(&hotel), "{r}");
        assert!(!find("9000033333").contains(&hotel));
        // the number is removed when the user is switched off
        c.execute("UPDATE users SET active=0 WHERE phone='9000022222'", []).unwrap();
        owner_tick(&mut c, &mut last).unwrap();
        assert!(!find("9000022222").contains(&hotel));
    }

    /// Against a local cloud: the owner's "from anywhere" link opens the snapshot and closes on sign-out.
    #[test]
    #[ignore]
    fn live_owner_view() {
        let (url, hotel, pw, npw) = (std::env::var("CLOUD_TEST_URL").unwrap(), std::env::var("CLOUD_TEST_HOTEL").unwrap(), std::env::var("CLOUD_TEST_PW").unwrap(), std::env::var("CLOUD_TEST_NEWPW").unwrap_or_default());
        let mut c = Connection::open_in_memory().unwrap();
        db::migrate_for_tests(&c);
        horeca::seed(&mut c, false).unwrap();
        cloud::link(&c, &url, &hotel, &pw, &npw).or_else(|_| cloud::link(&c, &url, &hotel, &npw, "")).unwrap();
        crate::auth::create_user(&c, "9876543210", "Surya", "owner", "1234").unwrap();
        let key = "ab".repeat(32);
        let rh = hex::encode(Sha256::digest(format!("remote|{key}").as_bytes()));
        c.execute("INSERT INTO mobile_sessions(token_hash,user_id,device,created_at,last_seen,remote_hash) VALUES ('t',1,'x','2026-01-01','2026-01-01',?1)", params![rh]).unwrap();
        let mut last = std::time::Instant::now() - std::time::Duration::from_secs(3600);
        owner_tick(&mut c, &mut last).unwrap();
        let get = |k: &str| ureq::get(&format!("{url}/api/relay/r/snap")).set("X-Setu-Hotel", &hotel).set("X-Remote-Key", k).call();
        let v: Value = get(&key).unwrap().into_json().unwrap();
        println!("snap shop={} bills={}", v["snap"]["shop"], v["snap"]["day_book"]["bills"]);
        assert!(v["snap"]["day_book"].is_object());
        assert!(matches!(get(&"cd".repeat(32)), Err(ureq::Error::Status(401, _))), "wrong key refused");
        // signing the phone out closes the link at the next update
        c.execute("DELETE FROM mobile_sessions", []).unwrap();
        owner_tick(&mut c, &mut last).unwrap();
        assert!(matches!(get(&key), Err(ureq::Error::Status(401, _))), "closed after sign-out");
    }
}

#[cfg(test)]
mod table_live {
    use super::*;

    /// Against a running cloud: CLOUD_TEST_URL, CLOUD_TEST_HOTEL, CLOUD_TEST_PW.
    #[test]
    #[ignore]
    fn live_online_table_booking() {
        let (url, hotel, pw) = (std::env::var("CLOUD_TEST_URL").unwrap(), std::env::var("CLOUD_TEST_HOTEL").unwrap(), std::env::var("CLOUD_TEST_PW").unwrap());
        let mut c = Connection::open_in_memory().unwrap();
        db::migrate_for_tests(&c);
        cloud::link(&c, &url, &hotel, &pw, "NewPass-77xy").or_else(|_| cloud::link(&c, &url, &hotel, "NewPass-77xy", "")).unwrap();
        let now = db::now_iso();
        for (n, seats) in [("T1", 2), ("T2", 4)] {
            c.execute("INSERT INTO hrc_tables(uid,name,seats,qr_token,updated_at) VALUES (?1,?1,?2,?1,?3)", params![n, seats, now]).unwrap();
        }
        put(&c, "web_table_on", "1").unwrap();
        put(&c, "shop_name", "Live Cafe").unwrap();
        let cfg = cloud::config(&c);
        web_table(&mut c, &cfg).unwrap();
        let get = |p: &str| -> Value { ureq::get(&format!("{url}{p}")).set("X-Setu-Hotel", &hotel).call().unwrap().into_json().unwrap() };
        let post = |body: Value| -> (u16, Value) {
            match ureq::post(&format!("{url}/api/relay/t/request")).set("X-Setu-Hotel", &hotel).send_json(body) {
                Ok(x) => (x.status(), x.into_json().unwrap()),
                Err(ureq::Error::Status(s, x)) => (s, x.into_json().unwrap_or(json!({}))),
                Err(e) => panic!("{e}"),
            }
        };
        let info = get("/api/relay/t/info");
        assert_eq!((info["on"].as_bool(), info["shop"].as_str()), (Some(true), Some("Live Cafe")));
        let day = (chrono::Local::now().date_naive() + chrono::Duration::days(2)).to_string();
        // 3 people at 20:00 → T2 (4 seats); a second 3 at 20:30 → full (T1 seats 2)
        let (s, r) = post(json!({ "cid": "abc123x1", "day": day, "time": "20:00", "party": 3, "guest": "Ravi", "phone": "9876543210" }));
        assert_eq!(s, 200, "{r}");
        web_table(&mut c, &cfg).unwrap();
        let st = get(&format!("/api/relay/t/status?id={}", r["id"].as_str().unwrap()));
        assert_eq!((st["status"].as_str(), st["table"].as_str()), (Some("confirmed"), Some("T2")), "{st}");
        // the page now shows 20:30 as only 2 seats free, so 3 people are refused there
        web_table(&mut c, &cfg).unwrap();
        let (s, r) = post(json!({ "cid": "abc123x2", "day": day, "time": "20:30", "party": 3, "guest": "Asha", "phone": "9876543211" }));
        assert_eq!(s, 409, "{r}");
        // a room-booking PC never sees table requests
        let (s, _) = post(json!({ "cid": "abc123x3", "day": day, "time": "13:00", "party": 2, "guest": "Mina", "phone": "9876543212" }));
        assert_eq!(s, 200);
        assert!(call(&cfg, "/api/relay/book/pending", &json!({})).unwrap()["items"].as_array().unwrap().is_empty());
        web_table(&mut c, &cfg).unwrap();
        let n: i64 = c.query_row("SELECT COUNT(*) FROM reservations WHERE source='Website' AND kind='table'", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 2);
    }
}
