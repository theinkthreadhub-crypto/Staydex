pub mod auth;
pub mod db;
pub mod horeca;
pub mod lan;
pub mod reports;
pub mod wa;

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use tauri::{Manager, State};

/// One connection behind a Mutex — the safest pattern for SQLite. Shared with the Wi-Fi order server.
struct Db(Arc<Mutex<Connection>>);
struct Wa(Arc<wa::WaBridge>);
static LAN_STARTED: AtomicBool = AtomicBool::new(false);

type Res<T> = Result<T, String>;

fn lock<'a>(db: &'a State<Db>) -> Res<MutexGuard<'a, Connection>> {
    db.0.lock().map_err(|_| "Database is busy, please try again".to_string())
}

fn require_owner() -> Res<()> {
    if auth::current_role() != "owner" {
        return Err("Only the owner can do this".into());
    }
    Ok(())
}

fn start_lan(db: Arc<Mutex<Connection>>) {
    if !LAN_STARTED.swap(true, Ordering::SeqCst) {
        tauri::async_runtime::spawn(lan::serve(db));
    }
}

// ---------------------------------------------------------------- setup, settings, users

#[tauri::command]
fn get_settings(db: State<Db>) -> Res<HashMap<String, String>> {
    let c = lock(&db)?;
    db::get_settings(&c)
}

#[tauri::command]
fn save_settings(db: State<Db>, values: HashMap<String, String>) -> Res<()> {
    let mut c = lock(&db)?;
    db::save_settings(&mut c, values)
}

#[derive(Deserialize)]
struct SetupInput {
    edition: String, // retail | restaurant | hotel
    values: HashMap<String, String>,
    owner_name: String,
    owner_phone: String,
    pin: String,
}

#[tauri::command]
fn setup_business(db: State<Db>, input: SetupInput) -> Res<auth::User> {
    let mut c = lock(&db)?;
    if auth::has_users(&c)? {
        return Err("Setup is already complete".into());
    }
    if !["retail", "restaurant", "hotel"].contains(&input.edition.as_str()) {
        return Err("Choose a business type".into());
    }
    let user = auth::create_user(&c, &input.owner_phone, &input.owner_name, "owner", &input.pin)?;
    let mut values = input.values;
    values.insert("edition".into(), input.edition.clone());
    values.insert("owner_name".into(), input.owner_name.trim().into());
    db::save_settings(&mut c, values)?;
    if input.edition == "retail" {
        db::seed_items(&mut c)?;
    } else {
        horeca::seed(&mut c, input.edition == "hotel")?;
        start_lan(Arc::clone(&db.0));
    }
    auth::login(&c, &input.owner_phone, &input.pin)?;
    Ok(user)
}

#[tauri::command]
fn has_users(db: State<Db>) -> Res<bool> {
    let c = lock(&db)?;
    auth::has_users(&c)
}

#[tauri::command]
fn login(db: State<Db>, phone: String, pin: String) -> Res<auth::User> {
    let c = lock(&db)?;
    auth::login(&c, &phone, &pin)
}

#[tauri::command]
fn logout() {
    auth::logout();
}

#[tauri::command]
fn list_users(db: State<Db>) -> Res<Vec<auth::User>> {
    let c = lock(&db)?;
    auth::list_users(&c)
}

#[tauri::command]
fn add_user(db: State<Db>, phone: String, name: String, role: String, pin: String) -> Res<auth::User> {
    require_owner()?;
    let c = lock(&db)?;
    auth::create_user(&c, &phone, &name, &role, &pin)
}

#[tauri::command]
fn remove_user(db: State<Db>, id: i64) -> Res<()> {
    require_owner()?;
    let c = lock(&db)?;
    auth::remove_user(&c, id)
}

// ---------------------------------------------------------------- items and counter bills

#[tauri::command]
fn list_items(db: State<Db>) -> Res<Vec<db::Item>> {
    let c = lock(&db)?;
    db::list_items(&c)
}

