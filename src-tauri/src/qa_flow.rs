//! QA: one restaurant day end to end on a real database — counter bill, counter KOT that runs until billed,
//! table order, cancelled order and bill, then the day book and bill register must agree to the paisa.
#![cfg(test)]

use crate::{db, horeca, reports};
use rusqlite::{params, Connection};

fn setup() -> Connection {
    let mut c = Connection::open_in_memory().unwrap();
    db::migrate_for_tests(&c);
    horeca::seed(&mut c, true).unwrap();
    c
}

fn items(c: &Connection) -> (i64, i64) {
    let v: Vec<i64> = c
        .prepare("SELECT id FROM items WHERE deleted_at IS NULL AND price > 0 ORDER BY id LIMIT 2").unwrap()
        .query_map([], |r| r.get(0)).unwrap().map(|x| x.unwrap()).collect();
    (v[0], v[1])
}

fn line(item_id: i64, qty: i64) -> db::NewLine {
    db::NewLine { item_id, qty, opts: vec![] }
}

fn bill_total(c: &Connection, no: &str) -> i64 {
    c.query_row("SELECT total FROM bills WHERE no=?1", params![no], |r| r.get(0)).unwrap()
}

#[test]
fn a_full_restaurant_day_adds_up() {
    let mut c = setup();
    let (a, b) = items(&c);

    // 1. counter: pay now
    let direct = db::save_bill(&mut c, db::NewBill {
        customer: "Walk-in Customer".into(), phone: None, mode: "Cash".into(), discount: 0,
        lines: vec![line(a, 2), line(b, 1)], split: vec![], whatsapp: Some(false), channel: None, day: None, redeem: 0,
    }).unwrap();
    assert!(direct.total > 0);

    // 2. counter: KOT first (lassi…), the order runs until billed
    let (kot, _) = horeca::counter_kot(&mut c, &[line(a, 1)], "Ravi").unwrap();
    let order = horeca::open_counter_order(&mut c, "Ravi", "", &[line(a, 1)], &[line(a, 1)], Some(kot.no)).unwrap();
    let run = horeca::list_running(&c).unwrap();
    let r = run.iter().find(|r| r.order_id == order).expect("counter KOT shows in Running");
    assert_eq!((r.kind.as_str(), r.unsent, r.name.as_str()), ("counter", 0, "Ravi"));
    // the kitchen must not get the first KOT twice
    assert!(horeca::send_kot(&mut c, order).unwrap().is_none());
    // he orders more: one more KOT with only the new item
    horeca::add_item(&mut c, order, b, 2, "", &[]).unwrap();
    let k2 = horeca::send_kot(&mut c, order).unwrap().expect("second KOT");
    assert_eq!(k2.lines.len(), 1);
    assert!(k2.no > kot.no);
    let amount = horeca::list_running(&c).unwrap().into_iter().find(|r| r.order_id == order).unwrap().amount;
    // settle from Running
    let settled = horeca::bill_order(&mut c, horeca::BillOrderInput {
        order_id: order, mode: "UPI".into(), discount: 0, customer: "Ravi".into(), phone: String::new(), split: vec![], whatsapp: Some(false), redeem: 0,
    }).unwrap();
    assert_eq!(settled.total, amount, "bill = Running amount");
    assert!(horeca::list_running(&c).unwrap().iter().all(|r| r.order_id != order), "billed order leaves Running");

    // 3. table with a discount
    let t: i64 = c.query_row("SELECT id FROM hrc_tables WHERE area != 'Parcel' ORDER BY sort LIMIT 1", [], |r| r.get(0)).unwrap();
    let to = horeca::open_table(&mut c, t, 3).unwrap();
    horeca::add_item(&mut c, to, a, 3, "less spicy", &[]).unwrap();
    horeca::send_kot(&mut c, to).unwrap().unwrap();
    let before = horeca::list_running(&c).unwrap().into_iter().find(|r| r.order_id == to).unwrap().amount;
    let tb = horeca::bill_order(&mut c, horeca::BillOrderInput {
        order_id: to, mode: "Card".into(), discount: 1000, customer: String::new(), phone: String::new(), split: vec![], whatsapp: Some(false), redeem: 0,
    }).unwrap();
    assert!(tb.total < before && tb.total > 0, "discount lowers the table bill");

    // 4. an order cancelled before billing (reason needed) and a cancelled bill
    let t2: i64 = c.query_row("SELECT id FROM hrc_tables WHERE area != 'Parcel' ORDER BY sort LIMIT 1 OFFSET 1", [], |r| r.get(0)).unwrap();
    let co = horeca::open_table(&mut c, t2, 1).unwrap();
    horeca::add_item(&mut c, co, b, 1, "", &[]).unwrap();
    assert!(horeca::cancel_order(&mut c, co, "").is_err(), "cancel needs a reason");
    horeca::cancel_order(&mut c, co, "Guest left").unwrap();
    assert!(horeca::list_running(&c).unwrap().iter().all(|r| r.order_id != co));
    let gone = db::save_bill(&mut c, db::NewBill {
        customer: "Walk-in Customer".into(), phone: None, mode: "Cash".into(), discount: 0,
        lines: vec![line(b, 1)], split: vec![], whatsapp: Some(false), channel: None, day: None, redeem: 0,
    }).unwrap();
    assert!(db::cancel_bill(&mut c, &gone.no, "").is_err(), "cancel needs a reason");
    db::cancel_bill(&mut c, &gone.no, "Wrong item").unwrap();

    // 5. the day: every number agrees
    let day: String = c.query_row("SELECT substr(created_at,1,10) FROM bills WHERE no=?1", params![direct.no], |r| r.get(0)).unwrap();
    let good = [direct.total, settled.total, tb.total];
    for (no, t) in [(&direct.no, direct.total), (&settled.no, settled.total), (&tb.no, tb.total)] {
        assert_eq!(bill_total(&c, no), t);
    }
    let book = reports::day_book(&c, &day, &day).unwrap();
    assert_eq!(book.bills, 3, "cancelled bill not counted");
    assert_eq!(book.sales, good.iter().sum::<i64>(), "day book sales");
    assert_eq!(book.by_mode.iter().map(|m| m.2).sum::<i64>(), book.sales, "cash + upi + card = sales");
    assert!(book.kots >= 3 && book.cancelled_orders >= 1);
    let reg = reports::register_summary(&c, &day, &day, "", "", "").unwrap();
    assert_eq!((reg.bills, reg.total), (3, book.sales), "bill register = day book");
    assert_eq!(reg.cancelled.0, 1);
    let s = db::stats(&c).unwrap();
    assert_eq!((s.today_bills, s.today_sales), (3, book.sales), "dashboard = day book");
    // bill numbers never repeat
    let dup: i64 = c.query_row("SELECT COUNT(*) - COUNT(DISTINCT no) FROM bills", [], |r| r.get(0)).unwrap();
    assert_eq!(dup, 0);
}
