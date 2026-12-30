pub mod auth;
pub mod banquet;
pub mod biz;
pub mod cloud;
pub mod db;
pub mod guestx;
pub mod horeca;
pub mod importer;
pub mod licence;
pub mod ops;
pub mod options;
pub mod pms;
pub mod tally;
pub mod folio;
pub mod hk;
pub mod lan;
pub mod loyalty;
pub mod print;
pub mod relay;
pub mod mobile;
pub mod fullbackup;
pub mod reports;
pub mod wa;
pub mod support;
pub mod register;
pub mod precheck;
pub mod owner;
pub mod auto;
pub mod search;
mod qa_flow;
mod loadtest;

use rusqlite::{Connection, OptionalExtension};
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

fn require_manager() -> Res<()> {
    if !["owner", "manager"].contains(&auth::current_role().as_str()) {
        return Err("Only the owner or a manager can do this".into());
    }
    Ok(())
}

/// App data folder (database, default backups, WhatsApp login).
struct AppDir(std::path::PathBuf);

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
    let mut s = db::get_settings(&c)?;
    // secrets never go to the screen
    for k in ["cloud_key", "feature_key"] {
        s.remove(k);
    }
    Ok(s)
}

#[tauri::command]
fn save_settings(db: State<Db>, values: HashMap<String, String>) -> Res<()> {
    let mut c = lock(&db)?;
    auth::can(&c, "settings")?;
    // keys only special commands may change: plan, install id, business type, permissions, counters
    if let Some(k) = values.keys().find(|k| ["feature_key", "feature_mask", "feature_until", "feature_edition", "basic_free", "trial_start", "clock_max", "vendor_lock", "vendor_lock_msg", "vendor_status", "short_fail", "short_lock", "business_id", "cloud_key", "cloud_on", "cloud_hotel", "cloud_url", "cloud_doc_version", "edition", "outlet_links"].contains(&k.as_str()) || k.starts_with("perm_") || k.starts_with("bill_seq")) {
        return Err(format!("{k} cannot be changed here"));
    }
    if values.values().any(|v| v.len() > 400_000) {
        return Err("This value is too large (logo images must be under 300 KB)".into());
    }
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
    auth::can(&c, "menu")?;
    db::save_item(&c, item)
}

#[tauri::command]
fn list_item_extras(db: State<Db>) -> Res<options::Extras> {
    let c = lock(&db)?;
    options::extras(&c)
}

#[tauri::command]
fn save_item_extras(db: State<Db>, item_id: i64, options: Vec<options::ItemOption>, parts: Vec<options::ComboPart>, gst_incl: bool) -> Res<options::Extras> {
    let mut c = lock(&db)?;
    auth::can(&c, "menu")?;
    options::save(&mut c, item_id, options, parts, gst_incl)
}

#[tauri::command]
fn set_item_off(db: State<Db>, id: i64, off: bool) -> Res<db::Item> {
    let c = lock(&db)?;
    auth::can(&c, "menu")?;
    db::set_item_off(&c, id, off)
}

