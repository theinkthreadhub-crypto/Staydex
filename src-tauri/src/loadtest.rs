//! 10-year load test (run by hand, not in CI):
//!   LOADTEST_DIR=/tmp/lt LOADTEST_PER_DAY=300 cargo test --release --lib loadtest -- --ignored --nocapture
//!
//! 1. Plays one busy day through the real code (tables, KOTs, counter bills, customers, WhatsApp queue).
//! 2. Copies that day back over the past 10 years with SQL, so every table grows the way real use makes it grow.
//! 3. Times the screens people use every day on the 10-year database, and saves new bills on it.

#![cfg(test)]

use crate::db::{self, NewBill, NewLine};
use crate::{horeca, reports};
use rusqlite::{params, Connection};
use std::time::Instant;

fn rng(seed: &mut u64) -> u64 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    *seed
}

/// One bill the way a restaurant makes it: a table order (KOT, bill) or a counter bill.
fn one_bill(c: &mut Connection, s: &mut u64, menu: &[i64], tables: &[i64], customers: u64) {
    let n_lines = 1 + (rng(s) % 6) as usize;
    let lines: Vec<NewLine> = (0..n_lines)
        .map(|_| NewLine { item_id: menu[(rng(s) % menu.len() as u64) as usize], qty: 1 + (rng(s) % 3) as i64, opts: vec![] })
        .collect();
    let with_phone = rng(s) % 10 < 4;
    let phone = if with_phone { format!("9{:09}", rng(s) % customers) } else { String::new() };
    let customer = if with_phone { format!("Guest {}", &phone[6..]) } else { "Walk-in Customer".into() };
    let mode = ["Cash", "UPI", "UPI", "Card", "Cash", "UPI"][(rng(s) % 6) as usize].to_string();
    if rng(s) % 10 < 7 {
        let t = tables[(rng(s) % tables.len() as u64) as usize];
        let order = horeca::open_table(c, t, 2).unwrap();
        for l in &lines {
            horeca::add_item(c, order, l.item_id, l.qty, "", &[]).unwrap();
        }
        horeca::send_kot(c, order).unwrap();
        horeca::bill_order(c, horeca::BillOrderInput { order_id: order, mode, discount: 0, customer, phone, split: vec![], whatsapp: Some(with_phone), redeem: 0 }).unwrap();
    } else {
        db::save_bill(c, NewBill { customer, phone: Some(phone), mode, discount: 0, lines, split: vec![], whatsapp: Some(with_phone), channel: None, day: None, redeem: 0 }).unwrap();
    }
}

