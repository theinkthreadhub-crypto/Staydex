pub mod db;

use rusqlite::Connection;
use std::collections::HashMap;
use std::sync::Mutex;
use tauri::{Manager, State};

/// Ek hi connection, Mutex ke peeche — SQLite ke liye sabse surakshit tareeka.
struct Db(Mutex<Connection>);

type Res<T> = Result<T, String>;

fn lock<'a>(db: &'a State<Db>) -> Res<std::sync::MutexGuard<'a, Connection>> {
    db.0.lock().map_err(|_| "Database busy hai, dobara try karein".to_string())
}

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

#[tauri::command]
fn list_items(db: State<Db>) -> Res<Vec<db::Item>> {
    let c = lock(&db)?;
    db::list_items(&c)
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
    db::save_bill(&mut c, bill)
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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            // Data yahan rehta hai: C:\Users\<naam>\AppData\Roaming\in.setu.business\
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let db_path = dir.join("setu.db");
            let mut conn = db::open(&db_path)?;
            db::seed_items(&mut conn)?;
            app.manage(Db(Mutex::new(conn)));

            // Backup alag thread aur alag connection se — software turant khulta hai, billing nahi rukti
            let backup_dir = dir.join("backups");
            std::thread::spawn(move || {
                let result = db::open(&db_path).and_then(|c| db::daily_backup(&c, &backup_dir));
                if let Err(err) = result {
                    eprintln!("backup failed: {err}");
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            save_settings,
            list_items,
            list_bills,
            next_bill_no,
            save_bill,
            stats,
            mark_all_synced
        ])
        .run(tauri::generate_context!())
        .expect("Setu start nahi ho paya");
}