#[tauri::command]
fn delete_item(db: State<Db>, id: i64) -> Res<()> {
    let c = lock(&db)?;
    auth::can(&c, "menu")?;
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
    let send = bill.whatsapp.unwrap_or(true);
    let b = db::save_bill(&mut c, bill)?;
    // counter bills also go to the customer's WhatsApp when a number is given
    if send && phone.len() >= 12 {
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
fn open_counter_order(db: State<Db>, customer: String, phone: String, lines: Vec<db::NewLine>, sent: Vec<db::NewLine>, kot_no: Option<i64>) -> Res<horeca::OrderView> {
    let mut c = lock(&db)?;
    let id = horeca::open_counter_order(&mut c, &customer, &phone, &lines, &sent, kot_no)?;
    horeca::get_order(&c, id)
}

#[tauri::command]
fn list_running(db: State<Db>) -> Res<Vec<horeca::RunningView>> {
    let c = lock(&db)?;
    horeca::list_running(&c)
}

#[tauri::command]
fn kots_after(db: State<Db>, after: i64) -> Res<Vec<horeca::KotEvent>> {
    let c = lock(&db)?;
    horeca::kots_after(&c, after)
}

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
fn add_order_item(db: State<Db>, order_id: i64, item_id: i64, qty: i64, note: String, opts: Option<Vec<i64>>) -> Res<horeca::OrderView> {
    let mut c = lock(&db)?;
    horeca::add_item(&mut c, order_id, item_id, qty, &note, &opts.unwrap_or_default())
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
    let mut c = lock(&db)?;
    horeca::cancel_order(&mut c, order_id, &reason)
}

#[tauri::command]
fn list_qr_requests(db: State<Db>) -> Res<Vec<horeca::QrRequest>> {
    let c = lock(&db)?;
    // asked every few seconds (Tables, badge, pop-up): without QR ordering in the plan there are none, not an error
    if !licence::on(&c, "qr") {
        return Ok(vec![]);
    }
    horeca::list_qr_requests(&c)
}

#[tauri::command]
fn accept_qr_request(db: State<Db>, id: i64) -> Res<Option<horeca::Kot>> {
    let mut c = lock(&db)?;
    licence::need(&c, "qr")?;
    horeca::accept_qr_request(&mut c, id)
}

#[tauri::command]
fn reject_qr_request(db: State<Db>, id: i64) -> Res<()> {
    let c = lock(&db)?;
    licence::need(&c, "qr")?;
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
fn guest_register(db: State<Db>, from: String, to: String) -> Res<Vec<register::RegRow>> {
    let c = lock(&db)?;
    register::register(&c, &from, &to)
}

#[tauri::command]
fn edit_guest(db: State<Db>, input: register::GuestEdit) -> Res<()> {
    let mut c = lock(&db)?;
    register::edit(&mut c, input)
}

#[tauri::command]
fn send_checkin_link(db: State<Db>, resv_id: i64, whatsapp: bool) -> Res<precheck::LinkSent> {
    let c = lock(&db)?;
    precheck::send_link(&c, resv_id, whatsapp)
}

#[tauri::command]
fn online_checkin(db: State<Db>, resv_id: i64) -> Res<precheck::PreCheckView> {
    let c = lock(&db)?;
    precheck::view(&c, resv_id)
}

#[tauri::command]
fn owner_report(db: State<Db>, kind: String, from: String, to: String) -> Res<serde_json::Value> {
    let c = lock(&db)?;
    auth::can(&c, "reports")?;
    let v = match kind.as_str() {
        "cancellations" => serde_json::to_value(owner::cancellations(&c, &from, &to)?),
        "purchases" => serde_json::to_value(owner::purchases(&c, &from, &to)?),
        "consumption" => serde_json::to_value(owner::consumption(&c, &from, &to)?),
        "item_profit" => serde_json::to_value(owner::item_profit(&c, &from, &to)?),
        "dues" => serde_json::to_value(owner::dues_ageing(&c)?),
        "pnl" => serde_json::to_value(owner::profit_loss(&c, &from, &to)?),
        _ => return Err("Unknown report".into()),
    };
    v.map_err(db::e)
}

#[tauri::command]
fn auto_settings(db: State<Db>) -> Res<auto::AutoSettings> {
    let c = lock(&db)?;
    Ok(auto::get_settings(&c))
}

#[tauri::command]
fn save_auto_settings(db: State<Db>, input: auto::AutoSettings) -> Res<()> {
    let c = lock(&db)?;
    auto::save_settings(&c, &input)
}

#[tauri::command]
fn feedback_list(db: State<Db>, from: String, to: String) -> Res<auto::FeedbackList> {
    let c = lock(&db)?;
    auth::can(&c, "customers")?;
    auto::feedback_list(&c, &from, &to)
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
fn save_room(db: State<Db>, input: pms::RoomInput) -> Res<i64> {
    let c = lock(&db)?;
    auth::can(&c, "settings")?;
    pms::save_room(&c, input)
}

#[tauri::command]
fn delete_room(db: State<Db>, id: i64) -> Res<()> {
    let c = lock(&db)?;
    auth::can(&c, "settings")?;
    pms::delete_room(&c, id)
}

#[tauri::command]
fn room_calendar(db: State<Db>, from: String, days: i64) -> Res<pms::Calendar> {
    let c = lock(&db)?;
    pms::calendar(&c, &from, days)
}

#[tauri::command]
fn move_booking(db: State<Db>, id: i64, room_id: i64, start: String) -> Res<()> {
    let c = lock(&db)?;
    auth::can(&c, "bookings")?;
    pms::move_booking(&c, id, room_id, &start)
}

#[tauri::command]
fn save_group_booking(db: State<Db>, input: pms::GroupInput) -> Res<Vec<i64>> {
    let mut c = lock(&db)?;
    auth::can(&c, "bookings")?;
    pms::save_group(&mut c, input)
}

#[tauri::command]
fn extend_stay(db: State<Db>, stay_id: i64, nights: i64) -> Res<()> {
    let c = lock(&db)?;
    pms::extend_stay(&c, stay_id, nights)
}

#[tauri::command]
fn transfer_room(db: State<Db>, stay_id: i64, to_room: i64, reason: String, keep_rate: bool) -> Res<()> {
    let mut c = lock(&db)?;
    pms::transfer_room(&mut c, stay_id, to_room, &reason, keep_rate)
}

#[tauri::command]
fn get_folio(db: State<Db>, stay_id: i64, nights: Option<i64>) -> Res<folio::Folio> {
    let c = lock(&db)?;
    folio::folio(&c, stay_id, nights)
}

#[tauri::command]
fn post_charge(db: State<Db>, input: folio::ChargeInput) -> Res<i64> {
    let c = lock(&db)?;
    auth::can(&c, "billing")?;
    folio::post_charge(&c, input)
}

#[tauri::command]
fn void_charge(db: State<Db>, id: i64, reason: String) -> Res<()> {
    let c = lock(&db)?;
    folio::void_charge(&c, id, &reason)
}

#[tauri::command]
fn folio_payment(db: State<Db>, stay_id: i64, kind: String, mode: String, amount: i64, note: String) -> Res<i64> {
    let c = lock(&db)?;
    auth::can(&c, "billing")?;
    folio::add_payment(&c, stay_id, &kind, &mode, amount, &note)
}

#[tauri::command]
fn set_folio_company(db: State<Db>, stay_id: i64, company: String, gstin: String, pays: String) -> Res<()> {
    let c = lock(&db)?;
    auth::can(&c, "billing")?;
    folio::set_company(&c, stay_id, &company, &gstin, &pays)
}

/// Counter / table items posted to a guest's room instead of a bill (paid at check-out).
#[tauri::command]
fn post_to_room(db: State<Db>, stay_id: i64, lines: Vec<db::NewLine>, order_id: Option<i64>) -> Res<i64> {
    let mut c = lock(&db)?;
    auth::can(&c, "billing")?;
    let tx = c.transaction().map_err(db::e)?;
    let total = match order_id {
        // a table order: its lines go to the room and the table is freed
        Some(oid) => {
            let ls: Vec<db::NewLine> = horeca::order_lines(&tx, oid)?.into_iter().map(|l| db::NewLine { item_id: l.item_id, qty: l.qty, opts: options::parse_key(&l.opts) }).collect();
            let t = folio::post_to_room(&tx, stay_id, &ls, &format!("Order {oid}"))?;
            tx.execute("UPDATE hrc_orders SET status='billed', closed_at=?1, updated_at=?1 WHERE id=?2 AND status='open'", rusqlite::params![db::now_iso(), oid]).map_err(db::e)?;
            t
        }
        None => folio::post_to_room(&tx, stay_id, &lines, "Counter")?,
    };
    tx.commit().map_err(db::e)?;
    Ok(total)
}

#[tauri::command]
fn check_out_folio(db: State<Db>, input: folio::CheckOutInput) -> Res<Vec<db::BillSummary>> {
    let mut c = lock(&db)?;
    folio::check_out(&mut c, input)
}

#[tauri::command]
fn housekeeping(db: State<Db>) -> Res<Vec<hk::HkRoom>> {
    let c = lock(&db)?;
    hk::board(&c)
}

#[tauri::command]
fn hk_assign(db: State<Db>, room_id: i64, by: String) -> Res<()> {
    let c = lock(&db)?;
    hk::assign(&c, room_id, &by)
}

#[tauri::command]
fn hk_clean(db: State<Db>, room_id: i64) -> Res<()> {
    let c = lock(&db)?;
    hk::mark_clean(&c, room_id)
}

#[tauri::command]
fn maint_tickets(db: State<Db>, open_only: bool) -> Res<Vec<hk::Ticket>> {
    let c = lock(&db)?;
    hk::tickets(&c, open_only)
}

#[tauri::command]
fn add_maint_ticket(db: State<Db>, room_id: Option<i64>, issue: String, priority: String, block: bool) -> Res<i64> {
    let c = lock(&db)?;
    hk::add_ticket(&c, room_id, &issue, &priority, block)
}

#[tauri::command]
fn close_maint_ticket(db: State<Db>, id: i64, note: String) -> Res<()> {
    let c = lock(&db)?;
    hk::close_ticket(&c, id, &note)
}

#[tauri::command]
fn lost_found(db: State<Db>) -> Res<Vec<hk::Found>> {
    let c = lock(&db)?;
    hk::lost_found(&c)
}

#[tauri::command]
fn add_lost_found(db: State<Db>, room_id: Option<i64>, item: String, found_by: String) -> Res<i64> {
    let c = lock(&db)?;
    hk::add_found(&c, room_id, &item, &found_by)
}

#[tauri::command]
fn close_lost_found(db: State<Db>, id: i64, status: String, to: String) -> Res<()> {
    let c = lock(&db)?;
    hk::close_found(&c, id, &status, &to)
}

#[tauri::command]
fn night_audit(db: State<Db>, day: String, no_shows: bool) -> Res<hk::AuditDay> {
    let mut c = lock(&db)?;
    auth::can(&c, "reports")?;
    hk::night_audit(&mut c, &day, no_shows)
}

#[tauri::command]
fn night_audits(db: State<Db>) -> Res<(String, Vec<hk::AuditDay>)> {
    let c = lock(&db)?;
    Ok((hk::next_audit_day(&c)?.to_string(), hk::audits(&c, 60)?))
}

#[tauri::command]
fn hotel_report(db: State<Db>, from: String, to: String) -> Res<hk::HotelReport> {
    let c = lock(&db)?;
    auth::can(&c, "reports")?;
    hk::hotel_report(&c, &from, &to)
}

#[tauri::command]
fn rate_rules(db: State<Db>) -> Res<pms::RateRules> {
    let c = lock(&db)?;
    Ok(pms::rate_rules(&c))
}

#[tauri::command]
fn save_rate_rules(db: State<Db>, rules: pms::RateRules) -> Res<()> {
    let c = lock(&db)?;
    auth::can(&c, "settings")?;
    pms::save_rate_rules(&c, &rules)
}

/// (average per night, total) before GST with the rate rules applied.
#[tauri::command]
fn suggest_rate(db: State<Db>, room_id: i64, start: String, nights: i64) -> Res<(i64, i64)> {
    let c = lock(&db)?;
    pms::suggest_rate(&c, room_id, &start, nights)
}

/// Online booking page: on / off, its link, and the note shown to guests.
#[tauri::command]
fn web_booking_info(db: State<Db>) -> Res<serde_json::Value> {
    let c = lock(&db)?;
    let s = db::get_settings(&c)?;
    let cfg = cloud::config(&c);
    let ready = cfg.on && !cfg.hotel.is_empty() && !cfg.key.is_empty();
    Ok(serde_json::json!({
        "on": s.get("web_booking_on").map(String::as_str) == Some("1"),
        "cloud": ready,
        "link": if ready { format!("{}/book/{}", cfg.url, cfg.hotel) } else { String::new() },
        "note": s.get("web_booking_note").cloned().unwrap_or_default(),
        "checkin": s.get("checkin_time").cloned().unwrap_or_else(|| "12:00".into()),
    }))
}

/// Table bookings: sitting length, opening hours, reminders, and the online table booking page.
#[tauri::command]
fn table_booking_info(db: State<Db>) -> Res<serde_json::Value> {
    let c = lock(&db)?;
    let s = db::get_settings(&c)?;
    let cfg = cloud::config(&c);
    let ready = cfg.on && !cfg.hotel.is_empty() && !cfg.key.is_empty();
    let (open, close) = biz::table_hours(&c);
    Ok(serde_json::json!({
        "on": s.get("web_table_on").map(String::as_str) == Some("1"),
        "cloud": ready,
        "link": if ready { format!("{}/table/{}", cfg.url, cfg.hotel) } else { String::new() },
        "note": s.get("web_table_note").cloned().unwrap_or_default(),
        "open": open.format("%H:%M").to_string(),
        "close": close.format("%H:%M").to_string(),
        "slot": biz::table_slot(&c),
        "reminders": s.get("booking_reminders").map(String::as_str) != Some("0"),
    }))
}

#[tauri::command]
fn save_table_booking(db: State<Db>, on: bool, note: String, open: String, close: String, slot: i64, reminders: bool) -> Res<()> {
    let c = lock(&db)?;
    auth::can(&c, "settings")?;
    let (o, cl) = (open.trim(), close.trim());
    let (Ok(ot), Ok(ct)) = (chrono::NaiveTime::parse_from_str(o, "%H:%M"), chrono::NaiveTime::parse_from_str(cl, "%H:%M")) else {
        return Err("Opening and closing time like 12:00 and 23:00".into());
    };
    if ct <= ot + chrono::Duration::hours(1) {
        return Err("Closing time must be at least 1 hour after opening".into());
    }
    if !(30..=480).contains(&slot) {
        return Err("A table booking holds the table for 30 to 480 minutes".into());
    }
    if on {
        let cfg = cloud::config(&c);
        if !(cfg.on && !cfg.hotel.is_empty() && !cfg.key.is_empty()) {
            return Err("Connect the cloud first (Settings → Cloud sync)".into());
        }
    }
    for (k, v) in [
        ("web_table_on", if on { "1".to_string() } else { "0".to_string() }),
        ("web_table_note", note.trim().chars().take(200).collect()),
        ("table_open", o.to_string()),
        ("table_close", cl.to_string()),
        ("table_slot_min", slot.to_string()),
        ("booking_reminders", if reminders { "1".to_string() } else { "0".to_string() }),
        // publish again on the next cloud round (or take the page down once)
        ("web_table_hash", if on { String::new() } else { "off".to_string() }),
    ] {
        c.execute("INSERT INTO settings(key,value) VALUES (?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value", rusqlite::params![k, v]).map_err(db::e)?;
    }
    db::audit(&c, "table_booking_settings", &format!("online {} · {o}–{cl} · {slot} min", if on { "on" } else { "off" }))
}

#[tauri::command]
fn save_web_booking(db: State<Db>, on: bool, note: String, checkin: String) -> Res<()> {
    let c = lock(&db)?;
    auth::can(&c, "settings")?;
    if on {
        let cfg = cloud::config(&c);
        if !(cfg.on && !cfg.hotel.is_empty() && !cfg.key.is_empty()) {
            return Err("Connect the cloud first (Settings → Cloud sync)".into());
        }
    }
    let t = checkin.trim();
    if chrono::NaiveTime::parse_from_str(t, "%H:%M").is_err() {
        return Err("Check-in time like 12:00".into());
    }
    for (k, v) in [("web_booking_on", if on { "1" } else { "0" }), ("web_booking_note", note.trim()), ("checkin_time", t)] {
        c.execute("INSERT INTO settings(key,value) VALUES (?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value", rusqlite::params![k, v]).map_err(db::e)?;
    }
    // the next cloud round publishes again (or takes the page down once)
    c.execute(
        "INSERT INTO settings(key,value) VALUES ('web_book_hash',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        rusqlite::params![if on { "" } else { "off" }],
    )
    .map_err(db::e)?;
    db::audit(&c, "web_booking", if on { "on" } else { "off" })
}

#[tauri::command]
fn list_halls(db: State<Db>) -> Res<Vec<banquet::Hall>> {
    let c = lock(&db)?;
    licence::need(&c, "banquet")?;
    banquet::halls(&c)
}

#[tauri::command]
fn save_hall(db: State<Db>, hall: banquet::Hall) -> Res<i64> {
    let c = lock(&db)?;
    licence::need(&c, "banquet")?;
    auth::can(&c, "settings")?;
    banquet::save_hall(&c, hall)
}

#[tauri::command]
fn delete_hall(db: State<Db>, id: i64) -> Res<()> {
    let c = lock(&db)?;
    licence::need(&c, "banquet")?;
    auth::can(&c, "settings")?;
    banquet::delete_hall(&c, id)
}

#[tauri::command]
fn list_events(db: State<Db>, from: String, to: String) -> Res<Vec<banquet::EventView>> {
    let c = lock(&db)?;
    licence::need(&c, "banquet")?;
    banquet::events(&c, &from, &to)
}

#[tauri::command]
fn save_event(db: State<Db>, input: banquet::EventInput) -> Res<i64> {
    let c = lock(&db)?;
    licence::need(&c, "banquet")?;
    auth::can(&c, "bookings")?;
    banquet::save_event(&c, input)
}

#[tauri::command]
fn set_event_status(db: State<Db>, id: i64, status: String) -> Res<()> {
    let c = lock(&db)?;
    licence::need(&c, "banquet")?;
    auth::can(&c, "bookings")?;
    banquet::set_event_status(&c, id, &status)
}

#[tauri::command]
fn event_payment(db: State<Db>, id: i64, kind: String, mode: String, amount: i64) -> Res<()> {
    let c = lock(&db)?;
    licence::need(&c, "banquet")?;
    auth::can(&c, "billing")?;
    banquet::event_payment(&c, id, &kind, &mode, amount)
}

#[tauri::command]
fn bill_event(db: State<Db>, id: i64, mode: String, discount: i64, split: Vec<db::Pay>) -> Res<db::BillSummary> {
    let mut c = lock(&db)?;
    licence::need(&c, "banquet")?;
    banquet::bill_event(&mut c, id, &mode, discount, &split)
}

#[tauri::command]
fn list_agents(db: State<Db>) -> Res<Vec<banquet::Agent>> {
    let c = lock(&db)?;
    licence::need(&c, "agents")?;
    banquet::agents(&c)
}

#[tauri::command]
fn save_agent(db: State<Db>, agent: banquet::Agent) -> Res<i64> {
    let c = lock(&db)?;
    licence::need(&c, "agents")?;
    auth::can(&c, "bookings")?;
    banquet::save_agent(&c, agent)
}

#[tauri::command]
fn delete_agent(db: State<Db>, id: i64) -> Res<()> {
    let c = lock(&db)?;
    licence::need(&c, "agents")?;
    auth::can(&c, "settings")?;
    banquet::delete_agent(&c, id)
}

#[tauri::command]
fn set_agent(db: State<Db>, kind: String, id: i64, agent: Option<i64>) -> Res<()> {
    let c = lock(&db)?;
    licence::need(&c, "agents")?;
    auth::can(&c, "bookings")?;
    banquet::set_agent(&c, &kind, id, agent)
}

#[tauri::command]
fn agent_commissions(db: State<Db>, only_due: bool) -> Res<Vec<banquet::Commission>> {
    let c = lock(&db)?;
    licence::need(&c, "agents")?;
    auth::can(&c, "reports")?;
    banquet::commissions(&c, only_due)
}

#[tauri::command]
fn pay_agent(db: State<Db>, agent_id: i64, mode: String) -> Res<i64> {
    let mut c = lock(&db)?;
    licence::need(&c, "agents")?;
    auth::can(&c, "accounts")?;
    banquet::pay_agent(&mut c, agent_id, &mode)
}

/// Guest ID photo / scan from a file the front desk picked (phone photo, scanner PDF).
#[tauri::command]
fn save_id_photo(db: State<Db>, stay_id: i64, path: String) -> Res<()> {
    let data = std::fs::read(&path).map_err(|_| "Could not read this file".to_string())?;
    let file = std::path::Path::new(&path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let c = lock(&db)?;
    banquet::save_id_photo(&c, stay_id, &file, &data)
}

#[tauri::command]
fn open_id_photo(db: State<Db>, stay_id: i64) -> Res<()> {
    let (file, data) = {
        let c = lock(&db)?;
        banquet::id_photo(&c, stay_id)?
    };
    let dir = std::env::temp_dir().join("HoReCa One").join("ids");
    std::fs::create_dir_all(&dir).map_err(db::e)?;
    let path = dir.join(file);
    std::fs::write(&path, data).map_err(db::e)?;
    open_file(&path);
    Ok(())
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
fn bill_register(db: State<Db>, from: String, to: String, search: String, mode: Option<String>, source: Option<String>, limit: i64, offset: i64) -> Res<Vec<reports::BillListRow>> {
    let c = lock(&db)?;
    reports::bill_register(&c, &from, &to, &search, mode.as_deref().unwrap_or(""), source.as_deref().unwrap_or(""), limit, offset)
}

/// Settings → Phone app: this PC's address on the Wi-Fi and the phones signed in.
#[tauri::command]
fn mobile_info(db: State<Db>) -> Res<serde_json::Value> {
    let c = lock(&db)?;
    let ip = lan::lan_ip();
    let cfg = cloud::config(&c);
    let cloud_on = cfg.on && !cfg.hotel.is_empty() && !cfg.key.is_empty();
    Ok(serde_json::json!({
        "address": ip.map(|i| format!("{i}:{}", lan::PORT)),
        "running": LAN_STARTED.load(Ordering::SeqCst),
        "cloud_on": cloud_on,
        "internet": relay::phone_on(&c),
        "shop_code": cfg.hotel,
        "devices": mobile::devices(&c)?,
    }))
}

#[tauri::command]
fn mobile_sign_out(db: State<Db>, id: i64) -> Res<()> {
    require_manager()?;
    let c = lock(&db)?;
    mobile::sign_out(&c, id)?;
    db::audit(&c, "app_signed_out", &format!("session {id}"))
}

#[tauri::command]
fn register_summary(db: State<Db>, from: String, to: String, search: String, mode: Option<String>, source: Option<String>) -> Res<reports::RegisterSummary> {
    let c = lock(&db)?;
    reports::register_summary(&c, &from, &to, &search, mode.as_deref().unwrap_or(""), source.as_deref().unwrap_or(""))
}

/// Sends a report PDF (made on screen) and its summary to any WhatsApp number.
#[tauri::command]
fn send_report_whatsapp(app: tauri::AppHandle, db: State<Db>, to: String, text: String, name: String, bytes: Vec<u8>) -> Res<String> {
    if auth::current_role() == "cashier" {
        return Err("Only an owner or manager can send reports".into());
    }
    let digits: String = to.chars().filter(|c| c.is_ascii_digit()).collect();
    let number = match digits.len() {
        10 => format!("91{digits}"),
        12 if digits.starts_with("91") => digits,
        _ => return Err("Enter a 10-digit mobile number".into()),
    };
    let path = save_download(app, name, bytes, false)?;
    let c = lock(&db)?;
    db::wa_queue_file(&c, &number, &text, "report", &path)?;
    db::audit(&c, "report_sent", &format!("Bill register to {}", &number[2..]))?;
    Ok(number[2..].to_string())
}

/// Saves a CSV report to Downloads\Setu and returns the full path. Excel opens CSV files directly.
#[tauri::command]
fn export_csv(app: tauri::AppHandle, name: String, content: String) -> Res<String> {
    let safe: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == ' ' { c } else { '-' }).take(80).collect();
    let dir = downloads(&app)?.join("HoReCa One");
    std::fs::create_dir_all(&dir).map_err(db::e)?;
    let path = dir.join(format!("{}.csv", safe.trim()));
    // UTF-8 BOM so Excel shows ₹ correctly
    std::fs::write(&path, format!("\u{feff}{content}")).map_err(db::e)?;
    Ok(path.to_string_lossy().to_string())
}

/// Tally Prime import file (sales vouchers + ledgers) for a period, saved to Downloads\HoReCa One.
#[tauri::command]
fn tally_export(app: tauri::AppHandle, db: State<Db>, from: String, to: String) -> Res<(String, usize)> {
    let (xml, n) = {
        let c = lock(&db)?;
    licence::need(&c, "tally")?;
        auth::can(&c, "reports")?;
        let r = tally::tally_xml(&c, &from, &to)?;
        db::audit(&c, "tally_export", &format!("{from} to {to} · {} bills", r.1))?;
        r
    };
    let dir = downloads(&app)?.join("HoReCa One");
    std::fs::create_dir_all(&dir).map_err(db::e)?;
    let path = dir.join(format!("Tally sales {from} to {to}.xml"));
    std::fs::write(&path, xml).map_err(db::e)?;
    Ok((path.to_string_lossy().to_string(), n))
}

/// GST e-invoice JSON (B2B bills of a period) for the e-invoice portal's bulk upload.
#[tauri::command]
fn einvoice_export(app: tauri::AppHandle, db: State<Db>, from: String, to: String) -> Res<(String, usize, Vec<String>)> {
    let (json, n, skipped) = {
        let c = lock(&db)?;
    licence::need(&c, "tally")?;
        auth::can(&c, "reports")?;
        let r = tally::einvoice_json(&c, &from, &to)?;
        db::audit(&c, "einvoice_export", &format!("{from} to {to} · {} invoices", r.1))?;
        r
    };
    let dir = downloads(&app)?.join("HoReCa One");
    std::fs::create_dir_all(&dir).map_err(db::e)?;
    let path = dir.join(format!("e-invoice {from} to {to}.json"));
    std::fs::write(&path, json).map_err(db::e)?;
    Ok((path.to_string_lossy().to_string(), n, skipped))
}

/// Saves a file (bill PDF …) to Downloads\Setu, opens it when asked, and returns the full path.
#[tauri::command]
fn save_download(app: tauri::AppHandle, name: String, bytes: Vec<u8>, open: bool) -> Res<String> {
    let safe: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == ' ' || c == '.' { c } else { '-' }).take(90).collect();
    let dir = downloads(&app)?.join("HoReCa One");
    std::fs::create_dir_all(&dir).map_err(db::e)?;
    let path = dir.join(safe.trim());
    std::fs::write(&path, bytes).map_err(db::e)?;
    if open {
        open_file(&path);
    }
    Ok(path.to_string_lossy().to_string())
}

/// The Downloads folder; falls back to <home>\Downloads when Windows does not report one.
fn downloads(app: &tauri::AppHandle) -> Res<std::path::PathBuf> {
    app.path().download_dir().or_else(|_| app.path().home_dir().map(|h| h.join("Downloads"))).map_err(db::e)
}

fn open_file(path: &std::path::Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("cmd").args(["/C", "start", ""]).arg(path).creation_flags(0x0800_0000).spawn();
    }
    #[cfg(target_os = "linux")]
    let _ = std::process::Command::new("xdg-open").arg(path).spawn();
}

/// Financial years with bills, newest first.
#[tauri::command]
fn fy_sessions(db: State<Db>) -> Res<Vec<(String, String, String, i64, i64)>> {
    let c = lock(&db)?;
    db::fy_sessions(&c)
}


// ---------------------------------------------------------------- bill edit / cancel, permissions

#[tauri::command]
fn report_bills(db: State<Db>, q: reports::ReportQuery, key: String) -> Res<Vec<reports::BillListRow>> {
    let c = lock(&db)?;
    reports::report_bills(&c, &q, &key)
}

#[tauri::command]
fn list_kots(db: State<Db>, from: String, to: String) -> Res<Vec<(i64, String, String, String, i64, String)>> {
    let c = lock(&db)?;
    horeca::list_kots(&c, &from, &to)
}

#[tauri::command]
fn cancel_bill(db: State<Db>, no: String, reason: String) -> Res<()> {
    let mut c = lock(&db)?;
    db::cancel_bill(&mut c, &no, &reason)
}

#[tauri::command]
fn delete_bill(db: State<Db>, no: String, reason: String) -> Res<()> {
    let mut c = lock(&db)?;
    db::delete_bill(&mut c, &no, &reason)
}

#[tauri::command]
fn edit_bill(db: State<Db>, input: db::EditBill) -> Res<db::BillSummary> {
    let mut c = lock(&db)?;
    db::edit_bill(&mut c, input)
}

#[tauri::command]
fn bill_history(db: State<Db>, no: String) -> Res<Vec<(String, String, String, String, String)>> {
    let c = lock(&db)?;
    db::bill_history(&c, &no)
}

#[derive(serde::Serialize)]
struct PermInfo {
    role: String,
    perms: Vec<String>,
    all: Vec<(&'static str, &'static str)>,
    roles: Vec<(String, Vec<String>)>,
}

/// What the signed-in user may do, plus every role's list (for Settings → Users).
#[tauri::command]
fn permissions(db: State<Db>) -> Res<PermInfo> {
    let c = lock(&db)?;
    let role = auth::current_role();
    let roles = auth::ROLES.iter().map(|r| Ok((r.to_string(), auth::perms_of(&c, r)?))).collect::<Res<Vec<_>>>()?;
    Ok(PermInfo { perms: auth::perms_of(&c, &role)?, role, all: auth::PERMS.to_vec(), roles })
}

#[tauri::command]
fn set_role_perms(db: State<Db>, role: String, perms: Vec<String>) -> Res<()> {
    require_owner()?;
    let c = lock(&db)?;
    auth::set_perms(&c, &role, &perms)
}


// ---------------------------------------------------------------- plan, business type, inventory, tokens, outlets, updates

#[tauri::command]
fn licence_info(db: State<Db>) -> Res<licence::LicenceInfo> {
    let c = lock(&db)?;
    licence::info(&c)
}

#[tauri::command]
fn apply_feature_key(db: State<Db>, key: String) -> Res<licence::LicenceInfo> {
    require_owner()?;
    let mut c = lock(&db)?;
    licence::apply(&mut c, &key)
}

/// Settings → Plan & features → "Check for a new key": asks the cloud now (no 2-minute wait) and says what happened.
#[tauri::command]
fn check_plan_key(db: State<Db>) -> Res<String> {
    require_owner()?;
    let mut c = lock(&db)?;
    let cfg = cloud::config(&c);
    if !cfg.on || cfg.hotel.is_empty() || cfg.key.is_empty() {
        return Err("Cloud sync is off on this PC, so the key cannot arrive by itself. Turn on Settings → Cloud sync, or paste the key from HoReCa One support (it starts with SETU-).".into());
    }
    Ok(match relay::plan_key_now(&mut c, &cfg)? {
        relay::PlanCheck::NoKey => "No key from HoReCa One support yet for this business. Ask support to make it for this Business ID.".into(),
        relay::PlanCheck::UpToDate => "Your plan is up to date: the newest key is already on this PC.".into(),
        relay::PlanCheck::Applied => "New key applied: the features in your plan are updated.".into(),
    })
}

#[tauri::command]
fn set_edition(db: State<Db>, edition: String) -> Res<()> {
    require_owner()?;
    let mut c = lock(&db)?;
    ops::set_edition(&mut c, &edition)
}

#[tauri::command]
fn list_materials(db: State<Db>) -> Res<Vec<ops::Material>> {
    let c = lock(&db)?;
    ops::list_materials(&c)
}

#[tauri::command]
fn save_material(db: State<Db>, m: ops::Material) -> Res<ops::Material> {
    let c = lock(&db)?;
    auth::can(&c, "menu")?;
    ops::save_material(&c, m)
}

#[tauri::command]
fn delete_material(db: State<Db>, id: i64) -> Res<()> {
    let c = lock(&db)?;
    auth::can(&c, "menu")?;
    ops::delete_material(&c, id)
}

#[tauri::command]
fn adjust_stock(db: State<Db>, id: i64, qty: f64, kind: String, note: String) -> Res<()> {
    let mut c = lock(&db)?;
    auth::can(&c, "menu")?;
    ops::adjust_stock(&mut c, id, qty, &kind, &note)
}

#[tauri::command]
fn list_moves(db: State<Db>, from: String, to: String) -> Res<Vec<ops::Move>> {
    let c = lock(&db)?;
    ops::list_moves(&c, &from, &to)
}

#[tauri::command]
fn get_recipe(db: State<Db>, item_id: i64) -> Res<Vec<ops::RecipeRow>> {
    let c = lock(&db)?;
    ops::get_recipe(&c, item_id)
}

#[tauri::command]
fn recipe_items(db: State<Db>) -> Res<Vec<i64>> {
    let c = lock(&db)?;
    ops::recipe_items(&c)
}

#[tauri::command]
fn save_recipe(db: State<Db>, item_id: i64, rows: Vec<ops::RecipeRow>) -> Res<()> {
    let mut c = lock(&db)?;
    auth::can(&c, "menu")?;
    ops::save_recipe(&mut c, item_id, rows)
}

#[tauri::command]
fn list_suppliers(db: State<Db>) -> Res<Vec<ops::Supplier>> {
    let c = lock(&db)?;
    ops::list_suppliers(&c)
}

#[tauri::command]
fn save_supplier(db: State<Db>, s: ops::Supplier) -> Res<i64> {
    let c = lock(&db)?;
    auth::can(&c, "menu")?;
    ops::save_supplier(&c, s)
}

#[tauri::command]
fn pay_supplier(db: State<Db>, id: i64, amount: i64, mode: String, note: String) -> Res<()> {
    let mut c = lock(&db)?;
    ops::pay_supplier(&mut c, id, amount, &mode, &note)
}

#[tauri::command]
fn save_purchase(db: State<Db>, p: ops::PurchaseInput) -> Res<i64> {
    let mut c = lock(&db)?;
    ops::save_purchase(&mut c, p)
}

#[tauri::command]
fn list_purchases(db: State<Db>, from: String, to: String) -> Res<Vec<ops::PurchaseRow>> {
    let c = lock(&db)?;
    ops::list_purchases(&c, &from, &to)
}

#[tauri::command]
fn cancel_purchase(db: State<Db>, id: i64) -> Res<()> {
    let mut c = lock(&db)?;
    ops::cancel_purchase(&mut c, id)
}

#[tauri::command]
fn list_tokens(db: State<Db>) -> Res<Vec<ops::Token>> {
    let c = lock(&db)?;
    // asked every few seconds (KOT screen, idle screen, token TV): without tokens in the plan there are none
    if !licence::on(&c, "tokens") {
        return Ok(vec![]);
    }
    ops::list_tokens(&c)
}

#[tauri::command]
fn set_token(db: State<Db>, no: i64, status: String) -> Res<()> {
    let c = lock(&db)?;
    licence::need(&c, "tokens")?;
    ops::set_token(&c, no, &status)
}

/// Opens the token display in its own window (drag it to the TV screen and press F11).
#[tauri::command]
fn open_token_tv(app: tauri::AppHandle) -> Res<()> {
    if let Some(w) = app.get_webview_window("tokens") {
        let _ = w.set_focus();
        return Ok(());
    }
    tauri::WebviewWindowBuilder::new(&app, "tokens", tauri::WebviewUrl::App("index.html#tokens".into()))
        .title("Token display")
        .inner_size(1280.0, 720.0)
        .build()
        .map_err(db::e)?;
    Ok(())
}

#[tauri::command]
fn outlet_links(db: State<Db>) -> Res<Vec<ops::OutletLink>> {
    let c = lock(&db)?;
    ops::outlet_links(&c)
}

#[tauri::command]
fn set_outlet_links(db: State<Db>, links: Vec<ops::OutletLink>) -> Res<()> {
    require_owner()?;
    let c = lock(&db)?;
    ops::set_outlet_links(&c, &links)
}

#[tauri::command]
fn outlets(db: State<Db>, from: String, to: String) -> Res<Vec<ops::OutletSummary>> {
    let c = lock(&db)?;
    auth::can(&c, "reports")?;
    ops::outlets(&c, &from, &to)
}

#[tauri::command]
async fn check_update(app: tauri::AppHandle) -> Res<ops::UpdateInfo> {
    let v = app.package_info().version.to_string();
    tauri::async_runtime::spawn_blocking(move || ops::check_update(&v)).await.map_err(db::e)?
}

/// Downloads the new installer, starts it (it installs over this version, data stays) and closes the app.
#[tauri::command]
async fn install_update(app: tauri::AppHandle, url: String) -> Res<()> {
    require_owner()?;
    let dir = std::env::temp_dir().join("HoReCa One");
    let path = tauri::async_runtime::spawn_blocking(move || ops::download_update(&url, &dir)).await.map_err(db::e)??;
    std::process::Command::new(&path).args(["/P", "/R"]).spawn().map_err(db::e)?;
    app.exit(0);
    Ok(())
}

// ---------------------------------------------------------------- guest calls and staff attendance QR

#[tauri::command]
fn list_calls(db: State<Db>) -> Res<Vec<guestx::Call>> {
    let c = lock(&db)?;
    guestx::list_calls(&c)
}

#[tauri::command]
fn done_call(db: State<Db>, id: i64) -> Res<()> {
    let c = lock(&db)?;
    guestx::done_call(&c, id)
}

/// Link printed in each table's QR: the cloud page (works on mobile data) when ordering over the internet is on.
#[tauri::command]
fn qr_links(db: State<Db>) -> Res<std::collections::HashMap<i64, String>> {
    let c = lock(&db)?;
    licence::need(&c, "qr")?;
    let mut st = c.prepare("SELECT id, qr_token FROM hrc_tables WHERE deleted_at IS NULL").map_err(db::e)?;
    let rows: Vec<(i64, String)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map_err(db::e)?.collect::<Result<_, _>>().map_err(db::e)?;
    Ok(rows.into_iter().filter_map(|(id, t)| relay::guest_url(&c, &t).map(|u| (id, u))).collect())
}

/// Link for today's attendance QR (changes every day). Shown on the Staff page.
#[tauri::command]
fn attendance_link(db: State<Db>) -> Res<String> {
    let c = lock(&db)?;
    licence::need(&c, "staff")?;
    auth::can(&c, "staff")?;
    let ip = lan::lan_ip().ok_or("This PC is not on a Wi-Fi / LAN network")?;
    Ok(format!("http://{ip}:{}/a/{}", lan::PORT, guestx::day_code(&c, &db::today())?))
}

#[tauri::command]
fn set_att_pin(db: State<Db>, employee_id: i64, pin: String) -> Res<()> {
    let c = lock(&db)?;
    licence::need(&c, "staff")?;
    auth::can(&c, "staff")?;
    guestx::set_att_pin(&c, employee_id, &pin)
}

#[tauri::command]
fn att_punches(db: State<Db>, day: String) -> Res<Vec<guestx::PunchRow>> {
    let c = lock(&db)?;
    licence::need(&c, "staff")?;
    guestx::punches(&c, &day)
}

#[tauri::command]
fn crm_audience(db: State<Db>, kind: String) -> Res<Vec<biz::Customer>> {
    let c = lock(&db)?;
    auth::can(&c, "customers")?;
    biz::crm_audience(&c, &kind)
}

#[tauri::command]
fn send_offer(db: State<Db>, phones: Vec<String>, message: String) -> Res<usize> {
    let c = lock(&db)?;
    auth::can(&c, "customers")?;
    biz::send_offer(&c, &phones, &message)
}

// ---------------------------------------------------------------- printer health, audit log, error log

#[tauri::command]
async fn printer_health(db: State<'_, Db>) -> Res<Vec<print::PrinterHealth>> {
    // network (IP) printers chosen in Settings → Printing are checked by connecting to them
    let ips: Vec<String> = {
        let c = lock(&db)?;
        let s = db::get_settings(&c)?;
        let mut v: Vec<String> = ["print_bill_printer", "print_kot_printer"].iter().filter_map(|k| s.get(*k).cloned()).collect();
        v.extend(horeca::stations(&s).into_iter().map(|x| x.printer));
        v.retain(|p| p.to_lowercase().starts_with("ip:"));
        v.sort();
        v.dedup();
        v
    };
    Ok(tauri::async_runtime::spawn_blocking(move || {
        let mut out = print::health();
        for p in ips {
            let addr = p[3..].to_string();
            let addr = if addr.contains(':') { addr } else { format!("{addr}:9100") };
            let ok = std::net::ToSocketAddrs::to_socket_addrs(&addr).ok().and_then(|mut a| a.next()).map(|sa| std::net::TcpStream::connect_timeout(&sa, std::time::Duration::from_secs(2)).is_ok()).unwrap_or(false);
            out.insert(0, print::PrinterHealth {
                name: p.clone(),
                port: format!("Network {addr}"),
                state: if ok { "ready".into() } else { "offline".into() },
                problems: if ok { vec![] } else { vec!["Offline / not connected: check the printer is on and the cable or Wi-Fi".into()] },
                ..Default::default()
            });
        }
        out
    })
    .await
    .unwrap_or_default())
}

#[tauri::command]
fn clear_print_queue(db: State<Db>, printer: String, ids: Vec<u32>) -> Res<usize> {
    let c = lock(&db)?;
    auth::can(&c, "settings")?;
    let n = print::clear_jobs(&printer, &ids)?;
    db::audit(&c, "print_queue_cleared", &format!("{printer}: {n} jobs"))?;
    Ok(n)
}

#[tauri::command]
fn set_printing_paused(db: State<Db>, paused: bool) -> Res<()> {
    let c = lock(&db)?;
    auth::can(&c, "settings")?;
    c.execute("INSERT INTO settings(key,value) VALUES ('print_paused',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value", [if paused { "1" } else { "0" }]).map_err(db::e)?;
    db::audit(&c, if paused { "printing_stopped" } else { "printing_started" }, "")
}

#[derive(serde::Serialize)]
struct LogRow {
    id: i64,
    at: String,
    a: String,
    b: String,
    c: String,
    ok: bool,
}

#[tauri::command]
fn print_history(db: State<Db>) -> Res<Vec<LogRow>> {
    let c = lock(&db)?;
    let mut st = c.prepare("SELECT id, at, printer, kind || ' ' || ref, error, ok FROM print_log ORDER BY id DESC LIMIT 100").map_err(db::e)?;
    let rows = st.query_map([], |r| Ok(LogRow { id: r.get(0)?, at: r.get(1)?, a: r.get(2)?, b: r.get(3)?, c: r.get(4)?, ok: r.get::<_, i64>(5)? == 1 })).map_err(db::e)?.collect::<Result<_, _>>().map_err(db::e)?;
    Ok(rows)
}

/// Audit log (who did what): newest first, optional search.
#[tauri::command]
fn audit_log(db: State<Db>, from: String, to: String, search: String) -> Res<Vec<LogRow>> {
    let c = lock(&db)?;
    auth::can(&c, "reports")?;
    let like = format!("%{}%", search.trim());
    let mut st = c
        .prepare("SELECT id, at, user, action, detail, 1 FROM audit_log WHERE substr(at,1,10) BETWEEN ?1 AND ?2 AND (action LIKE ?3 OR detail LIKE ?3 OR user LIKE ?3) ORDER BY id DESC LIMIT 1000")
        .map_err(db::e)?;
    let rows = st.query_map(rusqlite::params![from, to, like], |r| Ok(LogRow { id: r.get(0)?, at: r.get(1)?, a: r.get(2)?, b: r.get(3)?, c: r.get(4)?, ok: true })).map_err(db::e)?.collect::<Result<_, _>>().map_err(db::e)?;
    Ok(rows)
}

#[tauri::command]
fn error_log(db: State<Db>) -> Res<Vec<LogRow>> {
    let c = lock(&db)?;
    let mut st = c.prepare("SELECT id, at, source, message, detail || CASE WHEN user != '' THEN ' · user: ' || user ELSE '' END, 0 FROM error_log ORDER BY id DESC LIMIT 500").map_err(db::e)?;
    let rows = st.query_map([], |r| Ok(LogRow { id: r.get(0)?, at: r.get(1)?, a: r.get(2)?, b: r.get(3)?, c: r.get(4)?, ok: false })).map_err(db::e)?.collect::<Result<_, _>>().map_err(db::e)?;
    Ok(rows)
}

/// The screen reports a failure (a command that failed, a crash) for the Error log.
#[tauri::command]
fn log_error(db: State<Db>, source: String, message: String, detail: String) -> Res<()> {
    let c = lock(&db)?;
    db::log_error(&c, &source, &message, &detail);
    Ok(())
}

#[tauri::command]
fn clear_error_log(db: State<Db>) -> Res<()> {
    let c = lock(&db)?;
    require_owner()?;
    c.execute("DELETE FROM error_log", []).map_err(db::e)?;
    Ok(())
}

/// Opens a helpdesk link in the PC's browser / dialer (only WhatsApp chat and phone links).
#[tauri::command]
fn open_link(url: String) -> Res<()> {
    let ok = (url.starts_with("https://wa.me/") || url.starts_with("tel:+91")) && url.len() < 600 && !url.contains(['"', '\n', '\r', '&', '|', '^', '<', '>'].as_ref());
    if !ok {
        return Err("This link cannot be opened".into());
    }
    open_file(std::path::Path::new(&url));
    Ok(())
}

// ---------------------------------------------------------------- remote support

/// "Allow remote support": a 6-digit code for HoReCa One support, valid 30 minutes (owner or manager).
#[tauri::command]
async fn support_start(db: State<'_, Db>) -> Res<String> {
    let c = lock(&db)?;
    auth::can(&c, "settings")?;
    support::start(&c)
}

#[tauri::command]
fn support_stop(db: State<Db>) -> Res<()> {
    support::stop(&*lock(&db)?)
}

#[tauri::command]
fn support_state(db: State<Db>) -> Res<support::State> {
    Ok(support::state(&*lock(&db)?))
}

/// Full-screen help: opens RustDesk when it is installed (the shop then reads its ID and one-time password to
/// support); otherwise its official download page.
#[tauri::command]
fn remote_help() -> Res<String> {
    // Built in: RustDesk (unmodified, AGPL-3.0) ships with the installer as remote-help.exe next to HoReCa One.
    // It runs only while the shop has it open (no service, no unattended access); the shop reads out its ID and password.
    let name = if cfg!(windows) { "remote-help.exe" } else { "remote-help" };
    if let Some(p) = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join(name))).filter(|p| p.exists()) {
        std::process::Command::new(p).spawn().map_err(db::e)?;
        return Ok("opened".into());
    }
    let paths = [r"C:\Program Files\RustDesk\rustdesk.exe", r"C:\Program Files (x86)\RustDesk\rustdesk.exe"];
    if let Some(p) = paths.iter().find(|p| std::path::Path::new(p).exists()) {
        std::process::Command::new(p).spawn().map_err(db::e)?;
        return Ok("opened".into());
    }
    open_file(std::path::Path::new("https://rustdesk.com/download"));
    Ok("download".into())
}

/// Installs a new version from an installer file the owner picked (pen drive, WhatsApp download…).
#[tauri::command]
fn install_update_file(app: tauri::AppHandle, path: String) -> Res<()> {
    require_owner()?;
    let p = std::path::PathBuf::from(&path);
    let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    if !name.ends_with(".exe") || !(name.contains("horeca") || name.contains("setup")) {
        return Err("Choose the HoReCa One setup file (HoReCa-One-Setup-x.y.z.exe)".into());
    }
    let size = std::fs::metadata(&p).map_err(|_| "File not found".to_string())?.len();
    if size < 1_000_000 {
        return Err("This file is too small to be the HoReCa One setup".into());
    }
    std::process::Command::new(&p).args(["/P", "/R"]).spawn().map_err(db::e)?;
    app.exit(0);
    Ok(())
}

// ---------------------------------------------------------------- business documents

#[derive(serde::Serialize)]
struct DocInfo {
    id: i64,
    name: String,
    file: String,
    size: i64,
    user: String,
    created_at: String,
}

#[tauri::command]
fn list_documents(db: State<Db>) -> Res<Vec<DocInfo>> {
    let c = lock(&db)?;
    let mut st = c.prepare("SELECT id, name, file, size, user, created_at FROM documents ORDER BY id DESC").map_err(db::e)?;
    let rows = st
        .query_map([], |r| Ok(DocInfo { id: r.get(0)?, name: r.get(1)?, file: r.get(2)?, size: r.get(3)?, user: r.get(4)?, created_at: r.get(5)? }))
        .map_err(db::e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db::e)?;
    Ok(rows)
}

/// Copies a picked file (licence, certificate, agreement) into the database. Up to 5 MB.
#[tauri::command]
fn add_document(db: State<Db>, path: String, name: String) -> Res<()> {
    let c = lock(&db)?;
    auth::can(&c, "settings")?;
    let p = std::path::PathBuf::from(&path);
    let file: String = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let ext = file.rsplit('.').next().unwrap_or("").to_lowercase();
    if !["pdf", "jpg", "jpeg", "png", "webp", "doc", "docx", "xls", "xlsx", "txt"].contains(&ext.as_str()) {
        return Err("Choose a PDF, photo, Word or Excel file".into());
    }
    let data = std::fs::read(&p).map_err(|_| "Could not read this file".to_string())?;
    if data.len() > 5 * 1024 * 1024 {
        return Err("The file is larger than 5 MB. Scan at a lower size and try again.".into());
    }
    let label: String = if name.trim().is_empty() { file.clone() } else { name.trim().chars().take(80).collect() };
    c.execute(
        "INSERT INTO documents(name, file, size, data, user, created_at) VALUES (?1,?2,?3,?4,?5,?6)",
        rusqlite::params![label, file, data.len() as i64, data, db::current_user(), db::now_iso()],
    )
    .map_err(db::e)?;
    db::audit(&c, "document_added", &label)?;
    Ok(())
}

/// Opens a stored document with the PC's own viewer.
#[tauri::command]
fn open_document(db: State<Db>, id: i64) -> Res<()> {
    let c = lock(&db)?;
    let (file, data): (String, Vec<u8>) = c.query_row("SELECT file, data FROM documents WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).map_err(|_| "Document not found".to_string())?;
    let safe: String = file.chars().map(|ch| if ch.is_ascii_alphanumeric() || ch == '.' || ch == '-' || ch == '_' { ch } else { '-' }).collect();
    let dir = std::env::temp_dir().join("HoReCa One").join("documents");
    std::fs::create_dir_all(&dir).map_err(db::e)?;
    let path = dir.join(format!("{id}-{safe}"));
    std::fs::write(&path, data).map_err(db::e)?;
    open_file(&path);
    Ok(())
}

#[tauri::command]
fn remove_document(db: State<Db>, id: i64) -> Res<()> {
    let c = lock(&db)?;
    require_owner()?;
    let name: String = c.query_row("SELECT name FROM documents WHERE id=?1", [id], |r| r.get(0)).map_err(|_| "Document not found".to_string())?;
    c.execute("DELETE FROM documents WHERE id=?1", [id]).map_err(db::e)?;
    db::audit(&c, "document_removed", &name)?;
    Ok(())
}

// ---------------------------------------------------------------- cloud sync

#[tauri::command]
fn cloud_status(db: State<Db>) -> Res<cloud::Status> {
    let c = lock(&db)?;
    cloud::status(&c)
}

/// Connect with Hotel ID + owner cloud password. Allowed for the owner, or during first setup (no users yet).
#[tauri::command]
async fn cloud_link(db: State<'_, Db>, dir: State<'_, AppDir>, url: String, hotel: String, password: String, new_password: Option<String>) -> Res<cloud::LinkInfo> {
    {
        let c = lock(&db)?;
        let users: i64 = c.query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0)).map_err(db::e)?;
        if users > 0 {
            require_owner()?;
        }
    }
    let path = dir.0.join("setu.db");
    tauri::async_runtime::spawn_blocking(move || cloud::link(&db::open(&path)?, &url, &hotel, &password, new_password.as_deref().unwrap_or(""))).await.map_err(db::e)?
}

