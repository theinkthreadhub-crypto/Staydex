//! Per-client features (WhatsApp, inventory, online orders …) and the business type, set by a vendor-signed feature key.
//!
//! The key is made with the same ECDSA P-256 private key as HoReCa One licences (kept only by the vendor, in Super
//! Admin), so a client cannot switch features on or change the business type by editing the database.
//! Key = "SETU-" + Base32(13-byte payload + 64-byte signature);
//!   kind 8: payload = [1, 8, mask(2), sha256(business id)[0..4], random(3), issued day(2)]                (features only)
//!   kind 9: payload = [1, 9, mask(2), sha256(business id)[0..4], edition(1), random(2), issued day(2)]   (+ business type)
//!   kind 10: payload = [1, 10, mask(2), sha256(business id)[0..4], edition(1), valid till day(2), issued day(2)]
//!            (a subscription: billing stops after the last day until a new key is entered)
//!   edition: 1 retail, 2 restaurant, 3 hotel, 0 = keep the current one. Days are counted from 1 Jan 2026 (IST).
//! Short code (owner request, 30 Dec 2026): the same plan as 12 letters/digits to read out on the phone, e.g.
//! 7K4M-Q2XP-9WRT = Crockford Base32 of 60 bits: features(15) business type(2) last day(12, 0 = lifetime) and a
//! 31-bit check over those + the owner's mobile with a secret shared by the cloud and HoReCa One. Weaker than the
//! signed key (the secret is inside the software), so 5 wrong codes lock the box for 15 minutes.
//! Kind 8 and 9 keys have no end date (lifetime). Without any key a new install runs a 30-day trial of the basic
//! software; installs that were set up before subscriptions keep the basic software (owner rule, Dec 2026).
//! Without a key only the basic software runs: billing, tables and KOT, menu, customers, reports, printing, backups.
//! The business ID is the owner's mobile number, so the same key works on a new PC, and the switched features
//! travel inside every backup (they are settings in the database).

use crate::db::{self, e, Res};
use p256::ecdsa::{signature::Verifier, Signature, VerifyingKey};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use sha2::{Digest, Sha256};

/// Same public keys as HoReCa One (cloud/src/worker.js LIC_PUBKEYS).
const PUBLIC_KEYS: &[&str] = &[
    "BLqTi3yiy2JnNcdhuUtUD4psUtpVU9/SjOOwYqkNLwSgA9I3s86nKT8u1rDhLU4CGzIjWnwdERCdri/jAH7Tttc=",
    "BIaSZabMX2d0YUMVTeNbvQvwWGvewBdIUMBTDu83hyD84V2ursUn7/DNMjWY5yQcQULZ3zgHMuJCTwZol9WrPg0=",
    "BM5bUDY3UM7RlEK5DtWhEq0N3mySWG27xZA3gmkCzNETrSpwrM1GaubNvi0XKGLeBZHPE8HeXlzpFeUBzFS25/M=",
];

/// Feature bits, in key order (never reorder: issued keys depend on it). Without a feature key all are off (basic only).
pub const FEATURES: &[(&str, &str)] = &[
    ("whatsapp", "WhatsApp bills, KOT and reports"),
    ("qr", "QR table ordering"),
    ("tokens", "Token numbers and token TV"),
    ("inventory", "Stock, recipes, suppliers and purchase"),
    ("online", "Zomato / Swiggy orders"),
    ("bookings", "Bookings"),
    ("staff", "Staff and salary"),
    ("outlets", "Multi-outlet view"),
    ("accounts", "Income and expenses"),
    ("banquet", "Banquet halls and events"),
    ("loyalty", "Loyalty points"),
    ("kitchen", "Kitchen display and kitchen stations"),
    ("tally", "Tally and e-invoice export"),
    ("phone", "Phone app and owner app from anywhere"),
    ("agents", "Travel agent commission"),
];

/// Business types a key can set (index = code in the key).
pub const EDITIONS: &[&str] = &["", "retail", "restaurant", "hotel"];

#[derive(Serialize)]
pub struct LicenceInfo {
    /// last day of the plan (e.g. "24 Jan 2027"), '' = no end date
    pub valid_until: String,
    /// days left of the plan or the trial (None = no end date)
    pub days_left: Option<i64>,
    /// billing is stopped: the reason (plan ended, trial over, locked by support, PC date wrong)
    pub blocked: String,
    /// billing-only mode: the plan or trial ended — bills, KOT and print go on, everything else is closed till a new key
    pub limited: String,
    /// a warning to show at the top (plan ends soon, message from support)
    pub warning: String,
    /// running on the free trial (no key yet)
    pub trial: bool,
    /// owner's mobile number: the ID the vendor signs feature keys for
    pub business_id: String,
    pub features: Vec<(String, String, bool)>,
    pub key_applied: bool,
    /// business type from the plan ('' = not set by a key yet)
    pub edition: String,
    /// the business type cannot be changed on this PC (set by the plan, or locked once a key is applied)
    pub edition_locked: bool,
}

