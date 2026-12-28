//! Users and login. Login id = mobile number, secret = 4–6 digit PIN (Argon2-hashed).

use crate::db::{self, e, now_iso, uid, Res};
use argon2::password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Serialize, Debug, Clone)]
pub struct User {
    pub id: i64,
    pub phone: String,
    pub name: String,
    pub role: String,
}

/// Role of the signed-in user (owner | manager | cashier); empty when signed out.
static CURRENT_ROLE: Mutex<String> = Mutex::new(String::new());

pub fn current_role() -> String {
    if let Some((_, role)) = AS_USER.with(|a| a.borrow().clone()) {
        return role;
    }
    CURRENT_ROLE.lock().map(|r| r.clone()).unwrap_or_default()
}

thread_local! {
    /// The phone-app user a request runs as (name, role); None = the user signed in on this PC.
    pub static AS_USER: std::cell::RefCell<Option<(String, String)>> = const { std::cell::RefCell::new(None) };
}

/// Runs `f` as a phone-app user, so permissions and the audit log name that person, not the PC's user.
/// Only for synchronous work on one thread (no await inside).
pub fn as_user<T>(name: &str, role: &str, f: impl FnOnce() -> T) -> T {
    AS_USER.with(|a| *a.borrow_mut() = Some((name.to_string(), role.to_string())));
    let out = f();
    AS_USER.with(|a| *a.borrow_mut() = None);
    out
}

/// Checks a mobile number and PIN without signing anyone in on this PC (used by the phone app).
pub fn verify(conn: &Connection, phone: &str, pin: &str) -> Res<User> {
    let phone = normalize_phone(phone)?;
    {
        let mut g = FAILS.lock().map_err(e)?;
        let map = g.get_or_insert_with(HashMap::new);
        if let Some((n, at)) = map.get(&phone) {
            if *n >= 5 && at.elapsed() < Duration::from_secs(300) {
                return Err("Too many wrong PINs. Try again in 5 minutes.".into());
            }
        }
    }
    let row: Option<(i64, String, String, String)> = conn
        .query_row("SELECT id, name, role, pin_hash FROM users WHERE phone=?1 AND active=1", params![phone], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .optional()
        .map_err(e)?;
    let ok = row.as_ref().map(|(_, _, _, h)| PasswordHash::new(h).map(|ph| Argon2::default().verify_password(pin.as_bytes(), &ph).is_ok()).unwrap_or(false)) == Some(true);
    let mut g = FAILS.lock().map_err(e)?;
    let map = g.get_or_insert_with(HashMap::new);
    match row {
        Some((id, name, role, _)) if ok => {
            map.remove(&phone);
            Ok(User { id, phone, name, role })
        }
        _ => {
            let entry = map.entry(phone).or_insert((0, Instant::now()));
            entry.0 += 1;
            entry.1 = Instant::now();
            Err("Wrong mobile number or PIN".into())
        }
    }
}

/// Wrong-PIN counter per phone: 5 failures lock that login for 5 minutes.
static FAILS: Mutex<Option<HashMap<String, (u32, Instant)>>> = Mutex::new(None);

pub fn normalize_phone(p: &str) -> Res<String> {
    let d: String = p.chars().filter(|c| c.is_ascii_digit()).collect();
    let d = if d.len() == 12 && d.starts_with("91") { d[2..].to_string() } else { d };
    if d.len() != 10 || !d.starts_with(['6', '7', '8', '9']) {
        return Err("Enter a valid 10-digit mobile number".into());
    }
    Ok(d)
}

fn check_pin(pin: &str) -> Res<()> {
    if pin.len() < 4 || pin.len() > 6 || !pin.chars().all(|c| c.is_ascii_digit()) {
        return Err("PIN must be 4 to 6 digits".into());
    }
    Ok(())
}

fn hash(pin: &str) -> Res<String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default().hash_password(pin.as_bytes(), &salt).map(|h| h.to_string()).map_err(e)
}

pub fn has_users(conn: &Connection) -> Res<bool> {
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM users WHERE active=1", [], |r| r.get(0)).map_err(e)?;
    Ok(n > 0)
}

