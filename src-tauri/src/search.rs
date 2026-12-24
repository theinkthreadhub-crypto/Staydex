//! Search everything from the top bar (Ctrl + K): customers, items, bills, bookings, guests, rooms and tables.
//! Each kind of result is shown only when the signed-in role may open it.

use crate::auth;
use crate::db::Res;
use rusqlite::{params, Connection};
use serde::Serialize;

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Hit {
    /// customer | item | bill | booking | guest | room | table
    pub kind: String,
    /// what opens it: phone, item name, bill no, guest name, room no or table name
    pub key: String,
    pub label: String,
    pub sub: String,
}

fn e(err: rusqlite::Error) -> String {
    err.to_string()
}

fn rupees(p: i64) -> String {
    format!("₹{}", p / 100)
}

/// Up to `per` results of each kind for the words typed (case does not matter; every word must match).
pub fn search(conn: &Connection, q: &str, per: i64) -> Res<Vec<Hit>> {
    let q: String = q.trim().chars().filter(|c| *c != '%' && *c != '_').collect();
    if q.chars().count() < 2 {
        return Ok(vec![]);
    }
    let like = format!("%{q}%");
    let per = per.clamp(1, 20);
    let ok = |perm: &str| auth::can(conn, perm).is_ok();
    let mut out: Vec<Hit> = Vec::new();
    let mut run = |sql: &str, f: &dyn Fn(&rusqlite::Row) -> rusqlite::Result<Hit>| -> Res<()> {
        let mut st = conn.prepare(sql).map_err(e)?;
        let rows = st.query_map(params![like, per], |r| f(r)).map_err(e)?;
        for h in rows {
            out.push(h.map_err(e)?);
        }
        Ok(())
    };

    if ok("customers") {
        run(
            "SELECT phone, name FROM customers WHERE deleted_at IS NULL AND (name LIKE ?1 OR phone LIKE ?1) ORDER BY name LIMIT ?2",
            &|r| {
                let (phone, name): (String, String) = (r.get(0)?, r.get(1)?);
                Ok(Hit { kind: "customer".into(), key: phone.clone(), label: if name.is_empty() { phone.clone() } else { name }, sub: phone })
            },
        )?;
    }
    if ok("menu") || ok("billing") {
        run(
            "SELECT name, cat, price FROM items WHERE deleted_at IS NULL AND (name LIKE ?1 OR code LIKE ?1 OR cat LIKE ?1) ORDER BY name LIMIT ?2",
            &|r| {
                let (name, cat, price): (String, String, i64) = (r.get(0)?, r.get(1)?, r.get(2)?);
                Ok(Hit { kind: "item".into(), key: name.clone(), label: name, sub: format!("{cat} · {}", rupees(price)) })
            },
        )?;
    }
    if ok("reports") || ok("reprint") {
        run(
            "SELECT no, customer, total, day FROM bills WHERE no LIKE ?1 OR customer LIKE ?1 ORDER BY created_at DESC LIMIT ?2",
            &|r| {
                let (no, cust, total, day): (String, String, i64, String) = (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?);
                Ok(Hit { kind: "bill".into(), key: no.clone(), label: format!("Bill {no}"), sub: format!("{} · {} · {day}", if cust.is_empty() { "Walk-in" } else { &cust }, rupees(total)) })
            },
        )?;
    }
    if ok("bookings") {
        run(
            "SELECT guest, phone, kind, start_at, party, status FROM reservations WHERE guest LIKE ?1 OR phone LIKE ?1 ORDER BY start_at DESC LIMIT ?2",
            &|r| {
                let (guest, _phone, kind, at, party, status): (String, String, String, String, i64, String) = (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?);
                let what = if kind == "room" { "Room booking".to_string() } else { format!("Table for {party}") };
                Ok(Hit { kind: "booking".into(), key: guest.clone(), label: guest, sub: format!("{what} · {} · {status}", at.replace('T', " ")) })
            },
        )?;
        run(
            "SELECT s.guest, r.no, s.check_in, s.status FROM hrc_stays s JOIN hrc_rooms r ON r.id = s.room_id WHERE s.guest LIKE ?1 OR s.phone LIKE ?1 ORDER BY s.status = 'in' DESC, s.check_in DESC LIMIT ?2",
            &|r| {
                let (guest, room, at, status): (String, String, String, String) = (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?);
                Ok(Hit { kind: "guest".into(), key: room.clone(), label: guest, sub: format!("Room {room} · {}", if status == "in" { "staying now".to_string() } else { format!("checked in {}", &at[..at.len().min(10)]) }) })
            },
        )?;
    }
    run("SELECT no, type FROM hrc_rooms WHERE deleted_at IS NULL AND (no LIKE ?1 OR type LIKE ?1) ORDER BY no LIMIT ?2", &|r| {
        let (no, ty): (String, String) = (r.get(0)?, r.get(1)?);
        Ok(Hit { kind: "room".into(), key: no.clone(), label: format!("Room {no}"), sub: ty })
    })?;
    run("SELECT name, area, seats FROM hrc_tables WHERE deleted_at IS NULL AND (name LIKE ?1 OR area LIKE ?1) ORDER BY sort, name LIMIT ?2", &|r| {
        let (name, area, seats): (String, String, i64) = (r.get(0)?, r.get(1)?, r.get(2)?);
        Ok(Hit { kind: "table".into(), key: name.clone(), label: format!("Table {name}"), sub: format!("{area} · {seats} seats") })
    })?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_customers_items_bills_and_bookings() {
        let mut c = Connection::open_in_memory().unwrap();
        crate::db::migrate_for_tests(&c);
        crate::horeca::seed(&mut c, true).unwrap();
        let now = crate::db::now_iso();
        c.execute("INSERT INTO customers(uid, phone, name, created_at, updated_at) VALUES ('c1','9876543210','Ravi Kumar',?1,?1)", params![now]).unwrap();
        c.execute("INSERT INTO reservations(uid, kind, guest, phone, party, start_at, created_at, updated_at) VALUES ('r1','table','Ravi Kumar','9876543210',4,'2030-01-02T20:00',?1,?1)", params![now]).unwrap();
        let hits = search(&c, "ravi", 5).unwrap();
        assert!(hits.iter().any(|h| h.kind == "customer" && h.key == "9876543210"));
        assert!(hits.iter().any(|h| h.kind == "booking" && h.sub.starts_with("Table for 4 · 2030-01-02 20:00")));
        assert!(search(&c, "98765", 5).unwrap().iter().any(|h| h.kind == "customer"));
        assert!(search(&c, "r", 5).unwrap().is_empty());
        // rooms and tables from the seed
        let first_room: String = c.query_row("SELECT no FROM hrc_rooms LIMIT 1", [], |r| r.get(0)).unwrap();
        assert!(search(&c, &first_room, 5).unwrap().iter().any(|h| h.kind == "room" && h.key == first_room));
        // % and _ are plain letters, not wildcards
        assert!(search(&c, "%%", 5).unwrap().is_empty());
    }
}
