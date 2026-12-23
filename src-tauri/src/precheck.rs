//! Online check-in: the front desk sends the guest a link with the booking (WhatsApp). The guest fills the
//! register details and adds a photo of the ID on their phone before arriving; the cloud keeps them only until
//! this PC collects them, then forgets them. At arrival the check-in form is already filled.
//!
//! The link carries a random token; the cloud stores only its SHA-256, so the cloud cannot make links itself.

use crate::cloud;
use crate::db::{self, e, Res};
use crate::register::{self, Foreign, GuestReg};
use base64::Engine;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

/// What the guest sent (shown on the check-in form; nothing is saved on a stay until the desk checks them in).
#[derive(Deserialize, Serialize, Default, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct PreCheck {
    pub guest: String,
    pub phone: String,
    pub address: String,
    pub id_type: String,
    pub id_proof: String,
    pub guests: i64,
    pub eta: String,
    pub reg: GuestReg,
}

#[derive(Serialize, Debug)]
pub struct PreCheckView {
    pub data: Option<PreCheck>,
    pub at: String,
    pub has_photo: bool,
    pub link_sent: bool,
}

#[derive(Serialize, Debug)]
pub struct LinkSent {
    pub url: String,
    pub message: String,
    /// true when the message was put in the WhatsApp queue
    pub queued: bool,
}

fn hash(token: &str) -> String {
    hex::encode(Sha256::digest(format!("checkin|{token}").as_bytes()))
}

fn new_token() -> String {
    use rand_core::{OsRng, RngCore};
    const A: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789";
    (0..24).map(|_| A[(OsRng.next_u32() as usize) % A.len()] as char).collect()
}

fn post(conn: &Connection, path: &str, body: &Value) -> Res<Value> {
    let cfg = cloud::config(conn);
    if !cfg.on || cfg.hotel.is_empty() || cfg.key.is_empty() {
        return Err("Online check-in needs the cloud. Connect it first in Settings → Cloud.".into());
    }
    let r = ureq::post(&format!("{}{path}", cfg.url))
        .set("X-Setu-Hotel", &cfg.hotel)
        .set("X-Setu-Sync", &cfg.key)
        .set("User-Agent", "HoReCa-One-Desktop/1.0")
        .timeout(std::time::Duration::from_secs(20))
        .send_json(body.clone());
    match r {
        Ok(x) => x.into_json::<Value>().map_err(e),
        Err(ureq::Error::Status(_, x)) => Err(x.into_json::<Value>().ok().and_then(|v| v["error"].as_str().map(String::from)).unwrap_or("The cloud refused it".into())),
        Err(_) => Err("No internet".into()),
    }
}

fn setting(conn: &Connection, k: &str) -> String {
    conn.query_row("SELECT value FROM settings WHERE key=?1", params![k], |r| r.get(0)).unwrap_or_default()
}

/// Opens (or opens again) the online check-in link of a room booking and, with `whatsapp`, queues it to the guest.
pub fn send_link(conn: &Connection, resv_id: i64, whatsapp: bool) -> Res<LinkSent> {
    let (kind, guest, phone, start, nights, status, token, room_type): (String, String, String, String, i64, String, String, Option<String>) = conn
        .query_row(
            "SELECT r.kind, r.guest, r.phone, r.start_at, r.nights, r.status, r.ci_token, m.type FROM reservations r LEFT JOIN hrc_rooms m ON m.id = r.room_id WHERE r.id=?1",
            params![resv_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?)),
        )
        .map_err(|_| "Booking not found".to_string())?;
    if kind != "room" {
        return Err("Online check-in is for room bookings".into());
    }
    if status != "booked" {
        return Err("This booking is no longer open".into());
    }
    let day = start.get(..10).unwrap_or("").to_string();
    let today = chrono::Local::now().date_naive();
    if chrono::NaiveDate::parse_from_str(&day, "%Y-%m-%d").map(|d| d < today - chrono::Duration::days(1)).unwrap_or(true) {
        return Err("This booking date has passed".into());
    }
    let token = if token.len() >= 20 { token } else { new_token() };
    let shop = setting(conn, "shop_name");
    let checkin = setting(conn, "checkin_time");
    post(
        conn,
        "/api/relay/ci/open",
        &json!({ "h": hash(&token), "info": { "shop": shop, "guest": guest, "start": day, "nights": nights, "type": room_type.unwrap_or_default(), "checkin": if checkin.len() == 5 { checkin } else { "12:00".into() } } }),
    )?;
    conn.execute("UPDATE reservations SET ci_token=?1, updated_at=?2 WHERE id=?3", params![token, db::now_iso(), resv_id]).map_err(e)?;
    let cfg = cloud::config(conn);
    let url = format!("{}/ci/{}/{}", cfg.url, cfg.hotel, token);
    let when = chrono::NaiveDate::parse_from_str(&day, "%Y-%m-%d").map(|d| d.format("%-d %b").to_string()).unwrap_or(day);
    let message = format!(
        "Dear {guest}, thank you for booking with {shop} for {when}. Save time at the front desk: please fill your check-in details and add a photo of your ID here:\n{url}",
        shop = if shop.is_empty() { "us".to_string() } else { shop }
    );
    let mut queued = false;
    if whatsapp && db::phone10(&phone).len() == 10 && crate::licence::on(conn, "whatsapp") {
        db::wa_queue(conn, &db::phone10(&phone), &message, "checkin_link")?;
        queued = true;
    }
    db::audit(conn, "checkin_link_sent", &format!("booking {resv_id}"))?;
    Ok(LinkSent { url, message, queued })
}

