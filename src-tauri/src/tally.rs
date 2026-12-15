//! Accounts handover: Tally Prime import file (sales vouchers) and GST e-invoice JSON (B2B bills).
//!
//! Tally: one Sales voucher per bill, with the ledgers it needs created first. CGST + SGST (intra-state).
//! e-invoice: NIC schema 1.1, for bills whose customer has a GSTIN; the owner uploads the file on the
//! e-invoice portal (bulk upload) — the IRN comes from the portal, not from this app.

use std::collections::BTreeMap;

use rusqlite::{params, Connection};

use crate::db::{self, e, Res};

struct Bill {
    id: i64,
    no: String,
    day: String,
    customer: String,
    phone: String,
    mode: String,
    subtotal: i64,
    discount: i64,
    gst: i64,
    round_off: i64,
    total: i64,
}

fn bills(conn: &Connection, from: &str, to: &str) -> Res<Vec<Bill>> {
    let mut st = conn
        .prepare(
            "SELECT id, no, day, customer, phone, mode, subtotal, discount, gst, round_off, total FROM bills
             WHERE day BETWEEN ?1 AND ?2 AND deleted_at IS NULL AND hidden = 0 ORDER BY day, id",
        )
        .map_err(e)?;
    let rows = st
        .query_map(params![from, to], |r| {
            Ok(Bill {
                id: r.get(0)?,
                no: r.get(1)?,
                day: r.get(2)?,
                customer: r.get(3)?,
                phone: r.get(4)?,
                mode: r.get(5)?,
                subtotal: r.get(6)?,
                discount: r.get(7)?,
                gst: r.get(8)?,
                round_off: r.get(9)?,
                total: r.get(10)?,
            })
        })
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    Ok(rows)
}

/// Line amounts (before discount) per GST rate.
fn by_rate(conn: &Connection, bill_id: i64) -> Res<BTreeMap<i64, i64>> {
    let mut st = conn.prepare("SELECT gst, SUM(amount) FROM bill_lines WHERE bill_id=?1 GROUP BY gst").map_err(e)?;
    let m = st.query_map(params![bill_id], |r| Ok((r.get(0)?, r.get(1)?))).map_err(e)?.collect::<Result<BTreeMap<i64, i64>, _>>().map_err(e)?;
    Ok(m)
}

/// Taxable value per rate after the bill discount; the last rate takes the rounding so that
/// taxable + GST + round off = bill total, always.
fn taxable(b: &Bill, rates: &BTreeMap<i64, i64>) -> Vec<(i64, i64)> {
    let factor = if b.subtotal > 0 { (b.subtotal - b.discount) as f64 / b.subtotal as f64 } else { 0.0 };
    let mut out: Vec<(i64, i64)> = rates.iter().map(|(r, a)| (*r, (*a as f64 * factor).round() as i64)).collect();
    let want = b.total - b.gst - b.round_off;
    let have: i64 = out.iter().map(|x| x.1).sum();
    if let Some(last) = out.last_mut() {
        last.1 += want - have;
    }
    out
}

fn rs(p: i64) -> String {
    let sign = if p < 0 { "-" } else { "" };
    format!("{sign}{}.{:02}", p.abs() / 100, p.abs() % 100)
}

fn x(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

fn mode_ledger(mode: &str) -> &'static str {
    match mode {
        "Cash" => "Cash",
        "UPI" => "UPI Collections",
        "Card" => "Card Collections",
        _ => "",
    }
}

/// A ledger entry: debit = money in (party), credit = sales / tax.
fn entry(ledger: &str, paise: i64, debit: bool) -> String {
    // Tally: debit amounts are negative and "deemed positive"
    let amt = if debit { -paise } else { paise };
    format!(
        "<ALLLEDGERENTRIES.LIST><LEDGERNAME>{}</LEDGERNAME><ISDEEMEDPOSITIVE>{}</ISDEEMEDPOSITIVE><AMOUNT>{}</AMOUNT></ALLLEDGERENTRIES.LIST>",
        x(ledger),
        if debit { "Yes" } else { "No" },
        rs(amt)
    )
}

