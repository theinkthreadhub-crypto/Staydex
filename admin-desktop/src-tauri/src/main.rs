//! Setu Pro Admin for Windows: the vendor's Super Admin for HoReCa One (clients, plan keys, renewals, live status,
//! tickets, remote support). The screens are this app's own (React, the Setu design); every action goes to the
//! Setu cloud's Super Admin API with the Admin Key. The Admin Key and the authenticator session are kept in Windows
//! Credential Manager (only when "Remember on this PC" is on), never in a file, and never reach the screens.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::Serialize;
use serde_json::{json, Value};
use std::sync::Mutex;
use tauri::State;

const CLOUD: &str = "https://setu-cloud.theinkthreadhub.workers.dev";
const SERVICE: &str = "Setu Pro Admin";

#[derive(Default)]
struct Session {
    key: Mutex<String>,
    otp: Mutex<String>,
}

/// An error for the screens: the cloud's message, plus a code (OTP = the authenticator code is needed).
#[derive(Serialize, Debug)]
struct ApiErr {
    error: String,
    code: String,
    status: u16,
    data: Value,
}

impl ApiErr {
    fn new(error: impl Into<String>, code: &str) -> Self {
        ApiErr { error: error.into(), code: code.into(), status: 0, data: Value::Null }
    }
}

type Res<T> = Result<T, ApiErr>;

fn vault(name: &str) -> Option<keyring::Entry> {
    keyring::Entry::new(SERVICE, name).ok()
}
fn vault_get(name: &str) -> String {
    vault(name).and_then(|e| e.get_password().ok()).unwrap_or_default()
}
fn vault_set(name: &str, v: &str) {
    if let Some(e) = vault(name) {
        let _ = if v.is_empty() { e.delete_credential() } else { e.set_password(v) };
    }
}

