//! Bulk upload from Excel (.xlsx / .xls / .ods) or CSV: menu / items and old bills.
//! Columns are matched by their heading, in any order ("Item Name", "Rate", "GST %" …).

use crate::db::{self, e, now_iso, phone10, uid, Res};
use calamine::{open_workbook_auto_from_rs, Data, Reader};
use chrono::NaiveDate;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::collections::HashMap;

pub const MAX_ROWS: usize = 200_000;

#[derive(Serialize, Debug, Default)]
pub struct ImportResult {
    pub added: i64,
    pub updated: i64,
    pub skipped: i64,
    pub errors: Vec<String>,
}

impl ImportResult {
    fn err(&mut self, row: usize, msg: impl std::fmt::Display) {
        self.skipped += 1;
        if self.errors.len() < 50 {
            self.errors.push(format!("Row {row}: {msg}"));
        }
    }
}

/// Reads the first sheet (or the CSV) into rows of text.
pub fn read_table(bytes: &[u8], file_name: &str) -> Res<Vec<Vec<String>>> {
    let lower = file_name.to_lowercase();
    let rows: Vec<Vec<String>> = if lower.ends_with(".csv") || lower.ends_with(".txt") {
        let text = String::from_utf8_lossy(bytes);
        let text = text.trim_start_matches('\u{feff}');
        let mut rd = csv::ReaderBuilder::new().has_headers(false).flexible(true).from_reader(text.as_bytes());
        rd.records().filter_map(|r| r.ok()).map(|r| r.iter().map(|c| c.trim().to_string()).collect()).collect()
    } else if [".xlsx", ".xlsm", ".xls", ".xlsb", ".ods"].iter().any(|x| lower.ends_with(x)) {
        let mut wb = open_workbook_auto_from_rs(std::io::Cursor::new(bytes.to_vec())).map_err(|err| format!("Could not open the Excel file: {err}"))?;
        let range = wb.worksheet_range_at(0).ok_or("The Excel file has no sheet")?.map_err(|err| format!("Could not read the sheet: {err}"))?;
        range.rows().map(|r| r.iter().map(cell).collect()).collect()
    } else {
        return Err("Choose an Excel (.xlsx, .xls) or CSV file".into());
    };
    let rows: Vec<Vec<String>> = rows.into_iter().filter(|r| r.iter().any(|c| !c.is_empty())).collect();
    if rows.len() < 2 {
        return Err("The file needs a heading row and at least one data row".into());
    }
    if rows.len() > MAX_ROWS + 1 {
        return Err(format!("Too many rows (max {MAX_ROWS}). Split the file."));
    }
    Ok(rows)
}

fn cell(c: &Data) -> String {
    match c {
        Data::Empty | Data::Error(_) => String::new(),
        Data::String(s) => s.trim().to_string(),
        Data::Int(i) => i.to_string(),
        Data::Float(f) => {
            if f.fract() == 0.0 && f.abs() < 1e15 { format!("{}", *f as i64) } else { format!("{f}") }
        }
        Data::Bool(b) => if *b { "yes".into() } else { "no".into() },
        Data::DateTime(d) => excel_day(d.as_f64()).unwrap_or_default(),
        Data::DateTimeIso(s) | Data::DurationIso(s) => s.get(..10).unwrap_or(s).to_string(),
    }
}

fn excel_day(serial: f64) -> Option<String> {
    let base = NaiveDate::from_ymd_opt(1899, 12, 30)?;
    Some((base + chrono::Duration::days(serial.floor() as i64)).format("%Y-%m-%d").to_string())
}

fn key(h: &str) -> String {
    h.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect()
}

/// Finds a column by any of its accepted headings.
fn col(heads: &[String], names: &[&str]) -> Option<usize> {
    names.iter().find_map(|n| heads.iter().position(|h| h == n))
}

fn get<'a>(row: &'a [String], i: Option<usize>) -> &'a str {
    i.and_then(|i| row.get(i)).map(String::as_str).unwrap_or("").trim()
}

/// "1,250.50", "₹ 120", "Rs.99" → paise
fn money(s: &str) -> Option<i64> {
    let clean: String = s.chars().filter(|c| c.is_ascii_digit() || *c == '.' || *c == '-').collect();
    let clean = clean.trim_start_matches('.');
    if clean.is_empty() {
        return None;
    }
    clean.parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0 && *v < 1e9).map(|v| (v * 100.0).round() as i64)
}