#[tauri::command]
fn cloud_save(db: State<Db>, url: String, hotel: String, key: String, on: bool, every: i64) -> Res<()> {
    require_owner()?;
    let c = lock(&db)?;
    cloud::save_config(&c, &url, &hotel, &key, on, every)
}

/// Network work runs on its own connection, so billing never waits for the internet.
#[tauri::command]
async fn cloud_test(dir: State<'_, AppDir>) -> Res<String> {
    let path = dir.0.join("setu.db");
    tauri::async_runtime::spawn_blocking(move || cloud::test(&db::open(&path)?)).await.map_err(db::e)?
}

#[tauri::command]
async fn cloud_sync_now(dir: State<'_, AppDir>) -> Res<usize> {
    let path = dir.0.join("setu.db");
    tauri::async_runtime::spawn_blocking(move || {
        let c = db::open(&path)?;
        let mut total = 0;
        for _ in 0..10 {
            let n = cloud::push(&c)?;
            total += n;
            if n < 200 {
                break;
            }
        }
        Ok(total)
    })
    .await
    .map_err(db::e)?
}

// ---------------------------------------------------------------- WhatsApp

#[tauri::command]
fn wa_status(wa: State<Wa>) -> wa::WaStatus {
    wa.0.status()
}

#[tauri::command]
fn wa_start(db: State<Db>, wa: State<Wa>) -> Res<wa::WaStatus> {
    let mut c = lock(&db)?;
    licence::need(&c, "whatsapp")?;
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
    db::wa_queue(&c, &horeca::clean_phone(&to), &format!("Test message from {shop} (HoReCa One). WhatsApp is connected."), "test")
}

