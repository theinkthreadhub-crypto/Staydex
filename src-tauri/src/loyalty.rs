//! Loyalty points: a customer (by mobile number) earns a share of every bill as points, 1 point = ₹1,
//! and can pay part of a later bill with them. Settings → Business: `loyalty_on`, `loyalty_pct` (earn %),
//! `loyalty_min` (points needed before they can be used).
//!
//! Every movement is a row in `loyalty_points` tied to its bill, so an edited bill earns again on its new
//! total and a cancelled or deleted bill takes back what it earned and gives back what it used.

use std::cell::Cell;
use std::collections::HashMap;

use rusqlite::{params, Connection};

use crate::db::{self, e, now_iso, Res};

thread_local! {
    /// Part of the discount of the bill being saved that is points (needs no discount permission).
    pub static REDEEMED: Cell<i64> = const { Cell::new(0) };
}

#[derive(Debug, Clone, Copy)]
pub struct Rules {
    /// percent of the bill total earned as points
    pub pct: f64,
    /// points needed before they can be used
    pub min: i64,
}

pub fn rules(s: &HashMap<String, String>) -> Option<Rules> {
    if s.get("loyalty_on").map(String::as_str) != Some("1") {
        return None;
    }
    let pct = s.get("loyalty_pct").and_then(|v| v.trim().parse::<f64>().ok()).unwrap_or(2.0).clamp(0.0, 50.0);
    let min = s.get("loyalty_min").and_then(|v| v.trim().parse::<i64>().ok()).unwrap_or(100).max(0);
    Some(Rules { pct, min })
}

pub fn balance(conn: &Connection, phone: &str) -> i64 {
    let p = db::phone10(phone);
    if p.is_empty() {
        return 0;
    }
    conn.query_row("SELECT COALESCE(SUM(points),0) FROM loyalty_points WHERE phone=?1", params![p], |r| r.get(0)).unwrap_or(0)
}

/// Checks points the customer wants to use on a bill of `subtotal` paise; returns their value in paise.
pub fn check_redeem(conn: &Connection, phone: &str, points: i64, subtotal: i64) -> Res<i64> {
    if points > 0 && !crate::licence::on(conn, "loyalty") {
        return Err("Loyalty points are not in your plan.".into());
    }
    if points <= 0 {
        return Ok(0);
    }
    let Some(r) = rules(&db::get_settings(conn)?) else {
        return Err("Loyalty points are off (Settings → Business)".into());
    };
    let p = db::phone10(phone);
    if p.is_empty() {
        return Err("Enter the customer's 10-digit mobile number to use points".into());
    }
    let have = balance(conn, &p);
    if have < r.min {
        return Err(format!("Points can be used from {} points; this customer has {have}", r.min));
    }
    if points > have {
        return Err(format!("This customer has only {have} points"));
    }
    if points * 100 > subtotal {
        return Err("Points cannot be more than the bill".into());
    }
    Ok(points * 100)
}

/// Points used on a bill (saved with the bill, in the same transaction).
pub fn record_redeem(tx: &Connection, bill_id: i64, phone: &str, points: i64) -> Res<()> {
    if points <= 0 {
        return Ok(());
    }
    tx.execute(
        "INSERT INTO loyalty_points(phone, bill_id, points, kind, at) VALUES (?1,?2,?3,'redeem',?4)",
        params![db::phone10(phone), bill_id, -points, now_iso()],
    )
    .map_err(e)?;
    Ok(())
}

/// Points earned by a bill (written with the bill body; an edit writes them again).
pub fn record_earn(tx: &Connection, bill_id: i64, phone: &str, total: i64) -> Res<()> {
    if !crate::licence::on(tx, "loyalty") {
        return Ok(());
    }
    let p = db::phone10(phone);
    if p.is_empty() || total <= 0 {
        return Ok(());
    }
    let Some(r) = rules(&db::get_settings(tx)?) else { return Ok(()) };
    let pts = ((total as f64) * r.pct / 100.0 / 100.0).floor() as i64;
    if pts > 0 {
        tx.execute("INSERT INTO loyalty_points(phone, bill_id, points, kind, at) VALUES (?1,?2,?3,'earn',?4)", params![p, bill_id, pts, now_iso()]).map_err(e)?;
    }
    Ok(())
}

/// Bill edited: its earned points go (they are earned again on the new total).
pub fn undo_earn(tx: &Connection, bill_id: i64) -> Res<()> {
    tx.execute("DELETE FROM loyalty_points WHERE bill_id=?1 AND kind='earn'", params![bill_id]).map_err(e)?;
    Ok(())
}

/// Bill cancelled or deleted: earned points go, used points come back.
pub fn undo_all(tx: &Connection, bill_id: i64) -> Res<()> {
    tx.execute("DELETE FROM loyalty_points WHERE bill_id=?1", params![bill_id]).map_err(e)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn earn_redeem_edit_cancel() {
        let mut c = Connection::open_in_memory().unwrap();
        db::migrate_for_tests(&c);
        crate::horeca::seed(&mut c, false).unwrap();
        let id: i64 = c.query_row("SELECT id FROM items WHERE kind='menu' ORDER BY price DESC LIMIT 1", [], |r| r.get(0)).unwrap();
        let bill = |c: &mut Connection, qty: i64, redeem: i64| {
            db::save_bill(c, db::NewBill { redeem, customer: "Asha".into(), phone: Some("9000000033".into()), mode: "Cash".into(), discount: 0, lines: vec![db::NewLine { item_id: id, qty, opts: vec![] }], whatsapp: Some(false), split: vec![], channel: None, day: None })
        };
        let b1 = bill(&mut c, 20, 0).unwrap();
        assert_eq!(balance(&c, "9000000033"), 0, "loyalty off: nothing earned");
        db::save_settings(&mut c, [("loyalty_on".to_string(), "1".to_string()), ("loyalty_pct".to_string(), "5".to_string()), ("loyalty_min".to_string(), "10".to_string())].into()).unwrap();
        db::cancel_bill(&mut c, &b1.no, "test").unwrap();
        let b2 = bill(&mut c, 20, 0).unwrap();
        let earned = b2.total * 5 / 100 / 100;
        assert!(earned > 10);
        assert_eq!(balance(&c, "9000000033"), earned);
        assert!(bill(&mut c, 1, earned + 1).is_err(), "cannot use more than the balance");
        let b3 = bill(&mut c, 20, 10).unwrap();
        assert!(b3.total < b2.total, "10 points off");
        let after = balance(&c, "9000000033");
        assert_eq!(after, earned - 10 + b3.total * 5 / 100 / 100);
        // cancel gives back the 10 points used and takes back what b3 earned
        db::cancel_bill(&mut c, &b3.no, "test").unwrap();
        assert_eq!(balance(&c, "9000000033"), earned);
        // edit re-earns on the new total
        db::edit_bill(&mut c, db::EditBill { no: b2.no.clone(), customer: "Asha".into(), phone: Some("9000000033".into()), mode: "Cash".into(), discount: 0, lines: vec![db::NewLine { item_id: id, qty: 10, opts: vec![] }], split: vec![], reason: "qty".into() }).unwrap();
        let total2: i64 = c.query_row("SELECT total FROM bills WHERE no=?1", params![b2.no], |r| r.get(0)).unwrap();
        assert_eq!(balance(&c, "9000000033"), total2 * 5 / 100 / 100);
    }
}
