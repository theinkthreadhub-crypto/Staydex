//! Guest folio (hotel PMS phase 2, with restaurant posting from phase 5): the running account of a stay.
//!
//! Charges: room nights (posted by the night audit, the rest at check-out), restaurant bills posted to
//! the room, room-service orders, laundry, minibar, extra bed, late check-out and other charges.
//! Money: advance at check-in, payments during the stay, refunds. A company can pay the room
//! (or everything): check-out then makes two GST bills, the guest's and the company's.

use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};

use crate::db::{self, e, now_iso, BillSummary, Pay, PricedLine, Res};

pub const KINDS: [&str; 7] = ["room", "restaurant", "laundry", "minibar", "extra_bed", "late_checkout", "other"];
pub const PAY_MODES: [&str; 3] = ["Cash", "UPI", "Card"];

#[derive(Serialize, Debug, Clone)]
pub struct FolioLine {
    /// 0 = not posted yet (room nights still to come, open room-service order)
    pub id: i64,
    pub kind: String,
    pub name: String,
    pub qty: i64,
    pub price: i64,
    pub gst: i64,
    pub folio: String,
    pub at: String,
    pub user: String,
    pub void: bool,
}

#[derive(Serialize, Debug, Clone)]
pub struct FolioPay {
    pub id: i64,
    pub kind: String,
    pub mode: String,
    pub amount: i64,
    pub note: String,
    pub at: String,
    pub user: String,
}

#[derive(Serialize, Debug)]
pub struct Folio {
    pub stay_id: i64,
    pub room_no: String,
    pub room_type: String,
    pub guest: String,
    pub phone: String,
    pub check_in: String,
    pub nights: i64,
    pub rate: i64,
    pub gst: i64,
    pub company: String,
    pub company_gstin: String,
    pub company_pays: String,
    pub lines: Vec<FolioLine>,
    pub payments: Vec<FolioPay>,
    /// totals with GST (before any check-out discount)
    pub guest_total: i64,
    pub company_total: i64,
    /// advance + payments − refunds
    pub paid: i64,
    /// guest total − paid (company folio is billed to the company)
    pub balance: i64,
}

struct Stay {
    room_id: i64,
    room_no: String,
    room_type: String,
    guest: String,
    phone: String,
    status: String,
    check_in: String,
    nights: i64,
    rate: i64,
    gst: i64,
    advance: i64,
    company: String,
    company_gstin: String,
    company_pays: String,
}

fn stay(conn: &Connection, stay_id: i64) -> Res<Stay> {
    conn.query_row(
        "SELECT s.room_id, r.no, r.type, s.guest, s.phone, s.status, s.check_in, s.nights, COALESCE(NULLIF(s.rate,0), r.rate), r.gst, s.advance,
                s.company, s.company_gstin, s.company_pays
         FROM hrc_stays s JOIN hrc_rooms r ON r.id=s.room_id WHERE s.id=?1",
        params![stay_id],
        |r| {
            Ok(Stay {
                room_id: r.get(0)?,
                room_no: r.get(1)?,
                room_type: r.get(2)?,
                guest: r.get(3)?,
                phone: r.get(4)?,
                status: r.get(5)?,
                check_in: r.get(6)?,
                nights: r.get(7)?,
                rate: r.get(8)?,
                gst: r.get(9)?,
                advance: r.get(10)?,
                company: r.get(11)?,
                company_gstin: r.get(12)?,
                company_pays: r.get(13)?,
            })
        },
    )
    .map_err(|_| "Stay not found".to_string())
}

fn open_stay(conn: &Connection, stay_id: i64) -> Res<Stay> {
    let s = stay(conn, stay_id)?;
    if s.status != "in" {
        return Err("Guest has already checked out".into());
    }
    Ok(s)
}

/// Which folio a charge goes to when the company pays.
fn folio_for(s: &Stay, kind: &str) -> &'static str {
    match s.company_pays.as_str() {
        "all" => "company",
        "room" if kind == "room" => "company",
        _ => "guest",
    }
}