pub const GST_RATES: [i64; 7] = [0, 3, 5, 12, 18, 28, 40];

/// "5", "5%", "0.05", "GST 18" → 5 / 18
fn gst(s: &str) -> Result<i64, String> {
    if s.trim().is_empty() {
        return Ok(0);
    }
    let clean: String = s.chars().filter(|c| c.is_ascii_digit() || *c == '.').collect();
    let v: f64 = clean.parse().map_err(|_| format!("GST \"{s}\" is not a number"))?;
    let v = if v > 0.0 && v < 1.0 { v * 100.0 } else { v };
    let r = v.round() as i64;
    if GST_RATES.contains(&r) { Ok(r) } else { Err(format!("GST {r}% is not a valid rate")) }
}

fn yes_no(s: &str, default: bool) -> bool {
    let k = key(s);
    if k.is_empty() {
        return default;
    }
    !(k.starts_with("non") || k == "no" || k == "n" || k == "0" || k == "false" || k == "nv" || k == "egg")
}

/// Accepts 2024-03-15, 15-03-2024, 15/03/2024, 15.03.24, 15 Mar 2024 and Excel serial numbers.
pub fn parse_day(s: &str) -> Option<String> {
    let s = s.trim();
    let first = s.split(|c: char| c == ' ' || c == 'T').next().unwrap_or("");
    if let Ok(n) = s.parse::<f64>() {
        if (20000.0..80000.0).contains(&n) {
            return excel_day(n);
        }
    }
    for f in ["%Y-%m-%d", "%d-%m-%Y", "%d/%m/%Y", "%d.%m.%Y", "%d-%m-%y", "%d/%m/%y", "%d.%m.%y", "%Y/%m/%d"] {
        if let Ok(d) = NaiveDate::parse_from_str(first, f) {
            return Some(d.format("%Y-%m-%d").to_string());
        }
    }
    for f in ["%d %b %Y", "%d-%b-%Y", "%d %B %Y", "%d-%b-%y"] {
        if let Ok(d) = NaiveDate::parse_from_str(s, f) {
            return Some(d.format("%Y-%m-%d").to_string());
        }
    }
    None
}

fn pay_mode(s: &str) -> &'static str {
    let k = key(s);
    if k.contains("upi") || k.contains("online") || k.contains("gpay") || k.contains("phonepe") || k.contains("paytm") || k.contains("bank") || k.contains("neft") || k.contains("imps") {
        "UPI"
    } else if k.contains("card") || k.contains("debit") || k.contains("swipe") {
        "Card"
    } else if k.contains("credit") || k.contains("due") || k.contains("udhar") || k.contains("pending") {
        "Credit"
    } else {
        "Cash"
    }
}

// ================================================================ menu / items