// ---------------------------------------------------------------- printing

#[tauri::command]
async fn list_printers() -> Vec<print::PrinterInfo> {
    print::list_printers()
}

/// Sends a print job unless printing is stopped (Printer health), and keeps the result in the print log.
fn printed(db: &State<'_, Db>, kind: &str, reference: &str, job: (String, Vec<u8>, usize)) -> Res<()> {
    printed_on(&db.0, kind, reference, job)
}

/// Prints one job unless printing is stopped, and keeps the result in the print log (errors also in the error log).
/// The database is not held while the printer is contacted.
pub fn printed_on(db: &Mutex<Connection>, kind: &str, reference: &str, job: (String, Vec<u8>, usize)) -> Res<()> {
    let printer = job.0.clone();
    {
        let c = db.lock().map_err(|_| "Database is busy, please try again".to_string())?;
        if c.query_row("SELECT value FROM settings WHERE key='print_paused'", [], |r| r.get::<_, String>(0)).ok().as_deref() == Some("1") {
            let msg = "Printing is stopped. Start it again in Settings → Printer health.".to_string();
            let _ = c.execute("INSERT INTO print_log(at, printer, kind, ref, ok, error) VALUES (?1,?2,?3,?4,0,?5)", rusqlite::params![db::now_iso(), printer, kind, reference, msg]);
            return Err(msg);
        }
    }
    let res = print::run_job(job);
    if let Ok(c) = db.lock() {
        let err = res.as_ref().err().cloned().unwrap_or_default();
        let _ = c.execute("INSERT INTO print_log(at, printer, kind, ref, ok, error) VALUES (?1,?2,?3,?4,?5,?6)", rusqlite::params![db::now_iso(), printer, kind, reference, res.is_ok() as i64, err]);
        let _ = c.execute("DELETE FROM print_log WHERE id <= (SELECT MAX(id) - 500 FROM print_log)", []);
        if let Err(m) = &res {
            db::log_error(&c, "printer", m, &format!("{kind} {reference} on {printer}"));
        }
    }
    res
}