fn with_gst_total(lines: &[(i64, i64, i64)]) -> i64 {
    if lines.is_empty() {
        0
    } else {
        db::compute_totals(lines, 0).total
    }
}

/// Room nights posted so far (night audit) and not voided.
fn posted_nights(conn: &Connection, stay_id: i64) -> Res<i64> {
    conn.query_row("SELECT COALESCE(SUM(qty),0) FROM folio_items WHERE stay_id=?1 AND kind='room' AND void=0", params![stay_id], |r| r.get(0)).map_err(e)
}

/// The whole folio of a stay, with `nights` as the planned nights for the room charge still to post.
pub fn folio(conn: &Connection, stay_id: i64, nights: Option<i64>) -> Res<Folio> {
    let s = stay(conn, stay_id)?;
    let mut st = conn
        .prepare("SELECT id, kind, name, qty, price, gst, folio, at, user, void FROM folio_items WHERE stay_id=?1 ORDER BY id")
        .map_err(e)?;
    let mut lines: Vec<FolioLine> = st
        .query_map(params![stay_id], |r| {
            Ok(FolioLine { id: r.get(0)?, kind: r.get(1)?, name: r.get(2)?, qty: r.get(3)?, price: r.get(4)?, gst: r.get(5)?, folio: r.get(6)?, at: r.get(7)?, user: r.get(8)?, void: r.get::<_, i64>(9)? != 0 })
        })
        .map_err(e)?
        .collect::<Result<_, _>>()
        .map_err(e)?;
    let posted = posted_nights(conn, stay_id)?;
    let want = nights.unwrap_or(s.nights).max(1);
    if want > posted {
        lines.push(FolioLine {
            id: 0,
            kind: "room".into(),
            name: format!("Room {} · {} ({} night{} to post)", s.room_no, s.room_type, want - posted, if want - posted == 1 { "" } else { "s" }),
            qty: want - posted,
            price: s.rate,
            gst: s.gst,
            folio: folio_for(&s, "room").into(),
            at: String::new(),
            user: String::new(),
            void: false,
        });
    }
    // open room-service orders
    let mut st = conn
        .prepare("SELECT l.name, l.qty, l.price, l.gst, o.opened_at FROM hrc_orders o JOIN hrc_order_lines l ON l.order_id=o.id WHERE o.stay_id=?1 AND o.status='open' AND l.void=0 ORDER BY l.id")
        .map_err(e)?;
    let svc: Vec<(String, i64, i64, i64, String)> = st.query_map(params![stay_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    for (name, qty, price, gst, at) in svc {
        lines.push(FolioLine { id: 0, kind: "room_service".into(), name, qty, price, gst, folio: folio_for(&s, "room_service").into(), at, user: String::new(), void: false });
    }
    let mut st = conn.prepare("SELECT id, kind, mode, amount, note, at, user FROM folio_payments WHERE stay_id=?1 ORDER BY id").map_err(e)?;
    let mut payments: Vec<FolioPay> = st
        .query_map(params![stay_id], |r| Ok(FolioPay { id: r.get(0)?, kind: r.get(1)?, mode: r.get(2)?, amount: r.get(3)?, note: r.get(4)?, at: r.get(5)?, user: r.get(6)? }))
        .map_err(e)?
        .collect::<Result<_, _>>()
        .map_err(e)?;
    if s.advance > 0 {
        // the advance typed at check-in (before folios): shown as the first payment
        payments.insert(0, FolioPay { id: 0, kind: "advance".into(), mode: "Advance".into(), amount: s.advance, note: "At check-in".into(), at: s.check_in.clone(), user: String::new() });
    }
    let part = |f: &str| -> Vec<(i64, i64, i64)> { lines.iter().filter(|l| !l.void && l.folio == f).map(|l| (l.price, l.qty, l.gst)).collect() };
    let guest_total = with_gst_total(&part("guest"));
    let company_total = with_gst_total(&part("company"));
    let paid = paid_total(&payments);
    Ok(Folio {
        stay_id,
        room_no: s.room_no,
        room_type: s.room_type,
        guest: s.guest,
        phone: s.phone,
        check_in: s.check_in,
        nights: want,
        rate: s.rate,
        gst: s.gst,
        company: s.company,
        company_gstin: s.company_gstin,
        company_pays: s.company_pays,
        lines,
        payments,
        guest_total,
        company_total,
        paid,
        balance: guest_total - paid,
    })
}

fn paid_total(p: &[FolioPay]) -> i64 {
    p.iter().map(|x| if x.kind == "refund" { -x.amount } else { x.amount }).sum()
}

#[derive(Deserialize, Debug)]
pub struct ChargeInput {
    pub stay_id: i64,
    pub kind: String,
    pub name: String,
    #[serde(default)]
    pub qty: i64,
    /// paise; before GST unless `gst_incl`
    pub price: i64,
    pub gst: i64,
    #[serde(default)]
    pub gst_incl: bool,
    /// guest | company ('' = by the company rule)
    #[serde(default)]
    pub folio: String,
}

/// Laundry, minibar, extra bed, late check-out or any other charge on the room.
pub fn post_charge(conn: &Connection, c: ChargeInput) -> Res<i64> {
    let s = open_stay(conn, c.stay_id)?;
    if !KINDS.contains(&c.kind.as_str()) || c.kind == "room" || c.kind == "restaurant" {
        return Err("Choose what the charge is for".into());
    }
    let name = c.name.trim();
    if name.is_empty() || name.chars().count() > 80 {
        return Err("Describe the charge (max 80 characters)".into());
    }
    if !crate::pms::GST_RATES.contains(&c.gst) {
        return Err("GST must be 0, 5, 12, 18 or 28%".into());
    }
    let qty = if c.qty <= 0 { 1 } else { c.qty.min(999) };
    if c.price <= 0 || c.price > 100_000_000 {
        return Err("Enter the amount".into());
    }
    let price = if c.gst_incl { db::ex_gst(c.price, c.gst) } else { c.price };
    let folio = match c.folio.as_str() {
        "guest" | "company" => c.folio.as_str(),
        _ => folio_for(&s, &c.kind),
    };
    if folio == "company" && s.company.is_empty() {
        return Err("Add the company first (Folio → Company billing)".into());
    }
    conn.execute(
        "INSERT INTO folio_items(stay_id, kind, name, qty, price, gst, folio, at, user) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
        params![c.stay_id, c.kind, name, qty, price, c.gst, folio, now_iso(), db::current_user()],
    )
    .map_err(e)?;
    let id = conn.last_insert_rowid();
    db::audit(conn, "folio_charge", &format!("Room {} · {name} · {qty} × ₹{}", s.room_no, price / 100))?;
    Ok(id)
}

/// A wrong charge is voided (kept, struck through), never deleted.
pub fn void_charge(conn: &Connection, id: i64, reason: &str) -> Res<()> {
    let (stay_id, name, void): (i64, String, i64) = conn
        .query_row("SELECT stay_id, name, void FROM folio_items WHERE id=?1", params![id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .map_err(|_| "Charge not found".to_string())?;
    open_stay(conn, stay_id)?;
    if void != 0 {
        return Err("Already removed".into());
    }
    if reason.trim().is_empty() {
        return Err("Give a reason".into());
    }
    crate::auth::can(conn, "bill_edit")?;
    conn.execute("UPDATE folio_items SET void=1, void_reason=?1 WHERE id=?2", params![reason.trim(), id]).map_err(e)?;
    db::audit(conn, "folio_void", &format!("{name} · {}", reason.trim()))
}

/// Money taken (advance / payment) or given back (refund) during the stay.
pub fn add_payment(conn: &Connection, stay_id: i64, kind: &str, mode: &str, amount: i64, note: &str) -> Res<i64> {
    let s = open_stay(conn, stay_id)?;
    if !["advance", "payment", "refund"].contains(&kind) {
        return Err("Unknown payment".into());
    }
    if !PAY_MODES.contains(&mode) {
        return Err("Choose Cash, UPI or Card".into());
    }
    if amount <= 0 || amount > 100_000_000 {
        return Err("Enter the amount".into());
    }
    if kind == "refund" {
        let f = folio(conn, stay_id, None)?;
        if amount > f.paid {
            return Err(format!("Only ₹{} has been paid", f.paid / 100));
        }
    }
    conn.execute(
        "INSERT INTO folio_payments(stay_id, kind, mode, amount, note, at, user) VALUES (?1,?2,?3,?4,?5,?6,?7)",
        params![stay_id, kind, mode, amount, note.trim().chars().take(80).collect::<String>(), now_iso(), db::current_user()],
    )
    .map_err(e)?;
    let id = conn.last_insert_rowid();
    db::audit(conn, &format!("folio_{kind}"), &format!("Room {} · {mode} ₹{}", s.room_no, amount / 100))?;
    Ok(id)
}

/// Company billing: who pays (room only or everything), name and GSTIN on the company's invoice.
pub fn set_company(conn: &Connection, stay_id: i64, company: &str, gstin: &str, pays: &str) -> Res<()> {
    open_stay(conn, stay_id)?;
    let company = company.trim();
    let gstin = gstin.trim().to_uppercase();
    if !["", "room", "all"].contains(&pays) {
        return Err("Choose what the company pays".into());
    }
    if !pays.is_empty() && company.is_empty() {
        return Err("Enter the company name".into());
    }
    if !gstin.is_empty() && (gstin.len() != 15 || !gstin.chars().all(|c| c.is_ascii_alphanumeric())) {
        return Err("GSTIN must be 15 letters and digits".into());
    }
    conn.execute("UPDATE hrc_stays SET company=?1, company_gstin=?2, company_pays=?3, updated_at=?4 WHERE id=?5", params![company, gstin, pays, now_iso(), stay_id]).map_err(e)?;
    // charges follow the new rule (manual company / guest choices on extras are kept when the rule allows them)
    let (room_to, rest_to) = match pays {
        "all" => ("company", "company"),
        "room" => ("company", "guest"),
        _ => ("guest", "guest"),
    };
    conn.execute("UPDATE folio_items SET folio=?1 WHERE stay_id=?2 AND kind='room'", params![room_to, stay_id]).map_err(e)?;
    if pays != "room" {
        conn.execute("UPDATE folio_items SET folio=?1 WHERE stay_id=?2 AND kind!='room'", params![rest_to, stay_id]).map_err(e)?;
    }
    if !company.is_empty() {
        // the company's invoice shows its GSTIN (customers keyed by name)
        let key = db::name_key(company);
        db::upsert_customer(conn, &key, company)?;
        if !gstin.is_empty() {
            conn.execute("UPDATE customers SET gstin=?1 WHERE phone=?2", params![gstin, key]).map_err(e)?;
        }
    }
    db::audit(conn, "folio_company", &format!("{company} · pays {}", if pays.is_empty() { "nothing" } else { pays }))
}

/// Restaurant bill posted to a guest's room (counter or table): it is added to the folio and paid at check-out.
pub fn post_to_room(tx: &Transaction, stay_id: i64, lines: &[db::NewLine], what: &str) -> Res<i64> {
    let s = open_stay(tx, stay_id)?;
    if lines.is_empty() {
        return Err("Nothing to post".into());
    }
    let folio = folio_for(&s, "restaurant");
    let now = now_iso();
    let user = db::current_user();
    let mut total = 0;
    for l in lines {
        if l.qty <= 0 {
            continue;
        }
        let item = db::get_item(tx, l.item_id)?;
        let (name, price, opts) = crate::options::priced(tx, &item, &l.opts)?;
        tx.execute(
            "INSERT INTO folio_items(stay_id, kind, name, qty, price, gst, item_id, opts, folio, at, user) VALUES (?1,'restaurant',?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            params![stay_id, name, l.qty, price, item.gst, item.id, opts, folio, now, user],
        )
        .map_err(e)?;
        total += price * l.qty;
    }
    db::audit(tx, "posted_to_room", &format!("{what} → Room {} · ₹{}", s.room_no, total / 100))?;
    Ok(total)
}

/// The item a folio line is billed under when it has none (laundry, minibar…).
fn hotel_item(tx: &Transaction) -> Res<i64> {
    if let Some(id) = tx.query_row("SELECT id FROM items WHERE code='HOTEL'", [], |r| r.get(0)).optional().map_err(e)? {
        return Ok(id);
    }
    tx.execute(
        "INSERT INTO items(uid, code, name, cat, price, gst, stock, kind, veg, track_stock, updated_at) VALUES (?1,'HOTEL','Hotel charges','Rooms',0,0,0,'service',1,0,?2)",
        params![db::uid(), now_iso()],
    )
    .map_err(e)?;
    Ok(tx.last_insert_rowid())
}

/// One payment part → that mode and no split; several → the split (the last part takes the rest).
fn one_or_split(parts: Vec<Pay>, fallback: &str) -> (String, Vec<Pay>) {
    match parts.len() {
        0 => (fallback.to_string(), vec![]),
        1 => (parts[0].mode.clone(), vec![]),
        _ => (fallback.to_string(), parts),
    }
}

#[derive(Deserialize, Debug)]
pub struct CheckOutInput {
    pub stay_id: i64,
    pub nights: i64,
    /// how the guest pays what is left (after the folio payments)
    pub mode: String,
    #[serde(default)]
    pub split: Vec<Pay>,
    /// discount on the guest bill (paise)
    #[serde(default)]
    pub discount: i64,
    /// how the company pays its bill: Credit (due, default), Cash, UPI, Card
    #[serde(default)]
    pub company_mode: String,
}

/// Check-out from the folio: the room nights still to post, every charge, room service and payments.
/// One bill for the guest and, when a company pays, one for the company. The room goes to cleaning.
pub fn check_out(conn: &mut Connection, c: CheckOutInput) -> Res<Vec<BillSummary>> {
    let tx = conn.transaction().map_err(e)?;
    let s = open_stay(&tx, c.stay_id)?;
    let nights = c.nights.clamp(1, 365);
    let posted = posted_nights(&tx, c.stay_id)?;
    if nights < posted {
        return Err(format!("{posted} nights are already posted by the night audit"));
    }
    let room_item: i64 = tx.query_row("SELECT id FROM items WHERE code='ROOM'", [], |r| r.get(0)).map_err(e)?;
    let other_item = hotel_item(&tx)?;
    let room_name = format!("Room {} · {}", s.room_no, s.room_type);
    let mut guest: Vec<PricedLine> = vec![];
    let mut company: Vec<PricedLine> = vec![];
    let mut push = |folio: &str, l: PricedLine| if folio == "company" { company.push(l) } else { guest.push(l) };
    // room nights: posted (grouped by rate) + the rest at the stay rate
    let mut st = tx.prepare("SELECT price, gst, folio, SUM(qty) FROM folio_items WHERE stay_id=?1 AND kind='room' AND void=0 GROUP BY price, gst, folio").map_err(e)?;
    let rooms: Vec<(i64, i64, String, i64)> = st.query_map(params![c.stay_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    drop(st);
    for (price, gst, folio, qty) in rooms {
        push(&folio, PricedLine { item_id: room_item, name: room_name.clone(), qty, price, gst, track_stock: false, opts: String::new() });
    }
    if nights > posted {
        push(folio_for(&s, "room"), PricedLine { item_id: room_item, name: room_name.clone(), qty: nights - posted, price: s.rate, gst: s.gst, track_stock: false, opts: String::new() });
    }
    // other charges (restaurant postings keep their menu item)
    let mut st = tx.prepare("SELECT name, qty, price, gst, item_id, opts, folio FROM folio_items WHERE stay_id=?1 AND kind!='room' AND void=0 ORDER BY id").map_err(e)?;
    #[allow(clippy::type_complexity)]
    let extras: Vec<(String, i64, i64, i64, Option<i64>, String, String)> =
        st.query_map(params![c.stay_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    drop(st);
    for (name, qty, price, gst, item, opts, folio) in extras {
        push(&folio, PricedLine { item_id: item.unwrap_or(other_item), name, qty, price, gst, track_stock: false, opts });
    }
    // room-service orders
    let mut st = tx.prepare("SELECT id FROM hrc_orders WHERE stay_id=?1 AND status='open'").map_err(e)?;
    let orders: Vec<i64> = st.query_map(params![c.stay_id], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    drop(st);
    for oid in &orders {
        for l in crate::horeca::order_lines(&tx, *oid)? {
            push(folio_for(&s, "room_service"), PricedLine { item_id: l.item_id, name: l.name, qty: l.qty, price: l.price, gst: l.gst, track_stock: false, opts: l.opts });
        }
    }
    if !company.is_empty() && s.company.is_empty() {
        return Err("Add the company name (Folio → Company billing)".into());
    }
    // money already taken, by mode (advance at check-in counts as the mode chosen now)
    let mut paid: Vec<Pay> = vec![];
    if s.advance > 0 {
        paid.push(Pay { mode: if PAY_MODES.contains(&c.mode.as_str()) { c.mode.clone() } else { "Cash".into() }, amount: s.advance });
    }
    let mut st = tx.prepare("SELECT kind, mode, amount FROM folio_payments WHERE stay_id=?1").map_err(e)?;
    let rows: Vec<(String, String, i64)> = st.query_map(params![c.stay_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    drop(st);
    for (kind, mode, amount) in rows {
        let a = if kind == "refund" { -amount } else { amount };
        match paid.iter_mut().find(|p| p.mode == mode) {
            Some(p) => p.amount += a,
            None => paid.push(Pay { mode, amount: a }),
        }
    }
    // a refund in one mode comes out of money taken in another (largest first)
    let mut owed: i64 = paid.iter().filter(|p| p.amount < 0).map(|p| -p.amount).sum();
    paid.retain(|p| p.amount > 0);
    paid.sort_by_key(|p| std::cmp::Reverse(p.amount));
    for p in paid.iter_mut() {
        let cut = p.amount.min(owed);
        p.amount -= cut;
        owed -= cut;
    }
    paid.retain(|p| p.amount > 0);
    let now = now_iso();
    let mut bills = vec![];
    let mut first_bill: Option<i64> = None;
    let mut company_bill: Option<i64> = None;
    // the guest's payments go to the guest's bill; what is left over must be refunded first
    let mut left = paid.clone();
    let take = |left: &mut Vec<Pay>, total: i64| -> Vec<Pay> {
        let mut out = vec![];
        let mut need = total;
        for p in left.iter_mut() {
            if need <= 0 {
                break;
            }
            let a = p.amount.min(need);
            if a > 0 {
                out.push(Pay { mode: p.mode.clone(), amount: a });
                p.amount -= a;
                need -= a;
            }
        }
        left.retain(|p| p.amount > 0);
        out
    };
    let settle = |prepaid: Vec<Pay>, total: i64, rest_mode: &str, extra: &[Pay]| -> Vec<Pay> {
        let pre: i64 = prepaid.iter().map(|p| p.amount).sum();
        let mut parts = prepaid;
        if total - pre > 0 {
            if extra.len() > 1 {
                // the screen's split for the part still to pay
                parts.extend(extra.iter().cloned());
            } else {
                parts.push(Pay { mode: rest_mode.to_string(), amount: total - pre });
            }
        }
        parts
    };
    if !guest.is_empty() {
        let t = db::compute_totals(&guest.iter().map(|l| (l.price, l.qty, l.gst)).collect::<Vec<_>>(), c.discount);
        let pre = take(&mut left, t.total);
        let (mode, parts) = one_or_split(settle(pre, t.total, &c.mode, &c.split), &c.mode);
        let (id, b) = db::insert_bill(&tx, &s.guest, &s.phone, &mode, "room", &guest, c.discount, &parts)?;
        first_bill = Some(id);
        bills.push(b);
    }
    if !company.is_empty() {
        let t = db::compute_totals(&company.iter().map(|l| (l.price, l.qty, l.gst)).collect::<Vec<_>>(), if guest.is_empty() { c.discount } else { 0 });
        let mode = if c.company_mode.is_empty() { "Credit".to_string() } else { c.company_mode.clone() };
        // the guest's money stays with the guest's bill; the company is billed in full
        let (mode, parts) = one_or_split(settle(vec![], t.total, &mode, &[]), &mode);
        let (id, b) = db::insert_bill(&tx, &s.company, "", &mode, "room", &company, if guest.is_empty() { c.discount } else { 0 }, &parts)?;
        company_bill = Some(id);
        bills.push(b);
    }
    let over: i64 = left.iter().map(|p| p.amount).sum();
    if over > 0 {
        return Err(format!("₹{} more was paid than the bill. Give it back first (Folio → Refund).", over / 100));
    }
    let main = first_bill.or(company_bill);
    for oid in &orders {
        tx.execute("UPDATE hrc_orders SET status='billed', bill_id=?1, closed_at=?2, updated_at=?2 WHERE id=?3", params![main, now, oid]).map_err(e)?;
    }
    tx.execute(
        "UPDATE hrc_stays SET status='out', check_out=?1, nights=?2, bill_id=?3, company_bill_id=?4, updated_at=?1 WHERE id=?5",
        params![now, nights, main, company_bill, c.stay_id],
    )
    .map_err(e)?;
    tx.execute("UPDATE hrc_rooms SET status='cleaning', hk_by='', updated_at=?1 WHERE id=?2", params![now, s.room_id]).map_err(e)?;
    if let Some(id) = first_bill {
        crate::horeca::queue_bill_whatsapp(&tx, id, &s.phone)?;
    }
    // a guest who came through a travel agent: the agent's commission on the room rent
    crate::banquet::record_commission(&tx, c.stay_id)?;
    tx.commit().map_err(e)?;
    Ok(bills)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (Connection, i64, i64) {
        let mut c = Connection::open_in_memory().unwrap();
        db::migrate_for_tests(&c);
        crate::horeca::seed(&mut c, true).unwrap();
        let room: i64 = c.query_row("SELECT id FROM hrc_rooms WHERE no='101'", [], |r| r.get(0)).unwrap();
        let s = crate::horeca::check_in(
            &mut c,
            crate::horeca::CheckIn { room_id: room, guest: "Ravi Kumar".into(), phone: "9000000055".into(), id_proof: "4821".into(), guests: 1, nights: 2, advance: 100000, id_type: "Aadhaar".into(), address: "Kanpur".into(), resv_id: None, rate: 200000, reg: None },
        )
        .unwrap();
        (c, room, s)
    }

    #[test]
    fn charges_payments_refund_and_one_bill() {
        let (mut c, room, s) = setup();
        let ch = |kind: &str, name: &str, price: i64, gst: i64| ChargeInput { stay_id: s, kind: kind.into(), name: name.into(), qty: 1, price, gst, gst_incl: false, folio: String::new() };
        post_charge(&c, ch("laundry", "Laundry · 4 pcs", 20000, 18)).unwrap();
        let minibar = post_charge(&c, ch("minibar", "Water x2", 4000, 18)).unwrap();
        assert!(post_charge(&c, ch("room", "x", 100, 5)).is_err());
        assert!(post_charge(&c, ch("laundry", "x", 100, 7)).is_err());
        void_charge(&c, minibar, "wrong room").unwrap();
        // restaurant bill posted to the room
        let item: i64 = c.query_row("SELECT id FROM items WHERE kind='menu' LIMIT 1", [], |r| r.get(0)).unwrap();
        let tx = c.transaction().unwrap();
        post_to_room(&tx, s, &[db::NewLine { item_id: item, qty: 2, opts: vec![] }], "Counter").unwrap();
        tx.commit().unwrap();
        add_payment(&c, s, "payment", "UPI", 200000, "").unwrap();
        assert!(add_payment(&c, s, "refund", "Cash", 999999999, "").is_err());
        add_payment(&c, s, "refund", "Cash", 50000, "").unwrap();
        let f = folio(&c, s, Some(2)).unwrap();
        assert_eq!(f.paid, 100000 + 200000 - 50000);
        assert!(f.lines.iter().any(|l| l.void));
        assert_eq!(f.company_total, 0);
        let bills = check_out(&mut c, CheckOutInput { stay_id: s, nights: 2, mode: "Cash".into(), split: vec![], discount: 0, company_mode: String::new() }).unwrap();
        assert_eq!(bills.len(), 1);
        assert_eq!(bills[0].total, f.guest_total);
        // the bill's payments: what was paid before + the rest in cash
        let parts: i64 = c.query_row("SELECT COALESCE(SUM(amount),0) FROM bill_payments p JOIN bills b ON b.id=p.bill_id WHERE b.no=?1", params![bills[0].no], |r| r.get(0)).unwrap();
        assert!(parts == 0 || parts == bills[0].total);
        let lines: i64 = c.query_row("SELECT COUNT(*) FROM bill_lines l JOIN bills b ON b.id=l.bill_id WHERE b.no=?1", params![bills[0].no], |r| r.get(0)).unwrap();
        assert_eq!(lines, 3, "room, laundry, restaurant (voided minibar left out)");
        let st: String = c.query_row("SELECT status FROM hrc_rooms WHERE id=?1", params![room], |r| r.get(0)).unwrap();
        assert_eq!(st, "cleaning");
    }

    #[test]
    fn company_pays_room_two_bills() {
        let (mut c, _, s) = setup();
        assert!(set_company(&c, s, "", "", "room").is_err());
        set_company(&c, s, "Tata Steel", "20AAACT2803M1ZL", "room").unwrap();
        post_charge(&c, ChargeInput { stay_id: s, kind: "laundry".into(), name: "Laundry".into(), qty: 1, price: 10000, gst: 18, gst_incl: false, folio: String::new() }).unwrap();
        let f = folio(&c, s, Some(2)).unwrap();
        assert!(f.company_total > 0 && f.guest_total > 0);
        // the ₹1,000 advance is more than the guest's part: check-out asks for the refund first
        assert!(check_out(&mut c, CheckOutInput { stay_id: s, nights: 2, mode: "UPI".into(), split: vec![], discount: 0, company_mode: String::new() }).unwrap_err().contains("Refund"));
        add_payment(&c, s, "refund", "Cash", f.paid - f.guest_total, "").unwrap();
        let bills = check_out(&mut c, CheckOutInput { stay_id: s, nights: 2, mode: "UPI".into(), split: vec![], discount: 0, company_mode: String::new() }).unwrap();
        assert_eq!(bills.len(), 2);
        assert_eq!(bills[1].customer, "Tata Steel");
        assert_eq!(bills[1].mode, "Credit");
        let _ = &bills;
        // the company invoice carries its GSTIN
        let d = crate::print::bill_detail(&c, &bills[1].no).unwrap();
        assert_eq!(d.customer_gstin, "20AAACT2803M1ZL");
        assert!(bills[0].total < 100000, "guest pays only the laundry");
    }
}