fn counts(c: &Connection) -> Vec<(String, i64)> {
    let names: Vec<String> = c
        .prepare("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(|r| r.unwrap())
        .collect();
    names.into_iter().map(|n| { let k: i64 = c.query_row(&format!("SELECT COUNT(*) FROM \"{n}\""), [], |r| r.get(0)).unwrap(); (n, k) }).filter(|(_, k)| *k > 0).collect()
}

fn time<T>(label: &str, f: impl FnOnce() -> T) -> T {
    let t = Instant::now();
    let r = f();
    println!("  {:<46} {:>8.1} ms", label, t.elapsed().as_secs_f64() * 1000.0);
    r
}

#[test]
#[ignore]
fn ten_years() {
    let dir = std::path::PathBuf::from(std::env::var("LOADTEST_DIR").unwrap_or("/tmp/loadtest".into()));
    let per_day: usize = std::env::var("LOADTEST_PER_DAY").ok().and_then(|v| v.parse().ok()).unwrap_or(300);
    let years: i64 = std::env::var("LOADTEST_YEARS").ok().and_then(|v| v.parse().ok()).unwrap_or(10);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("horeca.db");
    let mut c = db::open(&path).unwrap();
    db::migrate_for_tests(&c);
    c.execute("INSERT OR REPLACE INTO settings(key, value) VALUES ('edition','restaurant'), ('bill_fy','1'), ('shop_name','Load Test')", []).unwrap();
    horeca::seed(&mut c, false).unwrap();
    // a 120-dish menu and 30 tables, like a big restaurant
    for k in 0..100 {
        c.execute("INSERT INTO items(uid, code, name, cat, price, gst, stock, kind, veg, track_stock, updated_at) VALUES (?1,?2,?3,'Main Course',?4,5,0,'menu',1,0,?5)",
            params![db::uid(), format!("L{k:03}"), format!("Dish number {k}"), 10000 + k * 300, db::now_iso()]).unwrap();
    }
    for k in 0..24 {
        horeca::add_table(&c, &format!("T{}", 10 + k), "Hall", 4).unwrap();
    }
    let menu: Vec<i64> = c.prepare("SELECT id FROM items WHERE kind='menu' AND deleted_at IS NULL").unwrap().query_map([], |r| r.get(0)).unwrap().map(|r| r.unwrap()).collect();
    let tables: Vec<i64> = c.prepare("SELECT id FROM hrc_tables").unwrap().query_map([], |r| r.get(0)).unwrap().map(|r| r.unwrap()).collect();

    // ---- 1. one real day
    let mut s = 0x9E3779B97F4A7C15u64;
    let t = Instant::now();
    for _ in 0..per_day {
        one_bill(&mut c, &mut s, &menu, &tables, 20000);
    }
    let day_ms = t.elapsed().as_secs_f64() * 1000.0;
    println!("\nOne day through the real code: {per_day} bills in {:.0} ms ({:.2} ms a bill)", day_ms, day_ms / per_day as f64);
    let today = db::bill_day();
    println!("Rows made by one day:");
    let day_counts = counts(&c);
    for (n, k) in &day_counts {
        println!("  {n:<22} {k}");
    }
    c.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);").unwrap();
    let day_size = std::fs::metadata(&path).unwrap().len();
    println!("File after one day: {:.1} MB", day_size as f64 / 1e6);

    // ---- 2. copy the day over the past years
    let days = years * 365;
    let t = Instant::now();
    copy_history(&mut c, &today, days);
    // every mobile that ever came is a customer (thousands of customers after 10 years)
    c.execute("INSERT OR IGNORE INTO customers(uid, phone, name, created_at, updated_at) SELECT lower(hex(randomblob(16))), phone, MAX(customer), MIN(created_at), MAX(created_at) FROM bills WHERE phone != '' GROUP BY phone", []).unwrap();
    c.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);").unwrap();
    let size = std::fs::metadata(&path).unwrap().len();
    println!("\nCopied {days} days in {:.0} s", t.elapsed().as_secs_f64());
    println!("Rows after {years} years:");
    for (n, k) in counts(&c) {
        println!("  {n:<22} {k}");
    }
    println!("FILE SIZE after {years} years at {per_day} bills a day: {:.0} MB", size as f64 / 1e6);

    // ---- 3. daily screens on the big database (fresh connection, like opening the app)
    drop(c);
    println!("\nTimings on the {years}-year database:");
    let c0 = time("open app, first time on this data (builds statistics once)", || db::open(&path).unwrap());
    drop(c0);
    let mut c = time("open app", || db::open(&path).unwrap());
    time("dashboard stats", || db::stats(&c).unwrap());
    time("tables screen", || horeca::list_tables(&c).unwrap());
    time("running orders", || horeca::list_running(&c).unwrap());
    time("menu list", || db::list_items(&c).unwrap());
    time("recent bills (first page)", || db::list_bills(&c, 50, 0).unwrap());
    time("recent bills (page 200)", || db::list_bills(&c, 50, 10_000).unwrap());
    let y = &today[..4];
    let first = format!("{y}-01-01");
    let month = format!("{}-01", &today[..7]);
    time("bill register today", || reports::bill_register(&c, &today, &today, "", "", "", 100, 0).unwrap());
    time("bill register search a mobile, 1 year", || reports::bill_register(&c, &first, &today, "9000001234", "", "", 100, 0).unwrap());
    time("register summary this month", || reports::register_summary(&c, &month, &today, "", "", "").unwrap());
    time("day book today", || reports::day_book(&c, &today, &today).unwrap());
    time("day book this month", || reports::day_book(&c, &month, &today).unwrap());
    for (label, from, level, dim) in [
        ("today", today.clone(), "line", "item"), ("this month", month.clone(), "line", "item"), ("this year", first.clone(), "line", "item"),
        ("this year", first.clone(), "line", "category"), ("this year", first.clone(), "bill", "day"), ("this year", first.clone(), "bill", "mode"),
        ("all years", "2000-01-01".to_string(), "bill", "month"), ("all years", "2000-01-01".to_string(), "line", "item"),
    ] {
        let q: reports::ReportQuery = serde_json::from_value(serde_json::json!({"level": level, "dim": dim, "from": from, "to": today})).unwrap();
        time(&format!("report {level} by {dim}, {label}"), || reports::run(&c, &q).unwrap());
    }
    time("customer list", || crate::biz::list_customers(&c, "", 50, 0).unwrap());
    time("customer search", || crate::biz::list_customers(&c, "Guest 0012", 50, 0).unwrap());
    time("dues list", || crate::biz::list_dues(&c).unwrap());
    time("customer history (mobile)", || crate::biz::customer_bills(&c, "9000001234", "").unwrap());
    time("customer history (name only)", || crate::biz::customer_bills(&c, "", "Walk-in Customer").unwrap());
    time("bill register a day 5 years ago", || { let d = format!("{}-06-01", y.parse::<i32>().unwrap() - 5); reports::bill_register(&c, &d, &d, "", "", "", 100, 0).unwrap() });
    time("bill register cancelled, this month", || reports::bill_register(&c, &month, &today, "", "Cancelled", "", 100, 0).unwrap());
    time("housekeeping (daily)", || db::housekeeping(&c).unwrap());
    time("WhatsApp pending", || db::wa_pending(&c, 20).unwrap());
    let mut s2 = 42u64;
    let t = Instant::now();
    for _ in 0..200 {
        one_bill(&mut c, &mut s2, &menu, &tables, 6000);
    }
    println!("  {:<46} {:>8.2} ms a bill (200 bills)", "NEW BILLS on the 10-year database", t.elapsed().as_secs_f64() * 1000.0 / 200.0);
    let backup = dir.join("backup-test.db");
    time("daily backup copy", || db::backup_to(&c, &backup).unwrap());
    println!("  backup file: {:.0} MB", std::fs::metadata(&backup).unwrap().len() as f64 / 1e6);
}