/// Prints a bill on the bill printer. The database is unlocked before the printer is contacted.
#[tauri::command]
async fn print_bill(db: State<'_, Db>, no: String) -> Res<()> {
    let job = { let c = lock(&db)?; print::bill_job(&c, &no)? };
    printed(&db, "bill", &no, job)
}

#[tauri::command]
async fn print_kot(db: State<'_, Db>, kot_no: i64) -> Res<()> {
    let jobs = { let c = lock(&db)?; print::kot_jobs(&c, kot_no)? };
    print_all(&db, &format!("KOT #{kot_no}"), jobs)
}

/// Prints every station slip of a KOT; reports the first failure after trying them all.
fn print_all(db: &State<'_, Db>, reference: &str, jobs: Vec<(String, Vec<u8>, usize)>) -> Res<()> {
    let mut first_err = None;
    for job in jobs {
        if let Err(err) = printed(db, "kot", reference, job) {
            first_err.get_or_insert(err);
        }
    }
    first_err.map_or(Ok(()), Err)
}

#[tauri::command]
fn kitchen_display(db: State<Db>, from: String, to: String) -> Res<Vec<horeca::KdsKot>> {
    let c = lock(&db)?;
    horeca::kds(&c, &from, &to)
}

#[tauri::command]
fn set_kot_status(db: State<Db>, no: i64, station: String, status: String) -> Res<()> {
    let c = lock(&db)?;
    licence::need(&c, "kitchen")?;
    horeca::set_kot_status(&c, no, &station, &status)
}

