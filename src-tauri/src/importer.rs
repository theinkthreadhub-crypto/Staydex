//! Bulk upload from Excel (.xlsx / .xls / .ods) or CSV: menu / items, old bills, customers with their due, opening stock.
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

// ================================================================ customers and their due (udhaar)

/// Adds or updates customers (matched by mobile). A "Due" column sets what the customer owes today:
/// the amount in the file becomes their balance (uploading the same file again changes nothing).
/// A row with a name and a due but no mobile only sets the due.
pub fn import_customers(conn: &mut Connection, rows: Vec<Vec<String>>) -> Res<ImportResult> {
    let heads: Vec<String> = rows[0].iter().map(|h| key(h)).collect();
    let c_name = col(&heads, &["name", "customer", "customername", "party", "partyname", "guest", "guestname"]);
    let c_phone = col(&heads, &["mobile", "phone", "mobileno", "phoneno", "contact", "whatsapp", "mobilenumber", "phonenumber"]);
    if c_name.is_none() && c_phone.is_none() {
        return Err("No \"Name\" or \"Mobile\" column found".into());
    }
    let c_addr = col(&heads, &["address", "addr", "city", "area"]);
    let c_gstin = col(&heads, &["gstin", "gst", "gstno", "gstnumber"]);
    let c_bday = col(&heads, &["birthday", "dob", "dateofbirth", "birthdate"]);
    let c_anniv = col(&heads, &["anniversary", "anniversarydate", "marriageanniversary"]);
    let c_notes = col(&heads, &["notes", "note", "remarks", "remark"]);
    let c_due = col(&heads, &["due", "balance", "outstanding", "credit", "udhar", "udhaar", "receivable", "dueamount", "closingbalance", "pending"]);
    let mut res = ImportResult::default();
    let tx = conn.transaction().map_err(e)?;
    let now = now_iso();
    let mut due_total = 0i64;
    for (i, row) in rows.iter().enumerate().skip(1) {
        let n = i + 1;
        let raw_phone = get(row, c_phone);
        let phone = phone10(raw_phone);
        let mut name: String = get(row, c_name).chars().take(80).collect();
        let due_text = get(row, c_due);
        let due = if due_text.is_empty() {
            None
        } else {
            match money(due_text) {
                Some(d) => Some(d),
                None => {
                    res.err(n, format!("due \"{due_text}\" is not a number (no minus: enter what the customer owes)"));
                    continue;
                }
            }
        };
        if !raw_phone.is_empty() && phone.is_empty() {
            res.err(n, format!("mobile \"{raw_phone}\" needs 10 digits"));
            continue;
        }
        if phone.is_empty() && (name.is_empty() || due.is_none()) {
            res.err(n, if name.is_empty() { "name and mobile are empty".to_string() } else { "mobile is empty (needed unless the row only sets a due)".to_string() });
            continue;
        }
        let gstin = get(row, c_gstin).to_uppercase();
        if !gstin.is_empty() && gstin.len() != 15 {
            res.err(n, format!("GSTIN \"{gstin}\" must have 15 characters"));
            continue;
        }
        if !phone.is_empty() {
            let existing: Option<(i64, String)> = tx
                .query_row("SELECT id, name FROM customers WHERE phone=?1", params![phone], |r| Ok((r.get(0)?, r.get(1)?)))
                .optional()
                .map_err(e)?;
            let md = |s: &str| parse_day(s).map(|d| d[5..].to_string()).unwrap_or_default();
            let (addr, bday, anniv, notes) = (get(row, c_addr), md(get(row, c_bday)), md(get(row, c_anniv)), get(row, c_notes));
            match existing {
                Some((id, old)) => {
                    tx.execute(
                        "UPDATE customers SET name=CASE WHEN ?1='' THEN name ELSE ?1 END, address=CASE WHEN ?2='' THEN address ELSE ?2 END,
                                gstin=CASE WHEN ?3='' THEN gstin ELSE ?3 END, birthday=CASE WHEN ?4='' THEN birthday ELSE ?4 END,
                                anniversary=CASE WHEN ?5='' THEN anniversary ELSE ?5 END, notes=CASE WHEN ?6='' THEN notes ELSE ?6 END,
                                updated_at=?7, deleted_at=NULL WHERE id=?8",
                        params![name, addr, gstin, bday, anniv, notes, now, id],
                    )
                    .map_err(e)?;
                    if name.is_empty() {
                        name = old;
                    }
                    res.updated += 1;
                }
                None => {
                    tx.execute(
                        "INSERT INTO customers(uid, phone, name, address, gstin, birthday, anniversary, notes, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?9)",
                        params![uid(), phone, name, addr, gstin, bday, anniv, notes, now],
                    )
                    .map_err(e)?;
                    res.added += 1;
                }
            }
        }
        if let Some(d) = due {
            // the bill screen keeps dues by the customer's name (or the mobile when there is no name)
            let who = if name.is_empty() { phone.clone() } else { name.clone() };
            tx.execute(
                "INSERT INTO credit_balances(customer, amount, updated_at) VALUES (?1,?2,?3)
                 ON CONFLICT(customer) DO UPDATE SET amount=excluded.amount, updated_at=excluded.updated_at",
                params![who, d, now],
            )
            .map_err(e)?;
            due_total += d;
            if phone.is_empty() {
                res.added += 1;
            }
        }
    }
    db::audit(&tx, "customers_imported", &format!("{} added, {} updated, dues set ₹{}", res.added, res.updated, due_total / 100))?;
    tx.commit().map_err(e)?;
    Ok(res)
}