pub fn create_user(conn: &Connection, phone: &str, name: &str, role: &str, pin: &str) -> Res<User> {
    let phone = normalize_phone(phone)?;
    check_pin(pin)?;
    if name.trim().is_empty() {
        return Err("Name is required".into());
    }
    if !ROLES.contains(&role) {
        return Err("Invalid role".into());
    }
    let now = now_iso();
    conn.execute(
        "INSERT INTO users(uid, phone, name, role, pin_hash, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?6)",
        params![uid(), phone, name.trim(), role, hash(pin)?, now],
    )
    .map_err(|err| if err.to_string().contains("UNIQUE") { "This mobile number already has a login".to_string() } else { err.to_string() })?;
    db::audit(conn, "user_created", &format!("{} ({role})", name.trim()))?;
    Ok(User { id: conn.last_insert_rowid(), phone, name: name.trim().into(), role: role.into() })
}

pub fn login(conn: &Connection, phone: &str, pin: &str) -> Res<User> {
    let phone = normalize_phone(phone)?;
    {
        let mut g = FAILS.lock().map_err(e)?;
        let map = g.get_or_insert_with(HashMap::new);
        if let Some((n, at)) = map.get(&phone) {
            if *n >= 5 && at.elapsed() < Duration::from_secs(300) {
                return Err("Too many wrong PINs. Try again in 5 minutes.".into());
            }
        }
    }
    let row: Option<(i64, String, String, String)> = conn
        .query_row("SELECT id, name, role, pin_hash FROM users WHERE phone=?1 AND active=1", params![phone], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })
        .optional()
        .map_err(e)?;
    let ok = row.as_ref().map(|(_, _, _, h)| {
        PasswordHash::new(h).map(|ph| Argon2::default().verify_password(pin.as_bytes(), &ph).is_ok()).unwrap_or(false)
    });
    let mut g = FAILS.lock().map_err(e)?;
    let map = g.get_or_insert_with(HashMap::new);
    match (row, ok) {
        (Some((id, name, role, _)), Some(true)) => {
            map.remove(&phone);
            drop(g);
            if let Ok(mut u) = db::CURRENT_USER.lock() {
                *u = name.clone();
            }
            if let Ok(mut r) = CURRENT_ROLE.lock() {
                *r = role.clone();
            }
            db::audit(conn, "login", &name)?;
            Ok(User { id, phone, name, role })
        }
        _ => {
            let entry = map.entry(phone).or_insert((0, Instant::now()));
            entry.0 += 1;
            entry.1 = Instant::now();
            Err("Wrong mobile number or PIN".into())
        }
    }
}

pub fn logout() {
    if let Ok(mut u) = db::CURRENT_USER.lock() {
        u.clear();
    }
    if let Ok(mut r) = CURRENT_ROLE.lock() {
        r.clear();
    }
}

pub fn list_users(conn: &Connection) -> Res<Vec<User>> {
    let mut st = conn.prepare("SELECT id, phone, name, role FROM users WHERE active=1 ORDER BY id").map_err(e)?;
    let rows = st
        .query_map([], |r| Ok(User { id: r.get(0)?, phone: r.get(1)?, name: r.get(2)?, role: r.get(3)? }))
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    Ok(rows)
}