fn ledger_master(name: &str, parent: &str, extra: &str) -> String {
    format!(
        "<TALLYMESSAGE xmlns:UDF=\"TallyUDF\"><LEDGER NAME=\"{n}\" ACTION=\"Create\"><NAME.LIST><NAME>{n}</NAME></NAME.LIST><PARENT>{p}</PARENT>{extra}</LEDGER></TALLYMESSAGE>",
        n = x(name),
        p = x(parent)
    )
}

/// Tally Prime import XML for the bills of a date range. Returns (xml, vouchers).
pub fn tally_xml(conn: &Connection, from: &str, to: &str) -> Res<(String, usize)> {
    let list = bills(conn, from, to)?;
    if list.is_empty() {
        return Err("No bills in this period".into());
    }
    let s = db::get_settings(conn)?;
    let company = s.get("tally_company").cloned().unwrap_or_default();
    let mut ledgers: BTreeMap<String, (String, String)> = BTreeMap::new();
    let mut vouchers = String::new();
    for b in &list {
        let rates = by_rate(conn, b.id)?;
        let parts: Vec<(String, i64)> = {
            let mut st = conn.prepare("SELECT mode, amount FROM bill_payments WHERE bill_id=?1 ORDER BY amount DESC").map_err(e)?;
            let v: Vec<(String, i64)> = st.query_map(params![b.id], |r| Ok((r.get(0)?, r.get(1)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
            v
        };
        let parts = if parts.is_empty() { vec![(b.mode.clone(), b.total)] } else { parts };
        let party_name = |mode: &str| -> String {
            match mode_ledger(mode) {
                "" => b.customer.trim().to_string(),
                l => l.to_string(),
            }
        };
        let mut body = String::new();
        for (m, amt) in &parts {
            let l = party_name(m);
            let parent = if mode_ledger(m).is_empty() { "Sundry Debtors" } else if m == "Cash" { "Cash-in-Hand" } else { "Bank Accounts" };
            ledgers.entry(l.clone()).or_insert((parent.into(), String::new()));
            body.push_str(&entry(&l, *amt, true));
        }
        for (rate, val) in taxable(b, &rates) {
            let l = if rate == 0 { "Sales Exempt".to_string() } else { format!("Sales @ {rate}% GST") };
            ledgers.entry(l.clone()).or_insert(("Sales Accounts".into(), "<ISGSTAPPLICABLE>Yes</ISGSTAPPLICABLE>".into()));
            body.push_str(&entry(&l, val, false));
        }
        if b.gst != 0 {
            let cgst = b.gst / 2;
            for (l, v, h) in [("Output CGST", cgst, "Central Tax"), ("Output SGST", b.gst - cgst, "State Tax")] {
                ledgers.entry(l.into()).or_insert(("Duties & Taxes".into(), format!("<TAXTYPE>GST</TAXTYPE><GSTDUTYHEAD>{h}</GSTDUTYHEAD>")));
                body.push_str(&entry(l, v, false));
            }
        }
        if b.round_off != 0 {
            ledgers.entry("Round Off".into()).or_insert(("Indirect Expenses".into(), String::new()));
            // a positive round off raised the bill: it is a credit
            body.push_str(&entry("Round Off", b.round_off, false));
        }
        let date = b.day.replace('-', "");
        let first = party_name(&parts[0].0);
        vouchers.push_str(&format!(
            "<TALLYMESSAGE xmlns:UDF=\"TallyUDF\"><VOUCHER VCHTYPE=\"Sales\" ACTION=\"Create\" OBJVIEW=\"Accounting Voucher View\"><DATE>{date}</DATE><EFFECTIVEDATE>{date}</EFFECTIVEDATE><VOUCHERTYPENAME>Sales</VOUCHERTYPENAME><VOUCHERNUMBER>{no}</VOUCHERNUMBER><REFERENCE>{no}</REFERENCE><PARTYLEDGERNAME>{party}</PARTYLEDGERNAME><NARRATION>{nar}</NARRATION><PERSISTEDVIEW>Accounting Voucher View</PERSISTEDVIEW>{body}</VOUCHER></TALLYMESSAGE>",
            no = x(&b.no),
            party = x(&first),
            nar = x(&format!("HoReCa One bill {} · {}{}", b.no, b.customer, if b.phone.is_empty() { String::new() } else { format!(" · {}", db::phone10(&b.phone)) })),
        ));
    }
    let masters: String = ledgers.iter().map(|(n, (p, extra))| ledger_master(n, p, extra)).collect();
    let company_tag = if company.trim().is_empty() { String::new() } else { format!("<STATICVARIABLES><SVCURRENTCOMPANY>{}</SVCURRENTCOMPANY></STATICVARIABLES>", x(company.trim())) };
    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ENVELOPE><HEADER><TALLYREQUEST>Import Data</TALLYREQUEST></HEADER><BODY><IMPORTDATA><REQUESTDESC><REPORTNAME>All Masters</REPORTNAME>{company_tag}</REQUESTDESC><REQUESTDATA>{masters}</REQUESTDATA></IMPORTDATA><IMPORTDATA><REQUESTDESC><REPORTNAME>Vouchers</REPORTNAME>{company_tag}</REQUESTDESC><REQUESTDATA>{vouchers}</REQUESTDATA></IMPORTDATA></BODY></ENVELOPE>\n"
    );
    Ok((xml, list.len()))
}

// ---------------------------------------------------------------- e-invoice

fn pin_of(addr: &str) -> Option<String> {
    let d: Vec<char> = addr.chars().collect();
    let mut i = 0;
    let mut found = None;
    while i < d.len() {
        if d[i].is_ascii_digit() {
            let j = (i..d.len()).find(|&k| !d[k].is_ascii_digit()).unwrap_or(d.len());
            if j - i == 6 && d[i] != '0' {
                found = Some(d[i..j].iter().collect());
            }
            i = j;
        } else {
            i += 1;
        }
    }
    found
}

/// Town from an address: the part just before the PIN code, or the last part.
fn town_of(addr: &str) -> String {
    let parts: Vec<String> = addr
        .split([',', '\n', '-'])
        .map(|p| p.trim().trim_matches(|c: char| c.is_ascii_digit() || c.is_whitespace()).trim().to_string())
        .filter(|p| p.chars().count() >= 3)
        .collect();
    parts.last().cloned().unwrap_or_else(|| addr.trim().to_string()).chars().take(50).collect()
}

fn valid_gstin(g: &str) -> bool {
    g.len() == 15 && g.chars().all(|c| c.is_ascii_alphanumeric()) && g[..2].chars().all(|c| c.is_ascii_digit())
}

fn r2(p: i64) -> serde_json::Value {
    serde_json::json!((p as f64) / 100.0)
}

/// e-invoice JSON (NIC schema 1.1) for the B2B bills of a period: bills whose customer has a GSTIN.
/// Returns (json, invoices, skipped bill numbers with the reason).
pub fn einvoice_json(conn: &Connection, from: &str, to: &str) -> Res<(String, usize, Vec<String>)> {
    let s = db::get_settings(conn)?;
    let seller_gstin = s.get("gstin").cloned().unwrap_or_default().trim().to_uppercase();
    if !valid_gstin(&seller_gstin) {
        return Err("Add your business GSTIN in Settings → Business first".into());
    }
    let addr = s.get("address").cloned().unwrap_or_default();
    let Some(pin) = pin_of(&addr) else {
        return Err("Add the 6-digit PIN code to your business address in Settings → Business".into());
    };
    let name = s.get("shop_name").cloned().unwrap_or_default();
    let seller = serde_json::json!({
        "Gstin": seller_gstin, "LglNm": name.chars().take(100).collect::<String>(), "Addr1": addr.replace('\n', ", ").chars().take(100).collect::<String>(),
        "Loc": town_of(&addr), "Pin": pin.parse::<i64>().unwrap_or(0), "Stcd": &seller_gstin[..2],
    });
    let mut out = vec![];
    let mut skipped = vec![];
    for b in bills(conn, from, to)? {
        let phone = db::phone10(&b.phone);
        if phone.is_empty() {
            continue;
        }
        let cust: Option<(String, String, String)> = conn
            .query_row("SELECT name, gstin, address FROM customers WHERE phone=?1 AND deleted_at IS NULL", params![phone], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .ok();
        let Some((cname, gstin, caddr)) = cust else { continue };
        let gstin = gstin.trim().to_uppercase();
        if gstin.is_empty() {
            continue;
        }
        if !valid_gstin(&gstin) {
            skipped.push(format!("{}: customer GSTIN is not valid", b.no));
            continue;
        }
        let Some(cpin) = pin_of(&caddr) else {
            skipped.push(format!("{}: add the PIN code to {}'s address (Customers)", b.no, if cname.is_empty() { &b.customer } else { &cname }));
            continue;
        };
        if b.no.len() > 16 {
            skipped.push(format!("{}: bill number longer than 16 characters", b.no));
            continue;
        }
        let mut st = conn
            .prepare("SELECT l.name, l.qty, l.price, l.gst, l.amount, i.hsn, i.kind FROM bill_lines l JOIN items i ON i.id=l.item_id WHERE l.bill_id=?1 ORDER BY l.id")
            .map_err(e)?;
        let lines: Vec<(String, i64, i64, i64, i64, String, String)> = st
            .query_map(params![b.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))
            .map_err(e)?
            .collect::<Result<_, _>>()
            .map_err(e)?;
        let factor = if b.subtotal > 0 { b.discount as f64 / b.subtotal as f64 } else { 0.0 };
        let (mut ass_t, mut cg_t, mut sg_t) = (0i64, 0i64, 0i64);
        let mut items = vec![];
        let mut bad = None;
        for (n, (lname, qty, price, rate, amount, hsn, kind)) in lines.iter().enumerate() {
            let service = kind != "goods";
            let hsn = if hsn.trim().is_empty() && service { "996331".to_string() } else { hsn.trim().to_string() };
            if hsn.len() < 4 {
                bad = Some(format!("{}: add the HSN code of {lname} (Menu / Items)", b.no));
                break;
            }
            let disc = (*amount as f64 * factor).round() as i64;
            let ass = amount - disc;
            let tax = (ass as f64 * *rate as f64 / 100.0).round() as i64;
            let cg = tax / 2;
            let sg = tax - cg;
            ass_t += ass;
            cg_t += cg;
            sg_t += sg;
            items.push(serde_json::json!({
                "SlNo": (n + 1).to_string(), "PrdDesc": lname.chars().take(300).collect::<String>(), "IsServc": if service { "Y" } else { "N" },
                "HsnCd": hsn, "Qty": qty, "Unit": if service { "OTH" } else { "NOS" }, "UnitPrice": r2(*price), "TotAmt": r2(*amount),
                "Discount": r2(disc), "AssAmt": r2(ass), "GstRt": rate, "CgstAmt": r2(cg), "SgstAmt": r2(sg), "IgstAmt": 0,
                "TotItemVal": r2(ass + cg + sg),
            }));
        }
        if let Some(m) = bad {
            skipped.push(m);
            continue;
        }
        let rnd = b.total - (ass_t + cg_t + sg_t);
        let d = &b.day;
        out.push(serde_json::json!({
            "Version": "1.1",
            "TranDtls": { "TaxSch": "GST", "SupTyp": "B2B", "RegRev": "N" },
            "DocDtls": { "Typ": "INV", "No": b.no, "Dt": format!("{}/{}/{}", &d[8..10], &d[5..7], &d[..4]) },
            "SellerDtls": seller,
            "BuyerDtls": {
                "Gstin": gstin, "LglNm": if cname.trim().is_empty() { b.customer.clone() } else { cname.clone() }, "Pos": &gstin[..2],
                "Addr1": caddr.replace('\n', ", ").chars().take(100).collect::<String>(), "Loc": town_of(&caddr), "Pin": cpin.parse::<i64>().unwrap_or(0), "Stcd": &gstin[..2],
            },
            "ItemList": items,
            "ValDtls": { "AssVal": r2(ass_t), "CgstVal": r2(cg_t), "SgstVal": r2(sg_t), "IgstVal": 0, "RndOffAmt": r2(rnd), "TotInvVal": r2(b.total) },
        }));
    }
    if out.is_empty() {
        return Err(if skipped.is_empty() {
            "No B2B bills in this period. A bill is B2B when its customer mobile has a GSTIN in Customers.".into()
        } else {
            format!("No bill could be made into an e-invoice: {}", skipped.join("; "))
        });
    }
    let n = out.len();
    Ok((serde_json::to_string_pretty(&out).map_err(e)?, n, skipped))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tally_balances_and_einvoice() {
        let mut c = Connection::open_in_memory().unwrap();
        db::migrate_for_tests(&c);
        crate::horeca::seed(&mut c, false).unwrap();
        let ids: Vec<i64> = c.prepare("SELECT id FROM items WHERE kind='menu' ORDER BY id LIMIT 2").unwrap().query_map([], |r| r.get(0)).unwrap().flatten().collect();
        let day = db::today();
        db::save_bill(&mut c, db::NewBill { redeem: 0, customer: "Ravi".into(), phone: Some("9000000011".into()), mode: "Cash".into(), discount: 1000, lines: vec![db::NewLine { item_id: ids[0], qty: 3, opts: vec![] }, db::NewLine { item_id: ids[1], qty: 1, opts: vec![] }], whatsapp: Some(false), split: vec![], channel: None, day: None }).unwrap();
        db::save_bill(&mut c, db::NewBill { redeem: 0, customer: "Sharma Traders".into(), phone: Some("9000000022".into()), mode: "Cash".into(), discount: 0, lines: vec![db::NewLine { item_id: ids[1], qty: 2, opts: vec![] }], whatsapp: Some(false), split: vec![db::Pay { mode: "UPI".into(), amount: 5000 }, db::Pay { mode: "Credit".into(), amount: 0 }], channel: None, day: None }).unwrap();
        let (xml, n) = tally_xml(&c, &day, &day).unwrap();
        assert_eq!(n, 2);
        // every voucher balances: debits (negative) + credits = 0
        for v in xml.split("<VOUCHER ").skip(1) {
            let sum: f64 = v.split("<AMOUNT>").skip(1).map(|a| a.split('<').next().unwrap().parse::<f64>().unwrap()).sum();
            assert!(sum.abs() < 0.001, "voucher does not balance: {sum}");
        }
        assert!(xml.contains("Sundry Debtors") && xml.contains("UPI Collections") && xml.contains("Output CGST"));
        // e-invoice: needs seller GSTIN + PIN and a customer GSTIN
        assert!(einvoice_json(&c, &day, &day).is_err());
        db::save_settings(&mut c, [("gstin".to_string(), "09ABCDE1234F1Z5".to_string()), ("address".to_string(), "Station Road, Orai 285001".to_string())].into()).unwrap();
        assert!(einvoice_json(&c, &day, &day).unwrap_err().contains("No B2B"));
        c.execute("UPDATE customers SET gstin='09AAACS1234K1Z2', address='Main Market, Jhansi 284001' WHERE phone='9000000022'", []).unwrap();
        let (j, n, skipped) = einvoice_json(&c, &day, &day).unwrap();
        assert_eq!((n, skipped.len()), (1, 0));
        let v: serde_json::Value = serde_json::from_str(&j).unwrap();
        let inv = &v[0];
        assert_eq!(inv["BuyerDtls"]["Pin"], 284001);
        assert_eq!(inv["SellerDtls"]["Loc"], "Orai");
        let total = inv["ValDtls"]["TotInvVal"].as_f64().unwrap();
        let parts = inv["ValDtls"]["AssVal"].as_f64().unwrap() + inv["ValDtls"]["CgstVal"].as_f64().unwrap() + inv["ValDtls"]["SgstVal"].as_f64().unwrap() + inv["ValDtls"]["RndOffAmt"].as_f64().unwrap();
        assert!((total - parts).abs() < 0.001);
    }

    #[test]
    fn pin_and_town() {
        assert_eq!(pin_of("12 Station Road, Orai, Jalaun 285001").as_deref(), Some("285001"));
        assert_eq!(pin_of("Shop 4, Orai"), None);
        assert_eq!(town_of("12 Station Road, Orai 285001"), "Orai");
    }
}