fn post(s: &Session, path: &str, body: &Value) -> Result<ureq::Response, ApiErr> {
    if !path.starts_with("/api/admin/") {
        return Err(ApiErr::new("Not a Super Admin address", "BAD_PATH"));
    }
    let key = s.key.lock().map(|k| k.clone()).unwrap_or_default();
    if key.is_empty() {
        return Err(ApiErr::new("Sign in with the Admin Key", "SIGN_IN"));
    }
    let otp = s.otp.lock().map(|k| k.clone()).unwrap_or_default();
    let r = ureq::post(&format!("{CLOUD}{path}"))
        .set("X-Setu-Admin", &key)
        .set("X-Setu-Otp", &otp)
        .set("User-Agent", concat!("SetuProAdminDesktop/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(60))
        .send_json(body.clone());
    match r {
        Ok(resp) => Ok(resp),
        Err(ureq::Error::Status(status, resp)) => {
            let v: Value = resp.into_json().unwrap_or(Value::Null);
            let msg = v["error"].as_str().unwrap_or("").to_string();
            let code = if status == 401 && msg == "otp" {
                "OTP".to_string()
            } else if status == 401 && msg == "admin key" {
                "KEY".to_string()
            } else {
                v["code"].as_str().unwrap_or("").to_string()
            };
            let error = match code.as_str() {
                "OTP" => "Authenticator code needed".to_string(),
                "KEY" => "This Admin Key is not right".to_string(),
                _ if msg.is_empty() => format!("The cloud answered {status}"),
                _ => msg,
            };
            Err(ApiErr { error, code, status, data: v })
        }
        Err(_) => Err(ApiErr::new("No internet. Check the connection and try again.", "OFFLINE")),
    }
}

fn post_json(s: &Session, path: &str, body: &Value) -> Res<Value> {
    post(s, path, body)?.into_json().map_err(|_| ApiErr::new("The cloud sent a bad answer", "BAD_ANSWER"))
}

/// A saved key from "Remember on this PC" is there.
#[tauri::command]
fn saved_key() -> bool {
    !vault_get("admin-key").is_empty()
}

/// Signs in with the Admin Key (or the saved one when `key` is empty). Returns the catalogue (plans, tiers…).
#[tauri::command]
async fn sign_in(s: State<'_, Session>, key: String, remember: bool) -> Res<Value> {
    let key = if key.trim().is_empty() { vault_get("admin-key") } else { key.trim().to_string() };
    if key.is_empty() {
        return Err(ApiErr::new("Type the Admin Key", "SIGN_IN"));
    }
    *s.key.lock().unwrap() = key.clone();
    *s.otp.lock().unwrap() = vault_get("otp-session");
    let s2 = Session { key: Mutex::new(key.clone()), otp: Mutex::new(s.otp.lock().unwrap().clone()) };
    let meta = tauri::async_runtime::spawn_blocking(move || post_json(&s2, "/api/admin/meta", &json!({})))
        .await
        .map_err(|_| ApiErr::new("Could not sign in", ""))?;
    match &meta {
        Ok(_) | Err(ApiErr { code: _, status: 0, .. }) => {}
        Err(e) if e.code == "OTP" => {}
        Err(_) => {
            *s.key.lock().unwrap() = String::new();
        }
    }
    if remember && (meta.is_ok() || matches!(&meta, Err(e) if e.code == "OTP")) {
        vault_set("admin-key", &key);
    }
    meta
}

/// The 6-digit authenticator code: a 30-day session for this PC.
#[tauri::command]
async fn otp_sign_in(s: State<'_, Session>, code: String) -> Res<()> {
    let s2 = Session { key: Mutex::new(s.key.lock().unwrap().clone()), otp: Mutex::new(String::new()) };
    let r = tauri::async_runtime::spawn_blocking(move || post_json(&s2, "/api/admin/totp/login", &json!({ "code": code.trim() })))
        .await
        .map_err(|_| ApiErr::new("Could not check the code", ""))??;
    let session = r["session"].as_str().unwrap_or("").to_string();
    *s.otp.lock().unwrap() = session.clone();
    if saved_key() {
        vault_set("otp-session", &session);
    }
    Ok(())
}

/// Keeps a new authenticator session (after switching the authenticator on).
#[tauri::command]
fn keep_otp(s: State<'_, Session>, session: String) {
    *s.otp.lock().unwrap() = session.clone();
    if saved_key() {
        vault_set("otp-session", &session);
    }
}

#[tauri::command]
fn sign_out(s: State<'_, Session>) {
    *s.key.lock().unwrap() = String::new();
    *s.otp.lock().unwrap() = String::new();
    vault_set("admin-key", "");
    vault_set("otp-session", "");
}

/// Any Super Admin call (POST /api/admin/...).
#[tauri::command]
async fn api(s: State<'_, Session>, path: String, body: Value) -> Res<Value> {
    let s2 = Session { key: Mutex::new(s.key.lock().unwrap().clone()), otp: Mutex::new(s.otp.lock().unwrap().clone()) };
    tauri::async_runtime::spawn_blocking(move || post_json(&s2, &path, &body)).await.map_err(|_| ApiErr::new("Could not reach the cloud", ""))?
}

fn safe_name(name: &str) -> String {
    let n: String = name.chars().map(|c| if c.is_alphanumeric() || " ._-".contains(c) { c } else { '-' }).collect();
    if n.trim().is_empty() { "download".into() } else { n }
}

fn downloads() -> std::path::PathBuf {
    let home = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).unwrap_or_else(|_| ".".into());
    std::path::Path::new(&home).join("Downloads").join("Setu Pro Admin")
}

/// Saves a file from the cloud (a client's backup) into Downloads\Setu Pro Admin and shows it in Explorer.
#[tauri::command]
async fn download(s: State<'_, Session>, path: String, body: Value, name: String) -> Res<String> {
    let s2 = Session { key: Mutex::new(s.key.lock().unwrap().clone()), otp: Mutex::new(s.otp.lock().unwrap().clone()) };
    tauri::async_runtime::spawn_blocking(move || {
        let resp = post(&s2, &path, &body)?;
        let mut bytes = Vec::new();
        use std::io::Read;
        resp.into_reader().take(500 * 1024 * 1024).read_to_end(&mut bytes).map_err(|_| ApiErr::new("The download stopped. Try again.", ""))?;
        save_bytes(&name, &bytes)
    })
    .await
    .map_err(|_| ApiErr::new("Could not save the file", ""))?
}

fn save_bytes(name: &str, bytes: &[u8]) -> Res<String> {
    let dir = downloads();
    std::fs::create_dir_all(&dir).map_err(|e| ApiErr::new(format!("Could not make the folder: {e}"), ""))?;
    let file = dir.join(safe_name(name));
    std::fs::write(&file, bytes).map_err(|e| ApiErr::new(format!("Could not save the file: {e}"), ""))?;
    let _ = tauri_plugin_opener::reveal_item_in_dir(&file);
    Ok(file.display().to_string())
}

/// Saves text the app made (Master Key file, Login Card) into Downloads\Setu Pro Admin.
#[tauri::command]
fn save_text(name: String, text: String) -> Res<String> {
    save_bytes(&name, text.as_bytes())
}

/// Opens a web link, WhatsApp or a phone call outside the app.
#[tauri::command]
fn open_url(url: String) -> Res<()> {
    if !(url.starts_with("https://") || url.starts_with("tel:") || url.starts_with("mailto:")) {
        return Err(ApiErr::new("Not a link", ""));
    }
    tauri_plugin_opener::open_url(&url, None::<&str>).map_err(|e| ApiErr::new(e.to_string(), ""))
}

fn rustdesk() -> Option<std::path::PathBuf> {
    // shipped with this app (official RustDesk, unmodified, AGPL-3.0) as remote-desktop.exe; else an installed one
    let name = if cfg!(windows) { "remote-desktop.exe" } else { "remote-desktop" };
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join(name)))
        .filter(|p| p.exists())
        .or_else(|| [r"C:\Program Files\RustDesk\rustdesk.exe", r"C:\Program Files (x86)\RustDesk\rustdesk.exe"].iter().map(std::path::PathBuf::from).find(|p| p.exists()))
}

/// Full-screen help: opens the client's screen with the RustDesk ID the shop reads out. RustDesk then asks for the
/// shop's one-time password. (Never pass it as --password: that would set this PC's own permanent password.)
#[tauri::command]
fn remote_desktop(id: String) -> Res<()> {
    let id: String = id.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    if id.len() < 6 {
        return Err(ApiErr::new("Type the RustDesk ID the shop reads out (9 or more digits)", ""));
    }
    let Some(exe) = rustdesk() else {
        return Err(ApiErr::new("Full-screen help is not installed on this PC", "NO_RUSTDESK"));
    };
    std::process::Command::new(exe)
        .arg("--connect")
        .arg(&id)
        .spawn().map(|_| ()).map_err(|e| ApiErr::new(format!("Could not open full-screen help: {e}"), ""))
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(Session::default())
        .invoke_handler(tauri::generate_handler![saved_key, sign_in, otp_sign_in, keep_otp, sign_out, api, download, save_text, open_url, remote_desktop])
        .run(tauri::generate_context!())
        .expect("Setu Pro Admin could not start");
}