#[tauri::command]
fn save_item(db: State<Db>, item: db::ItemInput) -> Res<db::Item> {
    let c = lock(&db)?;
    db::save_item(&c, item)
}

#[tauri::command]
fn delete_item(db: State<Db>, id: i64) -> Res<()> {
    let c = lock(&db)?;
    db::delete_item(&c, id)
}

#[tauri::command]
fn list_bills(db: State<Db>, limit: i64, offset: i64) -> Res<Vec<db::BillSummary>> {
    let c = lock(&db)?;
    db::list_bills(&c, limit, offset)
}

#[tauri::command]
fn next_bill_no(db: State<Db>) -> Res<String> {
    let c = lock(&db)?;
    db::peek_next_no(&c)
}

#[tauri::command]
fn save_bill(db: State<Db>, bill: db::NewBill) -> Res<db::BillSummary> {
    let mut c = lock(&db)?;
    let phone = horeca::clean_phone(&bill.phone.clone().unwrap_or_default());
    let b = db::save_bill(&mut c, bill)?;
    // counter bills also go to the customer's WhatsApp when a number is given
    if phone.len() >= 12 {
        let id: i64 = c.query_row("SELECT id FROM bills WHERE no=?1", [&b.no], |r| r.get(0)).map_err(db::e)?;
        let text = horeca::bill_text(&c, id)?;
        db::wa_queue(&c, &phone, &text, "bill")?;
    }
    Ok(b)
}

#[tauri::command]
fn stats(db: State<Db>) -> Res<db::Stats> {
    let c = lock(&db)?;
    db::stats(&c)
}

#[tauri::command]
fn mark_all_synced(db: State<Db>) -> Res<i64> {
    let c = lock(&db)?;
    db::mark_all_synced(&c)
}

// ---------------------------------------------------------------- tables, orders, KOT, QR

#[tauri::command]
fn list_tables(db: State<Db>) -> Res<Vec<horeca::TableView>> {
    let c = lock(&db)?;
    horeca::list_tables(&c)
}

#[tauri::command]
fn add_table(db: State<Db>, name: String, area: String, seats: i64) -> Res<()> {
    let c = lock(&db)?;
    horeca::add_table(&c, &name, &area, seats)
}

#[tauri::command]
fn open_table(db: State<Db>, table_id: i64, guests: i64) -> Res<horeca::OrderView> {
    let mut c = lock(&db)?;
    let id = horeca::open_table(&mut c, table_id, guests)?;
    horeca::get_order(&c, id)
}

#[tauri::command]
fn get_order(db: State<Db>, order_id: i64) -> Res<horeca::OrderView> {
    let c = lock(&db)?;
    horeca::get_order(&c, order_id)
}

#[tauri::command]
fn add_order_item(db: State<Db>, order_id: i64, item_id: i64, qty: i64, note: String) -> Res<horeca::OrderView> {
    let mut c = lock(&db)?;
    horeca::add_item(&mut c, order_id, item_id, qty, &note)
}

#[tauri::command]
fn set_line_qty(db: State<Db>, line_id: i64, qty: i64) -> Res<horeca::OrderView> {
    let mut c = lock(&db)?;
    horeca::set_line_qty(&mut c, line_id, qty)
}

#[tauri::command]
fn set_order_customer(db: State<Db>, order_id: i64, customer: String, phone: String, guests: i64) -> Res<()> {
    let c = lock(&db)?;
    horeca::set_order_customer(&c, order_id, &customer, &phone, guests)
}

#[tauri::command]
fn send_kot(db: State<Db>, order_id: i64) -> Res<Option<horeca::Kot>> {
    let mut c = lock(&db)?;
    horeca::send_kot(&mut c, order_id)
}

#[tauri::command]
fn bill_order(db: State<Db>, input: horeca::BillOrderInput) -> Res<db::BillSummary> {
    let mut c = lock(&db)?;
    horeca::bill_order(&mut c, input)
}

