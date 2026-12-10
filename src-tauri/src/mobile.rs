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
const PAGE: &str = include_str!("mobile.html");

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
async fn ping(State(db): State<Db>) -> Response {
    let name = db.lock().map(|c| shop(&c)).unwrap_or_default();
    ([(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"), (header::CACHE_CONTROL, "no-store")], Json(serde_json::json!({ "app": "horeca-one", "shop": name, "version": env!("CARGO_PKG_VERSION") }))).into_response()
}

fn hash(token: &str) -> String {
    hex::encode(Sha256::digest(format!("mobile|{token}").as_bytes()))
}

/// The signed-in phone user: (user id, name, role, phone).
struct Who {
    name: String,
    role: String,
    phone: String,
}

impl Who {
    fn boss(&self) -> bool {
        self.role == "owner" || self.role == "manager"
    }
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
    Ok(Who { name, role, phone })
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
    ok(serde_json::json!({ "token": token, "name": u.name, "role": u.role, "shop": shop(&c) }))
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
    let book = if w.boss() { reports::day_book(&c, &today, &today).ok() } else { None };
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
        "name": w.name, "role": w.role, "shop": shop(&c), "today": today,
        "day_book": book, "open_orders": open.0, "open_amount": open.1,
        "calls": guestx::list_calls(&c).unwrap_or_default(),
        "attendance": att, "is_staff": staff,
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
    let items: Vec<serde_json::Value> = db::list_items(&c)
        .unwrap_or_default()
        .into_iter()
        .filter(|i| i.kind == "menu")
        .map(|i| serde_json::json!({ "id": i.id, "code": i.code, "name": i.name, "cat": i.cat, "veg": i.veg,
            "price": if i.gst_incl { i.price * (100 + i.gst) / 100 } else { i.price } }))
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
        let res = auth::as_user(&w.name, &w.role, || -> Result<Option<horeca::Kot>, String> {
            let id = horeca::open_table(&mut c, table, b.guests.max(1))?;
            for l in &b.lines {
                let note: String = l.note.chars().take(80).collect();
                horeca::add_item(&mut c, id, l.item_id, l.qty, &note)?;
            }
            horeca::send_kot(&mut c, id)
        });
        match res {
            Ok(Some(k)) => (k.no, print::kot_job(&c, k.no).ok()),
            Ok(None) => return err(StatusCode::BAD_REQUEST, "Nothing new to send"),
            Err(m) => return err(StatusCode::BAD_REQUEST, m),
        }
    };
    let (no, job) = job;
    let mut printed = false;
    let mut print_error = String::new();
    if let Some(job) = job {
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
        Some(true) if !w.boss() => return err(StatusCode::FORBIDDEN, "This item is already in the kitchen. Ask the manager to cancel it."),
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
    if !w.boss() {
        return err(StatusCode::FORBIDDEN, "Only the owner or a manager can see bills");
    }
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
    if !w.boss() {
        return err(StatusCode::FORBIDDEN, "Only the owner or a manager can see bills");
    }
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