/// Copies every row made today onto each of the past `days` days with new ids, numbers and dates.
fn copy_history(c: &mut Connection, today: &str, days: i64) {
    // tables that grow with bills, the columns that hold dates, and id links to other copied tables
    let plan = history_plan(c);
    c.execute_batch("PRAGMA foreign_keys = OFF;").unwrap();
    let tx = c.transaction().unwrap();
    for (t, _, _, _) in &plan {
        tx.execute_batch(&format!("CREATE TEMP TABLE \"tpl_{t}\" AS SELECT * FROM \"{t}\";")).unwrap();
    }
    let max: std::collections::HashMap<String, i64> = plan
        .iter()
        .map(|(t, _, _, _)| (t.clone(), tx.query_row(&format!("SELECT COALESCE(MAX(rowid),0) FROM \"{t}\""), [], |r| r.get(0)).unwrap()))
        .collect();
    let stmts: Vec<String> = plan
        .iter()
        .map(|(t, cols, dates, links)| {
            let sel: Vec<String> = cols
                .iter()
                .map(|col| {
                    if col == "id" {
                        format!("id + ?1 * {}", max[t] + 1)
                    } else if let Some(other) = links.iter().find(|(c2, _)| c2 == col).map(|(_, o)| o) {
                        format!("CASE WHEN \"{col}\" IS NULL OR \"{col}\" = 0 THEN \"{col}\" ELSE \"{col}\" + ?1 * {} END", max[other] + 1)
                    } else if dates.contains(col) {
                        format!("CASE WHEN typeof(\"{col}\")='text' AND \"{col}\" LIKE '{y}%' THEN date(substr(\"{col}\",1,10), '-' || ?1 || ' days') || substr(\"{col}\", 11) ELSE \"{col}\" END", y = &today[..4])
                    } else if col == "phone" {
                        // the same regulars do not come every day: spread the mobiles over 20,000 customers
                        format!("CASE WHEN \"{col}\" = '' THEN '' ELSE '9' || printf('%09d', (CAST(substr(\"{col}\", 2) AS INTEGER) + ?1 * 7919) % 20000) END")
                    } else if col == "uid" || col == "no" || col == "bill_no" || col == "token" || col == "cid" {
                        format!("CASE WHEN \"{col}\" IS NULL OR \"{col}\" = '' THEN \"{col}\" ELSE \"{col}\" || '-' || ?1 END")
                    } else {
                        format!("\"{col}\"")
                    }
                })
                .collect();
            let names: Vec<String> = cols.iter().map(|c| format!("\"{c}\"")).collect();
            format!("INSERT INTO \"{t}\"({}) SELECT {} FROM \"tpl_{t}\"", names.join(","), sel.join(","))
        })
        .collect();
    for k in 1..=days {
        for st in &stmts {
            tx.execute(st, params![k]).unwrap_or_else(|err| panic!("{st}: {err}"));
        }
    }
    tx.commit().unwrap();
    c.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
    let bad: i64 = c.query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |r| r.get(0)).unwrap();
    assert_eq!(bad, 0, "copied rows must keep their links");
}