#[tauri::command]
fn cancel_order(db: State<Db>, order_id: i64, reason: String) -> Res<()> {
    if auth::current_role() == "cashier" {
        return Err("Only an owner or manager can cancel an order".into());
    }
    let mut c = lock(&db)?;
    horeca::cancel_order(&mut c, order_id, &reason)
}

#[tauri::command]
fn list_qr_requests(db: State<Db>) -> Res<Vec<horeca::QrRequest>> {
    let c = lock(&db)?;
    horeca::list_qr_requests(&c)
}

#[tauri::command]
fn accept_qr_request(db: State<Db>, id: i64) -> Res<Option<horeca::Kot>> {
    let mut c = lock(&db)?;
    horeca::accept_qr_request(&mut c, id)
}

#[tauri::command]
fn reject_qr_request(db: State<Db>, id: i64) -> Res<()> {
    let c = lock(&db)?;
    horeca::reject_qr_request(&c, id)
}

#[derive(Serialize)]
struct LanInfo {
    ip: Option<String>,
    port: u16,
    running: bool,
}

#[tauri::command]
fn lan_info() -> LanInfo {
    LanInfo { ip: lan::lan_ip(), port: lan::PORT, running: LAN_STARTED.load(Ordering::SeqCst) }
}

// ---------------------------------------------------------------- rooms

#[tauri::command]
fn list_rooms(db: State<Db>) -> Res<Vec<horeca::RoomView>> {
    let c = lock(&db)?;
    horeca::list_rooms(&c)
}

#[tauri::command]
fn check_in(db: State<Db>, input: horeca::CheckIn) -> Res<i64> {
    let mut c = lock(&db)?;
    horeca::check_in(&mut c, input)
}

#[tauri::command]
fn room_service_order(db: State<Db>, stay_id: i64) -> Res<horeca::OrderView> {
    let mut c = lock(&db)?;
    let id = horeca::room_service_order(&mut c, stay_id)?;
    horeca::get_order(&c, id)
}

#[tauri::command]
fn check_out(db: State<Db>, input: horeca::CheckOut) -> Res<db::BillSummary> {
    let mut c = lock(&db)?;
    horeca::check_out(&mut c, input)
}

#[tauri::command]
fn set_room_status(db: State<Db>, room_id: i64, status: String) -> Res<()> {
    let c = lock(&db)?;
    horeca::set_room_status(&c, room_id, &status)
}

// ---------------------------------------------------------------- reports

#[tauri::command]
fn run_report(db: State<Db>, query: reports::ReportQuery) -> Res<Vec<reports::ReportRow>> {
    let c = lock(&db)?;
    reports::run(&c, &query)
}

#[tauri::command]
fn day_book(db: State<Db>, from: String, to: String) -> Res<reports::DayBook> {
    let c = lock(&db)?;
    reports::day_book(&c, &from, &to)
}

#[tauri::command]
fn send_day_book(db: State<Db>, from: String, to: String) -> Res<String> {
    if auth::current_role() == "cashier" {
        return Err("Only an owner or manager can send the Day Book".into());
    }
    let c = lock(&db)?;
    reports::send_day_book(&c, &from, &to)
}

#[tauri::command]
fn bill_register(db: State<Db>, from: String, to: String, search: String, limit: i64, offset: i64) -> Res<Vec<reports::BillListRow>> {
    let c = lock(&db)?;
    reports::bill_register(&c, &from, &to, &search, limit, offset)
}

/// Saves a CSV report to Downloads\Setu and returns the full path. Excel opens CSV files directly.
#[tauri::command]
fn export_csv(app: tauri::AppHandle, name: String, content: String) -> Res<String> {
    let safe: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == ' ' { c } else { '-' }).take(80).collect();
    let dir = app.path().download_dir().map_err(db::e)?.join("Setu");
    std::fs::create_dir_all(&dir).map_err(db::e)?;
    let path = dir.join(format!("{}.csv", safe.trim()));
    // UTF-8 BOM so Excel shows ₹ correctly
    std::fs::write(&path, format!("\u{feff}{content}")).map_err(db::e)?;
    Ok(path.to_string_lossy().to_string())
}

