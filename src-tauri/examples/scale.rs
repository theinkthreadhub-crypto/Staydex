//! Load test with 1 crore bills:  cargo run --release --example scale -- <bills> <path>
use rusqlite::params;
use setu_lib::db;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let n: i64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(10_000_000);
    let path = std::path::PathBuf::from(args.get(2).cloned().unwrap_or("/tmp/setu-scale.db".into()));
    let _ = std::fs::remove_file(&path);
    let mut conn = db::open(&path).unwrap();
    db::seed_items(&mut conn).unwrap();
    let customers = ["Walk-in Customer", "Sharma Traders", "Gupta Kirana", "Rohit Verma", "Verma Medical"];
    let modes = ["Cash", "UPI", "Card", "Credit"];

    let t = Instant::now();
    let batch = 100_000;
    let mut done = 0i64;
    while done < n {
        let tx = conn.transaction().unwrap();
        {
            let mut b = tx.prepare_cached("INSERT INTO bills(uid,no,customer,mode,subtotal,discount,gst,round_off,total,day,created_at,synced,updated_at) VALUES (?1,?2,?3,?4,?5,0,?6,0,?7,?8,?9,1,?9)").unwrap();
            let mut l = tx.prepare_cached("INSERT INTO bill_lines(bill_id,item_id,name,qty,price,gst,amount) VALUES (?1,?2,'x',?3,?4,5,?5)").unwrap();
            for i in done..(done + batch).min(n) {
                // bills spread over ~3 years
                let day = chrono::NaiveDate::from_ymd_opt(2024, 1, 1).unwrap() + chrono::Duration::days(i * 1095 / n);
                let d = day.format("%Y-%m-%d").to_string();
                let total = 10_000 + (i * 7919 % 500_000);
                b.execute(params![format!("u{i}"), format!("INV-{:08}", i + 1), customers[(i % 5) as usize], modes[(i % 4) as usize], total, total / 20, total, d, format!("{d}T12:00:00")]).unwrap();
                let id = tx.last_insert_rowid();
                for k in 0..4 {
                    l.execute(params![id, 1 + (i + k) % 10, 1 + k, 5000, 5000 * (1 + k)]).unwrap();
                }
            }
        }
        tx.commit().unwrap();
        done = (done + batch).min(n);
        if done % 1_000_000 == 0 { eprintln!("  {done} bills  ({:.0}s)", t.elapsed().as_secs_f64()); }
    }
    conn.execute("INSERT INTO settings(key,value) VALUES('bill_seq',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![n.to_string()]).unwrap();
    conn.execute_batch("INSERT INTO credit_balances(customer, amount, updated_at) SELECT customer, SUM(total), '2026-12-09' FROM bills WHERE mode='Credit' GROUP BY customer; ANALYZE;").unwrap();
    println!("Inserted {n} bills + {} lines in {:.1}s", n * 4, t.elapsed().as_secs_f64());
    let size = std::fs::metadata(&path).unwrap().len() as f64 / 1e9;
    println!("DB size: {size:.2} GB");

    let time = |label: &str, f: &mut dyn FnMut()| {
        let t = Instant::now();
        f();
        println!("{label:<45} {:>8.2} ms", t.elapsed().as_secs_f64() * 1000.0);
    };
    let item_id: i64 = conn.query_row("SELECT id FROM items LIMIT 1", [], |r| r.get(0)).unwrap();
    time("Save new bill (bill + 3 lines + stock)", &mut || {
        let bill: db::NewBill = serde_json::from_value(serde_json::json!({ "customer": "Test", "mode": "UPI", "discount": 0,
            "lines": [{ "item_id": item_id, "qty": 1 }, { "item_id": item_id + 1, "qty": 2 }, { "item_id": item_id + 2, "qty": 1 }] })).unwrap();
        db::save_bill(&mut conn, bill).unwrap();
    });
    time("Dashboard stats (today, week, credit, mix)", &mut || { db::stats(&conn).unwrap(); });
    time("Recent 50 bills (page 1)", &mut || { db::list_bills(&conn, 50, 0).unwrap(); });
    time("Find bill by number (INV-05000000)", &mut || {
        let _: i64 = conn.query_row("SELECT total FROM bills WHERE no='INV-05000000'", [], |r| r.get(0)).unwrap();
    });
    time("One-day report (2025-06-15)", &mut || {
        let _: (i64, i64) = conn.query_row("SELECT COUNT(*), SUM(total) FROM bills WHERE day='2025-06-15'", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    });
    time("One-month report (June 2025)", &mut || {
        let _: i64 = conn.query_row("SELECT SUM(total) FROM bills WHERE day BETWEEN '2025-06-01' AND '2025-06-30'", [], |r| r.get(0)).unwrap();
    });
    time("Lines of one bill", &mut || {
        let mut st = conn.prepare("SELECT name, qty, amount FROM bill_lines WHERE bill_id = 4321000").unwrap();
        let _ = st.query_map([], |r| r.get::<_, i64>(1)).unwrap().count();
    });
    time("Latest 50 bills of one customer", &mut || {
        let mut st = conn.prepare("SELECT no, total FROM bills WHERE customer='Verma Medical' ORDER BY id DESC LIMIT 50").unwrap();
        let _ = st.query_map([], |r| r.get::<_, String>(0)).unwrap().count();
    });
    time("Daily backup (full DB copy)", &mut || {
        let _ = std::fs::remove_dir_all("/tmp/setu-bk");
        db::daily_backup(&conn, std::path::Path::new("/tmp/setu-bk")).unwrap();
    });
}
