//! Setu Pro Admin for Windows: the one Super Admin (clients, renewals, plan keys and business type, live status,
//! tickets and remote support). It shows the Super Admin page of the Setu cloud in its own window, so the PC app,
//! the phone app and the browser are always the same and always up to date. The Admin Key stays in this window's
//! own storage on this PC; nothing else is stored.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use tauri::webview::NewWindowResponse;
use tauri::{WebviewUrl, WebviewWindowBuilder};

const CLOUD: &str = "https://setu-cloud.theinkthreadhub.workers.dev";

/// Pages of our cloud open inside the app; WhatsApp, calls, RustDesk download and other links open outside.
fn ours(url: &tauri::Url) -> bool {
    url.scheme() == "https" && url.host_str() == Some("setu-cloud.theinkthreadhub.workers.dev")
}

fn outside(url: &tauri::Url) {
    if matches!(url.scheme(), "https" | "tel" | "mailto") {
        let _ = tauri_plugin_opener::open_url(url.as_str(), None::<&str>);
    }
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let start: tauri::Url = format!("{CLOUD}/admin").parse().expect("cloud url");
            WebviewWindowBuilder::new(app, "main", WebviewUrl::External(start))
                .title("Setu Pro Admin")
                .inner_size(1180.0, 820.0)
                .min_inner_size(420.0, 600.0)
                .center()
                .maximized(true)
                .on_navigation(|url| {
                    if ours(url) || url.scheme() == "about" || url.scheme() == "blob" || url.scheme() == "data" {
                        true
                    } else {
                        outside(url);
                        false
                    }
                })
                .on_new_window(|url, _| {
                    outside(&url);
                    NewWindowResponse::Deny
                })
                .build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("Setu Pro Admin could not start");
}