pub fn view(conn: &Connection, resv_id: i64) -> Res<PreCheckView> {
    let (data, at, token): (String, String, String) = conn
        .query_row("SELECT ci_data, ci_at, ci_token FROM reservations WHERE id=?1", params![resv_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .map_err(|_| "Booking not found".to_string())?;
    let has_photo = conn.query_row("SELECT 1 FROM precheck_ids WHERE resv_id=?1", params![resv_id], |_| Ok(())).optional().map_err(e)?.is_some();
    Ok(PreCheckView { data: serde_json::from_str(&data).ok(), at, has_photo, link_sent: !token.is_empty() })
}

/// Cleans what came from the internet: limited lengths, the register rules, digits-only mobile.
pub fn clean(v: &Value) -> PreCheck {
    let p: PreCheck = serde_json::from_value(v.clone()).unwrap_or_default();
    let cut = |s: &str, n: usize| -> String { s.trim().chars().filter(|c| !c.is_control()).take(n).collect() };
    let reg = register::clean(&GuestReg { foreign: Foreign { ..p.reg.foreign.clone() }, ..p.reg.clone() });
    PreCheck {
        guest: cut(&p.guest, 80),
        phone: db::phone10(&p.phone),
        address: cut(&p.address, 200),
        id_type: cut(&p.id_type, 30),
        id_proof: cut(&p.id_proof, 40),
        guests: p.guests.clamp(0, 20),
        eta: cut(&p.eta, 20),
        reg,
    }
}

/// Collects the details guests sent (only while some link is waiting), then tells the cloud to forget them.
pub fn pull(conn: &Connection) -> Res<usize> {
    // only links still waiting for the guest; at most every 2 minutes (a link can wait weeks before arrival)
    let waiting: i64 = conn
        .query_row("SELECT COUNT(*) FROM reservations WHERE ci_token != '' AND ci_data = '' AND status = 'booked'", [], |r| r.get(0))
        .map_err(e)?;
    if waiting == 0 {
        return Ok(0);
    }
    {
        static LAST: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
        let mut last = LAST.lock().map_err(|_| "busy".to_string())?;
        if cfg!(not(test)) && last.is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(120)) {
            return Ok(0);
        }
        *last = Some(std::time::Instant::now());
    }
    let got = post(conn, "/api/relay/ci/pending", &json!({}))?;
    let items = got["items"].as_array().cloned().unwrap_or_default();
    if items.is_empty() {
        return Ok(0);
    }
    let mut tokens: Vec<(i64, String)> = vec![];
    {
        let mut st = conn.prepare("SELECT id, ci_token FROM reservations WHERE ci_token != ''").map_err(e)?;
        let rows = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))).map_err(e)?;
        for r in rows.flatten() {
            tokens.push((r.0, hash(&r.1)));
        }
    }
    let mut done = vec![];
    let mut n = 0;
    for it in items {
        let h = it["h"].as_str().unwrap_or("").to_string();
        done.push(json!(h));
        let Some((rid, _)) = tokens.iter().find(|t| t.1 == h) else { continue };
        let data = clean(&it["data"]);
        conn.execute("UPDATE reservations SET ci_data=?1, ci_at=?2, updated_at=?2 WHERE id=?3", params![serde_json::to_string(&data).map_err(e)?, db::now_iso(), rid]).map_err(e)?;
        let photo = it["photo"].as_str().unwrap_or("");
        if !photo.is_empty() {
            match base64::engine::general_purpose::STANDARD.decode(photo) {
                Ok(bytes) if bytes.len() > 100 && bytes.len() <= 3 * 1024 * 1024 && bytes.starts_with(&[0xFF, 0xD8]) => {
                    conn.execute(
                        "INSERT OR REPLACE INTO precheck_ids(resv_id, file, data, at) VALUES (?1,?2,?3,?4)",
                        params![rid, format!("resv-{rid}.jpg"), bytes, db::now_iso()],
                    )
                    .map_err(e)?;
                }
                _ => db::log_error(conn, "online check-in", "The ID photo was not a JPEG photo and was not kept", &format!("booking {rid}")),
            }
        }
        db::audit(conn, "online_checkin_received", &format!("booking {rid} · {}", data.guest))?;
        n += 1;
    }
    post(conn, "/api/relay/ci/done", &json!({ "hs": done }))?;
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guest_details_are_cleaned_and_foreign_rules_apply() {
        let p = clean(&json!({
            "guest": "  Anna Weber\u{7}  ", "phone": "+91 98765-43210", "address": "Berlin", "id_type": "Passport", "id_proof": "C01X00T47", "guests": 99,
            "reg": { "gender": "female", "age": 300, "nationality": "German", "coming_from": "Delhi", "foreign": { "passport_no": "c01x00t47", "visa_no": "vx1", "arrived_india": "2026-12-20", "dob": "x" } },
            "unknown": "ignored"
        }));
        assert_eq!(p.guest, "Anna Weber");
        assert_eq!(p.phone, "9876543210");
        assert_eq!(p.guests, 20);
        assert_eq!((p.reg.gender.as_str(), p.reg.age), ("Female", 120));
        assert_eq!((p.reg.foreign.passport_no.as_str(), p.reg.foreign.visa_no.as_str(), p.reg.foreign.dob.as_str()), ("C01X00T47", "VX1", ""));
        // an Indian guest keeps no passport details
        let i = clean(&json!({ "guest": "Ravi", "reg": { "nationality": "indian", "foreign": { "passport_no": "Z1" } } }));
        assert_eq!(i.reg.foreign, Foreign::default());
        // garbage is an empty form, never a crash
        assert_eq!(clean(&json!("x")), PreCheck { reg: register::clean(&GuestReg::default()), ..Default::default() });
    }

    #[test]
    fn link_needs_an_open_room_booking_and_the_cloud() {
        let mut c = Connection::open_in_memory().unwrap();
        db::migrate_for_tests(&c);
        crate::horeca::seed(&mut c, true).unwrap();
        let room: i64 = c.query_row("SELECT id FROM hrc_rooms ORDER BY no LIMIT 1", [], |r| r.get(0)).unwrap();
        let day = chrono::Local::now().date_naive() + chrono::Duration::days(2);
        let rid = crate::biz::save_reservation(&c, crate::biz::ResvInput { id: None, kind: "room".into(), guest: "Ravi".into(), phone: "9876543210".into(), party: 2, table_id: None, room_id: Some(room), start_at: format!("{day}T12:00"), nights: 1, advance: 0, note: String::new(), group: String::new(), source: "Phone".into(), rate: 0, agent_id: None }).unwrap();
        assert!(send_link(&c, rid, true).unwrap_err().contains("cloud"));
        assert!(send_link(&c, 999, true).unwrap_err().contains("not found"));
        let v = view(&c, rid).unwrap();
        assert!(v.data.is_none() && !v.has_photo && !v.link_sent);
        // the photo the guest sent moves to the stay at check-in
        c.execute("INSERT INTO precheck_ids(resv_id, file, data, at) VALUES (?1, 'resv-1.jpg', x'FFD8FF00', 'now')", params![rid]).unwrap();
        c.execute("UPDATE reservations SET start_at=?1 WHERE id=?2", params![format!("{}T12:00", chrono::Local::now().date_naive()), rid]).unwrap();
        let stay = crate::horeca::check_in(&mut c, crate::horeca::CheckIn { room_id: room, guest: "Ravi".into(), phone: "9876543210".into(), id_proof: String::new(), guests: 2, nights: 1, advance: 0, id_type: "Aadhaar".into(), address: String::new(), resv_id: Some(rid), rate: 0, reg: None }).unwrap();
        let (file, n): (String, i64) = c.query_row("SELECT file, (SELECT COUNT(*) FROM precheck_ids) FROM guest_ids WHERE stay_id=?1", params![stay], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((file, n), (format!("id-{stay}.jpg"), 0));
    }

    /// Against a running cloud: CLOUD_TEST_URL, CLOUD_TEST_HOTEL, CLOUD_TEST_PW.
    #[test]
    #[ignore]
    fn live_online_checkin() {
        let (url, hotel, pw) = (std::env::var("CLOUD_TEST_URL").unwrap(), std::env::var("CLOUD_TEST_HOTEL").unwrap(), std::env::var("CLOUD_TEST_PW").unwrap());
        let mut c = Connection::open_in_memory().unwrap();
        db::migrate_for_tests(&c);
        crate::horeca::seed(&mut c, true).unwrap();
        cloud::link(&c, &url, &hotel, &pw, "NewPass-77xy").or_else(|_| cloud::link(&c, &url, &hotel, "NewPass-77xy", "")).unwrap();
        c.execute("INSERT INTO settings(key,value) VALUES ('shop_name','Live Inn') ON CONFLICT(key) DO UPDATE SET value=excluded.value", []).unwrap();
        let room: i64 = c.query_row("SELECT id FROM hrc_rooms ORDER BY no LIMIT 1", [], |r| r.get(0)).unwrap();
        let today = chrono::Local::now().date_naive();
        let rid = crate::biz::save_reservation(&c, crate::biz::ResvInput { id: None, kind: "room".into(), guest: "Anna".into(), phone: "9876543210".into(), party: 2, table_id: None, room_id: Some(room), start_at: format!("{today}T12:00"), nights: 2, advance: 0, note: String::new(), group: String::new(), source: "Phone".into(), rate: 0, agent_id: None }).unwrap();
        let sent = send_link(&c, rid, false).unwrap();
        assert!(!sent.queued && sent.message.contains(&sent.url));
        let token = sent.url.rsplit('/').next().unwrap().to_string();
        let get = |path: &str| -> (u16, Value) {
            match ureq::get(&format!("{url}{path}")).set("X-Setu-Hotel", &hotel).call() {
                Ok(x) => (x.status(), x.into_json().unwrap()),
                Err(ureq::Error::Status(s, x)) => (s, x.into_json().unwrap_or(json!({}))),
                Err(e) => panic!("{e}"),
            }
        };
        let submit = |body: Value| -> (u16, Value) {
            match ureq::post(&format!("{url}/api/relay/i/submit")).set("X-Setu-Hotel", &hotel).send_json(body) {
                Ok(x) => (x.status(), x.into_json().unwrap()),
                Err(ureq::Error::Status(s, x)) => (s, x.into_json().unwrap_or(json!({}))),
                Err(e) => panic!("{e}"),
            }
        };
        // the page opens with the booking; a wrong token is refused
        let (st, info) = get(&format!("/api/relay/i/info?t={token}"));
        assert_eq!((st, info["guest"].as_str(), info["shop"].as_str(), info["status"].as_str()), (200, Some("Anna"), Some("Live Inn"), Some("open")));
        assert_eq!(get("/api/relay/i/info?t=AAAAAAAAAAAAAAAAAAAAAAAA").0, 404);
        // the page always sends a real JPEG; anything else is refused
        assert_eq!(submit(json!({ "t": token, "data": { "guest": "Anna Weber", "phone": "9876543210" }, "photo": "iVBORw0KGgo=" })).0, 400);
        let jpeg = base64::engine::general_purpose::STANDARD.encode([0xFFu8, 0xD8, 0xFF, 0xE0].iter().chain([0u8; 200].iter()).copied().collect::<Vec<u8>>());
        let form = json!({ "guest": "Anna Weber", "phone": "9876543210", "address": "Berlin", "id_type": "Passport", "id_proof": "C01X00T47", "guests": 2, "eta": "15:30",
            "reg": { "gender": "Female", "age": 31, "nationality": "German", "coming_from": "Agra", "going_to": "Varanasi", "purpose": "Tourism", "foreign": { "passport_no": "C01X00T47", "visa_no": "V123", "arrived_india": today.to_string() } } });
        assert_eq!(submit(json!({ "t": token, "data": form, "photo": jpeg })).0, 200);
        assert_eq!(pull(&c).unwrap(), 1);
        let v = view(&c, rid).unwrap();
        let d = v.data.unwrap();
        assert!(v.has_photo && v.link_sent);
        assert_eq!((d.guest.as_str(), d.reg.nationality.as_str(), d.reg.foreign.visa_no.as_str(), d.eta.as_str()), ("Anna Weber", "German", "V123", "15:30"));
        // the cloud forgot it: the page shows "received" and a second send is refused
        assert_eq!(get(&format!("/api/relay/i/info?t={token}")).1["status"], "done");
        assert_eq!(submit(json!({ "t": token, "data": form })).0, 409);
        assert_eq!(pull(&c).unwrap(), 0);
        // check-in with those details: the register has them, the photo is with the stay
        let stay = crate::horeca::check_in(&mut c, crate::horeca::CheckIn { room_id: room, guest: d.guest.clone(), phone: d.phone.clone(), id_proof: d.id_proof.clone(), guests: 2, nights: 2, advance: 0, id_type: d.id_type.clone(), address: d.address.clone(), resv_id: Some(rid), rate: 0, reg: Some(d.reg.clone()) }).unwrap();
        let row = crate::register::register(&c, &today.to_string(), &today.to_string()).unwrap().into_iter().find(|r| r.stay_id == stay).unwrap();
        assert!(row.has_photo && row.missing.is_empty(), "{:?}", row.missing);
    }
}