type Plan = Vec<(String, Vec<String>, Vec<String>, Vec<(String, String)>)>;

fn history_plan(c: &Connection) -> Plan {
    // what a day of use adds (settings, menu, tables, users and the like are made once)
    let grows = [
        "bills", "bill_lines", "bill_payments", "hrc_orders", "hrc_order_lines", "hrc_kots", "kot_log", "kot_status", "tokens",
        "audit_log", "wa_outbox", "print_log", "stock_moves", "loyalty_points", "cashbook", "app_bills_in",
    ];
    let mut plan = vec![];
    for t in grows {
        let n: i64 = c.query_row("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?1", [t], |r| r.get(0)).unwrap();
        if n == 0 {
            continue;
        }
        let rows: i64 = c.query_row(&format!("SELECT COUNT(*) FROM \"{t}\""), [], |r| r.get(0)).unwrap();
        if rows == 0 {
            continue;
        }
        let cols: Vec<(String, String)> = c
            .prepare(&format!("PRAGMA table_info(\"{t}\")"))
            .unwrap()
            .query_map([], |r| Ok((r.get::<_, String>(1)?, r.get::<_, String>(2)?)))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        let names: Vec<String> = cols.iter().map(|(n, _)| n.clone()).collect();
        let dates: Vec<String> = names.iter().filter(|n| matches!(n.as_str(), "day" | "at" | "created_at" | "updated_at" | "opened_at" | "closed_at" | "sent_at" | "billed_at" | "ready_at" | "done_at")).cloned().collect();
        let fks: Vec<(String, String)> = c
            .prepare(&format!("PRAGMA foreign_key_list(\"{t}\")"))
            .unwrap()
            .query_map([], |r| Ok((r.get::<_, String>(3)?, r.get::<_, String>(2)?)))
            .unwrap()
            .map(|r| r.unwrap())
            .filter(|(_, other)| grows.contains(&other.as_str()))
            .collect();
        // links kept by name only (no FOREIGN KEY clause)
        let mut links = fks;
        for (col, other) in [("bill_id", "bills"), ("order_id", "hrc_orders"), ("kot_id", "hrc_kots"), ("line_id", "hrc_order_lines")] {
            if names.iter().any(|n| n == col) && !links.iter().any(|(c2, _)| c2 == col) && t != other {
                links.push((col.to_string(), other.to_string()));
            }
        }
        plan.push((t.to_string(), names, dates, links));
    }
    let have: Vec<String> = plan.iter().map(|p| p.0.clone()).collect();
    for p in plan.iter_mut() {
        p.3.retain(|(_, other)| have.contains(other));
    }
    plan
}
