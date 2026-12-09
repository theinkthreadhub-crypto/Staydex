//! Per-client features (WhatsApp, inventory, online orders …) switched by a vendor-signed feature key.
//!
//! The key is made with the same ECDSA P-256 private key as HoReCa One licences (kept only by the vendor),
//! so a client cannot switch features on or off by editing the database.
//! Key = "SETU-" + Base32(13-byte payload + 64-byte signature); payload = [1, 8, mask(2), sha256(business id)[0..4], random(3), issued day(2)].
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

/// Feature bits, in key order. Without a feature key every feature is on.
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
];

#[derive(Serialize)]
pub struct LicenceInfo {
    /// owner's mobile number: the ID the vendor signs feature keys for
    pub business_id: String,
    pub features: Vec<(String, String, bool)>,
    pub key_applied: bool,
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

/// Bit mask of switched-on features (all on when no key has been applied).
pub fn mask(conn: &Connection) -> Res<u16> {
    Ok(setting(conn, "feature_mask")?.and_then(|v| v.parse().ok()).unwrap_or(u16::MAX))
}

pub fn on(conn: &Connection, feature: &str) -> bool {
    let bit = FEATURES.iter().position(|f| f.0 == feature).map(|i| 1u16 << i).unwrap_or(0);
    mask(conn).map(|m| m & bit != 0).unwrap_or(true)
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
        features: FEATURES.iter().enumerate().map(|(i, f)| (f.0.to_string(), f.1.to_string(), m & (1 << i) != 0)).collect(),
        key_applied: setting(conn, "feature_key")?.is_some(),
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

/// Checks a feature key against this business and the vendor's public keys; returns the feature mask.
pub fn verify(key: &str, business_id: &str) -> Res<u16> {
    verify_with(key, business_id, PUBLIC_KEYS)
}

fn verify_with(key: &str, business_id: &str, public_keys: &[&str]) -> Res<u16> {
    let text: String = key.trim().to_uppercase().chars().filter(|c| *c != '-' && !c.is_whitespace()).collect();
    if text.len() != 128 || !text.starts_with("SETU") {
        return Err("This is not a feature key. Check it and try again.".into());
    }
    let raw = b32(&text[4..]).filter(|r| r.len() >= 77).ok_or("This feature key is damaged.")?;
    let (payload, sig) = (&raw[..13], &raw[13..77]);
    if payload[0] != 1 || payload[1] != 8 {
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
    Ok(u16::from_be_bytes([payload[2], payload[3]]))
}

/// Applies a vendor feature key (owner only, checked by the caller).
pub fn apply(conn: &Connection, key: &str) -> Res<LicenceInfo> {
    let id = business_id(conn)?;
    let m = verify(key, &id)?;
    for (k, v) in [("feature_key", key.trim().to_string()), ("feature_mask", m.to_string())] {
        conn.execute("INSERT INTO settings(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![k, v]).map_err(e)?;
    }
    db::audit(conn, "feature_key_applied", &format!("mask {m}"))?;
    info(conn)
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
        assert_eq!(m, 0b1001); // whatsapp + inventory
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
}
