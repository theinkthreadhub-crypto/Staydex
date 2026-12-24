//! Cloud sync to the HoReCa One cloud (Cloudflare Worker `setu-cloud`, one Durable Object per hotel).
//!
//! Every few minutes the scheduler sends new, edited and cancelled bills as one envelope to
//! `POST /api/sync/ops` (envelope v1, same format as the HoReCa One counter PC), with the hotel code and the
//! hotel's sync key. A bill is marked synced only after the cloud answers "committed". No internet = the bills
//! wait and go on the next try; billing never waits for the cloud.

use crate::db::{self, e, now_iso, Res};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

pub const DEFAULT_URL: &str = "https://setu-cloud.theinkthreadhub.workers.dev";
const BATCH: i64 = 200;

fn setting(conn: &Connection, k: &str) -> String {
    conn.query_row("SELECT value FROM settings WHERE key=?1", params![k], |r| r.get(0)).optional().ok().flatten().unwrap_or_default()
}

fn put(conn: &Connection, k: &str, v: &str) -> Res<()> {
    conn.execute("INSERT INTO settings(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![k, v]).map_err(e)?;
    Ok(())
}

pub struct Config {
    pub url: String,
    pub hotel: String,
    pub key: String,
    pub on: bool,
    pub every_min: i64,
}

pub fn config(conn: &Connection) -> Config {
    let url = setting(conn, "cloud_url");
    Config {
        url: if url.trim().is_empty() { DEFAULT_URL.into() } else { url.trim().trim_end_matches('/').into() },
        hotel: setting(conn, "cloud_hotel").trim().to_uppercase(),
        key: setting(conn, "cloud_key").trim().to_string(),
        on: setting(conn, "cloud_on") == "1",
        every_min: setting(conn, "cloud_every").parse().unwrap_or(2).clamp(1, 60),
    }
}

#[derive(Serialize)]
pub struct Status {
    pub configured: bool,
    pub on: bool,
    pub url: String,
    pub hotel: String,
    pub every_min: i64,
    pub pending: i64,
    pub last_ok: String,
    pub last_try: String,
    pub last_error: String,
    pub sent_total: i64,
}

pub fn status(conn: &Connection) -> Res<Status> {
    let c = config(conn);
    let pending: i64 = conn.query_row("SELECT COUNT(*) FROM bills WHERE synced=0 AND source != 'import'", [], |r| r.get(0)).map_err(e)?;
    Ok(Status {
        configured: !c.hotel.is_empty() && !c.key.is_empty(),
        on: c.on,
        url: c.url,
        hotel: c.hotel,
        every_min: c.every_min,
        pending,
        last_ok: setting(conn, "cloud_last_ok"),
        last_try: setting(conn, "cloud_last_try"),
        last_error: setting(conn, "cloud_last_error"),
        sent_total: setting(conn, "cloud_sent_total").parse().unwrap_or(0),
    })
}

/// Saves the cloud account (owner only, checked by the caller). The key is kept only on this PC.
pub fn save_config(conn: &Connection, url: &str, hotel: &str, key: &str, on: bool, every_min: i64) -> Res<()> {
    let hotel = hotel.trim().to_uppercase();
    if on && (hotel.is_empty() || (key.trim().is_empty() && setting(conn, "cloud_key").is_empty())) {
        return Err("Enter the hotel code and the sync key".into());
    }
    let url = url.trim().trim_end_matches('/');
    if !url.is_empty() && !url.starts_with("https://") && !url.starts_with("http://127.0.0.1") && !url.starts_with("http://localhost") {
        return Err("The cloud address must start with https://".into());
    }
    put(conn, "cloud_url", url)?;
    put(conn, "cloud_hotel", &hotel)?;
    if !key.trim().is_empty() {
        put(conn, "cloud_key", key.trim())?;
    }
    put(conn, "cloud_on", if on { "1" } else { "0" })?;
    put(conn, "cloud_every", &every_min.clamp(1, 60).to_string())?;
    db::audit(conn, "cloud_settings", &format!("{hotel} on={on}"))
}

/// Same canonical JSON as the cloud (keys sorted, no spaces) so the checksum matches.
pub fn canonical(v: &Value) -> String {
    match v {
        Value::Object(m) => {
            let mut keys: Vec<&String> = m.keys().collect();
            keys.sort();
            format!("{{{}}}", keys.iter().map(|k| format!("{}:{}", Value::String((*k).clone()), canonical(&m[*k]))).collect::<Vec<_>>().join(","))
        }
        Value::Array(a) => format!("[{}]", a.iter().map(canonical).collect::<Vec<_>>().join(",")),
        other => other.to_string(),
    }
}

/// Rupees as the cloud stores them (whole numbers stay integers so the checksum is the same everywhere).
fn rs(paise: i64) -> Value {
    if paise % 100 == 0 { json!(paise / 100) } else { json!((paise as f64) / 100.0) }
}

/// Bills not yet in the cloud, as cloud bill records. Returns (bill ids, records).
pub fn pending_bills(conn: &Connection) -> Res<(Vec<i64>, Vec<Value>)> {
    let mut st = conn
        .prepare(
            "SELECT id, uid, no, customer, phone, mode, subtotal, discount, gst, round_off, total, day, created_at, source, user, channel, token,
                    deleted_at IS NOT NULL, cancel_reason, split
             FROM bills WHERE synced=0 AND source != 'import' ORDER BY id LIMIT ?1",
        )
        .map_err(e)?;
    let rows: Vec<(i64, Value)> = st
        .query_map(params![BATCH], |r| {
            let (id, uid, no): (i64, String, String) = (r.get(0)?, r.get(1)?, r.get(2)?);
            let created: String = r.get(12)?;
            let channel: String = r.get(15)?;
            let source: String = r.get(13)?;
            let seq: i64 = no.rsplit(|c: char| !c.is_ascii_digit()).next().and_then(|d| d.parse().ok()).unwrap_or(id);
            let mut b = Map::new();
            b.insert("id".into(), json!(uid));
            b.insert("no".into(), json!(seq));
            b.insert("billNo".into(), json!(no));
            b.insert("cust".into(), json!(r.get::<_, String>(3)?));
            b.insert("phone".into(), json!(r.get::<_, String>(4)?));
            b.insert("mode".into(), json!(r.get::<_, String>(5)?));
            b.insert("sub".into(), rs(r.get(6)?));
            b.insert("disc".into(), rs(r.get(7)?));
            b.insert("taxable".into(), rs(r.get::<_, i64>(6)? - r.get::<_, i64>(7)?));
            b.insert("tax".into(), rs(r.get(8)?));
            b.insert("round".into(), rs(r.get(9)?));
            b.insert("total".into(), rs(r.get(10)?));
            b.insert("date".into(), json!(r.get::<_, String>(11)?));
            b.insert("time".into(), json!(created.get(11..16).unwrap_or("")));
            b.insert("channel".into(), json!(match channel.as_str() { "zomato" => "Zomato", "swiggy" => "Swiggy", _ => if source == "table" { "Dine-In" } else if source == "room" { "Room" } else { "Takeaway" } }));
            b.insert("token".into(), json!(r.get::<_, i64>(16)?));
            b.insert("by".into(), json!(r.get::<_, String>(14)?));
            b.insert("cancelled".into(), json!(r.get::<_, bool>(17)?));
            let reason: String = r.get(18)?;
            if !reason.is_empty() {
                b.insert("cancelReason".into(), json!(reason));
            }
            b.insert("idemKey".into(), json!(format!("setu_{uid}")));
            Ok((id, Value::Object(b)))
        })
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    let mut ids = vec![];
    let mut out = vec![];
    for (id, mut b) in rows {
        let mut li = conn.prepare("SELECT l.item_id, COALESCE(i.uid, ''), l.name, l.price, l.qty, l.amount, l.gst FROM bill_lines l LEFT JOIN items i ON i.id=l.item_id WHERE l.bill_id=?1 ORDER BY l.id").map_err(e)?;
        let items: Vec<Value> = li
            .query_map(params![id], |r| {
                let uid: String = r.get(1)?;
                Ok(json!({ "mid": if uid.is_empty() { r.get::<_, i64>(0)?.to_string() } else { uid }, "name": r.get::<_, String>(2)?, "price": rs(r.get(3)?), "qty": r.get::<_, i64>(4)?, "amount": rs(r.get(5)?), "gst": r.get::<_, i64>(6)? }))
            })
            .map_err(e)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(e)?;
        let mut pq = conn.prepare("SELECT mode, amount FROM bill_payments WHERE bill_id=?1 ORDER BY id").map_err(e)?;
        let mut pays: Vec<Value> = pq.query_map(params![id], |r| Ok(json!({ "mode": r.get::<_, String>(0)?, "amt": rs(r.get(1)?) }))).map_err(e)?.collect::<Result<Vec<_>, _>>().map_err(e)?;
        if pays.is_empty() {
            pays.push(json!({ "mode": b["mode"].clone(), "amt": b["total"].clone() }));
        }
        b["items"] = Value::Array(items);
        b["pays"] = Value::Array(pays);
        ids.push(id);
        out.push(b);
    }
    Ok((ids, out))
}

/// One envelope (v1) carrying these bills. `doc_version` goes up by one for every envelope this PC sends.
pub fn envelope(conn: &Connection, hotel: &str, bills: Vec<Value>) -> Res<Value> {
    let version: i64 = setting(conn, "cloud_doc_version").parse::<i64>().unwrap_or(0).max(chrono::Utc::now().timestamp_millis() / 1000) + 1;
    put(conn, "cloud_doc_version", &version.to_string())?;
    let n = bills.len();
    let payload = json!({ "records": { "bills": { "ups": bills, "rm": [] } }, "maps": {}, "values": {} });
    let checksum = hex::encode(Sha256::digest(canonical(&payload).as_bytes()));
    let device = setting(conn, "business_id");
    Ok(json!({
        "envelope_version": 1,
        "op_id": format!("setu-{}", uuid::Uuid::new_v4()),
        "hotel_id": hotel,
        "device_id": format!("setu-desktop-{device}"),
        "doc_version": version,
        "timestamp": chrono::Utc::now().timestamp_millis(),
        "event_type": "bills",
        "actor": { "role": "sync", "app": "HoReCa One desktop" },
        "payload": payload,
        "conflicts": [],
        "integrity": { "checksum": format!("sha256:{checksum}"), "record_count": n, "keys": ["bills"] }
    }))
}

/// The same call for other modules (full backup).
pub fn post_pub(cfg: &Config, path: &str, body: &Value) -> Result<(u16, Value), String> {
    post(cfg, path, body)
}

fn post(cfg: &Config, path: &str, body: &Value) -> Result<(u16, Value), String> {
    let r = ureq::post(&format!("{}{path}", cfg.url))
        .set("X-Setu-Hotel", &cfg.hotel)
        .set("X-Setu-Sync", &cfg.key)
        .set("X-Setu-Caps", "secure1")
        .set("User-Agent", "HoReCa-One-Desktop/1.0")
        .timeout(std::time::Duration::from_secs(30))
        .send_json(body.clone());
    match r {
        Ok(resp) => Ok((resp.status(), resp.into_json().unwrap_or(Value::Null))),
        Err(ureq::Error::Status(code, resp)) => Ok((code, resp.into_json().unwrap_or(Value::Null))),
        Err(_) => Err("No internet or the cloud cannot be reached".into()),
    }
}

fn plain_error(code: u16, body: &Value) -> String {
    let msg = body["error"].as_str().unwrap_or("");
    match code {
        401 | 403 if msg.contains("TENANT") => "The hotel code does not match this sync key".into(),
        401 | 403 => "Wrong hotel code or sync key".into(),
        402 => "Cloud plan expired or the account is suspended".into(),
        404 => "Hotel code not found on the cloud".into(),
        413 => "Too many bills in one go; will retry in smaller parts".into(),
        426 => "The cloud asks for an update of this app".into(),
        _ => if msg.is_empty() { format!("Cloud answered {code}") } else { format!("Cloud: {msg}") },
    }
}

/// Sends one batch of pending bills. Returns how many the cloud took. Called by the scheduler and by "Sync now".
pub fn push(conn: &Connection) -> Res<usize> {
    let cfg = config(conn);
    if cfg.hotel.is_empty() || cfg.key.is_empty() {
        return Err("Cloud is not set up".into());
    }
    let (ids, bills) = pending_bills(conn)?;
    put(conn, "cloud_last_try", &now_iso())?;
    if ids.is_empty() {
        // nothing to send: still ask the cloud, so "Connected" is never shown for a wrong Hotel ID, a wrong
        // sync key or a hotel that is not on the cloud
        test(conn)?;
        return Ok(0);
    }
    let env = envelope(conn, &cfg.hotel, bills)?;
    let op = env["op_id"].as_str().unwrap_or("").to_string();
    let (code, body) = match post(&cfg, "/api/sync/ops", &json!({ "batch": [env] })) {
        Ok(x) => x,
        Err(err) => {
            // only log when the message changes, so an offline evening is one line, not hundreds
            if setting(conn, "cloud_last_error") != err {
                db::log_error(conn, "cloud sync", &err, "");
            }
            put(conn, "cloud_last_error", &err)?;
            return Err(err);
        }
    };
    let res = &body["results"][&op];
    if code == 200 && res["status"].as_str() == Some("committed") {
        let tx = conn.unchecked_transaction().map_err(e)?;
        for id in &ids {
            tx.execute("UPDATE bills SET synced=1 WHERE id=?1", params![id]).map_err(e)?;
        }
        let total: i64 = setting(&tx, "cloud_sent_total").parse().unwrap_or(0) + ids.len() as i64;
        put(&tx, "cloud_sent_total", &total.to_string())?;
        put(&tx, "cloud_last_ok", &now_iso())?;
        put(&tx, "cloud_last_error", "")?;
        tx.commit().map_err(e)?;
        return Ok(ids.len());
    }
    let err = if code == 200 { format!("Cloud did not take the bills: {}", res["error"].as_str().or(res["reason"].as_str()).unwrap_or("unknown")) } else { plain_error(code, &body) };
    if setting(conn, "cloud_last_error") != err {
        db::log_error(conn, "cloud sync", &err, &format!("HTTP {code}"));
    }
    put(conn, "cloud_last_error", &err)?;
    Err(err)
}

/// Checks the hotel code and key against the cloud without sending bills.
pub fn test(conn: &Connection) -> Res<String> {
    let cfg = config(conn);
    if cfg.hotel.is_empty() || cfg.key.is_empty() {
        return Err("Enter the hotel code and the sync key first".into());
    }
    let r = ureq::get(&format!("{}/api/sync/state", cfg.url))
        .set("X-Setu-Hotel", &cfg.hotel)
        .set("X-Setu-Sync", &cfg.key)
        .set("X-Setu-Caps", "secure1")
        .set("User-Agent", "HoReCa-One-Desktop/1.0")
        .timeout(std::time::Duration::from_secs(20))
        .call();
    let res = match r {
        Ok(resp) => {
            let v: Value = resp.into_json().unwrap_or(Value::Null);
            if v["hotel"].as_str().is_none() && v["bills_count"].is_null() {
                Err("The cloud did not confirm this hotel. Check the Hotel ID and connect again.".to_string())
            } else {
                Ok(format!("Connected to {} · {} bills in the cloud", v["hotel"].as_str().unwrap_or(&cfg.hotel), v["bills_count"].as_i64().unwrap_or(0)))
            }
        }
        Err(ureq::Error::Status(code, resp)) => Err(plain_error(code, &resp.into_json().unwrap_or(Value::Null))),
        Err(_) => Err("No internet or the cloud cannot be reached".into()),
    };
    // the status card shows the true state: connected only after the cloud said yes
    match &res {
        Ok(_) => {
            put(conn, "cloud_last_ok", &now_iso())?;
            put(conn, "cloud_last_error", "")?;
        }
        Err(m) => {
            if setting(conn, "cloud_last_error") != *m {
                db::log_error(conn, "cloud sync", m, "");
            }
            put(conn, "cloud_last_error", m)?;
        }
    }
    res
}

#[derive(Serialize, Default, Debug)]
pub struct LinkInfo {
    pub hotel: String,
    pub name: String,
    pub owner: String,
    pub phone: String,
    pub business_type: String,
    pub features: Vec<String>,
}

/// Cloud plan features → our feature names (the cloud plan decides unless a vendor feature key was applied).
fn apply_cloud_features(conn: &Connection, f: &Value) -> Res<Vec<String>> {
    if !f.is_object() || !setting(conn, "feature_key").is_empty() {
        return Ok(vec![]);
    }
    let map = [("whatsapp", "whatsapp"), ("qr", "qr"), ("tokens", "tokens"), ("inventory", "inventory"), ("online", "online"), ("reservations", "bookings"), ("staff", "staff"), ("outlets", "outlets")];
    let mut mask: u16 = 0;
    let mut on = vec![];
    for (i, (key, _)) in crate::licence::FEATURES.iter().enumerate() {
        let cloud_key = map.iter().find(|m| m.1 == *key).map(|m| m.0);
        // features the cloud plan does not list (income & expenses) stay on
        let enabled = match cloud_key { Some(k) => f[k].as_bool().unwrap_or(true), None => true };
        if enabled {
            mask |= 1 << i;
            on.push(key.to_string());
        }
    }
    // features come only from the vendor's key (Super Admin → Features); the cloud plan no longer switches them
    let _ = mask;
    Ok(on)
}

/// Connects this PC to the hotel's cloud account with the Hotel ID and the owner's cloud password.
/// The cloud answers with the sync key and the plan; sync starts by itself. The password is not stored.
/// `new_password`: the owner's own password when the cloud asks to replace the temporary one from support.
pub fn link(conn: &Connection, url: &str, hotel: &str, password: &str, new_password: &str) -> Res<LinkInfo> {
    let hotel = login_id(hotel);
    if hotel.is_empty() || password.trim().is_empty() {
        return Err("Enter the Hotel ID or owner mobile number, and the password".into());
    }
    let url = if url.trim().is_empty() { DEFAULT_URL.to_string() } else { url.trim().trim_end_matches('/').to_string() };
    let r = ureq::post(&format!("{url}/api/hotel/login"))
        .set("User-Agent", "HoReCa-One-Desktop/1.0")
        .set("X-Setu-Caps", "secure1")
        .timeout(std::time::Duration::from_secs(25))
        .send_json(json!({ "hotelId": hotel, "username": "owner", "password": password.trim(), "newPassword": new_password.trim() }));
    let (code, body): (u16, Value) = match r {
        Ok(resp) => (resp.status(), resp.into_json().unwrap_or(Value::Null)),
        Err(ureq::Error::Status(c, resp)) => (c, resp.into_json().unwrap_or(Value::Null)),
        Err(_) => return Err("No internet. Connect to the internet and try again (billing works without it).".into()),
    };
    if code != 200 {
        let c = body["code"].as_str().unwrap_or("");
        // the UI shows "choose your own password" when the error starts with this code
        match c {
            // one mobile number, several hotels: the screen lists them and connects the chosen Hotel ID
            "CHOOSE_HOTEL" => return Err(format!("CHOOSE_HOTEL:{}", body["hotels"])),
            "PHONE_NOT_FOUND" => return Err("No hotel is registered on this mobile number. Use your Hotel ID, or call HoReCa One support: 92772 08955.".into()),
            "MUST_CHANGE_PASSWORD" => return Err("MUST_CHANGE_PASSWORD: This is the temporary password from support. Choose your own password to finish connecting.".into()),
            "WEAK_NEW_PASSWORD" | "SAME_PASSWORD" | "WEAK_PASSWORD" => return Err(body["error"].as_str().unwrap_or("Choose a stronger password").to_string()),
            "PENDING_ACTIVATION" => return Err("This hotel is waiting for activation. Contact HoReCa One support: 92772 08955.".into()),
            "SUSPENDED" => return Err("This hotel's cloud account is suspended. Contact HoReCa One support: 92772 08955.".into()),
            _ => {}
        }
        return Err(match code {
            404 => "Hotel ID not found. Check the Hotel ID.".into(),
            401 | 403 => body["error"].as_str().map(|m| if m.to_lowercase().contains("password") || m.to_lowercase().contains("wrong") { "Wrong password".to_string() } else { m.to_string() }).unwrap_or_else(|| "Wrong password".into()),
            402 => "Your HoReCa One plan has expired. Contact HoReCa One support.".into(),
            429 => "Too many tries. Wait a few minutes and try again.".into(),
            _ => body["error"].as_str().unwrap_or("Could not connect to the cloud").to_string(),
        });
    }
    let key = body["syncKey"].as_str().unwrap_or("").to_string();
    if key.is_empty() {
        return Err("The cloud did not give a sync key for this hotel. Contact HoReCa One support.".into());
    }
    let hotel_id = body["hotelId"].as_str().unwrap_or(&hotel).to_uppercase();
    put(conn, "cloud_url", if url == DEFAULT_URL { "" } else { &url })?;
    put(conn, "cloud_hotel", &hotel_id)?;
    put(conn, "cloud_key", &key)?;
    put(conn, "cloud_on", "1")?;
    put(conn, "cloud_last_error", "")?;
    let features = apply_cloud_features(conn, &body["saas"]["features"])?;
    db::audit(conn, "cloud_linked", &hotel_id)?;
    Ok(LinkInfo {
        hotel: hotel_id,
        name: body["hotelName"].as_str().unwrap_or("").to_string(),
        owner: body["owner"].as_str().unwrap_or("").to_string(),
        phone: body["phone"].as_str().unwrap_or("").to_string(),
        business_type: body["saas"]["businessType"].as_str().unwrap_or("").to_string(),
        features,
    })
}

/// What the owner typed to sign in: a Hotel ID (upper case) or a 10-digit mobile number (+91, spaces and dashes dropped).
pub fn login_id(s: &str) -> String {
    let t = s.trim();
    let digits: String = t.chars().filter(|c| c.is_ascii_digit()).collect();
    let phone_like = !t.is_empty() && t.chars().all(|c| c.is_ascii_digit() || " +-".contains(c));
    if phone_like && (digits.len() == 10 || (digits.len() == 12 && digits.starts_with("91"))) {
        return digits[digits.len() - 10..].to_string();
    }
    t.to_uppercase()
}

/// Scheduler step: push when sync is on and the interval has passed (keeps sending while a backlog remains).
pub fn tick(conn: &Connection, last: &mut std::time::Instant, first: &mut bool) {
    let cfg = config(conn);
    if !cfg.on || cfg.hotel.is_empty() || cfg.key.is_empty() {
        return;
    }
    if !*first && last.elapsed() < std::time::Duration::from_secs(cfg.every_min as u64 * 60) {
        return;
    }
    *first = false;
    *last = std::time::Instant::now();
    // up to 5 batches per tick so a long offline day catches up quickly
    for _ in 0..5 {
        match push(conn) {
            Ok(n) if n as i64 >= BATCH => continue,
            Ok(_) => break,
            Err(err) => {
                eprintln!("cloud sync: {err}");
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_by_mobile_or_hotel_id() {
        assert_eq!(login_id(" shubh057 "), "SHUBH057");
        assert_eq!(login_id("+91 98765-43210"), "9876543210");
        assert_eq!(login_id("9876543210"), "9876543210");
        assert_eq!(login_id("12345"), "12345");
    }

    #[test]
    fn canonical_matches_cloud_rules() {
        let v = json!({ "b": 1, "a": [ { "z": 1.5, "y": "x" } ], "c": null });
        assert_eq!(canonical(&v), r#"{"a":[{"y":"x","z":1.5}],"b":1,"c":null}"#);
        assert_eq!(rs(9900), json!(99));
        assert_eq!(rs(9950), json!(99.5));
    }

    #[test]
    fn pending_bills_become_one_envelope() {
        let mut c = Connection::open_in_memory().unwrap();
        db::migrate_for_tests(&c);
        crate::horeca::seed(&mut c, false).unwrap();
        let id: i64 = c.query_row("SELECT id FROM items WHERE kind='menu' LIMIT 1", [], |r| r.get(0)).unwrap();
        db::save_bill(&mut c, db::NewBill { redeem: 0, customer: "".into(), phone: None, mode: "UPI".into(), discount: 0, lines: vec![db::NewLine { item_id: id, qty: 2, opts: vec![] }], whatsapp: None, split: vec![], channel: None, day: None }).unwrap();
        let (ids, bills) = pending_bills(&c).unwrap();
        assert_eq!(ids.len(), 1);
        assert_eq!(bills[0]["items"].as_array().unwrap().len(), 1);
        assert_eq!(bills[0]["pays"][0]["mode"], json!("UPI"));
        let env = envelope(&c, "HOTEL1", bills).unwrap();
        let sum = hex::encode(Sha256::digest(canonical(&env["payload"]).as_bytes()));
        assert_eq!(env["integrity"]["checksum"], json!(format!("sha256:{sum}")));
        assert_eq!(env["envelope_version"], json!(1));
        let v1 = env["doc_version"].as_i64().unwrap();
        let env2 = envelope(&c, "HOTEL1", vec![]).unwrap();
        assert!(env2["doc_version"].as_i64().unwrap() > v1);
    }

    /// Runs against a real (local) cloud: CLOUD_TEST_URL, CLOUD_TEST_HOTEL, CLOUD_TEST_KEY.
    #[test]
    #[ignore]
    fn live_cloud_link() {
        let (url, hotel, pw) = (std::env::var("CLOUD_TEST_URL").unwrap(), std::env::var("CLOUD_TEST_HOTEL").unwrap(), std::env::var("CLOUD_TEST_PW").unwrap());
        let mut c = Connection::open_in_memory().unwrap();
        db::migrate_for_tests(&c);
        crate::horeca::seed(&mut c, false).unwrap();
        println!("wrong pw -> {}", link(&c, &url, &hotel, "nope-wrong", "").unwrap_err());
        println!("bad id -> {}", link(&c, &url, "NOSUCH999", &pw, "").unwrap_err());
        let info = link(&c, &url, &hotel, &pw, &std::env::var("CLOUD_TEST_NEWPW").unwrap_or_default()).unwrap();
        println!("{} {} {} {:?} mask={}", info.hotel, info.name, info.business_type, info.features, setting(&c, "feature_mask"));
        assert!(status(&c).unwrap().configured);
        println!("{}", test(&c).unwrap());
        let id: i64 = c.query_row("SELECT id FROM items WHERE kind='menu' LIMIT 1", [], |r| r.get(0)).unwrap();
        db::save_bill(&mut c, db::NewBill { redeem: 0, customer: "Asha".into(), phone: None, mode: "Cash".into(), discount: 0, lines: vec![db::NewLine { item_id: id, qty: 2, opts: vec![] }], whatsapp: Some(false), split: vec![], channel: None, day: None }).unwrap();
        assert_eq!(push(&c).unwrap(), 1);
    }

    #[test]
    #[ignore]
    fn live_cloud_round_trip() {
        let (url, hotel, key) = (std::env::var("CLOUD_TEST_URL").unwrap(), std::env::var("CLOUD_TEST_HOTEL").unwrap(), std::env::var("CLOUD_TEST_KEY").unwrap());
        let mut c = Connection::open_in_memory().unwrap();
        db::migrate_for_tests(&c);
        crate::horeca::seed(&mut c, false).unwrap();
        save_config(&c, &url, &hotel, &key, true, 2).unwrap();
        println!("{}", test(&c).unwrap());
        let id: i64 = c.query_row("SELECT id FROM items WHERE kind='menu' LIMIT 1", [], |r| r.get(0)).unwrap();
        let mut nos = vec![];
        for q in 1..=3 {
            let b = db::save_bill(&mut c, db::NewBill { redeem: 0, customer: "Ravi".into(), phone: Some("9000000077".into()), mode: "Cash".into(), discount: 0, lines: vec![db::NewLine { item_id: id, qty: q, opts: vec![] }], whatsapp: Some(false), split: vec![], channel: None, day: None }).unwrap();
            nos.push(b.no);
        }
        assert_eq!(push(&c).unwrap(), 3);
        assert_eq!(status(&c).unwrap().pending, 0);
        // a cancel and an edit go again as updates of the same bills
        db::cancel_bill(&mut c, &nos[0], "guest left").unwrap();
        db::edit_bill(&mut c, db::EditBill { no: nos[1].clone(), customer: "Ravi".into(), phone: None, mode: "UPI".into(), discount: 0, lines: vec![db::NewLine { item_id: id, qty: 5, opts: vec![] }], split: vec![], reason: "qty".into() }).unwrap();
        assert_eq!(push(&c).unwrap(), 2);
        println!("{}", test(&c).unwrap());
        // nothing pending: a push is a no-op
        assert_eq!(push(&c).unwrap(), 0);
        // wrong key is a clear error
        save_config(&c, &url, &hotel, "wrongkey", true, 2).unwrap();
        println!("wrong key -> {}", test(&c).unwrap_err());
    }
}