// ================================================================ opening stock

/// Sets the stock count of items and raw materials (matched by code, then name). The quantity in the file becomes
/// the stock; the change is kept in the stock history as "opening". A new name with a Unit is added as a raw material
/// (Stock & recipes feature). Uploading the same file again changes nothing.
pub fn import_stock(conn: &mut Connection, rows: Vec<Vec<String>>) -> Res<ImportResult> {
    let heads: Vec<String> = rows[0].iter().map(|h| key(h)).collect();
    let c_name = col(&heads, &["name", "itemname", "item", "product", "productname", "material", "materialname", "rawmaterial", "particulars"]);
    let c_code = col(&heads, &["code", "itemcode", "sku", "barcode"]);
    if c_name.is_none() && c_code.is_none() {
        return Err("No \"Name\" or \"Code\" column found".into());
    }
    let c_qty = col(&heads, &["stock", "qty", "quantity", "openingstock", "balance", "closingstock", "closingqty", "inhand", "instock"]).ok_or("No \"Stock\" (quantity) column found")?;
    let c_unit = col(&heads, &["unit", "uom", "units"]);
    let c_min = col(&heads, &["minstock", "minimumstock", "reorderlevel", "reorder", "minqty", "alertat"]);
    let c_cost = col(&heads, &["cost", "costprice", "purchaserate", "purchaseprice", "buyrate"]);
    let inventory = crate::licence::on(conn, "inventory");
    let mut res = ImportResult::default();
    let tx = conn.transaction().map_err(e)?;
    let now = now_iso();
    for (i, row) in rows.iter().enumerate().skip(1) {
        let n = i + 1;
        let name = get(row, c_name);
        let code = get(row, c_code);
        if name.is_empty() && code.is_empty() {
            res.err(n, "name is empty");
            continue;
        }
        let qtext = get(row, Some(c_qty));
        let Some(qty) = qtext.replace(',', "").parse::<f64>().ok().filter(|q| q.is_finite() && *q >= 0.0 && *q < 1e9) else {
            res.err(n, format!("stock \"{qtext}\" is not a number (0 or more)"));
            continue;
        };
        let item: Option<(i64, i64)> = if !code.is_empty() {
            tx.query_row("SELECT id, stock FROM items WHERE code=?1 AND deleted_at IS NULL AND kind != 'service'", params![code], |r| Ok((r.get(0)?, r.get(1)?))).optional().map_err(e)?
        } else {
            None
        }
        .or(if name.is_empty() {
            None
        } else {
            tx.query_row("SELECT id, stock FROM items WHERE lower(name)=lower(?1) AND deleted_at IS NULL AND kind != 'service'", params![name], |r| Ok((r.get(0)?, r.get(1)?))).optional().map_err(e)?
        });
        if let Some((id, old)) = item {
            let q = qty.round() as i64;
            tx.execute("UPDATE items SET stock=?1, track_stock=1, updated_at=?2 WHERE id=?3", params![q, now, id]).map_err(e)?;
            if q != old {
                crate::ops::move_log(&tx, None, Some(id), (q - old) as f64, "opening", "import", "Opening stock upload")?;
            }
            res.updated += 1;
            continue;
        }
        if name.is_empty() {
            res.err(n, format!("no item with code \"{code}\""));
            continue;
        }
        if !inventory {
            res.err(n, format!("\"{name}\" is not in your items. Add it first (raw materials need the Stock & recipes feature)"));
            continue;
        }
        let unit = get(row, c_unit);
        let min = get(row, c_min).parse::<f64>().ok().filter(|v| *v >= 0.0);
        let cost = money(get(row, c_cost));
        let mat: Option<(i64, f64)> = tx
            .query_row("SELECT id, stock FROM materials WHERE lower(name)=lower(?1) AND deleted_at IS NULL", params![name], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()
            .map_err(e)?;
        match mat {
            Some((id, old)) => {
                tx.execute(
                    "UPDATE materials SET stock=?1, unit=CASE WHEN ?2='' THEN unit ELSE ?2 END, min_stock=COALESCE(?3, min_stock), cost=COALESCE(?4, cost), updated_at=?5 WHERE id=?6",
                    params![qty, unit, min, cost, now, id],
                )
                .map_err(e)?;
                if (qty - old).abs() > 1e-9 {
                    crate::ops::move_log(&tx, Some(id), None, qty - old, "opening", "import", "Opening stock upload")?;
                }
                res.updated += 1;
            }
            None if unit.is_empty() => {
                res.err(n, format!("\"{name}\" is not in your items or raw materials. Add a Unit (kg, ltr, pcs) to add it as a raw material"));
            }
            None => {
                tx.execute(
                    "INSERT INTO materials(name, unit, stock, min_stock, cost, updated_at) VALUES (?1,?2,?3,?4,?5,?6)",
                    params![name.chars().take(80).collect::<String>(), unit, qty, min.unwrap_or(0.0), cost.unwrap_or(0), now],
                )
                .map_err(e)?;
                let id = tx.last_insert_rowid();
                if qty > 0.0 {
                    crate::ops::move_log(&tx, Some(id), None, qty, "opening", "import", "Opening stock upload")?;
                }
                res.added += 1;
            }
        }
    }
    db::audit(&tx, "stock_imported", &format!("{} updated, {} raw materials added", res.updated, res.added))?;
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

    #[test]
    fn customers_with_due_import_and_reimport() {
        let mut c = Connection::open_in_memory().unwrap();
        db::migrate_for_tests(&c);
        let file = "Customer Name,Mobile No,Address,Birthday,Balance\nAsha Verma,+91 98765 43210,Orai,15-08-1990,\"1,250.50\"\nRavi,9000000002,,,\nShyam Traders,,,,500\n,,,,\nBad,12345,,,10\nNeg,9000000003,,,-40\n";
        let r = import_customers(&mut c, rows(file)).unwrap();
        assert_eq!((r.added, r.updated, r.skipped), (3, 0, 2), "{:?}", r.errors);
        let (name, bday, addr): (String, String, String) = c.query_row("SELECT name, birthday, address FROM customers WHERE phone='9876543210'", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap();
        assert_eq!((name.as_str(), bday.as_str(), addr.as_str()), ("Asha Verma", "08-15", "Orai"));
        let due = |c: &Connection, who: &str| -> i64 { c.query_row("SELECT amount FROM credit_balances WHERE customer=?1", [who], |r| r.get(0)).unwrap_or(-1) };
        assert_eq!(due(&c, "Asha Verma"), 125050);
        assert_eq!(due(&c, "Shyam Traders"), 50000);
        assert_eq!(due(&c, "Ravi"), -1, "no due column value: no balance row");
        // the same file again: nothing doubles
        let r = import_customers(&mut c, rows(file)).unwrap();
        assert_eq!(r.updated, 2);
        assert_eq!(due(&c, "Asha Verma"), 125050);
        let n: i64 = c.query_row("SELECT COUNT(*) FROM customers", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 2);
        // a later file with a smaller due replaces it; an empty name keeps the old one
        import_customers(&mut c, rows("Mobile,Due\n9876543210,200\n")).unwrap();
        assert_eq!(due(&c, "Asha Verma"), 20000);
        let name: String = c.query_row("SELECT name FROM customers WHERE phone='9876543210'", [], |r| r.get(0)).unwrap();
        assert_eq!(name, "Asha Verma");
    }

    #[test]
    fn opening_stock_for_items_and_materials() {
        let mut c = Connection::open_in_memory().unwrap();
        db::migrate_for_tests(&c);
        import_items(&mut c, rows("Code,Item Name,Price,Stock\nR1,Rice 5kg,540,3\n"), "goods", false).unwrap();
        c.execute("INSERT INTO materials(name, unit, stock, min_stock, cost, updated_at) VALUES ('Paneer','kg',1.5,0,0,'x')", []).unwrap();
        let file = "Item,Code,Opening Stock,Unit,Reorder Level,Cost\nRice 5kg,,40,,,\n,R1,42,,,\nPaneer,,12.5,,2,320\nTomato,,8,kg,1,30\nOnion,,5,,,\nSalt,,-2,kg,,\n";
        let r = import_stock(&mut c, rows(file)).unwrap();
        assert_eq!((r.added, r.updated, r.skipped), (1, 3, 2), "{:?}", r.errors);
        let rice: i64 = c.query_row("SELECT stock FROM items WHERE code='R1'", [], |r| r.get(0)).unwrap();
        assert_eq!(rice, 42);
        let (p, pmin, pcost): (f64, f64, i64) = c.query_row("SELECT stock, min_stock, cost FROM materials WHERE name='Paneer'", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap();
        assert_eq!((p, pmin, pcost), (12.5, 2.0, 32000));
        let tomato: f64 = c.query_row("SELECT stock FROM materials WHERE name='Tomato'", [], |r| r.get(0)).unwrap();
        assert_eq!(tomato, 8.0);
        let moves: f64 = c.query_row("SELECT SUM(qty) FROM stock_moves WHERE kind='opening'", [], |r| r.get(0)).unwrap();
        assert_eq!(moves, (40.0 - 3.0) + 2.0 + 11.0 + 8.0);
        // the same file again changes nothing
        import_stock(&mut c, rows(file)).unwrap();
        let moves2: f64 = c.query_row("SELECT SUM(qty) FROM stock_moves WHERE kind='opening'", [], |r| r.get(0)).unwrap();
        let n: i64 = c.query_row("SELECT COUNT(*) FROM materials", [], |r| r.get(0)).unwrap();
        assert_eq!((moves2, n), (moves, 2));
    }
}
