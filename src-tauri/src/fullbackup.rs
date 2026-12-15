//! Full backup of this PC's whole database to the HoReCa One cloud, and restore on a new PC.
//!
//! Once a day (and on "Back up now") a copy of the database is made, the cloud sync key is taken out of the copy,
//! the copy is compressed (gzip) and sent in 1 MB parts; the cloud checks the SHA-256 of the whole and keeps the
//! newest three (and puts one in the vendor's Google Drive on Sundays and the 1st). A new PC links with the hotel
//! code and the owner's password, downloads the newest copy, checks it, and restores it with the same checks as a
//! restore from a file. The new PC keeps its own cloud link.

use crate::{cloud, db};
use base64::Engine;
use rusqlite::Connection;
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

type Res<T> = Result<T, String>;

/// Cloud settings of this PC: kept as they are when an older copy is restored over the database.
const KEEP: [&str; 6] = ["cloud_url", "cloud_hotel", "cloud_key", "cloud_on", "cloud_every", "cloud_doc_version"];

fn post(cfg: &cloud::Config, path: &str, body: &Value) -> Res<Value> {
    let (code, v) = cloud::post_pub(cfg, path, body)?;
    if code == 200 {
        Ok(v)
    } else {
        Err(v["error"].as_str().map(|m| format!("Cloud: {m}")).unwrap_or_else(|| format!("Cloud answered {code}")))
    }
}

fn ready(conn: &Connection) -> Res<cloud::Config> {
    let cfg = cloud::config(conn);
    if cfg.hotel.is_empty() || cfg.key.is_empty() {
        return Err("Connect Cloud sync first (Settings → Cloud sync)".into());
    }
    Ok(cfg)
}

/// Step 1 (needs the database): a consistent copy into `dir`. Fast; the database is free again right after.
pub fn copy_db(conn: &Connection, dir: &Path) -> Res<PathBuf> {
    let tmp = dir.join("cloud-backup.tmp.db");
    let _ = std::fs::remove_file(&tmp);
    db::backup_to(conn, &tmp)?;
    Ok(tmp)
}

/// Step 2 (no database lock): take the secrets out, compress, send. Returns a short note for the screen.
pub fn send_copy(conn_for_settings: &Connection, tmp: &Path) -> Res<String> {
    let cfg = ready(conn_for_settings)?;
    let (bills, last_bill, shop) = {
        let c = Connection::open(tmp).map_err(db::e)?;
        // the sync key never leaves this PC inside a backup
        c.execute("DELETE FROM settings WHERE key = 'cloud_key'", []).map_err(db::e)?;
        // this PC's own status lines change every few minutes and mean nothing on another PC
        c.execute(
            "DELETE FROM settings WHERE key LIKE 'full_bk_%' OR key LIKE 'cloud_last%' OR key IN ('owner_snap_hash','qr_cloud_hash','qr_cloud_ok','phone_page_ver')",
            [],
        )
        .map_err(db::e)?;
        c.execute_batch("VACUUM").map_err(db::e)?;
        let bills: i64 = c.query_row("SELECT COUNT(*) FROM bills", [], |r| r.get(0)).map_err(db::e)?;
        let last: String = c.query_row("SELECT COALESCE(MAX(created_at),'') FROM bills", [], |r| r.get(0)).map_err(db::e)?;
        let shop: String = c.query_row("SELECT COALESCE((SELECT value FROM settings WHERE key='shop_name'),'')", [], |r| r.get(0)).map_err(db::e)?;
        (bills, last, shop)
    };
    let raw = std::fs::read(tmp).map_err(db::e)?;
    let _ = std::fs::remove_file(tmp);
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gz.write_all(&raw).map_err(db::e)?;
    let bytes = gz.finish().map_err(db::e)?;
    let sha = hex::encode(Sha256::digest(&bytes));
    // same data as the last copy sent: nothing to do
    let old_sha: String = conn_for_settings.query_row("SELECT value FROM settings WHERE key='full_bk_sha'", [], |r| r.get(0)).unwrap_or_default();
    if old_sha == sha {
        put(conn_for_settings, "full_bk_at", &db::now_iso())?;
        return Ok("Cloud already has this data".into());
    }
    let part: usize = 1 << 20;
    let parts = bytes.len().div_ceil(part);
    let start = post(&cfg, "/api/relay/full/start", &json!({
        "size": bytes.len(), "parts": parts, "sha": sha, "raw": raw.len(), "bills": bills, "last_bill": last_bill,
        "shop": shop, "version": env!("CARGO_PKG_VERSION"),
    }))?;
    let id = start["id"].as_str().ok_or("Cloud did not start the backup")?.to_string();
    for (n, chunk) in bytes.chunks(part).enumerate() {
        let body = json!({ "id": id, "n": n, "data": base64::engine::general_purpose::STANDARD.encode(chunk) });
        let mut tries = 0;
        loop {
            match post(&cfg, "/api/relay/full/part", &body) {
                Ok(_) => break,
                Err(m) if tries < 3 => {
                    tries += 1;
                    let _ = m;
                    std::thread::sleep(std::time::Duration::from_secs(3 * tries));
                }
                Err(m) => return Err(m),
            }
        }
    }
    post(&cfg, "/api/relay/full/finish", &json!({ "id": id }))?;
    put(conn_for_settings, "full_bk_sha", &sha)?;
    put(conn_for_settings, "full_bk_at", &db::now_iso())?;
    put(conn_for_settings, "full_bk_size", &bytes.len().to_string())?;
    Ok(format!("Full backup sent: {bills} bills, {:.1} MB", bytes.len() as f64 / 1_048_576.0))
}

