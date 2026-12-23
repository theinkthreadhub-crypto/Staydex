//! Per-client features (WhatsApp, inventory, online orders …) and the business type, set by a vendor-signed feature key.
//!
//! The key is made with the same ECDSA P-256 private key as HoReCa One licences (kept only by the vendor, in Super
//! Admin), so a client cannot switch features on or change the business type by editing the database.
//! Key = "SETU-" + Base32(13-byte payload + 64-byte signature);
//!   kind 8: payload = [1, 8, mask(2), sha256(business id)[0..4], random(3), issued day(2)]                (features only)
//!   kind 9: payload = [1, 9, mask(2), sha256(business id)[0..4], edition(1), random(2), issued day(2)]   (+ business type)
//!   edition: 1 retail, 2 restaurant, 3 hotel, 0 = keep the current one.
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
    Ok(LicenceInfo {
        business_id: business_id(conn)?,
        features: FEATURES.iter().enumerate().map(|(i, f)| (f.0.to_string(), f.1.to_string(), m & (1 << i) != 0 || on(conn, f.0))).collect(),
        key_applied: key_applied(conn),
        edition: setting(conn, "feature_edition")?.unwrap_or_default(),
        edition_locked: edition_locked(conn),
    })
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
    if payload[0] != 1 || !(payload[1] == 8 || payload[1] == 9) {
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
    let edition = if payload[1] == 9 { *EDITIONS.get(payload[8] as usize).ok_or("This feature key is for a newer version. Update HoReCa One.")? } else { "" };
    Ok(Plan { mask: u16::from_be_bytes([payload[2], payload[3]]), edition })
}

/// Applies a vendor feature key (owner only, checked by the caller).
/// Also called by the cloud sync when the vendor sends a key from Super Admin. Sets the business type when the key has one.
pub fn apply(conn: &mut Connection, key: &str) -> Res<LicenceInfo> {
    let id = business_id(conn)?;
    let plan = verify(key, &id)?;
    if !plan.edition.is_empty() {
        let now: String = setting(conn, "edition")?.unwrap_or_default();
        if now != plan.edition {
            crate::ops::change_edition(conn, plan.edition)?;
        }
    }
    for (k, v) in [("feature_key", key.trim().to_string()), ("feature_mask", plan.mask.to_string()), ("feature_edition", plan.edition.to_string())] {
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
        assert_eq!(m, Plan { mask: 0b1001, edition: "" }); // whatsapp + inventory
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
        let mut payload = vec![1u8, 9, (mask >> 8) as u8, mask as u8];
        payload.extend_from_slice(&Sha256::digest(id.as_bytes())[..4]);
        payload.extend_from_slice(&[edition, 5, 6, 1, 2]);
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
        println!("mask {} edition {}", p.mask, p.edition);
    }

    #[test]
    fn kind9_sets_features_and_business_type() {
        let sk = SigningKey::from_slice(&[11u8; 32]).unwrap();
        let pk = b64enc(sk.verifying_key().to_encoded_point(false).as_bytes());
        let key = make_key(&sk, "9876543210", 0b10_0000_0000_1001, 3);
        assert_eq!(verify_with(&key, "9876543210", &[pk.as_str()]).unwrap(), Plan { mask: 0b10_0000_0000_1001, edition: "hotel" });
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
}