fn setting(conn: &Connection, k: &str) -> Res<Option<String>> {
    conn.query_row("SELECT value FROM settings WHERE key=?1", params![k], |r| r.get(0)).optional().map_err(e)
}

/// The business ID = the first owner's mobile number (kept once, so a later number change does not break the key).
pub fn business_id(conn: &Connection) -> Res<String> {
    if let Some(v) = setting(conn, "business_id")?.filter(|v| !v.is_empty()) {
        return Ok(v);
    }
    let phone: Option<String> = conn.query_row("SELECT phone FROM users WHERE role='owner' ORDER BY id LIMIT 1", [], |r| r.get(0)).optional().map_err(e)?;
    let id: String = phone.unwrap_or_default().chars().filter(|c| c.is_ascii_digit()).collect();
    if id.len() == 10 {
        conn.execute("INSERT INTO settings(key, value) VALUES ('business_id', ?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![id]).map_err(e)?;
    }
    Ok(id)
}

/// Bit mask of switched-on features: only what the vendor's key lists (none without a key: basic only).
pub fn mask(conn: &Connection) -> Res<u16> {
    if setting(conn, "feature_key")?.filter(|k| !k.is_empty()).is_none() {
        return Ok(0);
    }
    Ok(setting(conn, "feature_mask")?.and_then(|v| v.parse().ok()).unwrap_or(0))
}

pub fn on(conn: &Connection, feature: &str) -> bool {
    // billing-only mode: no paid feature works until a new key
    if limited(conn) {
        return false;
    }
    // bookings are part of every hotel and restaurant plan (rooms and table reservations)
    if feature == "bookings" && matches!(setting(conn, "edition").ok().flatten().as_deref(), Some("hotel") | Some("restaurant")) {
        return true;
    }
    let bit = FEATURES.iter().position(|f| f.0 == feature).map(|i| 1u16 << i).unwrap_or(0);
    mask(conn).map(|m| m & bit != 0).unwrap_or(false)
}

/// Business type changes are only through the vendor's key once one was applied (the plan is for one business type).
pub fn edition_locked(conn: &Connection) -> bool {
    // owner rule: once the business is set up, only HoReCa One (Super Admin plan key) changes the business type
    key_applied(conn) || conn.query_row("SELECT EXISTS(SELECT 1 FROM users)", [], |r| r.get::<_, bool>(0)).unwrap_or(false)
}

/// The vendor's plan key is on this PC.
pub fn key_applied(conn: &Connection) -> bool {
    setting(conn, "feature_key").ok().flatten().is_some_and(|k| !k.is_empty())
}

/// Errors with a plain message when the client's plan does not include `feature`.
pub fn need(conn: &Connection, feature: &str) -> Res<()> {
    if on(conn, feature) {
        return Ok(());
    }
    let label = FEATURES.iter().find(|f| f.0 == feature).map(|f| f.1).unwrap_or(feature);
    Err(format!("{label} is not in your plan. Contact HoReCa One support to add it."))
}

pub fn info(conn: &Connection) -> Res<LicenceInfo> {
    let m = mask(conn)?;
    let g = gate(conn);
    Ok(LicenceInfo {
        valid_until: g.until.map(day_text).unwrap_or_default(),
        days_left: g.days_left,
        blocked: g.blocked.unwrap_or_default(),
        limited: g.limited.unwrap_or_default(),
        warning: g.warning.unwrap_or_default(),
        trial: g.trial,
        business_id: business_id(conn)?,
        features: FEATURES.iter().enumerate().map(|(i, f)| (f.0.to_string(), f.1.to_string(), m & (1 << i) != 0 || on(conn, f.0))).collect(),
        key_applied: key_applied(conn),
        edition: setting(conn, "feature_edition")?.unwrap_or_default(),
        edition_locked: edition_locked(conn),
    })
}

// ---------------------------------------------------------------- subscription: end date, trial, vendor lock

pub const TRIAL_DAYS: i64 = 30;
const HELP: &str = "HoReCa One support (92772 08955)";

/// Today as a key day (days from 1 Jan 2026, India time).
pub fn today() -> u16 {
    let ist = chrono::Utc::now() + chrono::Duration::minutes(330);
    let start = chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
    (ist.date_naive() - start).num_days().clamp(0, u16::MAX as i64) as u16
}

pub fn day_text(d: u16) -> String {
    (chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap() + chrono::Duration::days(d as i64)).format("%-d %b %Y").to_string()
}

fn put(conn: &Connection, k: &str, v: &str) {
    let _ = conn.execute("INSERT INTO settings(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![k, v]);
}

pub struct Gate {
    pub blocked: Option<String>,
    /// plan / trial ended or PC date set back: billing only (see `limited`)
    pub limited: Option<String>,
    pub warning: Option<String>,
    pub until: Option<u16>,
    pub days_left: Option<i64>,
    pub trial: bool,
}

/// May this PC make bills now? Plan end date, free trial, support's lock / suspend, and a PC date set back.
pub fn gate(conn: &Connection) -> Gate {
    let get = |k: &str| setting(conn, k).ok().flatten().unwrap_or_default();
    let now = today();
    let mut g = Gate { blocked: None, limited: None, warning: None, until: None, days_left: None, trial: false };
    // the date on this PC must not go back (that would stretch a plan or a trial)
    let seen: u16 = get("clock_max").parse().unwrap_or(0);
    if now + 1 < seen {
        g.limited = Some(format!("The date on this PC is behind ({}). Only billing works. Set the correct date and time in Windows.", (chrono::Utc::now() + chrono::Duration::minutes(330)).format("%-d %b %Y")));
        cache(&g);
        return g;
    }
    if now > seen {
        put(conn, "clock_max", &now.to_string());
    }
    // support's switch through the cloud (Super Admin → Lock / Warning / Suspend)
    let lock_msg = get("vendor_lock_msg");
    match get("vendor_lock").as_str() {
        "2" => g.blocked = Some(if lock_msg.is_empty() { format!("HoReCa One is locked by support. Contact {HELP}.") } else { lock_msg.clone() }),
        "1" => g.warning = Some(if lock_msg.is_empty() { format!("Message from {HELP}.") } else { lock_msg.clone() }),
        _ => {}
    }
    if get("vendor_status") == "suspended" {
        g.blocked = Some(format!("This account is suspended. Contact {HELP}."));
    }
    if key_applied(conn) {
        if let Ok(u) = get("feature_until").parse::<u16>() {
            g.until = Some(u);
            let left = u as i64 - now as i64;
            g.days_left = Some(left.max(0));
            if left < 0 {
                g.limited = Some(format!("Your HoReCa One plan ended on {}. Only billing works now; reports and everything else open again with the new key. Renew with {HELP}. Your data is safe.", day_text(u)));
            } else if left <= 7 && g.warning.is_none() {
                g.warning = Some(format!("Your HoReCa One plan ends {} ({}). Renew with {HELP} to keep billing.", if left == 0 { "today".into() } else { format!("in {left} days") }, day_text(u)));
            }
        }
    } else if get("basic_free") != "1" {
        // no key yet: the free trial, counted from the first day this PC ran
        let start: u16 = match get("trial_start").parse() {
            Ok(d) => d,
            Err(_) => {
                put(conn, "trial_start", &now.to_string());
                now
            }
        };
        g.trial = true;
        let left = start as i64 + TRIAL_DAYS - 1 - now as i64;
        g.days_left = Some(left.max(0));
        g.until = Some((start as i64 + TRIAL_DAYS - 1) as u16);
        if left < 0 {
            g.limited = Some(format!("The free trial ended on {}. Only billing works now; reports and everything else open with your plan key. Ask {HELP}. Your data is safe.", day_text(start + TRIAL_DAYS as u16 - 1)));
        } else if left <= 7 && g.warning.is_none() {
            g.warning = Some(format!("Free trial: {} left. Ask {HELP} for your plan key.", if left == 0 { "last day".to_string() } else { format!("{left} days") }));
        }
    }
    cache(&g);
    g
}

// last result of `gate`: billing-only mode, read by every command (refreshed at most every 30 s)
static LIMITED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static LIMITED_AT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn cache(g: &Gate) {
    use std::sync::atomic::Ordering::Relaxed;
    LIMITED.store(g.limited.is_some(), Relaxed);
    LIMITED_AT.store(chrono::Utc::now().timestamp() as u64, Relaxed);
}

/// Billing-only mode now (the plan or trial ended)?
pub fn limited(conn: &Connection) -> bool {
    use std::sync::atomic::Ordering::Relaxed;
    // tests run many databases at once: no shared cache there
    #[cfg(test)]
    if true {
        return gate(conn).limited.is_some();
    }
    if (chrono::Utc::now().timestamp() as u64).saturating_sub(LIMITED_AT.load(Relaxed)) > 30 {
        gate(conn);
    }
    LIMITED.load(Relaxed)
}

/// The last known billing-only state, without the database (when it is busy).
pub fn limited_cached() -> bool {
    LIMITED.load(std::sync::atomic::Ordering::Relaxed)
}

/// Permissions that stay in billing-only mode (every role, the owner too).
pub const LIMITED_PERMS: &[&str] = &["billing", "discount", "due", "kot_cancel", "order_cancel"];

/// Desktop commands that still work in billing-only mode: billing, tables, KOT, printing, front desk check-in /
/// check-out, signing in, the plan key and remote support. Everything else answers with `LIMITED_MSG`.
pub const LIMITED_COMMANDS: &[&str] = &[
    "get_settings", "has_users", "login", "logout", "list_users", "permissions", "licence_info", "apply_feature_key", "check_plan_key",
    "list_items", "next_bill_no", "save_bill", "bill_detail", "find_customer", "save_customer",
    "list_tables", "open_table", "get_order", "add_order_item", "set_line_qty", "set_order_customer", "send_kot", "bill_order", "cancel_order",
    "open_counter_order", "list_running", "kots_after", "list_kots", "latest_kot_no", "counter_kot",
    "list_printers", "print_bill", "print_kot", "print_order", "print_test", "print_preview", "printer_health", "clear_print_queue", "set_printing_paused",
    "list_rooms", "check_in", "check_out", "get_folio", "post_charge", "folio_payment", "check_out_folio", "post_to_room", "room_service_order", "set_room_status",
    "support_start", "support_stop", "support_state", "remote_help", "open_link", "log_error", "cloud_status",
];

pub const LIMITED_MSG: &str = "Your plan has ended: only billing works. Enter the new plan key in Settings → Plan & features (HoReCa One support 92772 08955).";

/// Stops a new bill when the plan does not allow billing now (the reason in plain words).
pub fn billing_allowed(conn: &Connection) -> Res<()> {
    match gate(conn).blocked {
        Some(m) => Err(m),
        None => Ok(()),
    }
}

fn b32(text: &str) -> Option<Vec<u8>> {
    const A: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let mut out = Vec::new();
    let (mut buf, mut bits) = (0u32, 0u32);
    for c in text.chars() {
        buf = (buf << 5) | A.find(c)? as u32;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    Some(out)
}

fn b64(s: &str) -> Option<Vec<u8>> {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::new();
    let (mut buf, mut bits) = (0u32, 0u32);
    for c in s.bytes().filter(|c| *c != b'=') {
        buf = (buf << 6) | A.iter().position(|x| *x == c)? as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// What a genuine key switches on.
#[derive(Debug, PartialEq)]
pub struct Plan {
    pub mask: u16,
    /// '' = the key does not set the business type
    pub edition: &'static str,
    /// last day the plan runs (days from 1 Jan 2026); None = lifetime
    pub until: Option<u16>,
}

/// Checks a feature key against this business and the vendor's public keys.
pub fn verify(key: &str, business_id: &str) -> Res<Plan> {
    #[cfg(test)]
    if let Ok(k) = std::env::var("LICENCE_TEST_PUBKEY") {
        return verify_with(key, business_id, &[k.as_str()]);
    }
    verify_with(key, business_id, PUBLIC_KEYS)
}

fn verify_with(key: &str, business_id: &str, public_keys: &[&str]) -> Res<Plan> {
    let text: String = key.trim().to_uppercase().chars().filter(|c| *c != '-' && !c.is_whitespace()).collect();
    if text.len() != 128 || !text.starts_with("SETU") {
        return Err("This is not a feature key. Check it and try again.".into());
    }
    let raw = b32(&text[4..]).filter(|r| r.len() >= 77).ok_or("This feature key is damaged.")?;
    let (payload, sig) = (&raw[..13], &raw[13..77]);
    if payload[0] != 1 || !(8..=10).contains(&payload[1]) {
        return Err("This key is not a feature key (it may be a licence key).".into());
    }
    let clean: String = business_id.chars().filter(|c| c.is_ascii_digit()).collect();
    if clean.len() != 10 || payload[4..8] != Sha256::digest(clean.as_bytes())[..4] {
        return Err("This feature key is for another business (owner mobile number).".into());
    }
    let sig = Signature::from_slice(sig).map_err(|_| "This feature key is damaged.")?;
    // accept both low-S and high-S signatures (Python cryptography does not normalise)
    let sig = sig.normalize_s().unwrap_or(sig);
    let genuine = public_keys.iter().any(|k| {
        b64(k).and_then(|pk| VerifyingKey::from_sec1_bytes(&pk).ok()).map(|vk| vk.verify(payload, &sig).is_ok()).unwrap_or(false)
    });
    if !genuine {
        return Err("This feature key is not genuine.".into());
    }
    let edition = if payload[1] >= 9 { *EDITIONS.get(payload[8] as usize).ok_or("This feature key is for a newer version. Update HoReCa One.")? } else { "" };
    let until = if payload[1] == 10 { Some(u16::from_be_bytes([payload[9], payload[10]])) } else { None };
    Ok(Plan { mask: u16::from_be_bytes([payload[2], payload[3]]), edition, until })
}

// short code check secret: also in hotel-erp cloud/src/worker.js (SHORT_PEPPER); never change, issued codes depend on it
const SHORT_PEPPER: &str = "a2737c77a73e32e8f7b06eebce476d1f";
const SHORT_ABC: &[u8] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const SHORT_TRIES: i64 = 5;

/// The 12 letters/digits of a short code (O → 0, I / L → 1, U → V), or None when the text is not one.
pub fn short_norm(s: &str) -> Option<String> {
    let t: String = s.trim().to_uppercase().chars().filter(|c| c.is_ascii_alphanumeric())
        .map(|c| match c { 'O' => '0', 'I' | 'L' => '1', 'U' => 'V', x => x }).collect();
    (t.len() == 12).then_some(t)
}

fn short_mac(id: &str, p: u32) -> u32 {
    let mut h = Sha256::new();
    h.update(Sha256::digest(format!("SETU-SHORT-1|{SHORT_PEPPER}").as_bytes()));
    h.update(format!("|{id}|").as_bytes());
    h.update(p.to_be_bytes());
    let d = h.finalize();
    u32::from_be_bytes([d[0], d[1], d[2], d[3]]) >> 1
}

/// Checks a 12-character short code against this business (owner mobile).
pub fn verify_short(code: &str, business_id: &str) -> Res<Plan> {
    let t = short_norm(code).ok_or("This is not a plan code. It has 12 letters and digits, like 7K4M-Q2XP-9WRT.")?;
    let clean: String = business_id.chars().filter(|c| c.is_ascii_digit()).collect();
    if clean.len() != 10 {
        return Err("Set the owner mobile (Business ID) first.".into());
    }
    let mut n: u64 = 0;
    for c in t.bytes() {
        n = (n << 5) | SHORT_ABC.iter().position(|x| *x == c).ok_or("This plan code has a wrong letter.")? as u64;
    }
    let p = (n >> 31) as u32;
    if (n & 0x7fff_ffff) as u32 != short_mac(&clean, p) {
        return Err("This plan code is not right for this business (owner mobile). Check each letter and try again.".into());
    }
    let edition = *EDITIONS.get(((p >> 12) & 3) as usize).unwrap_or(&"");
    let until = p & 0xfff;
    Ok(Plan { mask: ((p >> 14) & 0x7fff) as u16, edition, until: (until != 0).then_some(until as u16) })
}

/// Makes a short code (tests; the cloud makes the real ones the same way).
#[cfg(test)]
pub fn make_short(business_id: &str, mask: u16, edition: u8, until: u16) -> String {
    let p = ((mask as u32 & 0x7fff) << 14) | ((edition as u32 & 3) << 12) | (until as u32 & 0xfff);
    let n = ((p as u64) << 31) | short_mac(business_id, p) as u64;
    let s: String = (0..12).rev().map(|i| SHORT_ABC[((n >> (i * 5)) & 31) as usize] as char).collect();
    format!("{}-{}-{}", &s[..4], &s[4..8], &s[8..])
}

/// Applies a vendor feature key or 12-character plan code (owner only, checked by the caller).
/// Also called by the cloud sync when the vendor sends a key from Super Admin. Sets the business type when the key has one.
pub fn apply(conn: &mut Connection, key: &str) -> Res<LicenceInfo> {
    let id = business_id(conn)?;
    let short = short_norm(key).is_some();
    let plan = if short {
        // short codes are guessable in theory: 5 wrong ones lock this box for 15 minutes
        let now = chrono::Utc::now().timestamp();
        let lock: i64 = setting(conn, "short_lock")?.and_then(|v| v.parse().ok()).unwrap_or(0);
        if lock > now {
            return Err(format!("Too many wrong plan codes. Try again in {} minutes, or paste the long SETU- key.", (lock - now + 59) / 60));
        }
        match verify_short(key, &id) {
            Ok(p) => {
                conn.execute("DELETE FROM settings WHERE key IN ('short_fail', 'short_lock')", []).map_err(e)?;
                p
            }
            Err(err) => {
                let fails: i64 = setting(conn, "short_fail")?.and_then(|v| v.parse().ok()).unwrap_or(0) + 1;
                let (f, l) = if fails >= SHORT_TRIES { (0, now + 15 * 60) } else { (fails, 0) };
                for (k, v) in [("short_fail", f.to_string()), ("short_lock", l.to_string())] {
                    conn.execute("INSERT INTO settings(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![k, v]).map_err(e)?;
                }
                db::audit(conn, "plan_code_wrong", &format!("try {fails}"))?;
                return Err(err);
            }
        }
    } else {
        verify(key, &id)?
    };
    if let Some(u) = plan.until {
        if u < today() {
            return Err(format!("This key ended on {}. Ask HoReCa One support for a new key.", day_text(u)));
        }
    }
    if !plan.edition.is_empty() {
        let now: String = setting(conn, "edition")?.unwrap_or_default();
        if now != plan.edition {
            crate::ops::change_edition(conn, plan.edition)?;
        }
    }
    let until = plan.until.map(|u| u.to_string()).unwrap_or_default();
    let stored = if short { short_norm(key).map(|t| format!("{}-{}-{}", &t[..4], &t[4..8], &t[8..])).unwrap_or_default() } else { key.trim().to_string() };
    for (k, v) in [("feature_key", stored), ("feature_mask", plan.mask.to_string()), ("feature_edition", plan.edition.to_string()), ("feature_until", until)] {
        conn.execute("INSERT INTO settings(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![k, v]).map_err(e)?;
    }
    db::audit(conn, "feature_key_applied", &format!("mask {} {}", plan.mask, plan.edition))?;
    info(conn)
}

/// A key the vendor sent through the cloud: applied when it is new and genuine for this business.
pub fn apply_from_cloud(conn: &mut Connection, key: &str) -> Res<bool> {
    let key = key.trim();
    if key.is_empty() || setting(conn, "feature_key")?.as_deref() == Some(key) {
        return Ok(false);
    }
    apply(conn, key)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::{signature::Signer, SigningKey};

    #[test]
    fn key_from_vendor_tool_verifies() {
        // made by tools/feature_key.py with a throw-away test key pair
        let key = "SETUAEEA-ACLWDHXI-YWWC2AAV-NWMI3F4F-CZPD2EQ2-5ECFOM3L-A4FH3LMZ-7CTDBB4X-SHJ4RORC-EJM5ONU6-DM637TM4-HW3BXDDB-X72AYMTM-VANIBZ5L-OXDITXK2-XLSDCNXQ";
        let m = verify_with(key, "9876543210", &["BIDEANb7pihggR+aKJ1mT/C2mpMZom62pgXz9zwAp0M2E6Ta3vJvHh7rG8wOQMyXwIuJFIzKwXKZpdPVgfGlOYE="]).unwrap();
        assert_eq!(m, Plan { mask: 0b1001, edition: "", until: None }); // whatsapp + inventory
        assert!(verify_with(key, "9000000001", &["BIDEANb7pihggR+aKJ1mT/C2mpMZom62pgXz9zwAp0M2E6Ta3vJvHh7rG8wOQMyXwIuJFIzKwXKZpdPVgfGlOYE="]).is_err());
    }

    #[test]
    fn key_round_trip_and_binding() {
        let sk = SigningKey::from_slice(&[7u8; 32]).unwrap();
        let id = "9876543210";
        let mut payload = vec![1u8, 8, 0, 0b0000_0110];
        payload.extend_from_slice(&Sha256::digest(id.as_bytes())[..4]);
        payload.extend_from_slice(&[9, 9, 9, 1, 2]);
        let sig: Signature = sk.sign(&payload);
        let mut raw = payload.clone();
        raw.extend_from_slice(&sig.to_bytes());
        // base32 encode
        const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
        let (mut s, mut buf, mut bits) = (String::from("SETU"), 0u32, 0u32);
        for b in &raw {
            buf = (buf << 8) | *b as u32;
            bits += 8;
            while bits >= 5 {
                bits -= 5;
                s.push(A[((buf >> bits) & 31) as usize] as char);
            }
        }
        if bits > 0 {
            s.push(A[((buf << (5 - bits)) & 31) as usize] as char);
        }
        assert_eq!(s.len(), 128);
        // a key signed by an unknown private key is refused
        assert!(verify(&s, id).unwrap_err().contains("not genuine"));
        assert!(verify(&s, "9000000001").unwrap_err().contains("another business"));
        assert_eq!(b32("MZXW6"), Some(b"foo".to_vec()));
        assert_eq!(b64("Zm9v"), Some(b"foo".to_vec()));
    }

    fn b64enc(b: &[u8]) -> String {
        const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut s = String::new();
        for c in b.chunks(3) {
            let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
            for i in 0..4 {
                if i <= c.len() { s.push(A[(n >> (18 - 6 * i) & 63) as usize] as char) } else { s.push('=') }
            }
        }
        s
    }

    /// The kind-9 key Super Admin makes: features + business type, bound to the owner's mobile.
    pub(crate) fn make_key(sk: &SigningKey, id: &str, mask: u16, edition: u8) -> String {
        make_key_until(sk, id, mask, edition, None)
    }

    /// Kind 10 when `until` is set: a subscription key with its last day.
    pub(crate) fn make_key_until(sk: &SigningKey, id: &str, mask: u16, edition: u8, until: Option<u16>) -> String {
        let mut payload = vec![1u8, if until.is_some() { 10 } else { 9 }, (mask >> 8) as u8, mask as u8];
        payload.extend_from_slice(&Sha256::digest(id.as_bytes())[..4]);
        match until {
            Some(u) => payload.extend_from_slice(&[edition, (u >> 8) as u8, u as u8, 1, 2]),
            None => payload.extend_from_slice(&[edition, 5, 6, 1, 2]),
        }
        let sig: Signature = sk.sign(&payload);
        let mut raw = payload.clone();
        raw.extend_from_slice(&sig.to_bytes());
        const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
        let (mut s, mut buf, mut bits) = (String::from("SETU"), 0u32, 0u32);
        for b in &raw {
            buf = (buf << 8) | *b as u32;
            bits += 8;
            while bits >= 5 {
                bits -= 5;
                s.push(A[((buf >> bits) & 31) as usize] as char);
            }
        }
        if bits > 0 {
            s.push(A[((buf << (5 - bits)) & 31) as usize] as char);
        }
        s
    }

    /// A key from tools/feature_key.py or Super Admin (KEY, LICENCE_TEST_PUBKEY, expects business 9876543210).
    #[test]
    #[ignore]
    fn env_key_verifies() {
        let p = verify(&std::env::var("KEY").unwrap(), "9876543210").unwrap();
        println!("mask {} edition {} until {:?} = {}", p.mask, p.edition, p.until, p.until.map(day_text).unwrap_or_default());
    }

    #[test]
    fn kind9_sets_features_and_business_type() {
        let sk = SigningKey::from_slice(&[11u8; 32]).unwrap();
        let pk = b64enc(sk.verifying_key().to_encoded_point(false).as_bytes());
        let key = make_key(&sk, "9876543210", 0b10_0000_0000_1001, 3);
        assert_eq!(verify_with(&key, "9876543210", &[pk.as_str()]).unwrap(), Plan { mask: 0b10_0000_0000_1001, edition: "hotel", until: None });
        let bad = make_key(&sk, "9876543210", 1, 7);
        assert!(verify_with(&bad, "9876543210", &[pk.as_str()]).unwrap_err().contains("newer version"));
    }

    #[test]
    fn basic_only_without_key_and_type_locked_with_key() {
        let mut c = Connection::open_in_memory().unwrap();
        db::migrate_for_tests(&c);
        c.execute("DELETE FROM settings WHERE key IN ('feature_key', 'feature_mask')", []).unwrap();
        // no key: nothing extra, business type can still be chosen
        assert_eq!(mask(&c).unwrap(), 0);
        assert!(!on(&c, "whatsapp") && need(&c, "inventory").is_err());
        crate::ops::set_edition(&mut c, "restaurant").unwrap();
        // an old feature_mask without a key does not switch anything on
        c.execute("INSERT INTO settings(key, value) VALUES ('feature_mask', '65535')", []).unwrap();
        assert!(!on(&c, "staff"));
        // a key is on the PC: the owner cannot change the business type any more
        c.execute("INSERT OR REPLACE INTO settings(key, value) VALUES ('feature_key', 'SETU-x'), ('feature_mask', '9')", []).unwrap();
        assert!(on(&c, "whatsapp") && on(&c, "inventory") && !on(&c, "staff"));
        assert!(crate::ops::set_edition(&mut c, "hotel").unwrap_err().contains("HoReCa One plan"));
        assert!(info(&c).unwrap().edition_locked);
    }

    #[test]
    fn subscription_key_trial_and_lock() {
        let sk = SigningKey::from_slice(&[12u8; 32]).unwrap();
        let pk = b64enc(sk.verifying_key().to_encoded_point(false).as_bytes());
        let id = "9876543210";
        let now = today();
        // a kind 10 key carries its last day
        let k = make_key_until(&sk, id, 1, 2, Some(now + 30));
        assert_eq!(verify_with(&k, id, &[pk.as_str()]).unwrap(), Plan { mask: 1, edition: "restaurant", until: Some(now + 30) });

        let c = Connection::open_in_memory().unwrap();
        db::migrate_for_tests(&c);
        // plan with an end date: runs, warns in the last 7 days, stops after
        c.execute("INSERT OR REPLACE INTO settings(key, value) VALUES ('feature_until', ?1)", params![(now + 30).to_string()]).unwrap();
        assert!(billing_allowed(&c).is_ok() && gate(&c).warning.is_none());
        c.execute("UPDATE settings SET value=?1 WHERE key='feature_until'", params![(now + 3).to_string()]).unwrap();
        assert!(billing_allowed(&c).is_ok() && gate(&c).warning.unwrap().contains("in 3 days"));
        c.execute("UPDATE settings SET value=?1 WHERE key='feature_until'", params![(now - 1).to_string()]).unwrap();
        // plan ended: billing goes on, everything else closes (features, every role's other permissions)
        assert!(billing_allowed(&c).is_ok() && gate(&c).limited.unwrap().contains("plan ended"));
        assert!(limited(&c) && !on(&c, "whatsapp"));
        let owner = crate::auth::perms_of(&c, "owner").unwrap();
        assert!(owner.contains(&"billing".to_string()) && !owner.contains(&"reports".to_string()));
        // no end date (old kind 9 key): lifetime
        c.execute("DELETE FROM settings WHERE key='feature_until'", []).unwrap();
        assert!(billing_allowed(&c).is_ok() && gate(&c).until.is_none());
        // the PC date set back stops billing
        c.execute("INSERT OR REPLACE INTO settings(key, value) VALUES ('clock_max', ?1)", params![(now + 5).to_string()]).unwrap();
        assert!(billing_allowed(&c).is_ok() && gate(&c).limited.unwrap().contains("date on this PC"));
        c.execute("DELETE FROM settings WHERE key='clock_max'", []).unwrap();
        // Super Admin: warning keeps billing, lock and suspend stop it
        c.execute("INSERT OR REPLACE INTO settings(key, value) VALUES ('vendor_lock', '1'), ('vendor_lock_msg', 'Please pay')", []).unwrap();
        assert!(billing_allowed(&c).is_ok() && gate(&c).warning.unwrap() == "Please pay");
        c.execute("UPDATE settings SET value='2' WHERE key='vendor_lock'", []).unwrap();
        assert_eq!(billing_allowed(&c).unwrap_err(), "Please pay");
        c.execute("UPDATE settings SET value='0' WHERE key='vendor_lock'", []).unwrap();
        c.execute("INSERT OR REPLACE INTO settings(key, value) VALUES ('vendor_status', 'suspended')", []).unwrap();
        assert!(billing_allowed(&c).unwrap_err().contains("suspended"));
        c.execute("DELETE FROM settings WHERE key='vendor_status'", []).unwrap();
        // no key, new install: 30-day trial from the first day, then billing needs a key
        c.execute("DELETE FROM settings WHERE key IN ('feature_key', 'feature_mask')", []).unwrap();
        let g = gate(&c);
        assert!(g.trial && g.days_left == Some(TRIAL_DAYS - 1) && billing_allowed(&c).is_ok());
        c.execute("UPDATE settings SET value=?1 WHERE key='trial_start'", params![(now - TRIAL_DAYS as u16).to_string()]).unwrap();
        assert!(billing_allowed(&c).is_ok() && gate(&c).limited.unwrap().contains("free trial ended"));
        // a PC set up before subscriptions keeps the basic software
        c.execute("INSERT OR REPLACE INTO settings(key, value) VALUES ('basic_free', '1')", []).unwrap();
        assert!(billing_allowed(&c).is_ok() && !gate(&c).trial);
    }

    #[test]
    fn an_ended_key_is_refused() {
        let mut c = Connection::open_in_memory().unwrap();
        db::migrate_for_tests(&c);
        crate::auth::create_user(&c, "9876543210", "Ravi", "owner", "1234").unwrap();
        let sk = SigningKey::from_slice(&[13u8; 32]).unwrap();
        let k = make_key_until(&sk, "9876543210", 1, 2, Some(today() - 1));
        std::env::set_var("LICENCE_TEST_PUBKEY", b64enc(sk.verifying_key().to_encoded_point(false).as_bytes()));
        let r = apply(&mut c, &k);
        std::env::remove_var("LICENCE_TEST_PUBKEY");
        assert!(r.err().unwrap().contains("ended on"));
    }

    #[test]
    fn existing_install_keeps_basic_after_update() {
        // users exist before migration v28 runs → basic_free
        let c = Connection::open_in_memory().unwrap();
        db::migrate_to_for_tests(&c, 27);
        c.execute("INSERT INTO users(uid, phone, name, role, pin_hash, created_at, updated_at) VALUES ('u1','9876543210','Ravi','owner','x','2026-01-01','2026-01-01')", []).unwrap();
        db::migrate_for_tests(&c);
        assert_eq!(setting(&c, "basic_free").unwrap().as_deref(), Some("1"));
    }

    #[test]
    fn short_code_round_trip_binding_and_lock() {
        let id = "9876543210";
        let code = make_short(id, 0b101, 2, 400);
        assert_eq!(code.len(), 14);
        assert_eq!(verify_short(&code, id).unwrap(), Plan { mask: 0b101, edition: "restaurant", until: Some(400) });
        // spoken / typed loosely: lower case, spaces, O for 0
        assert!(verify_short(&code.to_lowercase().replace('-', " ").replace('0', "o"), id).is_ok());
        assert!(verify_short(&make_short(id, 3, 3, 0), id).unwrap().until.is_none()); // lifetime
        assert!(verify_short(&code, "9000000001").is_err()); // another shop
        let mut bad: Vec<char> = code.chars().collect();
        bad[13] = if bad[13] == 'A' { 'B' } else { 'A' };
        assert!(verify_short(&bad.iter().collect::<String>(), id).is_err());
        // on a PC: applied, and 5 wrong codes lock it
        let mut c = rusqlite::Connection::open_in_memory().unwrap();
        db::migrate_for_tests(&c);
        c.execute("INSERT OR REPLACE INTO settings(key, value) VALUES ('business_id', ?1)", params![id]).unwrap();
        let good = make_short(id, 1, 0, today() + 30);
        assert_eq!(apply(&mut c, &good).unwrap().valid_until.is_empty(), false);
        for _ in 0..5 { assert!(apply(&mut c, "AAAA-AAAA-AAAA").is_err()); }
        assert!(apply(&mut c, &good).err().unwrap().contains("Too many wrong"));
    }
}