fn put(conn: &Connection, key: &str, value: &str) -> Res<()> {
    conn.execute("INSERT INTO settings(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value", rusqlite::params![key, value]).map_err(db::e)?;
    Ok(())
}

#[derive(Serialize, Default)]
pub struct CloudCopy {
    /// the newest full backup on the cloud (None = none yet)
    pub at: Option<String>,
    pub size: i64,
    pub bills: i64,
    pub last_bill: String,
    pub shop: String,
    pub version: String,
    /// when this PC last sent one
    pub sent_at: String,
}

/// The newest full backup the cloud has for this hotel.
pub fn latest(conn: &Connection) -> Res<CloudCopy> {
    let cfg = ready(conn)?;
    let v = post(&cfg, "/api/relay/full/latest", &json!({}))?;
    let sent_at: String = conn.query_row("SELECT value FROM settings WHERE key='full_bk_at'", [], |r| r.get(0)).unwrap_or_default();
    if v["id"].is_null() {
        return Ok(CloudCopy { sent_at, ..Default::default() });
    }
    Ok(CloudCopy {
        at: v["at"].as_str().map(String::from),
        size: v["size"].as_i64().unwrap_or(0),
        bills: v["bills"].as_i64().unwrap_or(0),
        last_bill: v["last_bill"].as_str().unwrap_or("").into(),
        shop: v["shop"].as_str().unwrap_or("").into(),
        version: v["version"].as_str().unwrap_or("").into(),
        sent_at,
    })
}

/// Downloads the newest full backup and checks it (no database lock). Returns the restored-ready file.
pub fn download(cfg: &cloud::Config, dir: &Path) -> Res<PathBuf> {
    let v = post(cfg, "/api/relay/full/latest", &json!({}))?;
    let id = v["id"].as_str().ok_or("There is no full backup of this hotel on the cloud yet")?.to_string();
    let parts = v["parts"].as_u64().unwrap_or(0) as usize;
    let sha = v["sha"].as_str().unwrap_or("").to_string();
    let mut bytes = Vec::with_capacity(v["size"].as_u64().unwrap_or(0) as usize);
    for n in 0..parts {
        let p = post(cfg, "/api/relay/full/get", &json!({ "id": id, "n": n }))?;
        let chunk = base64::engine::general_purpose::STANDARD.decode(p["data"].as_str().unwrap_or("")).map_err(|_| "The backup came damaged, try again")?;
        bytes.extend_from_slice(&chunk);
    }
    if hex::encode(Sha256::digest(&bytes)) != sha {
        return Err("The backup did not arrive whole. Check the internet and try again.".into());
    }
    let mut raw = Vec::new();
    flate2::read::GzDecoder::new(&bytes[..]).read_to_end(&mut raw).map_err(|_| "The backup came damaged, try again")?;
    let file = dir.join("cloud-restore.tmp.db");
    std::fs::write(&file, raw).map_err(db::e)?;
    Ok(file)
}