/// Adds or updates items. A row matches an existing item by code, otherwise by name.
/// price_incl_gst: the prices in the file already include GST (common on restaurant menus).
pub fn import_items(conn: &mut Connection, rows: Vec<Vec<String>>, default_kind: &str, price_incl_gst: bool) -> Res<ImportResult> {
    let heads: Vec<String> = rows[0].iter().map(|h| key(h)).collect();
    let c_name = col(&heads, &["name", "itemname", "item", "product", "productname", "dish", "description", "particulars"]).ok_or("No \"Name\" column found")?;
    let c_price = col(&heads, &["price", "rate", "sellingprice", "saleprice", "mrp", "amount", "salerate"]).ok_or("No \"Price\" column found")?;
    let c_code = col(&heads, &["code", "itemcode", "sku", "barcode", "id"]);
    let c_cat = col(&heads, &["category", "cat", "group", "itemgroup", "section", "type"]);
    let c_gst = col(&heads, &["gst", "gstrate", "gstpercent", "tax", "taxrate", "gstpercentage"]);
    let c_veg = col(&heads, &["veg", "vegnonveg", "foodtype", "isveg"]);
    let c_stock = col(&heads, &["stock", "qty", "quantity", "openingstock", "balance"]);
    let c_hsn = col(&heads, &["hsn", "hsncode", "hsnsac", "sac"]);
    let kind = if default_kind == "menu" { "menu" } else { "goods" };
    let mut res = ImportResult::default();
    let tx = conn.transaction().map_err(e)?;
    let now = now_iso();
    for (i, row) in rows.iter().enumerate().skip(1) {
        let n = i + 1;
        let name = get(row, Some(c_name));
        if name.is_empty() {
            res.err(n, "name is empty");
            continue;
        }
        if name.chars().count() > 80 {
            res.err(n, "name is longer than 80 characters");
            continue;
        }
        let rate = match gst(get(row, c_gst)) {
            Ok(r) => r,
            Err(m) => {
                res.err(n, m);
                continue;
            }
        };
        let Some(mut price) = money(get(row, Some(c_price))) else {
            res.err(n, format!("price \"{}\" is not a number", get(row, Some(c_price))));
            continue;
        };
        if price_incl_gst && rate > 0 {
            price = (price as f64 * 100.0 / (100.0 + rate as f64)).round() as i64;
        }
        let cat = { let c = get(row, c_cat); if c.is_empty() || key(c) == "veg" || key(c) == "nonveg" { "General" } else { c } };
        let veg = yes_no(get(row, c_veg), true);
        let stock = get(row, c_stock).parse::<f64>().ok().map(|v| v.round() as i64);
        let hsn = get(row, c_hsn);
        let code = get(row, c_code);
        let existing: Option<i64> = if !code.is_empty() {
            tx.query_row("SELECT id FROM items WHERE code=?1", params![code], |r| r.get(0)).optional().map_err(e)?
        } else {
            None
        }
        .or(tx.query_row("SELECT id FROM items WHERE lower(name)=lower(?1) AND deleted_at IS NULL AND kind != 'service'", params![name], |r| r.get(0)).optional().map_err(e)?);
        match existing {
            Some(id) => {
                tx.execute(
                    "UPDATE items SET name=?1, cat=?2, price=?3, gst=?4, veg=?5, hsn=CASE WHEN ?6='' THEN hsn ELSE ?6 END,
                            stock=COALESCE(?7, stock), deleted_at=NULL, updated_at=?8 WHERE id=?9",
                    params![name, cat, price, rate, veg as i64, hsn, stock, now, id],
                )
                .map_err(e)?;
                res.updated += 1;
            }
            None => {
                let code = if code.is_empty() { format!("M{}", &uid()[24..32]) } else { code.to_string() };
                tx.execute(
                    "INSERT INTO items(uid, code, name, hsn, cat, price, gst, stock, kind, veg, track_stock, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
                    params![uid(), code, name, hsn, cat, price, rate, stock.unwrap_or(0), kind, veg as i64, (kind == "goods") as i64, now],
                )
                .map_err(e)?;
                res.added += 1;
            }
        }
    }
    db::audit(&tx, "items_imported", &format!("{} added, {} updated", res.added, res.updated))?;
    tx.commit().map_err(e)?;
    Ok(res)
}

// ================================================================ old bills

struct OldLine {
    name: String,
    qty: i64,
    price: i64,
    gst: i64,
}

struct OldBill {
    day: String,
    time: String,
    customer: String,
    phone: String,
    mode: &'static str,
    lines: Vec<OldLine>,
    total: Option<i64>,
}

