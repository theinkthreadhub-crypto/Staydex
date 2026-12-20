//! Remote support. The shop presses "Allow remote support"; HoReCa One makes a 6-digit code and opens a 30-minute
//! session on the cloud (only the code's hash goes there). Setu Pro Admin types the code and can then see this PC's
//! health, errors and settings, change ordinary settings, sync, back up, test the printer and send a message.
//! While the session is open the counter shows "HoReCa One support is connected" with a Stop button.
//! Never reachable: bills' money, passwords, PINs, keys, tokens, the plan and the business type. Every change is
//! written to the audit log. Nothing works without the shop's code, and the shop can stop it at any moment.

use crate::{cloud, db, Res};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::sync::OnceLock;

static PATHS: OnceLock<(std::path::PathBuf, std::path::PathBuf)> = OnceLock::new();
const MINUTES: i64 = 30;

fn setting(conn: &Connection, k: &str) -> String {
    conn.query_row("SELECT value FROM settings WHERE key=?1", [k], |r| r.get(0)).unwrap_or_default()
}
fn put(conn: &Connection, k: &str, v: &str) -> Res<()> {
    conn.execute("INSERT INTO settings(key, value) VALUES (?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![k, v]).map_err(db::e)?;
    Ok(())
}

fn post(conn: &Connection, path: &str, body: &Value) -> Res<Value> {
    let cfg = cloud::config(conn);
    if !cfg.on || cfg.hotel.is_empty() || cfg.key.is_empty() {
        return Err("Remote support needs the cloud. Connect it first in Settings → Cloud.".into());
    }
    let r = ureq::post(&format!("{}{path}", cfg.url))
        .set("X-Setu-Hotel", &cfg.hotel)
        .set("X-Setu-Sync", &cfg.key)
        .set("User-Agent", "HoReCa-One-Desktop/1.0")
        .timeout(std::time::Duration::from_secs(20))
        .send_json(body.clone());
    match r {
        Ok(x) => x.into_json::<Value>().map_err(db::e),
        Err(ureq::Error::Status(_, x)) => Err(x.into_json::<Value>().ok().and_then(|v| v["error"].as_str().map(String::from)).unwrap_or("The cloud refused it".into())),
        Err(_) => Err("No internet. Remote support needs the internet.".into()),
    }
}

fn hash(code: &str) -> String {
    hex::encode(Sha256::digest(format!("support|{code}").as_bytes()))
}

fn until(conn: &Connection) -> Option<chrono::DateTime<chrono::FixedOffset>> {
    chrono::DateTime::parse_from_rfc3339(&setting(conn, "support_until")).ok().filter(|t| *t > chrono::Local::now())
}

/// Is a support session open right now?
pub fn open(conn: &Connection) -> bool {
    until(conn).is_some() && !setting(conn, "support_h").is_empty()
}

#[derive(serde::Serialize)]
pub struct State {
    pub on: bool,
    pub minutes_left: i64,
    pub message: String,
    pub message_at: String,
    pub actions: Vec<(String, String)>,
}

pub fn state(conn: &Connection) -> State {
    let on = open(conn);
    let left = until(conn).map(|t| (t - chrono::Local::now().fixed_offset()).num_minutes() + 1).unwrap_or(0);
    let actions = if on {
        let since = setting(conn, "support_since");
        conn.prepare("SELECT at, detail FROM audit_log WHERE action='remote_support' AND at >= ?1 ORDER BY id DESC LIMIT 8")
            .and_then(|mut st| st.query_map([since], |r| Ok((r.get(0)?, r.get(1)?)))?.collect())
            .unwrap_or_default()
    } else {
        vec![]
    };
    State { on, minutes_left: left.max(0), message: setting(conn, "support_msg"), message_at: setting(conn, "support_msg_at"), actions }
}

/// "Allow remote support": a new code for 30 minutes. Returns the code to read out to support.
pub fn start(conn: &Connection) -> Res<String> {
    let n = u32::from_le_bytes(uuid::Uuid::new_v4().as_bytes()[..4].try_into().unwrap()) % 1_000_000;
    let code = format!("{n:06}");
    let h = hash(&code);
    post(conn, "/api/relay/support/open", &json!({ "h": h }))?;
    let t = chrono::Local::now() + chrono::Duration::minutes(MINUTES);
    put(conn, "support_h", &h)?;
    put(conn, "support_until", &t.to_rfc3339())?;
    put(conn, "support_since", &db::now_iso())?;
    put(conn, "support_msg", "")?;
    db::audit(conn, "remote_support", "Support allowed for 30 minutes")?;
    Ok(code)
}

/// "Stop": closes the session here and on the cloud.
pub fn stop(conn: &Connection) -> Res<()> {
    let was = open(conn);
    put(conn, "support_h", "")?;
    put(conn, "support_until", "")?;
    let _ = post(conn, "/api/relay/support/close", &json!({}));
    if was {
        db::audit(conn, "remote_support", "Support stopped")?;
    }
    Ok(())
}

/// Settings support may never see or change.
fn secret(k: &str) -> bool {
    let k = k.to_lowercase();
    ["key", "token", "secret", "pass", "pin", "hash", "otp", "cookie", "session"].iter().any(|w| k.contains(w))
        || ["feature_mask", "business_id", "cloud_on", "cloud_hotel", "cloud_url", "cloud_doc_version", "edition", "outlet_links", "support_h", "support_until", "support_since"].contains(&k.as_str())
        || k.starts_with("perm_")
        || k.starts_with("bill_seq")
}

/// Runs one support command that came from the cloud (only while the session is open and the code matches).
pub fn handle(token: &str, cmd: &str, body: &str) -> (u16, String) {
    let Some((db_path, backup_dir)) = PATHS.get() else { return (503, r#"{"error":"not ready"}"#.into()) };
    let conn = match db::open(db_path) {
        Ok(c) => c,
        Err(err) => return (500, json!({ "error": err }).to_string()),
    };
    if !open(&conn) || token != setting(&conn, "support_h") {
        return (403, json!({ "error": "The shop closed the support session" }).to_string());
    }
    let args: Value = serde_json::from_str(body).unwrap_or(json!({}));
    match run(&conn, backup_dir, cmd, &args) {
        Ok(v) => (200, v.to_string()),
        Err(m) => (400, json!({ "error": m }).to_string()),
    }
}

fn run(conn: &Connection, backup_dir: &std::path::Path, cmd: &str, a: &Value) -> Res<Value> {
    let log = |what: &str| db::audit(conn, "remote_support", what);
    match cmd {
        "overview" => {
            let s = db::get_settings(conn)?;
            let g = |k: &str| s.get(k).cloned().unwrap_or_default();
            let size = PATHS.get().and_then(|(p, _)| std::fs::metadata(p).ok()).map(|m| m.len()).unwrap_or(0);
            let today = db::bill_day();
            let bills_today: i64 = conn.query_row("SELECT COUNT(*) FROM bills WHERE day=?1 AND deleted_at IS NULL", [&today], |r| r.get(0)).map_err(db::e)?;
            let unsynced: i64 = conn.query_row("SELECT COUNT(*) FROM bills WHERE synced=0", [], |r| r.get(0)).unwrap_or(0);
            let errors_24h: i64 = conn.query_row("SELECT COUNT(*) FROM error_log WHERE at >= datetime('now','-1 day')", [], |r| r.get(0)).unwrap_or(0);
            let last_backup = std::fs::read_dir(backup_dir).ok().and_then(|d| d.filter_map(|x| x.ok()).filter(|x| x.file_name().to_string_lossy().ends_with(".db")).map(|x| x.file_name().to_string_lossy().to_string()).max()).unwrap_or_default();
            let printers: Vec<String> = crate::print::list_printers().into_iter().map(|p| p.name).collect();
            let left = until(conn).map(|t| (t - chrono::Local::now().fixed_offset()).num_minutes() + 1).unwrap_or(0);
            Ok(json!({
                "shop": g("shop_name"), "version": env!("CARGO_PKG_VERSION"), "edition": g("edition"),
                "os": format!("{} {}", std::env::consts::OS, std::env::consts::ARCH), "database_mb": (size as f64 / 1_048_576.0 * 10.0).round() / 10.0,
                "bills_today": bills_today, "bills_waiting_to_sync": unsynced, "last_cloud_sync": g("cloud_last_ok"), "cloud_error": g("cloud_last_error"),
                "last_local_backup": last_backup, "last_cloud_full_copy": g("full_bk_at"), "errors_last_24h": errors_24h,
                "bill_printer": g("print_bill_printer"), "kot_printer": g("print_kot_printer"), "printers_on_pc": printers,
                "whatsapp": g("wa_mode"), "minutes_left": left,
            }))
        }
        "errors" => {
            let mut st = conn.prepare("SELECT at, source, message, detail FROM error_log ORDER BY id DESC LIMIT 100").map_err(db::e)?;
            let rows: Vec<Value> = st
                .query_map([], |r| Ok(json!({ "at": r.get::<_, String>(0)?, "source": r.get::<_, String>(1)?, "message": r.get::<_, String>(2)?, "detail": r.get::<_, String>(3)? })))
                .map_err(db::e)?
                .filter_map(|x| x.ok())
                .collect();
            Ok(json!({ "errors": rows }))
        }
        "settings" => {
            let mut rows: Vec<(String, String)> = db::get_settings(conn)?
                .into_iter()
                .filter(|(k, _)| !secret(k))
                .map(|(k, v)| if v.len() > 300 { (k, format!("({} characters)", v.len())) } else { (k, v) })
                .collect();
            rows.sort();
            Ok(json!({ "settings": rows }))
        }
        "set_setting" => {
            let k = a["key"].as_str().unwrap_or("").trim().to_string();
            let v = a["value"].as_str().unwrap_or("").to_string();
            if k.is_empty() || k.len() > 60 || !k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                return Err("Bad setting name".into());
            }
            if secret(&k) {
                return Err(format!("{k} cannot be changed over remote support"));
            }
            if v.len() > 2000 {
                return Err("This value is too long".into());
            }
            let old = setting(conn, &k);
            put(conn, &k, &v)?;
            log(&format!("Setting {k}: \"{}\" → \"{}\"", old.chars().take(60).collect::<String>(), v.chars().take(60).collect::<String>()))?;
            Ok(json!({ "ok": true }))
        }
        "sync_now" => {
            let n = cloud::push(conn)?;
            log("Cloud sync run")?;
            Ok(json!({ "ok": true, "sent": n }))
        }
        "backup_now" => {
            // today's copy, made again now (through a .part file, so a half copy never remains)
            let name = format!("setu-{}.db", db::today());
            let part = backup_dir.join(format!("{name}.now"));
            db::backup_to(conn, &part)?;
            std::fs::rename(&part, backup_dir.join(&name)).map_err(db::e)?;
            // and the cloud copy on the next scheduler pass (within an hour)
            put(conn, "full_bk_at", "")?;
            log("Backup taken")?;
            Ok(json!({ "ok": true, "file": name }))
        }
        "test_print" => {
            let printer = a["printer"].as_str().map(String::from).unwrap_or_else(|| setting(conn, "print_bill_printer"));
            if printer.is_empty() {
                return Err("No bill printer is set on this PC".into());
            }
            let width = if setting(conn, "print_bill_width") == "58" { 58 } else { 80 };
            crate::print::send(&printer, &crate::print::test_doc(conn, width)?.escpos())?;
            log(&format!("Test print on {printer}"))?;
            Ok(json!({ "ok": true }))
        }
        "message" => {
            let t: String = a["text"].as_str().unwrap_or("").trim().chars().take(300).collect();
            if t.is_empty() {
                return Err("Write a message".into());
            }
            put(conn, "support_msg", &t)?;
            put(conn, "support_msg_at", &db::now_iso())?;
            Ok(json!({ "ok": true }))
        }
        "end" => {
            stop(conn)?;
            Ok(json!({ "ok": true }))
        }
        _ => Err("Unknown command".into()),
    }
}

/// Background thread: while a session is open, waits on the cloud for support commands (also when the phone app
/// over the internet is off). Phone-app calls that arrive here are passed on as usual.
pub fn start_thread(db_path: std::path::PathBuf, backup_dir: std::path::PathBuf) {
    let _ = PATHS.set((db_path.clone(), backup_dir));
    std::thread::spawn(move || {
        let conn = match db::open(&db_path) {
            Ok(c) => c,
            Err(err) => return eprintln!("remote support: {err}"),
        };
        loop {
            // the phone relay already waits on the cloud when it is on; then it carries support commands too
            if !open(&conn) || crate::relay::phone_on(&conn) {
                std::thread::sleep(std::time::Duration::from_secs(3));
                continue;
            }
            match crate::relay::wait_once(&conn) {
                Ok(()) => {}
                Err(_) => std::thread::sleep(std::time::Duration::from_secs(5)),
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_and_locked_settings_are_hidden() {
        for k in ["cloud_key", "feature_key", "wa_token", "owner_pass", "admin_pin_hash", "edition", "perm_cashier", "bill_seq_INV", "support_h", "google_refresh_token"] {
            assert!(secret(k), "{k}");
        }
        for k in ["print_bill_printer", "print_kot_printer", "shop_name", "idle_on", "wa_mode"] {
            assert!(!secret(k), "{k}");
        }
    }

    #[test]
    fn commands_need_an_open_session_and_its_code() {
        let dir = std::env::temp_dir().join(format!("support-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("s.db");
        let conn = db::open(&path).unwrap();
        db::migrate_for_tests(&conn);
        let _ = PATHS.set((path.clone(), dir.join("backups")));
        // no session
        assert_eq!(handle("x", "overview", "{}").0, 403);
        let h = hash("123456");
        put(&conn, "support_h", &h).unwrap();
        put(&conn, "support_until", &(chrono::Local::now() + chrono::Duration::minutes(5)).to_rfc3339()).unwrap();
        assert_eq!(handle("wrong", "overview", "{}").0, 403);
        let (st, body) = handle(&h, "overview", "{}");
        assert_eq!(st, 200, "{body}");
        let (st, body) = handle(&h, "set_setting", r#"{"key":"cloud_key","value":"x"}"#);
        assert_eq!(st, 400, "{body}");
        let (st, _) = handle(&h, "set_setting", r#"{"key":"print_bill_printer","value":"POS-80"}"#);
        assert_eq!(st, 200);
        assert_eq!(setting(&conn, "print_bill_printer"), "POS-80");
        let (_, body) = handle(&h, "settings", "{}");
        assert!(!body.contains("support_h") && body.contains("POS-80"));
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM audit_log WHERE action='remote_support'", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1);
        // expired
        put(&conn, "support_until", &(chrono::Local::now() - chrono::Duration::minutes(1)).to_rfc3339()).unwrap();
        assert_eq!(handle(&h, "overview", "{}").0, 403);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Against a running cloud: CLOUD_TEST_URL, CLOUD_TEST_HOTEL, CLOUD_TEST_PW, CLOUD_TEST_ADMIN.
    #[test]
    #[ignore]
    fn live_remote_support() {
        let (url, hotel, pw, admin) = (std::env::var("CLOUD_TEST_URL").unwrap(), std::env::var("CLOUD_TEST_HOTEL").unwrap(), std::env::var("CLOUD_TEST_PW").unwrap(), std::env::var("CLOUD_TEST_ADMIN").unwrap());
        let dir = std::env::temp_dir().join(format!("support-live-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("pc.db");
        let conn = db::open(&path).unwrap();
        db::migrate_for_tests(&conn);
        cloud::link(&conn, &url, &hotel, &pw, "NewPass-77xy").or_else(|_| cloud::link(&conn, &url, &hotel, "NewPass-77xy", "")).unwrap();
        put(&conn, "shop_name", "Live Support Cafe").unwrap();
        put(&conn, "phone_cloud", "0").unwrap(); // the phone relay is not running in this test
        stop(&conn).unwrap(); // a session left open by an earlier run
        let ask = |pin: &str, cmd: &str, args: Value| -> (u16, Value) {
            let r = ureq::post(&format!("{url}/api/admin/support")).set("X-Setu-Admin", &admin).send_json(json!({ "code": hotel, "pin": pin, "cmd": cmd, "args": args }));
            match r {
                Ok(x) => (x.status(), x.into_json().unwrap()),
                Err(ureq::Error::Status(c, x)) => (c, x.into_json().unwrap_or(json!({}))),
                Err(e) => panic!("{e}"),
            }
        };
        // before the shop allows it
        assert_eq!(ask("000000", "overview", json!({})).1["code"], "NO_SESSION");
        let code = start(&conn).unwrap();
        start_thread(path.clone(), dir.join("backups"));
        std::thread::sleep(std::time::Duration::from_secs(4));
        let (st, o) = ask(&code, "overview", json!({}));
        assert_eq!(st, 200, "{o}");
        assert_eq!(o["shop"], "Live Support Cafe");
        let wrong = if code == "111111" { "222222" } else { "111111" };
        assert_eq!(ask(wrong, "overview", json!({})).1["code"], "BAD_CODE");
        assert_eq!(ask(&code, "set_setting", json!({ "key": "cloud_key", "value": "x" })).0, 400);
        assert_eq!(ask(&code, "set_setting", json!({ "key": "print_bill_printer", "value": "POS-80" })).0, 200);
        assert_eq!(setting(&conn, "print_bill_printer"), "POS-80");
        assert_eq!(ask(&code, "message", json!({ "text": "Please switch the printer on" })).0, 200);
        assert_eq!(state(&conn).message, "Please switch the printer on");
        // the shop presses Stop: support is out at once
        stop(&conn).unwrap();
        assert_eq!(ask(&code, "overview", json!({})).1["code"], "NO_SESSION");
        println!("remote support: ok");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