/// KOT for the counter / takeaway bill: kitchen WhatsApp, then the KOT printer.
#[tauri::command]
async fn counter_kot(db: State<'_, Db>, lines: Vec<db::NewLine>, customer: String, print: bool) -> Res<i64> {
    let (k, jobs) = {
        let mut c = lock(&db)?;
        horeca::counter_kot(&mut c, &lines, &customer)?
    };
    let jobs: Vec<_> = jobs.into_iter().filter(|j| !j.0.is_empty()).collect();
    if print && !jobs.is_empty() {
        print_all(&db, &format!("KOT #{}", k.no), jobs).map_err(|err| format!("KOT #{} sent, but printing failed: {err}", k.no))?;
    }
    Ok(k.no)
}

#[tauri::command]
fn latest_kot_no(db: State<Db>) -> Res<Option<i64>> {
    let c = lock(&db)?;
    c.query_row("SELECT MAX(no) FROM hrc_kots", [], |r| r.get(0)).map_err(db::e)
}

#[tauri::command]
async fn print_order(db: State<'_, Db>, order_id: i64, discount: i64) -> Res<()> {
    let job = { let c = lock(&db)?; print::order_job(&c, order_id, discount)? };
    printed(&db, "pre-bill", &format!("order {order_id}"), job)
}

#[tauri::command]
async fn print_test(db: State<'_, Db>, printer: String, width: u32) -> Res<()> {
    let bytes = { let c = lock(&db)?; print::test_doc(&c, width)?.escpos() };
    print::send(&printer, &bytes)
}

/// Paper preview for Settings → Printing: the latest bill (or a test page) and the latest KOT.
#[tauri::command]
fn print_preview(db: State<Db>, kind: String) -> Res<String> {
    let c = lock(&db)?;
    let s = db::get_settings(&c)?;
    match kind.as_str() {
        "kot" => {
            let last: Option<i64> = c.query_row("SELECT MAX(no) FROM hrc_kots", [], |r| r.get(0)).map_err(db::e)?;
            match last {
                Some(n) => Ok(print::kot_doc(&c, n)?.preview()),
                None => Ok("No KOT yet. Send a KOT from Tables to see it here.".into()),
            }
        }
        _ => {
            let last: Option<String> = c.query_row("SELECT no FROM bills WHERE deleted_at IS NULL ORDER BY id DESC LIMIT 1", [], |r| r.get(0)).optional().map_err(db::e)?;
            match last {
                Some(no) => Ok(print::bill_doc(&print::bill_detail(&c, &no)?).preview()),
                None => Ok(print::test_doc(&c, if s.get("print_bill_width").map(String::as_str) == Some("58") { 58 } else { 80 })?.preview()),
            }
        }
    }
}

#[tauri::command]
fn bill_detail(db: State<Db>, no: String) -> Res<print::BillDetail> {
    let c = lock(&db)?;
    print::bill_detail(&c, &no)
}

// ---------------------------------------------------------------- customers

#[tauri::command]
fn global_search(db: State<Db>, q: String) -> Res<Vec<search::Hit>> {
    let c = lock(&db)?;
    search::search(&c, &q, 6)
}

#[tauri::command]
fn list_customers(db: State<Db>, search: String, limit: i64, offset: i64) -> Res<Vec<biz::Customer>> {
    let c = lock(&db)?;
    biz::list_customers(&c, &search, limit, offset)
}

#[tauri::command]
fn find_customer(db: State<Db>, phone: String) -> Res<Option<biz::Customer>> {
    let c = lock(&db)?;
    biz::find_customer(&c, &phone)
}

#[tauri::command]
fn save_customer(db: State<Db>, input: biz::CustomerInput) -> Res<()> {
    let c = lock(&db)?;
    biz::save_customer(&c, input)
}

#[tauri::command]
fn customer_bills(db: State<Db>, phone: String, name: String) -> Res<Vec<biz::CustomerBill>> {
    let c = lock(&db)?;
    biz::customer_bills(&c, &phone, &name)
}

#[tauri::command]
fn list_dues(db: State<Db>) -> Res<Vec<(String, i64)>> {
    let c = lock(&db)?;
    biz::list_dues(&c)
}

#[tauri::command]
fn receive_due(db: State<Db>, customer: String, amount: i64, mode: String) -> Res<i64> {
    let mut c = lock(&db)?;
    biz::receive_due(&mut c, &customer, amount, &mode)
}

// ---------------------------------------------------------------- reservations

#[tauri::command]
fn save_reservation(db: State<Db>, input: biz::ResvInput) -> Res<i64> {
    let c = lock(&db)?;
    licence::need(&c, "bookings")?;
    biz::save_reservation(&c, input)
}