/// Imports bills from another software so reports and customer history include them.
/// One row per item (rows with the same bill number make one bill), or one row per bill with only a total.
/// Bill numbers get the prefix OLD-; importing the same file again skips bills already imported.
/// Stock and credit balances are not changed.
pub fn import_bills(conn: &mut Connection, rows: Vec<Vec<String>>, rates_incl_gst: bool) -> Res<ImportResult> {
    let heads: Vec<String> = rows[0].iter().map(|h| key(h)).collect();
    let c_no = col(&heads, &["billno", "billnumber", "invoiceno", "invoicenumber", "bill", "invoice", "voucherno", "no"]).ok_or("No \"Bill No\" column found")?;
    let c_day = col(&heads, &["date", "billdate", "invoicedate", "day", "voucherdate"]).ok_or("No \"Date\" column found")?;
    let c_time = col(&heads, &["time", "billtime"]);
    let c_cust = col(&heads, &["customer", "customername", "name", "party", "partyname", "guest"]);
    let c_phone = col(&heads, &["phone", "mobile", "mobileno", "phoneno", "contact", "whatsapp"]);
    let c_mode = col(&heads, &["mode", "paymentmode", "payment", "paymode", "paidby", "settlement"]);
    let c_item = col(&heads, &["item", "itemname", "product", "dish", "particulars"]);
    let c_qty = col(&heads, &["qty", "quantity"]);
    let c_rate = col(&heads, &["rate", "price", "unitprice"]);
    let c_gst = col(&heads, &["gst", "gstrate", "gstpercent", "taxrate"]);
    let c_total = col(&heads, &["total", "amount", "billamount", "netamount", "grandtotal", "nettotal", "value"]);
    if c_item.is_none() && c_total.is_none() {
        return Err("Add an \"Item\" column (with Qty and Rate) or a \"Total\" column".into());
    }
    let mut res = ImportResult::default();
    let mut order: Vec<String> = vec![];
    let mut bills: HashMap<String, OldBill> = HashMap::new();
    for (i, row) in rows.iter().enumerate().skip(1) {
        let n = i + 1;
        let no = get(row, Some(c_no));
        if no.is_empty() {
            res.err(n, "bill number is empty");
            continue;
        }
        let Some(day) = parse_day(get(row, Some(c_day))) else {
            res.err(n, format!("date \"{}\" not understood (use DD-MM-YYYY)", get(row, Some(c_day))));
            continue;
        };
        let rate = match gst(get(row, c_gst)) {
            Ok(r) => r,
            Err(m) => {
                res.err(n, m);
                continue;
            }
        };
        let b = bills.entry(no.to_string()).or_insert_with(|| {
            order.push(no.to_string());
            let time = get(row, c_time);
            OldBill {
                day,
                time: if time.len() >= 4 && time.contains(':') { format!("{:0>5}", &time[..time.len().min(5)]) } else { "12:00".into() },
                customer: { let c = get(row, c_cust); if c.is_empty() { "Walk-in Customer".into() } else { c.into() } },
                phone: phone10(get(row, c_phone)),
                mode: pay_mode(get(row, c_mode)),
                lines: vec![],
                total: None,
            }
        });
        let item = get(row, c_item);
        if !item.is_empty() {
            let qty = get(row, c_qty).parse::<f64>().ok().map(|q| q.round() as i64).filter(|q| *q > 0).unwrap_or(1);
            let price = match money(get(row, c_rate)) {
                Some(p) => p,
                None => match money(get(row, c_total)) {
                    Some(t) => t / qty,
                    None => {
                        res.err(n, "item row needs a Rate or Amount");
                        continue;
                    }
                },
            };
            let price = if rates_incl_gst && rate > 0 { (price as f64 * 100.0 / (100.0 + rate as f64)).round() as i64 } else { price };
            b.lines.push(OldLine { name: item.chars().take(80).collect(), qty, price, gst: rate });
        } else if let Some(t) = money(get(row, c_total)) {
            b.total = Some(b.total.unwrap_or(0) + t);
        } else {
            res.err(n, "row has neither an item nor a total");
        }
    }

    let tx = conn.transaction().map_err(e)?;
    let item_id: i64 = match tx.query_row("SELECT id FROM items WHERE code='IMPORT'", [], |r| r.get(0)).optional().map_err(e)? {
        Some(id) => id,
        None => {
            tx.execute(
                "INSERT INTO items(uid, code, name, cat, price, gst, stock, kind, veg, track_stock, updated_at) VALUES (?1,'IMPORT','Imported sale','Imported',0,0,0,'service',1,0,?2)",
                params![uid(), now_iso()],
            )
            .map_err(e)?;
            tx.last_insert_rowid()
        }
    };
    for no in order {
        let b = bills.remove(&no).expect("bill present");
        let full_no = format!("OLD-{}", no.chars().take(40).collect::<String>());
        let exists: bool = tx.query_row("SELECT 1 FROM bills WHERE no=?1", params![full_no], |_| Ok(true)).optional().map_err(e)?.unwrap_or(false);
        if exists {
            res.skipped += 1;
            continue;
        }
        let mut lines = b.lines;
        if lines.is_empty() {
            match b.total {
                Some(t) if t > 0 => lines.push(OldLine { name: "Imported sale".into(), qty: 1, price: t, gst: 0 }),
                _ => {
                    res.skipped += 1;
                    continue;
                }
            }
        }
        let t = db::compute_totals(&lines.iter().map(|l| (l.price, l.qty, l.gst)).collect::<Vec<_>>(), 0);
        let created = format!("{}T{}:00.000+05:30", b.day, b.time);
        tx.execute(
            "INSERT INTO bills(uid, no, customer, mode, subtotal, discount, gst, round_off, total, day, created_at, updated_at, phone, source, user, synced)
             VALUES (?1,?2,?3,?4,?5,0,?6,?7,?8,?9,?10,?11,?12,'import','import',0)",
            params![uid(), full_no, b.customer, b.mode, t.subtotal, t.gst, t.round_off, t.total, b.day, created, now_iso(), b.phone],
        )
        .map_err(e)?;
        let bill_id = tx.last_insert_rowid();
        for l in &lines {
            tx.execute(
                "INSERT INTO bill_lines(bill_id, item_id, name, qty, price, gst, amount) VALUES (?1,?2,?3,?4,?5,?6,?7)",
                params![bill_id, item_id, l.name, l.qty, l.price, l.gst, l.price * l.qty],
            )
            .map_err(e)?;
        }
        if !b.phone.is_empty() {
            db::upsert_customer(&tx, &b.phone, &b.customer)?;
        }
        res.added += 1;
    }
    db::audit(&tx, "bills_imported", &format!("{} bills", res.added))?;
    tx.commit().map_err(e)?;
    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(csv: &str) -> Vec<Vec<String>> {
        read_table(csv.as_bytes(), "x.csv").unwrap()
    }

    #[test]
    fn menu_import_from_csv() {
        let mut c = Connection::open_in_memory().unwrap();
        db::migrate_for_tests(&c);
        let r = import_items(
            &mut c,
            rows("\u{feff}Item Name,Category,Rate,GST %,Veg/Non-veg\nPaneer Tikka,Starters,\"₹ 315\",5%,Veg\nChicken 65,Starters,350,5,Non-veg\n,Starters,10,5,veg\nDal Fry,Main,180,7,veg\n"),
            "menu",
            true,
        )
        .unwrap();
        assert_eq!((r.added, r.updated, r.skipped), (2, 0, 2));
        let (p, v): (i64, i64) = c.query_row("SELECT price, veg FROM items WHERE name='Chicken 65'", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((p, v), (33333, 0)); // 350 incl. 5% GST → 333.33
        let r = import_items(&mut c, rows("name,price\npaneer tikka,400\n"), "menu", false).unwrap();
        assert_eq!((r.added, r.updated), (0, 1));
    }

    #[test]
    fn old_bills_import() {
        let mut c = Connection::open_in_memory().unwrap();
        db::migrate_for_tests(&c);
        let csv = "Bill No,Date,Customer,Mobile,Payment,Item,Qty,Rate,GST\n101,15/03/2024,Asha,9000000001,GPay,Tea,2,20,5\n101,15/03/2024,Asha,9000000001,GPay,Samosa,3,15,5\n102,16-03-2024,,,cash,Tea,1,20,0\n";
        let r = import_bills(&mut c, rows(csv), false).unwrap();
        assert_eq!((r.added, r.skipped), (2, 0));
        let (total, mode, day): (i64, String, String) = c.query_row("SELECT total, mode, day FROM bills WHERE no='OLD-101'", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap();
        assert_eq!((total, mode.as_str(), day.as_str()), (8900, "UPI", "2024-03-15")); // (40+45) × 1.05 = 89.25 → ₹89
        let again = import_bills(&mut c, rows(csv), false).unwrap();
        assert_eq!((again.added, again.skipped), (0, 2));
        let totals_only = import_bills(&mut c, rows("Invoice No,Invoice Date,Amount\nA-1,45366,1500.50\n"), false).unwrap();
        assert_eq!(totals_only.added, 1);
        assert_eq!(parse_day("45366").as_deref(), Some("2024-03-15"));
    }
}
