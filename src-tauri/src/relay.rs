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
    // first: bills the owner made in the app while this PC was off
    pull_app_bills(conn, &cfg)?;
    let keys = crate::mobile::remote_keys(conn);
    let sessions = crate::mobile::cloud_sessions(conn);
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
    c.on && !c.hotel.is_empty() && !c.key.is_empty() && setting(conn, "phone_cloud") != "0"
}

fn forward(item: &Value) -> (u16, String, String) {
    let path = item["path"].as_str().unwrap_or("");
    let method = item["method"].as_str().unwrap_or("GET");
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
            let cfg = cloud::config(&conn);
            let r = ureq::post(&format!("{}/api/relay/rpc/wait", cfg.url))
                .set("X-Setu-Hotel", &cfg.hotel)
                .set("X-Setu-Sync", &cfg.key)
                .set("User-Agent", "HoReCa-One-Desktop/1.0")
                .timeout(std::time::Duration::from_secs(35))
                .send_json(json!({}));
            let items = match r {
                Ok(resp) => {
                    last_err.clear();
                    resp.into_json::<Value>().map(|v| v["items"].as_array().cloned().unwrap_or_default()).unwrap_or_default()
                }
                Err(err) => {
                    let m = match err {
                        ureq::Error::Status(code, _) => format!("Phone app over the internet: cloud answered {code}"),
                        _ => "No internet".to_string(),
                    };
                    if m != last_err && m != "No internet" {
                        db::log_error(&conn, "phone over internet", &m, "");
                    }
                    last_err = m;
                    std::thread::sleep(std::time::Duration::from_secs(15));
                    continue;
                }
            };
            for item in items {
                let cfg = cloud::config(&conn);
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
        }
    });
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