pub fn remove_user(conn: &Connection, id: i64) -> Res<()> {
    let owners: i64 = conn.query_row("SELECT COUNT(*) FROM users WHERE role='owner' AND active=1 AND id<>?1", params![id], |r| r.get(0)).map_err(e)?;
    let role: String = conn.query_row("SELECT role FROM users WHERE id=?1", params![id], |r| r.get(0)).map_err(e)?;
    if role == "owner" && owners == 0 {
        return Err("At least one owner is required".into());
    }
    conn.execute("UPDATE users SET active=0, updated_at=?1 WHERE id=?2", params![now_iso(), id]).map_err(e)?;
    db::audit(conn, "user_removed", &id.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_by_phone_and_pin() {
        let c = Connection::open_in_memory().unwrap();
        db::migrate_for_tests(&c);
        assert!(!has_users(&c).unwrap());
        create_user(&c, "+91 98765 43210", "Ramesh", "owner", "1234").unwrap();
        assert!(create_user(&c, "9876543210", "Dup", "cashier", "1111").is_err());
        assert!(create_user(&c, "12345", "Bad", "cashier", "1111").is_err());
        assert!(login(&c, "9876543210", "0000").is_err());
        let u = login(&c, "98765-43210", "1234").unwrap();
        assert_eq!(u.role, "owner");
        assert_eq!(db::current_user(), "Ramesh");
        for _ in 0..5 {
            let _ = login(&c, "9876543210", "9999");
        }
        assert!(login(&c, "9876543210", "1234").unwrap_err().contains("Too many"));
    }
}

// ---------------------------------------------------------------- roles and permissions

/// All roles. The owner can always do everything.
pub const ROLES: &[&str] = &["owner", "manager", "cashier", "waiter"];

/// Every permission: (key, what it allows).
pub const PERMS: &[(&str, &str)] = &[
    ("billing", "Make and settle bills"),
    ("discount", "Give discount"),
    ("due", "Give due (credit)"),
    ("kot_cancel", "Remove items after KOT"),
    ("order_cancel", "Cancel a running table order"),
    ("bill_edit", "Edit a saved bill"),
    ("bill_cancel", "Cancel a saved bill"),
    ("bill_delete", "Delete a wrong bill"),
    ("bill_date", "Bill on an earlier or later date"),
    ("reprint", "Reprint / download bills"),
    ("reports", "Reports and Day Book"),
    ("customers", "Customers and dues"),
    ("bookings", "Bookings"),
    ("accounts", "Income and expenses"),
    ("staff", "Staff and salary"),
    ("menu", "Menu and prices"),
    ("settings", "Settings and backup"),
];

/// Starting permissions per role (the owner changes them in Settings → Users).
pub fn default_perms(role: &str) -> Vec<&'static str> {
    match role {
        "owner" => PERMS.iter().map(|p| p.0).collect(),
        "manager" => vec!["billing", "bill_date", "discount", "due", "kot_cancel", "order_cancel", "bill_edit", "bill_cancel", "reprint", "reports", "customers", "bookings", "accounts", "staff", "menu"],
        "cashier" => vec!["billing", "discount", "due", "reprint", "customers", "bookings"],
        "waiter" => vec![],
        _ => vec![],
    }
}

/// Permissions of a role: saved list (settings key perm_<role>) or the defaults.
pub fn perms_of(conn: &Connection, role: &str) -> Res<Vec<String>> {
    let all = perms_saved(conn, role)?;
    // billing-only mode (plan or trial ended): every role, the owner too, keeps only billing
    if crate::licence::limited(conn) {
        return Ok(all.into_iter().filter(|p| crate::licence::LIMITED_PERMS.contains(&p.as_str())).collect());
    }
    Ok(all)
}

fn perms_saved(conn: &Connection, role: &str) -> Res<Vec<String>> {
    if role == "owner" {
        return Ok(PERMS.iter().map(|p| p.0.to_string()).collect());
    }
    let saved: Option<String> = conn
        .query_row("SELECT value FROM settings WHERE key = ?1", params![format!("perm_{role}")], |r| r.get(0))
        .optional()
        .map_err(e)?;
    Ok(match saved {
        Some(v) => v.split(',').map(str::trim).filter(|k| PERMS.iter().any(|p| p.0 == *k)).map(String::from).collect(),
        None => default_perms(role).into_iter().map(String::from).collect(),
    })
}

/// Errors unless the signed-in user's role has `perm`.
pub fn can(conn: &Connection, perm: &str) -> Res<()> {
    let role = current_role();
    #[cfg(test)]
    if role.is_empty() {
        return Ok(());
    }
    if perms_of(conn, &role)?.iter().any(|p| p == perm) {
        return Ok(());
    }
    let what = PERMS.iter().find(|p| p.0 == perm).map(|p| p.1).unwrap_or(perm);
    Err(format!("Your role ({role}) is not allowed: {what}. Ask the owner."))
}

/// Saves a role's permissions (owner only, checked by the caller).
pub fn set_perms(conn: &Connection, role: &str, perms: &[String]) -> Res<()> {
    if role == "owner" || !ROLES.contains(&role) {
        return Err("The owner always has every permission".into());
    }
    let list: Vec<&str> = perms.iter().map(String::as_str).filter(|k| PERMS.iter().any(|p| p.0 == *k)).collect();
    conn.execute(
        "INSERT INTO settings(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![format!("perm_{role}"), list.join(",")],
    )
    .map_err(e)?;
    db::audit(conn, "permissions_changed", &format!("{role}: {}", list.join(",")))
}