#[tauri::command]
fn list_reservations(db: State<Db>, from: String, to: String) -> Res<Vec<biz::Reservation>> {
    let c = lock(&db)?;
    licence::need(&c, "bookings")?;
    biz::list_reservations(&c, &from, &to)
}

#[tauri::command]
fn set_reservation_status(db: State<Db>, id: i64, status: String) -> Res<()> {
    let c = lock(&db)?;
    licence::need(&c, "bookings")?;
    biz::set_reservation_status(&c, id, &status)
}

// ---------------------------------------------------------------- cash book

#[tauri::command]
fn add_cash(db: State<Db>, input: biz::CashInput) -> Res<i64> {
    let c = lock(&db)?;
    licence::need(&c, "accounts")?;
    biz::add_cash(&c, input)
}

#[tauri::command]
fn list_cash(db: State<Db>, from: String, to: String) -> Res<Vec<biz::CashEntry>> {
    let c = lock(&db)?;
    licence::need(&c, "accounts")?;
    biz::list_cash(&c, &from, &to)
}

#[tauri::command]
fn delete_cash(db: State<Db>, id: i64) -> Res<()> {
    auth::can(&*lock(&db)?, "accounts")?;
    let c = lock(&db)?;
    licence::need(&c, "accounts")?;
    biz::delete_cash(&c, id)
}

// ---------------------------------------------------------------- staff and salary (owner / manager)

#[tauri::command]
fn list_employees(db: State<Db>) -> Res<Vec<biz::Employee>> {
    auth::can(&*lock(&db)?, "staff")?;
    let c = lock(&db)?;
    licence::need(&c, "staff")?;
    biz::list_employees(&c)
}

#[tauri::command]
fn save_employee(db: State<Db>, input: biz::Employee) -> Res<i64> {
    auth::can(&*lock(&db)?, "staff")?;
    let c = lock(&db)?;
    licence::need(&c, "staff")?;
    biz::save_employee(&c, input)
}

#[tauri::command]
fn get_attendance(db: State<Db>, day: String) -> Res<Vec<(i64, String)>> {
    auth::can(&*lock(&db)?, "staff")?;
    let c = lock(&db)?;
    licence::need(&c, "staff")?;
    biz::get_attendance(&c, &day)
}

#[tauri::command]
fn mark_attendance(db: State<Db>, day: String, marks: Vec<(i64, String)>) -> Res<()> {
    auth::can(&*lock(&db)?, "staff")?;
    let mut c = lock(&db)?;
    licence::need(&c, "staff")?;
    biz::mark_attendance(&mut c, &day, marks)
}

#[tauri::command]
fn add_advance(db: State<Db>, employee_id: i64, amount: i64, mode: String, note: String) -> Res<()> {
    auth::can(&*lock(&db)?, "staff")?;
    let mut c = lock(&db)?;
    licence::need(&c, "staff")?;
    biz::add_advance(&mut c, employee_id, amount, &mode, &note)
}

#[tauri::command]
fn salary_sheet(db: State<Db>, month: String) -> Res<Vec<biz::SalaryRow>> {
    auth::can(&*lock(&db)?, "staff")?;
    let c = lock(&db)?;
    licence::need(&c, "staff")?;
    biz::salary_sheet(&c, &month)
}

#[tauri::command]
fn pay_salary(db: State<Db>, employee_id: i64, month: String, bonus: i64, deduction: i64, mode: String, days: Option<f64>) -> Res<i64> {
    auth::can(&*lock(&db)?, "staff")?;
    let mut c = lock(&db)?;
    licence::need(&c, "staff")?;
    biz::pay_salary(&mut c, employee_id, &month, bonus, deduction, &mode, days)
}

// ---------------------------------------------------------------- bulk upload

/// Reads an Excel/CSV file chosen in the file picker and adds or updates items.
#[tauri::command]
async fn import_items(db: State<'_, Db>, path: String, kind: String, price_incl_gst: bool) -> Res<importer::ImportResult> {
    auth::can(&*lock(&db)?, "menu")?;
    let bytes = std::fs::read(&path).map_err(|err| format!("Cannot read the file: {err}"))?;
    let rows = importer::read_table(&bytes, &path)?;
    let mut c = lock(&db)?;
    importer::import_items(&mut c, rows, &kind, price_incl_gst)
}

#[tauri::command]
async fn import_bills(db: State<'_, Db>, path: String, rates_incl_gst: bool) -> Res<importer::ImportResult> {
    require_owner()?;
    let bytes = std::fs::read(&path).map_err(|err| format!("Cannot read the file: {err}"))?;
    let rows = importer::read_table(&bytes, &path)?;
    let mut c = lock(&db)?;
    importer::import_bills(&mut c, rows, rates_incl_gst)
}

/// Customers with mobile, address, GSTIN, birthday and their due today (udhaar) from another software.
#[tauri::command]
async fn import_customers(db: State<'_, Db>, path: String) -> Res<importer::ImportResult> {
    require_owner()?;
    let bytes = std::fs::read(&path).map_err(|err| format!("Cannot read the file: {err}"))?;
    let rows = importer::read_table(&bytes, &path)?;
    let mut c = lock(&db)?;
    importer::import_customers(&mut c, rows)
}

/// Opening stock of items and raw materials.
#[tauri::command]
async fn import_stock(db: State<'_, Db>, path: String) -> Res<importer::ImportResult> {
    auth::can(&*lock(&db)?, "menu")?;
    let bytes = std::fs::read(&path).map_err(|err| format!("Cannot read the file: {err}"))?;
    let rows = importer::read_table(&bytes, &path)?;
    let mut c = lock(&db)?;
    importer::import_stock(&mut c, rows)
}

// ---------------------------------------------------------------- backup and restore

#[derive(Serialize)]
struct BackupInfo {
    default_dir: String,
    extra_dir: String,
    drives: Vec<String>,
    backups: Vec<db::BackupFile>,
    db_size: u64,
}

fn drives() -> Vec<String> {
    if cfg!(windows) {
        ('C'..='Z').map(|l| format!("{l}:\\")).filter(|d| std::path::Path::new(d).exists()).collect()
    } else {
        let mut v = vec![];
        for base in ["/media", "/mnt", "/run/media"] {
            if let Ok(rd) = std::fs::read_dir(base) {
                v.extend(rd.filter_map(|d| d.ok()).map(|d| d.path().to_string_lossy().to_string()));
            }
        }
        v
    }
}

#[tauri::command]
fn backup_info(db: State<Db>, dir: State<AppDir>) -> Res<BackupInfo> {
    let c = lock(&db)?;
    let extra = db::get_settings(&c)?.get("backup_dir").cloned().unwrap_or_default();
    let default_dir = dir.0.join("backups");
    let mut backups = db::list_backups(&default_dir);
    if !extra.is_empty() {
        backups.extend(db::list_backups(std::path::Path::new(&extra)));
        backups.sort_by(|a, b| b.modified.cmp(&a.modified));
    }
    let len = |n: &str| std::fs::metadata(dir.0.join(n)).map(|m| m.len()).unwrap_or(0);
    let db_size = len("setu.db") + len("setu.db-wal");
    Ok(BackupInfo { default_dir: default_dir.to_string_lossy().to_string(), extra_dir: extra, drives: drives(), backups, db_size })
}

/// Saves a backup now — to the app folder and to the chosen backup folder (another drive, pen drive).
#[tauri::command]
async fn backup_now(db: State<'_, Db>, dir: State<'_, AppDir>) -> Res<Vec<String>> {
    let c = lock(&db)?;
    let name = format!("setu-{}.db", chrono::Local::now().format("%Y-%m-%d-%H%M"));
    let mut targets = vec![dir.0.join("backups")];
    if let Some(x) = db::get_settings(&c)?.get("backup_dir").filter(|x| !x.is_empty()) {
        targets.push(std::path::PathBuf::from(x));
    }
    let mut saved = vec![];
    for t in targets {
        let path = t.join(&name);
        db::backup_to(&c, &path)?;
        saved.push(path.to_string_lossy().to_string());
    }
    db::audit(&c, "backup", &saved.join(", "))?;
    Ok(saved)
}

/// Chooses the extra backup folder. A small test file checks that Setu can write there.
#[tauri::command]
fn set_backup_dir(db: State<Db>, path: String) -> Res<String> {
    require_manager()?;
    let mut c = lock(&db)?;
    let p = path.trim();
    if !p.is_empty() {
        let dir = std::path::Path::new(p);
        let dir = if dir.file_name().map(|n| n == "Setu Backup").unwrap_or(false) { dir.to_path_buf() } else { dir.join("Setu Backup") };
        std::fs::create_dir_all(&dir).map_err(|err| format!("Cannot use this folder: {err}"))?;
        let test = dir.join(".setu-write-test");
        std::fs::write(&test, b"ok").map_err(|err| format!("Cannot write to this folder: {err}"))?;
        let _ = std::fs::remove_file(test);
        let s = dir.to_string_lossy().to_string();
        db::save_settings(&mut c, HashMap::from([("backup_dir".to_string(), s.clone())]))?;
        return Ok(s);
    }
    db::save_settings(&mut c, HashMap::from([("backup_dir".to_string(), String::new())]))?;
    Ok(String::new())
}

#[tauri::command]
async fn restore_backup(db: State<'_, Db>, dir: State<'_, AppDir>, path: String) -> Res<String> {
    require_owner()?;
    let mut c = lock(&db)?;
    db::restore_from(&mut c, std::path::Path::new(&path), &dir.0.join("backups"))
}

/// Sends a full backup of the whole database to the cloud now (the scheduler also does it once a day).
#[tauri::command]
async fn cloud_full_backup(db: State<'_, Db>, dir: State<'_, AppDir>) -> Res<String> {
    require_manager()?;
    let tmp = {
        let c = lock(&db)?;
        fullbackup::copy_db(&c, &dir.0)?
    };
    let d = db.0.clone();
    let path = dir.0.join("setu.db");
    tauri::async_runtime::spawn_blocking(move || {
        let c = db::open(&path)?;
        let note = fullbackup::send_copy(&c, &tmp);
        if let Ok(main) = d.lock() {
            let _ = db::audit(&main, "cloud_full_backup", note.as_deref().unwrap_or("failed"));
        }
        note
    })
    .await
    .map_err(db::e)?
}

/// The newest full backup the cloud has for this hotel (for Settings → Cloud sync and the new-PC restore).
#[tauri::command]
async fn cloud_full_info(dir: State<'_, AppDir>) -> Res<fullbackup::CloudCopy> {
    let path = dir.0.join("setu.db");
    // its own connection, so the cloud's answer never holds up billing
    tauri::async_runtime::spawn_blocking(move || fullbackup::latest(&db::open(&path)?)).await.map_err(db::e)?
}