// ---------------------------------------------------------------- WhatsApp

#[tauri::command]
fn wa_status(wa: State<Wa>) -> wa::WaStatus {
    wa.0.status()
}

#[tauri::command]
fn wa_start(db: State<Db>, wa: State<Wa>) -> Res<wa::WaStatus> {
    let mut c = lock(&db)?;
    db::save_settings(&mut c, [("wa_enabled".to_string(), "1".to_string())].into())?;
    wa.0.start();
    Ok(wa.0.status())
}

#[tauri::command]
fn wa_stop(db: State<Db>, wa: State<Wa>) -> Res<()> {
    let mut c = lock(&db)?;
    db::save_settings(&mut c, [("wa_enabled".to_string(), "0".to_string())].into())?;
    wa.0.stop();
    Ok(())
}

#[tauri::command]
fn wa_logout(wa: State<Wa>) -> Res<()> {
    require_owner()?;
    wa.0.logout()
}

#[tauri::command]
fn wa_recent(db: State<Db>, limit: i64) -> Res<Vec<db::WaMsg>> {
    let c = lock(&db)?;
    db::wa_recent(&c, limit.clamp(1, 200))
}

#[tauri::command]
fn wa_retry(db: State<Db>, id: i64) -> Res<()> {
    let c = lock(&db)?;
    db::wa_retry(&c, id)
}

#[tauri::command]
fn wa_test(db: State<Db>, to: String) -> Res<()> {
    let c = lock(&db)?;
    let shop = db::get_settings(&c)?.get("shop_name").cloned().unwrap_or_default();
    db::wa_queue(&c, &horeca::clean_phone(&to), &format!("Test message from {shop} (Setu). WhatsApp is connected."), "test")
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            // Data lives in: C:\Users\<name>\AppData\Roaming\in.setu.business\
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let db_path = dir.join("setu.db");
            let conn = db::open(&db_path)?;
            let settings = db::get_settings(&conn)?;
            let shared = Arc::new(Mutex::new(conn));

            let bridge = wa::WaBridge::new(dir.join("whatsapp-auth"));
            if settings.get("wa_enabled").map(String::as_str) == Some("1") {
                bridge.start();
            }
            wa::start_outbox_worker(Arc::clone(&shared), Arc::clone(&bridge));
            if matches!(settings.get("edition").map(String::as_str), Some("restaurant") | Some("hotel")) {
                start_lan(Arc::clone(&shared));
            }
            app.manage(Db(shared));
            app.manage(Wa(bridge));

            // Backup runs on its own thread and connection, so the app opens instantly and billing never waits
            let backup_dir = dir.join("backups");
            std::thread::spawn(move || {
                let result = db::open(&db_path).and_then(|c| db::daily_backup(&c, &backup_dir));
                if let Err(err) = result {
                    eprintln!("backup failed: {err}");
                }
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Destroyed = event {
                if let Some(wa) = window.app_handle().try_state::<Wa>() {
                    wa.0.stop();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_settings, save_settings, setup_business, has_users, login, logout, list_users, add_user, remove_user,
            list_items, save_item, delete_item, list_bills, next_bill_no, save_bill, stats, mark_all_synced,
            list_tables, add_table, open_table, get_order, add_order_item, set_line_qty, set_order_customer, send_kot,
            bill_order, cancel_order, list_qr_requests, accept_qr_request, reject_qr_request, lan_info,
            list_rooms, check_in, room_service_order, check_out, set_room_status,
            run_report, day_book, send_day_book, bill_register, export_csv,
            wa_status, wa_start, wa_stop, wa_logout, wa_recent, wa_retry, wa_test
        ])
        .run(tauri::generate_context!())
        .expect("Setu failed to start");
}
