//! The HoReCa One phone app (one app for the owner and the staff). The phone opens
//! http://<this-pc>:8787/m on the shop Wi-Fi; the login (mobile number + PIN of a user on this PC)
//! decides what it shows: owner and manager see sales, bills and the Day Book; everyone takes
//! table orders, sends KOTs and marks attendance.

use crate::{auth, db, guestx, horeca, print, reports};
use axum::{
    extract::{Path, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::sync::{Arc, Mutex};

type Db = Arc<Mutex<Connection>>;
pub const PAGE: &str = include_str!("mobile.html");

pub fn routes() -> Router<Db> {
    Router::new()
        .route("/m", get(page))
        .route("/m/", get(page))
        .route("/m/api/ping", get(ping))
        .route("/m/api/login", post(login))
        .route("/m/api/logout", post(logout))
        .route("/m/api/home", get(home))
        .route("/m/api/tables", get(tables))
        .route("/m/api/menu", get(menu))
        .route("/m/api/order/:table", get(order))
        .route("/m/api/order/:table/kot", post(send_kot))
        .route("/m/api/order/:table/print", post(print_bill))
        .route("/m/api/line/:id", post(line_qty))
        .route("/m/api/call/:id/done", post(call_done))
        .route("/m/api/bills", get(bills))
        .route("/m/api/bill/:no", get(bill))
        .route("/m/api/attendance", post(attendance))
        .route("/m/api/order/:table/preview", post(preview))
        .route("/m/api/order/:table/bill", post(settle))
        .route("/m/api/item/:id", post(edit_item))
        .route("/m/api/remote", post(remote_link))
        .route("/m/api/events", get(events).post(add_event))
}

async fn page() -> Response {
    ([(header::CONTENT_TYPE, "text/html; charset=utf-8"), (header::CACHE_CONTROL, "no-store")], PAGE).into_response()
}

fn err(code: StatusCode, msg: impl Into<String>) -> Response {
    (code, Json(serde_json::json!({ "error": msg.into() }))).into_response()
}

fn ok<T: serde::Serialize>(v: T) -> Response {
    ([(header::CACHE_CONTROL, "no-store")], Json(v)).into_response()
}

fn shop(c: &Connection) -> String {
    db::get_settings(c).ok().and_then(|s| s.get("shop_name").cloned()).unwrap_or_default()
}

/// The app looks for this PC on the Wi-Fi with this call (open to any page, says nothing private).
/// With the cloud connected it also names the shop's cloud address, so the app can reach this PC over the internet later.
async fn ping(State(db): State<Db>) -> Response {
    let (name, cloud) = db
        .lock()
        .map(|c| {
            let cfg = crate::cloud::config(&c);
            let cloud = if crate::relay::phone_on(&c) { serde_json::json!({ "url": cfg.url, "hotel": cfg.hotel }) } else { serde_json::Value::Null };
            (shop(&c), cloud)
        })
        .unwrap_or_default();
    ([(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"), (header::CACHE_CONTROL, "no-store")], Json(serde_json::json!({ "app": "horeca-one", "shop": name, "version": env!("CARGO_PKG_VERSION"), "cloud": cloud }))).into_response()
}

fn hash(token: &str) -> String {
    hex::encode(Sha256::digest(format!("mobile|{token}").as_bytes()))
}

/// The signed-in phone user and what their role may do (Settings → Users → permissions).
struct Who {
    name: String,
    role: String,
    phone: String,
    perms: Vec<String>,
}

impl Who {
    fn has(&self, perm: &str) -> bool {
        self.perms.iter().any(|p| p == perm)
    }
}

fn need(w: &Who, perm: &str) -> Result<(), Response> {
    if w.has(perm) {
        return Ok(());
    }
    let what = auth::PERMS.iter().find(|p| p.0 == perm).map(|p| p.1).unwrap_or(perm);
    Err(err(StatusCode::FORBIDDEN, format!("Not allowed for your role: {what}. Ask the owner.")))
}

macro_rules! need {
    ($w:expr, $p:expr) => {
        if let Err(r) = need(&$w, $p) {
            return r;
        }
    };
}

fn who(c: &Connection, h: &HeaderMap) -> Result<Who, Response> {
    let token = h.get("x-setu-token").and_then(|v| v.to_str().ok()).unwrap_or("");
    if token.len() < 32 {
        return Err(err(StatusCode::UNAUTHORIZED, "Please sign in"));
    }
    let row: Option<(i64, String, String, String)> = c
        .query_row(
            "SELECT s.id, u.name, u.role, u.phone FROM mobile_sessions s JOIN users u ON u.id=s.user_id WHERE s.token_hash=?1 AND u.active=1",
            params![hash(token)],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()
        .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let Some((sid, name, role, phone)) = row else { return Err(err(StatusCode::UNAUTHORIZED, "Signed out. Please sign in again.")) };
    let _ = c.execute("UPDATE mobile_sessions SET last_seen=?1 WHERE id=?2", params![db::now_iso(), sid]);
    let perms = auth::perms_of(c, &role).unwrap_or_default();
    Ok(Who { name, role, phone, perms })
}

macro_rules! conn {
    ($db:expr) => {
        match $db.lock() {
            Ok(c) => c,
            Err(_) => return err(StatusCode::SERVICE_UNAVAILABLE, "Busy, please retry"),
        }
    };
}

macro_rules! signed_in {
    ($c:expr, $h:expr) => {
        match who(&$c, &$h) {
            Ok(w) => w,
            Err(r) => return r,
        }
    };
}

#[derive(Deserialize)]
struct LoginIn {
    phone: String,
    pin: String,
    #[serde(default)]
    device: String,
}

async fn login(State(db): State<Db>, Json(b): Json<LoginIn>) -> Response {
    let c = conn!(db);
    let u = match auth::verify(&c, &b.phone, &b.pin) {
        Ok(u) => u,
        Err(m) => return err(StatusCode::UNAUTHORIZED, m),
    };
    let mut raw = [0u8; 32];
    {
        use argon2::password_hash::rand_core::{OsRng, RngCore};
        if OsRng.try_fill_bytes(&mut raw).is_err() {
            return err(StatusCode::INTERNAL_SERVER_ERROR, "Could not sign in, please retry");
        }
    }
    let token = hex::encode(raw);
    let now = db::now_iso();
    let device: String = b.device.chars().filter(|c| !c.is_control()).take(60).collect();
    if let Err(e) = c.execute("INSERT INTO mobile_sessions(token_hash, user_id, device, created_at, last_seen) VALUES (?1,?2,?3,?4,?4)", params![hash(&token), u.id, device, now]) {
        return err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string());
    }
    let _ = auth::as_user(&u.name, &u.role, || db::audit(&c, "app_login", &format!("{} on {}", u.name, if device.is_empty() { "phone" } else { &device })));
    ok(serde_json::json!({ "token": token, "name": u.name, "role": u.role, "shop": shop(&c), "perms": auth::perms_of(&c, &u.role).unwrap_or_default() }))
}

async fn logout(State(db): State<Db>, h: HeaderMap) -> Response {
    let c = conn!(db);
    let token = h.get("x-setu-token").and_then(|v| v.to_str().ok()).unwrap_or("");
    let _ = c.execute("DELETE FROM mobile_sessions WHERE token_hash=?1", params![hash(token)]);
    ok(serde_json::json!({ "ok": true }))
}

/// Home screen: owner / manager get today's money; everyone gets tables, calls and their attendance.
async fn home(State(db): State<Db>, h: HeaderMap) -> Response {
    let c = conn!(db);
    let w = signed_in!(c, h);
    let today = db::today();
    let book = if w.has("reports") { reports::day_book(&c, &today, &today).ok() } else { None };
    let open: (i64, i64) = c
        .query_row(
            "SELECT COUNT(*), COALESCE(SUM((SELECT SUM(l.qty*l.price) FROM hrc_order_lines l WHERE l.order_id=o.id AND l.void=0)),0) FROM hrc_orders o WHERE o.status='open'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap_or((0, 0));
    let att: Option<String> = c
        .query_row(
            "SELECT p.kind || ' ' || substr(p.at,12,5) FROM att_punches p JOIN employees e ON e.id=p.employee_id
             WHERE e.active=1 AND substr(replace(replace(e.phone,' ',''),'+',''), -10)=?1 AND p.day=?2 AND p.kind IN ('in','out') ORDER BY p.id DESC LIMIT 1",
            params![w.phone, today],
            |r| r.get(0),
        )
        .optional()
        .ok()
        .flatten();
    let staff: bool = c
        .query_row("SELECT COUNT(*) FROM employees WHERE active=1 AND substr(replace(replace(phone,' ',''),'+',''), -10)=?1", params![w.phone], |r| r.get::<_, i64>(0))
        .map(|n| n > 0)
        .unwrap_or(false);
    ok(serde_json::json!({
        "name": w.name, "role": w.role, "shop": shop(&c), "today": today, "perms": w.perms,
        "day_book": book, "open_orders": open.0, "open_amount": open.1,
        // hotel: rooms at a glance, for whoever may see the day book
        "hotel": if book.is_some() { crate::hk::hotel_brief(&c) } else { None },
        "calls": guestx::list_calls(&c).unwrap_or_default(),
        "attendance": att, "is_staff": staff, "via_cloud": h.get("x-setu-via").and_then(|v| v.to_str().ok()) == Some("cloud"),
    }))
}

async fn tables(State(db): State<Db>, h: HeaderMap) -> Response {
    let c = conn!(db);
    let _ = signed_in!(c, h);
    match horeca::list_tables(&c) {
        Ok(t) => ok(serde_json::json!({ "tables": t, "calls": guestx::list_calls(&c).unwrap_or_default() })),
        Err(m) => err(StatusCode::INTERNAL_SERVER_ERROR, m),
    }
}

async fn menu(State(db): State<Db>, h: HeaderMap) -> Response {
    let c = conn!(db);
    let _ = signed_in!(c, h);
    let extras = crate::options::extras(&c).unwrap_or_default();
    let items: Vec<serde_json::Value> = db::list_items(&c)
        .unwrap_or_default()
        .into_iter()
        .filter(|i| i.kind == "menu")
        .map(|i| {
            let x = crate::options::menu_json(&extras, &i);
            serde_json::json!({ "id": i.id, "code": i.code, "name": i.name, "cat": i.cat, "veg": i.veg, "off": i.off,
            "price": db::with_gst(i.price, i.gst), "base": i.price, "gst": i.gst, "gst_incl": i.gst_incl, "opts": x["opts"], "combo": x["combo"] })
        })
        .collect();
    ok(serde_json::json!({ "items": items }))
}

fn open_order(c: &Connection, table: i64) -> Option<i64> {
    c.query_row("SELECT id FROM hrc_orders WHERE table_id=?1 AND status='open'", params![table], |r| r.get(0)).optional().ok().flatten()
}

async fn order(State(db): State<Db>, h: HeaderMap, Path(table): Path<i64>) -> Response {
    let c = conn!(db);
    let _ = signed_in!(c, h);
    let name: Option<String> = c.query_row("SELECT name FROM hrc_tables WHERE id=?1 AND deleted_at IS NULL", params![table], |r| r.get(0)).optional().ok().flatten();
    let Some(name) = name else { return err(StatusCode::NOT_FOUND, "Table not found") };
    match open_order(&c, table) {
        Some(id) => match horeca::get_order(&c, id) {
            Ok(o) => ok(serde_json::json!({ "table": name, "order": o })),
            Err(m) => err(StatusCode::INTERNAL_SERVER_ERROR, m),
        },
        None => ok(serde_json::json!({ "table": name, "order": null })),
    }
}

#[derive(Deserialize)]
struct KotLine {
    item_id: i64,
    qty: i64,
    #[serde(default)]
    note: String,
    #[serde(default)]
    opts: Vec<i64>,
}

#[derive(Deserialize)]
struct KotIn {
    #[serde(default)]
    guests: i64,
    lines: Vec<KotLine>,
}

/// Adds the new items to the table's order and sends them to the kitchen as one KOT, printed on this PC.
async fn send_kot(State(db): State<Db>, h: HeaderMap, Path(table): Path<i64>, Json(b): Json<KotIn>) -> Response {
    if b.lines.is_empty() || b.lines.len() > 60 || b.lines.iter().any(|l| l.qty < 1 || l.qty > 99) {
        return err(StatusCode::BAD_REQUEST, "Add items first");
    }
    let job = {
        let mut c = conn!(db);
        let w = signed_in!(c, h);
        let was_open = open_order(&c, table).is_some();
        let res = auth::as_user(&w.name, &w.role, || -> Result<Option<horeca::Kot>, String> {
            let id = horeca::open_table(&mut c, table, b.guests.max(1))?;
            let added = (|| -> Result<Option<horeca::Kot>, String> {
                for l in &b.lines {
                    let note: String = l.note.chars().take(80).collect();
                    horeca::add_item(&mut c, id, l.item_id, l.qty, &note, &l.opts)?;
                }
                horeca::send_kot(&mut c, id)
            })();
            // a refused line must not leave a new, empty order holding the table
            if added.is_err() && !was_open {
                let _ = c.execute(
                    "UPDATE hrc_orders SET status='cancelled', closed_at=?1, updated_at=?1 WHERE id=?2 AND status='open' AND NOT EXISTS (SELECT 1 FROM hrc_order_lines WHERE order_id=?2 AND void=0)",
                    params![db::now_iso(), id],
                );
            }
            added
        });
        match res {
            Ok(Some(k)) => (k.no, print::kot_jobs(&c, k.no).ok()),
            Ok(None) => return err(StatusCode::BAD_REQUEST, "Nothing new to send"),
            Err(m) => return err(StatusCode::BAD_REQUEST, m),
        }
    };
    let (no, job) = job;
    let mut printed = false;
    let mut print_error = String::new();
    for job in job.unwrap_or_default() {
        let d = Arc::clone(&db);
        match tokio::task::spawn_blocking(move || crate::printed_on(&d, "kot", &format!("KOT #{no} (app)"), job)).await {
            Ok(Ok(())) => printed = true,
            Ok(Err(m)) => print_error = m,
            Err(_) => print_error = "Printing stopped unexpectedly".into(),
        }
    }
    ok(serde_json::json!({ "ok": true, "kot": no, "printed": printed, "print_error": print_error }))
}

/// Prints the running bill of a table on this PC (guest asked for the bill).
async fn print_bill(State(db): State<Db>, h: HeaderMap, Path(table): Path<i64>) -> Response {
    let job = {
        let c = conn!(db);
        let _ = signed_in!(c, h);
        let Some(id) = open_order(&c, table) else { return err(StatusCode::BAD_REQUEST, "This table has no order") };
        match print::order_job(&c, id, 0) {
            Ok(j) => (id, j),
            Err(m) => return err(StatusCode::BAD_REQUEST, m),
        }
    };
    let d = Arc::clone(&db);
    match tokio::task::spawn_blocking(move || crate::printed_on(&d, "pre-bill", &format!("order {} (app)", job.0), job.1)).await {
        Ok(Ok(())) => ok(serde_json::json!({ "ok": true })),
        Ok(Err(m)) => err(StatusCode::BAD_REQUEST, m),
        Err(_) => err(StatusCode::INTERNAL_SERVER_ERROR, "Printing stopped unexpectedly"),
    }
}

#[derive(Deserialize)]
struct QtyIn {
    qty: i64,
}

/// Changes a line. Lines already sent to the kitchen can only be reduced by the owner or a manager.
async fn line_qty(State(db): State<Db>, h: HeaderMap, Path(id): Path<i64>, Json(b): Json<QtyIn>) -> Response {
    let mut c = conn!(db);
    let w = signed_in!(c, h);
    let sent: Option<bool> = c.query_row("SELECT kot_id IS NOT NULL FROM hrc_order_lines WHERE id=?1 AND void=0", params![id], |r| r.get(0)).optional().ok().flatten();
    match sent {
        None => return err(StatusCode::NOT_FOUND, "Line not found"),
        Some(true) if !w.has("kot_cancel") => return err(StatusCode::FORBIDDEN, "This item is already in the kitchen. Ask the manager to cancel it."),
        _ => {}
    }
    match auth::as_user(&w.name, &w.role, || horeca::set_line_qty(&mut c, id, b.qty.clamp(0, 99))) {
        Ok(o) => ok(o),
        Err(m) => err(StatusCode::BAD_REQUEST, m),
    }
}

async fn call_done(State(db): State<Db>, h: HeaderMap, Path(id): Path<i64>) -> Response {
    let c = conn!(db);
    let _ = signed_in!(c, h);
    match guestx::done_call(&c, id) {
        Ok(()) => ok(serde_json::json!({ "ok": true })),
        Err(m) => err(StatusCode::BAD_REQUEST, m),
    }
}

#[derive(Deserialize)]
struct BillsQ {
    from: String,
    to: String,
    #[serde(default)]
    mode: String,
    #[serde(default)]
    search: String,
}

/// Bill register with totals (owner and manager).
async fn bills(State(db): State<Db>, h: HeaderMap, Query(q): Query<BillsQ>) -> Response {
    let c = conn!(db);
    let w = signed_in!(c, h);
    need!(w, "reports");
    let rows = match reports::bill_register(&c, &q.from, &q.to, &q.search, &q.mode, "", 300, 0) {
        Ok(r) => r,
        Err(m) => return err(StatusCode::BAD_REQUEST, m),
    };
    let sum = reports::register_summary(&c, &q.from, &q.to, &q.search, &q.mode, "").ok();
    let book = reports::day_book(&c, &q.from, &q.to).ok();
    ok(serde_json::json!({ "rows": rows, "summary": sum, "day_book": book }))
}

async fn bill(State(db): State<Db>, h: HeaderMap, Path(no): Path<String>) -> Response {
    let c = conn!(db);
    let w = signed_in!(c, h);
    need!(w, "reports");
    match print::bill_detail(&c, &no) {
        Ok(b) => {
            // the phone needs the bill only, never the shop's settings
            let mut v = serde_json::to_value(b).unwrap_or_default();
            if let Some(o) = v.as_object_mut() {
                o.remove("shop");
            }
            ok(v)
        }
        Err(m) => err(StatusCode::NOT_FOUND, m),
    }
}

#[derive(Deserialize)]
struct AttIn {
    kind: String,
    pin: String,
}

/// IN / OUT for the signed-in staff member (their attendance PIN, no QR needed: the phone is on the shop Wi-Fi).
async fn attendance(State(db): State<Db>, h: HeaderMap, Json(b): Json<AttIn>) -> Response {
    // attendance only from inside the shop
    if h.get("x-setu-via").and_then(|v| v.to_str().ok()) == Some("cloud") {
        return err(StatusCode::FORBIDDEN, "Mark attendance on the shop Wi-Fi");
    }
    let mut c = conn!(db);
    let w = signed_in!(c, h);
    let code = match guestx::day_code(&c, &db::today()) {
        Ok(x) => x,
        Err(m) => return err(StatusCode::INTERNAL_SERVER_ERROR, m),
    };
    match guestx::punch(&mut c, &code, &w.phone, &b.pin, &b.kind) {
        Ok(p) => ok(p),
        Err(m) => err(StatusCode::BAD_REQUEST, m),
    }
}

#[derive(Deserialize)]
struct PreviewIn {
    #[serde(default)]
    discount: i64,
}

fn order_totals(c: &Connection, table: i64, discount: i64) -> Result<(i64, db::Totals), Response> {
    let Some(id) = open_order(c, table) else { return Err(err(StatusCode::BAD_REQUEST, "This table has no order")) };
    let o = horeca::get_order(c, id).map_err(|m| err(StatusCode::INTERNAL_SERVER_ERROR, m))?;
    let lines: Vec<(i64, i64, i64)> = o.lines.iter().map(|l| (l.price, l.qty, l.gst)).collect();
    Ok((id, db::compute_totals(&lines, discount)))
}

/// Bill amount for the settle screen (with the discount typed so far).
async fn preview(State(db): State<Db>, h: HeaderMap, Path(table): Path<i64>, Json(b): Json<PreviewIn>) -> Response {
    let c = conn!(db);
    let w = signed_in!(c, h);
    need!(w, "billing");
    match order_totals(&c, table, b.discount.max(0)) {
        Ok((_, t)) => ok(t),
        Err(r) => r,
    }
}

#[derive(Deserialize)]
struct SettleIn {
    mode: String,
    #[serde(default)]
    discount: i64,
    #[serde(default)]
    customer: String,
    #[serde(default)]
    phone: String,
    #[serde(default)]
    split: Vec<db::Pay>,
    #[serde(default)]
    whatsapp: bool,
    #[serde(default = "yes")]
    print: bool,
}

fn yes() -> bool {
    true
}

/// Settles a table's bill from the phone (Cash / UPI / Card / Due or split), prints it at the counter.
async fn settle(State(db): State<Db>, h: HeaderMap, Path(table): Path<i64>, Json(b): Json<SettleIn>) -> Response {
    const MODES: [&str; 4] = ["Cash", "UPI", "Card", "Credit"];
    let (bill, job) = {
        let mut c = conn!(db);
        let w = signed_in!(c, h);
        need!(w, "billing");
        if b.discount > 0 {
            need!(w, "discount");
        }
        let split: Vec<db::Pay> = b.split.into_iter().filter(|p| p.amount > 0).collect();
        if !MODES.contains(&b.mode.as_str()) || split.iter().any(|p| !MODES.contains(&p.mode.as_str())) {
            return err(StatusCode::BAD_REQUEST, "Choose how the guest paid");
        }
        let customer: String = b.customer.trim().chars().take(60).collect();
        let phone: String = b.phone.chars().filter(|c| c.is_ascii_digit()).collect();
        let phone = if phone.len() > 10 { phone[phone.len() - 10..].to_string() } else { phone };
        if !phone.is_empty() && phone.len() != 10 {
            return err(StatusCode::BAD_REQUEST, "Enter a 10-digit mobile number");
        }
        let due = b.mode == "Credit" || split.iter().any(|p| p.mode == "Credit");
        if due {
            need!(w, "due");
            if customer.is_empty() || phone.is_empty() {
                return err(StatusCode::BAD_REQUEST, "For Due, enter the customer's name and mobile number");
            }
        }
        let (order_id, t) = match order_totals(&c, table, b.discount.max(0)) {
            Ok(x) => x,
            Err(r) => return r,
        };
        if !split.is_empty() && split.iter().map(|p| p.amount).sum::<i64>() != t.total {
            return err(StatusCode::BAD_REQUEST, format!("The split must add up to the bill total of ₹{}", t.total / 100));
        }
        let res = auth::as_user(&w.name, &w.role, || {
            horeca::bill_order(&mut c, horeca::BillOrderInput { redeem: 0, order_id, mode: b.mode.clone(), discount: b.discount.max(0), customer, phone, split, whatsapp: Some(b.whatsapp) })
        });
        match res {
            Ok(bill) => {
                let job = if b.print { print::bill_job(&c, &bill.no).ok() } else { None };
                (bill, job)
            }
            Err(m) => return err(StatusCode::BAD_REQUEST, m),
        }
    };
    let mut printed = false;
    let mut print_error = String::new();
    if let Some(job) = job {
        let d = Arc::clone(&db);
        let no = bill.no.clone();
        match tokio::task::spawn_blocking(move || crate::printed_on(&d, "bill", &format!("{no} (app)"), job)).await {
            Ok(Ok(())) => printed = true,
            Ok(Err(m)) => print_error = m,
            Err(_) => print_error = "Printing stopped unexpectedly".into(),
        }
    }
    ok(serde_json::json!({ "no": bill.no, "total": bill.total, "mode": bill.mode, "printed": printed, "print_error": print_error }))
}

#[derive(Deserialize)]
struct ItemIn {
    /// new price in paise, as the item is priced (with GST if the item's price includes GST)
    price: Option<i64>,
    off: Option<bool>,
}

/// Owner / manager (Menu permission): change an item's rate or mark it sold out. Audited.
async fn edit_item(State(db): State<Db>, h: HeaderMap, Path(id): Path<i64>, Json(b): Json<ItemIn>) -> Response {
    let c = conn!(db);
    let w = signed_in!(c, h);
    need!(w, "menu");
    let it = match db::get_item(&c, id) {
        Ok(i) if i.kind == "menu" => i,
        _ => return err(StatusCode::NOT_FOUND, "Item not found"),
    };
    let res = auth::as_user(&w.name, &w.role, || -> Result<db::Item, String> {
        let mut out = it.clone();
        if let Some(p) = b.price {
            if !(100..=10_000_000).contains(&p) {
                return Err("Enter a price between ₹1 and ₹1,00,000".into());
            }
            let old = if it.gst_incl { db::with_gst(it.price, it.gst) } else { it.price };
            if p != old {
                out = db::save_item(&c, db::ItemInput { id: Some(it.id), name: it.name.clone(), cat: it.cat.clone(), price: p, gst: it.gst, veg: it.veg, kind: it.kind.clone(), code: None, gst_incl: it.gst_incl })?;
                db::audit(&c, "price_change", &format!("{}: ₹{:.2} → ₹{:.2}{} (phone app)", it.name, old as f64 / 100.0, p as f64 / 100.0, if it.gst_incl { " incl. GST" } else { "" }))?;
            }
        }
        if let Some(off) = b.off {
            if off != it.off {
                out = db::set_item_off(&c, it.id, off)?;
            }
        }
        Ok(out)
    });
    match res {
        Ok(i) => ok(serde_json::json!({ "id": i.id, "off": i.off, "price": db::with_gst(i.price, i.gst), "base": i.price, "gst_incl": i.gst_incl })),
        Err(m) => err(StatusCode::BAD_REQUEST, m),
    }
}

/// Owner / manager: a private link to see the shop's numbers from anywhere (mobile data), through the cloud.
/// The link carries a key; the PC sends the cloud only a hash of it with each snapshot, so signing this phone
/// out (Settings → Phone app) closes the link at the next update.
async fn remote_link(State(db): State<Db>, h: HeaderMap) -> Response {
    let c = conn!(db);
    let w = signed_in!(c, h);
    need!(w, "reports");
    let cfg = crate::cloud::config(&c);
    if !cfg.on || cfg.hotel.is_empty() || cfg.key.is_empty() {
        return err(StatusCode::BAD_REQUEST, "Connect Cloud sync on the shop PC first (Settings → Cloud sync)");
    }
    let mut raw = [0u8; 32];
    {
        use argon2::password_hash::rand_core::{OsRng, RngCore};
        if OsRng.try_fill_bytes(&mut raw).is_err() {
            return err(StatusCode::INTERNAL_SERVER_ERROR, "Please retry");
        }
    }
    let key = hex::encode(raw);
    let token = h.get("x-setu-token").and_then(|v| v.to_str().ok()).unwrap_or("");
    let remote = hex::encode(Sha256::digest(format!("remote|{key}").as_bytes()));
    if let Err(e) = c.execute("UPDATE mobile_sessions SET remote_hash=?1 WHERE token_hash=?2", params![remote, hash(token)]) {
        return err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string());
    }
    let _ = auth::as_user(&w.name, &w.role, || db::audit(&c, "remote_link", &format!("{} opened the shop from anywhere link", w.name)));
    ok(serde_json::json!({ "url": format!("{}/r/{}#{key}", cfg.url, cfg.hotel) }))
}

/// Owner / manager phones that may keep working through the cloud while this PC is off: the hash of each
/// sign-in token (the cloud keeps no token, only these hashes), with the person's name, role and permissions.
pub fn cloud_sessions(c: &Connection) -> Vec<serde_json::Value> {
    let Ok(mut st) = c.prepare(
        "SELECT s.token_hash, u.name, u.role FROM mobile_sessions s JOIN users u ON u.id=s.user_id
         WHERE u.active=1 AND u.role IN ('owner','manager') ORDER BY s.last_seen DESC LIMIT 30",
    ) else {
        return vec![];
    };
    let rows: Vec<(String, String, String)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map(|r| r.filter_map(Result::ok).collect()).unwrap_or_default();
    rows.into_iter()
        .map(|(h, name, role)| {
            let perms = auth::perms_of(c, &role).unwrap_or_default();
            serde_json::json!({ "h": h, "name": name, "role": role, "perms": perms })
        })
        .collect()
}

/// The menu the owner bills from while this PC is off: price before GST and GST %, as the PC bills them.
pub fn cloud_menu(c: &Connection) -> Vec<serde_json::Value> {
    let extras = crate::options::extras(c).unwrap_or_default();
    db::list_items(c)
        .unwrap_or_default()
        .into_iter()
        .filter(|i| i.kind == "menu")
        .map(|i| {
            let x = crate::options::menu_json(&extras, &i);
            serde_json::json!({ "id": i.id, "code": i.code, "name": i.name, "cat": i.cat, "veg": i.veg, "off": i.off, "base": i.price, "gst": i.gst, "price": db::with_gst(i.price, i.gst), "opts": x["opts"], "combo": x["combo"] })
        })
        .collect()
}

/// Hashes of the open "from anywhere" links (sent to the cloud with the snapshot).
pub fn remote_keys(c: &Connection) -> Vec<String> {
    let Ok(mut st) = c.prepare(
        "SELECT s.remote_hash FROM mobile_sessions s JOIN users u ON u.id=s.user_id WHERE s.remote_hash != '' AND u.active=1 AND u.role IN ('owner','manager') ORDER BY s.last_seen DESC LIMIT 20",
    ) else {
        return vec![];
    };
    st.query_map([], |r| r.get(0)).map(|rows| rows.filter_map(Result::ok).collect()).unwrap_or_default()
}

/// What the owner sees from anywhere: today's Day Book, running tables, today's bills, yesterday and this month.
pub fn owner_snapshot(c: &Connection) -> db::Res<serde_json::Value> {
    let today = db::today();
    let yday = (chrono::Local::now().date_naive() - chrono::Duration::days(1)).format("%Y-%m-%d").to_string();
    let month = format!("{}01", &today[..8]);
    let open: Vec<serde_json::Value> = horeca::list_tables(c)?
        .into_iter()
        .filter(|t| t.order_id.is_some())
        .map(|t| serde_json::json!({ "name": t.name, "area": t.area, "amount": t.amount, "since": t.opened_at, "guests": t.guests }))
        .collect();
    let calls = guestx::list_calls(c).unwrap_or_default().len();
    let s = db::get_settings(c).unwrap_or_default();
    let pick = |k: &str| s.get(k).cloned().unwrap_or_default();
    Ok(serde_json::json!({
        "shop": shop(c),
        // for bills made in the app while this PC is off (printed / shared from the phone)
        "bill": { "address": pick("address"), "phone": pick("phone"), "gstin": pick("gstin"), "fssai": pick("fssai"), "footer": pick("bill_footer") },
        "fy_prefix": "APP",
        "today": today,
        "day_book": reports::day_book(c, &today, &today)?,
        "summary": reports::register_summary(c, &today, &today, "", "", "")?,
        "yesterday": reports::register_summary(c, &yday, &yday, "", "", "")?,
        "month": reports::register_summary(c, &month, &today, "", "", "")?,
        "open": open,
        "calls": calls,
        "hotel": crate::hk::hotel_brief(c),
        "bills": reports::bill_register(c, &today, &today, "", "", "", 80, 0)?,
    }))
}

/// Phones signed in to the app, for Settings → Phone app.
pub fn devices(c: &Connection) -> db::Res<Vec<(i64, String, String, String, String)>> {
    let mut st = c
        .prepare("SELECT s.id, u.name, u.role, s.device, s.last_seen FROM mobile_sessions s JOIN users u ON u.id=s.user_id ORDER BY s.last_seen DESC")
        .map_err(db::e)?;
    let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).map_err(db::e)?.collect::<Result<_, _>>().map_err(db::e)?;
    Ok(rows)
}

pub fn sign_out(c: &Connection, id: i64) -> db::Res<()> {
    c.execute("DELETE FROM mobile_sessions WHERE id=?1", params![id]).map_err(db::e)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::db;

    /// Guests and the phone see what the bill charges: the price before GST plus GST, also for prices typed with GST.
    #[test]
    fn guest_price_matches_bill() {
        for (typed, gst) in [(10500, 5), (15000, 18), (9900, 12), (100, 5)] {
            let stored = db::ex_gst(typed, gst);
            let t = db::compute_totals(&[(stored, 1, gst)], 0);
            assert_eq!(db::with_gst(stored, gst), typed, "typed {typed} at {gst}%");
            assert!((t.subtotal + t.gst - typed).abs() <= 1);
        }
    }

    /// A bill made in the app while the PC was off is added once, with its own number, day, time and prices.
    #[test]
    fn app_bill_added_once() {
        let mut c = rusqlite::Connection::open_in_memory().unwrap();
        db::migrate_for_tests(&c);
        crate::horeca::seed(&mut c, false).unwrap();
        let it = db::list_items(&c).unwrap().into_iter().find(|i| i.kind == "menu").unwrap();
        let day = db::today();
        let b = db::AppBill {
            id: "b123456789".into(), no: "APP/26-27/00001".into(), day: day.clone(), at: format!("{day}T08:01:13.957+05:30"),
            user: "Surya".into(), role: "owner".into(), mode: "UPI".into(), discount: 0, customer: "Ravi".into(), phone: "".into(), split: vec![],
            lines: vec![db::AppLine { item_id: it.id, qty: 2, price: 5000, gst: 5, name: String::new(), opts: String::new() }], total: 10500,
        };
        assert_eq!(db::import_app_bill(&mut c, &b).unwrap(), "APP/26-27/00001");
        assert_eq!(db::import_app_bill(&mut c, &b).unwrap(), "APP/26-27/00001");
        let (n, total, at): (i64, i64, String) = c.query_row("SELECT COUNT(*), SUM(total), MAX(created_at) FROM bills", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap();
        assert_eq!((n, total), (1, 10500), "once, at the app's prices");
        assert!(at.contains("T08:01:13"));
        // the PC's own numbering is untouched
        assert!(db::peek_next_no(&c).unwrap().ends_with("00001") || db::peek_next_no(&c).unwrap().ends_with("00002"));
    }
}

/// Banquet: events of the next 60 days (hotel edition), for the phone.
async fn events(State(db): State<Db>, h: HeaderMap) -> Response {
    let c = conn!(db);
    let w = signed_in!(c, h);
    need!(w, "bookings");
    if !crate::licence::on(&c, "banquet") {
        return ok(serde_json::json!({ "halls": [], "events": [] }));
    }
    let from = db::today();
    let to = (chrono::Local::now().date_naive() + chrono::Duration::days(60)).to_string();
    let halls = crate::banquet::halls(&c).unwrap_or_default();
    match crate::banquet::events(&c, &from, &to) {
        Ok(list) => ok(serde_json::json!({
            "halls": halls.iter().map(|h| serde_json::json!({ "id": h.id, "name": h.name, "capacity": h.capacity })).collect::<Vec<_>>(),
            "events": list.iter().filter(|v| v.status != "cancelled").map(|v| serde_json::json!({
                "id": v.id, "title": v.title, "kind": v.kind, "hall": v.hall, "client": v.client, "phone": v.phone, "day": v.day,
                "start": v.start_time, "end": v.end_time, "guests": v.guests, "status": v.status, "total": v.total, "paid": v.paid,
            })).collect::<Vec<_>>(),
        })),
        Err(m) => err(StatusCode::BAD_REQUEST, m),
    }
}

#[derive(Deserialize)]
struct EventIn {
    hall_id: i64,
    title: String,
    client: String,
    #[serde(default)]
    phone: String,
    day: String,
    start: String,
    end: String,
    #[serde(default)]
    guests: i64,
}

/// Banquet: take an event enquiry from the phone (the desk confirms and prices it).
async fn add_event(State(db): State<Db>, h: HeaderMap, Json(b): Json<EventIn>) -> Response {
    let c = conn!(db);
    let w = signed_in!(c, h);
    need!(w, "bookings");
    if let Err(m) = crate::licence::need(&c, "banquet") {
        return err(StatusCode::FORBIDDEN, m);
    }
    let input = crate::banquet::EventInput {
        id: 0, hall_id: b.hall_id, title: b.title, kind: "Other".into(), client: b.client, phone: b.phone, company: String::new(), gstin: String::new(),
        day: b.day, start_time: b.start, end_time: b.end, guests: b.guests, status: "enquiry".into(), hall_rate: 0, plate_rate: 0, plate_gst: 5, plates: 0,
        extras: vec![], menu: String::new(), notes: format!("Taken on phone by {}", w.name),
    };
    match crate::banquet::save_event(&c, input) {
        Ok(id) => ok(serde_json::json!({ "id": id })),
        Err(m) => err(StatusCode::BAD_REQUEST, m),
    }
}