/// Restores a downloaded copy over this PC's database (safety copy first, same checks as a file restore),
/// keeping this PC's own cloud link.
pub fn restore(conn: &mut Connection, file: &Path, safety_dir: &Path) -> Res<String> {
    let keep: Vec<(String, String)> = KEEP
        .iter()
        .filter_map(|k| conn.query_row("SELECT value FROM settings WHERE key=?1", [k], |r| r.get::<_, String>(0)).ok().map(|v| (k.to_string(), v)))
        .collect();
    let res = db::restore_from(conn, file, safety_dir);
    let _ = std::fs::remove_file(file);
    let safety = res?;
    for (k, v) in keep {
        put(conn, &k, &v)?;
    }
    // what was just restored came from the cloud: the next backup is a fresh one
    put(conn, "full_bk_sha", "")?;
    db::audit(conn, "restored_from_cloud", "full backup")?;
    Ok(safety)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A copy taken out, compressed and read back is a valid database without the sync key.
    #[test]
    fn copy_is_whole_and_keyless() {
        let dir = std::env::temp_dir().join(format!("fullbk-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.db");
        let c = db::open(&path).unwrap();
        put(&c, "cloud_key", "secret-key").unwrap();
        put(&c, "shop_name", "Shubh Cafe").unwrap();
        let tmp = copy_db(&c, &dir).unwrap();
        {
            let t = Connection::open(&tmp).unwrap();
            t.execute("DELETE FROM settings WHERE key = 'cloud_key'", []).unwrap();
        }
        let raw = std::fs::read(&tmp).unwrap();
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(&raw).unwrap();
        let bytes = gz.finish().unwrap();
        let mut back = Vec::new();
        flate2::read::GzDecoder::new(&bytes[..]).read_to_end(&mut back).unwrap();
        assert_eq!(back, raw);
        let out = dir.join("b.db");
        std::fs::write(&out, back).unwrap();
        let mut target = db::open(&dir.join("c.db")).unwrap();
        put(&target, "cloud_key", "new-pc-key").unwrap();
        restore(&mut target, &out, &dir).unwrap();
        let shop: String = target.query_row("SELECT value FROM settings WHERE key='shop_name'", [], |r| r.get(0)).unwrap();
        let key: String = target.query_row("SELECT value FROM settings WHERE key='cloud_key'", [], |r| r.get(0)).unwrap();
        assert_eq!((shop.as_str(), key.as_str()), ("Shubh Cafe", "new-pc-key"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Against a local cloud: PC A sends its whole database; a new PC B links the same hotel and gets it all back.
    #[test]
    #[ignore]
    fn live_full_backup_restore() {
        let (url, hotel, pw, npw) = (std::env::var("CLOUD_TEST_URL").unwrap(), std::env::var("CLOUD_TEST_HOTEL").unwrap(), std::env::var("CLOUD_TEST_PW").unwrap(), std::env::var("CLOUD_TEST_NEWPW").unwrap_or_default());
        let dir = std::env::temp_dir().join(format!("fullbk-live-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut a = db::open(&dir.join("a.db")).unwrap();
        cloud::link(&a, &url, &hotel, &pw, &npw).or_else(|_| cloud::link(&a, &url, &hotel, &npw, "")).unwrap();
        crate::horeca::seed(&mut a, false).unwrap();
        crate::auth::create_user(&a, "9876543210", "Surya", "owner", "1234").unwrap();
        put(&a, "shop_name", "Shubh Cafe").unwrap();
        // about 3 MB that does not compress, so the copy goes in several parts
        let pad: String = (0..96_000).map(|i| hex::encode(Sha256::digest(format!("{i}").as_bytes()))).collect();
        put(&a, "test_pad", &pad).unwrap();
        let tmp = copy_db(&a, &dir).unwrap();
        println!("{}", send_copy(&a, &tmp).unwrap());
        let again = copy_db(&a, &dir).unwrap();
        assert_eq!(send_copy(&a, &again).unwrap(), "Cloud already has this data");
        let info = latest(&a).unwrap();
        assert!(info.at.is_some());
        // the new PC
        let mut b = db::open(&dir.join("b.db")).unwrap();
        cloud::link(&b, &url, &hotel, &npw, "").or_else(|_| cloud::link(&b, &url, &hotel, &pw, "")).unwrap();
        let key_b = cloud::config(&b).key;
        let file = download(&cloud::config(&b), &dir).unwrap();
        restore(&mut b, &file, &dir).unwrap();
        let (shop, users, items): (String, i64, i64) = b.query_row("SELECT (SELECT value FROM settings WHERE key='shop_name'), (SELECT COUNT(*) FROM users), (SELECT COUNT(*) FROM items)", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap();
        println!("restored: {shop}, {users} users, {items} items");
        assert_eq!((shop.as_str(), users), ("Shubh Cafe", 1));
        assert!(items > 0);
        let p: String = b.query_row("SELECT value FROM settings WHERE key='test_pad'", [], |r| r.get(0)).unwrap();
        assert_eq!(p.len(), pad.len(), "every part arrived");
        assert_eq!(cloud::config(&b).key, key_b, "the new PC keeps its own link");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