/// Restores the newest full backup from the cloud over this PC's data (owner; or a new PC with no users yet).
#[tauri::command]
async fn cloud_full_restore(db: State<'_, Db>, dir: State<'_, AppDir>) -> Res<String> {
    let cfg = {
        let c = lock(&db)?;
        if auth::has_users(&c)? {
            require_owner()?;
        }
        cloud::config(&c)
    };
    if cfg.hotel.is_empty() || cfg.key.is_empty() {
        return Err("Connect Cloud sync first".into());
    }
    let d = dir.0.clone();
    let file = tauri::async_runtime::spawn_blocking(move || fullbackup::download(&cfg, &d)).await.map_err(db::e)??;
    let mut c = lock(&db)?;
    fullbackup::restore(&mut c, &file, &dir.0.join("backups"))
}

// ---------------------------------------------------------------- file and folder picker

#[derive(Deserialize)]
struct PickFilter {
    name: String,
    extensions: Vec<String>,
}

/// Native Windows file / folder dialog. Runs off the main thread so the window keeps painting.
#[tauri::command]
async fn pick_path(window: tauri::WebviewWindow, directory: bool, title: String, filters: Vec<PickFilter>) -> Option<String> {
    let mut d = rfd::FileDialog::new().set_title(&title).set_parent(&window);
    for f in &filters {
        d = d.add_filter(&f.name, &f.extensions);
    }
    let picked = if directory { d.pick_folder() } else { d.pick_file() };
    picked.map(|p| p.to_string_lossy().to_string())
}

// ---------------------------------------------------------------- WhatsApp reports

/// Sends any text (a report) on WhatsApp. Empty number = owner's login mobile.
#[tauri::command]
fn wa_send_text(db: State<Db>, to: String, text: String) -> Res<String> {
    let c = lock(&db)?;
    let to = if auth::normalize_phone(&to).is_ok() {
        to
    } else {
        c.query_row("SELECT phone FROM users WHERE role='owner' AND active=1 ORDER BY id LIMIT 1", [], |r| r.get::<_, String>(0)).map_err(|_| "No owner mobile number found".to_string())?
    };
    if text.trim().is_empty() || text.len() > 60_000 {
        return Err("Nothing to send".into());
    }
    db::wa_queue(&c, &horeca::clean_phone(&to), &text, "report")?;
    Ok(to)
}

/// Background jobs, once a minute: daily backups (app folder + chosen folder) and the automatic Day Book on WhatsApp.
fn start_scheduler(db_path: std::path::PathBuf, backup_dir: std::path::PathBuf) {
    std::thread::spawn(move || {
        let conn = match db::open(&db_path) {
            Ok(c) => c,
            Err(err) => return eprintln!("scheduler: {err}"),
        };
        let mut backed_up_on = String::new();
        let (mut cloud_last, mut cloud_first) = (std::time::Instant::now(), true);
        let mut full_try = std::time::Instant::now() - std::time::Duration::from_secs(7200);
        loop {
            cloud::tick(&conn, &mut cloud_last, &mut cloud_first);
            let today = db::today();
            let s = db::get_settings(&conn).unwrap_or_default();
            // full backup of the whole database to the cloud, once a day (retry hourly after a failure)
            let cfg = cloud::config(&conn);
            let sent_today = s.get("full_bk_at").map(|x| x.starts_with(&today)).unwrap_or(false);
            // a very big database goes once a week (bills keep syncing all day); a small one every day
            let big = s.get("full_bk_size").and_then(|x| x.parse::<u64>().ok()).unwrap_or(0) > fullbackup::WEEKLY_ABOVE;
            let days_since = s
                .get("full_bk_at")
                .and_then(|x| chrono::NaiveDate::parse_from_str(x.get(..10).unwrap_or(""), "%Y-%m-%d").ok())
                .zip(chrono::NaiveDate::parse_from_str(&today, "%Y-%m-%d").ok())
                .map(|(a, b)| (b - a).num_days())
                .unwrap_or(999);
            let due = !sent_today && (!big || days_since >= 7);
            if cfg.on && !cfg.hotel.is_empty() && !cfg.key.is_empty() && due && full_try.elapsed().as_secs() >= 3600 {
                full_try = std::time::Instant::now();
                let res = fullbackup::copy_db(&conn, &backup_dir).and_then(|tmp| fullbackup::send_copy(&conn, &tmp));
                if let Err(m) = res {
                    if m != "No internet or the cloud cannot be reached" {
                        db::log_error(&conn, "cloud full backup", &m, "");
                    }
                }
            }
            if backed_up_on != today {
                if let Err(err) = db::housekeeping(&conn) {
                    eprintln!("housekeeping failed: {err}");
                }
                if let Err(err) = db::daily_backup(&conn, &backup_dir) {
                    eprintln!("backup failed: {err}");
                }
                if let Some(x) = s.get("backup_dir").filter(|x| !x.is_empty()) {
                    // a pen drive may be unplugged: try again later
                    if db::daily_backup(&conn, std::path::Path::new(x)).is_err() {
                        std::thread::sleep(std::time::Duration::from_secs(60));
                        continue;
                    }
                }
                backed_up_on = today.clone();
            }
            if s.get("wa_daybook_auto").map(String::as_str) == Some("1") {
                let at = s.get("wa_daybook_time").cloned().unwrap_or_else(|| "22:00".into());
                let now = chrono::Local::now().format("%H:%M").to_string();
                if now >= at && s.get("wa_daybook_last") != Some(&today) {
                    match reports::send_day_book(&conn, &today, &today) {
                        Ok(_) => {
                            let _ = conn.execute(
                                "INSERT INTO settings(key,value) VALUES ('wa_daybook_last',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
                                [&today],
                            );
                        }
                        Err(err) => eprintln!("auto day book: {err}"),
                    }
                }
            }
            std::thread::sleep(std::time::Duration::from_secs(60));
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // One copy of Setu at a time: a second copy would fight over the WhatsApp login and the QR-order port.
    // The lock is a local port held for the life of the process.
    static INSTANCE_LOCK: std::sync::OnceLock<std::net::TcpListener> = std::sync::OnceLock::new();
    match std::net::TcpListener::bind(("127.0.0.1", 47391)) {
        Ok(l) => {
            let _ = INSTANCE_LOCK.set(l);
        }
        Err(_) => {
            // already running: wake the open window and quit
            let _ = std::net::TcpStream::connect(("127.0.0.1", 47391));
            return;
        }
    }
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

            // Backups and the automatic Day Book run on their own thread and connection, so billing never waits
            relay::start(db_path.clone());
            relay::start_phone(db_path.clone());
            support::start_thread(db_path.clone(), dir.join("backups"));
            start_scheduler(db_path, dir.join("backups"));
            // a second copy was started: bring this window to the front
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                if let Some(l) = INSTANCE_LOCK.get() {
                    for _ in l.incoming().flatten() {
                        if let Some(w) = handle.get_webview_window("main") {
                            let _ = w.unminimize();
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }
                }
            });
            app.manage(AppDir(dir));
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Destroyed = event {
                if let Some(wa) = window.app_handle().try_state::<Wa>() {
                    wa.0.stop();
                }
            }
        })
        .invoke_handler({
            let handler: Box<dyn Fn(tauri::ipc::Invoke) -> bool + Send + Sync> = Box::new(tauri::generate_handler![
            get_settings, save_settings, setup_business, has_users, login, logout, list_users, add_user, remove_user,
            list_items, save_item, delete_item, list_bills, next_bill_no, save_bill, stats, mark_all_synced,
            list_tables, add_table, open_table, get_order, add_order_item, set_line_qty, set_order_customer, send_kot,
            bill_order, cancel_order, list_qr_requests, accept_qr_request, reject_qr_request, lan_info,
            list_rooms, check_in, auto_settings, save_auto_settings, feedback_list, owner_report, table_booking_info, save_table_booking, guest_register, edit_guest, send_checkin_link, online_checkin, room_service_order, check_out, set_room_status, save_room, delete_room, room_calendar, move_booking, save_group_booking, extend_stay, transfer_room, get_folio, post_charge, void_charge, folio_payment, set_folio_company, post_to_room, check_out_folio, housekeeping, hk_assign, hk_clean, maint_tickets, add_maint_ticket, close_maint_ticket, lost_found, add_lost_found, close_lost_found, night_audit, night_audits, hotel_report, rate_rules, save_rate_rules, suggest_rate, web_booking_info, save_web_booking, list_halls, save_hall, delete_hall, list_events, save_event, set_event_status, event_payment, bill_event, list_agents, save_agent, delete_agent, set_agent, agent_commissions, pay_agent, save_id_photo, open_id_photo,
            run_report, day_book, send_day_book, bill_register, register_summary, set_item_off, list_item_extras, save_item_extras, tally_export, einvoice_export, kitchen_display, set_kot_status, mobile_info, mobile_sign_out, send_report_whatsapp, export_csv, save_download, fy_sessions, licence_info, apply_feature_key, check_plan_key, set_edition, list_materials, save_material, delete_material, adjust_stock, list_moves, get_recipe, recipe_items, save_recipe, list_suppliers, save_supplier, pay_supplier, save_purchase, list_purchases, cancel_purchase, list_tokens, set_token, open_token_tv, outlet_links, set_outlet_links, outlets, check_update, install_update, install_update_file, open_link, list_calls, done_call, attendance_link, set_att_pin, att_punches, crm_audience, send_offer, qr_links, printer_health, clear_print_queue, set_printing_paused, print_history, audit_log, error_log, log_error, clear_error_log, list_documents, add_document, open_document, remove_document, cancel_bill, delete_bill, open_counter_order, list_running, kots_after, edit_bill, bill_history, cloud_status, cloud_link, cloud_save, cloud_test, cloud_sync_now, list_kots, report_bills, permissions, set_role_perms,
            wa_status, wa_start, wa_stop, wa_logout, wa_recent, wa_retry, wa_test, wa_send_text,
            list_printers, print_bill, print_kot, print_order, latest_kot_no, counter_kot, print_test, print_preview, bill_detail,
            global_search, list_customers, find_customer, save_customer, customer_bills, list_dues, receive_due,
            save_reservation, list_reservations, set_reservation_status,
            add_cash, list_cash, delete_cash,
            list_employees, save_employee, get_attendance, mark_attendance, add_advance, salary_sheet, pay_salary,
            import_items, import_bills, import_customers, import_stock, support_start, support_stop, support_state, remote_help,
            backup_info, backup_now, set_backup_dir, restore_backup, cloud_full_backup, cloud_full_info, cloud_full_restore, pick_path
        ]);
            // billing-only mode (plan or trial ended): only billing, tables, KOT, print and the plan key answer
            move |invoke: tauri::ipc::Invoke| {
                let cmd = invoke.message.command().to_string();
                if !licence::LIMITED_COMMANDS.contains(&cmd.as_str()) {
                    let limited = match invoke.message.webview().try_state::<Db>() {
                        Some(db) => match db.0.try_lock() {
                            Ok(c) => licence::limited(&c),
                            Err(_) => licence::limited_cached(),
                        },
                        None => false,
                    };
                    if limited {
                        invoke.resolver.reject(licence::LIMITED_MSG);
                        return true;
                    }
                }
                handler(invoke)
            }
        })
        .run(tauri::generate_context!())
        .expect("HoReCa One failed to start");
}
