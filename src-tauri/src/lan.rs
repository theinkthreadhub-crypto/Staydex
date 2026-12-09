//! Local Wi-Fi server for QR ordering. Guests on the shop's Wi-Fi scan the table QR,
//! open http://<this-pc>:8787/t/<token>, see the menu and send an order. No internet needed.

use crate::{db, horeca};
use axum::{
    extract::{DefaultBodyLimit, Path, State},
    http::{header, StatusCode},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};

pub const PORT: u16 = 8787;
const PAGE: &str = include_str!("guest.html");

type Db = Arc<Mutex<Connection>>;

pub fn lan_ip() -> Option<String> {
    local_ip_address::local_ip().ok().map(|ip| ip.to_string())
}

pub async fn serve(db: Db) {
    let app = Router::new()
        .route("/", get(|| async { Html("<p style='font-family:sans-serif'>HoReCa One ordering. Scan the QR code on your table.</p>") }))
        .route("/t/:token", get(page))
        .route("/api/menu/:token", get(menu))
        .route("/api/order/:token", post(order))
        .layer(DefaultBodyLimit::max(32 * 1024))
        .with_state(db);
    match tokio::net::TcpListener::bind(("0.0.0.0", PORT)).await {
        Ok(listener) => {
            let _ = axum::serve(listener, app).await;
        }
        Err(err) => eprintln!("QR order server could not start on port {PORT}: {err}"),
    }
}

async fn page() -> Response {
    ([(header::CONTENT_TYPE, "text/html; charset=utf-8"), (header::CACHE_CONTROL, "no-store")], PAGE).into_response()
}

fn err(code: StatusCode, msg: String) -> Response {
    (code, Json(serde_json::json!({ "error": msg }))).into_response()
}

#[derive(Serialize)]
struct MenuItem {
    id: i64,
    name: String,
    cat: String,
    price: i64,
    gst: i64,
    veg: bool,
}

async fn menu(State(db): State<Db>, Path(token): Path<String>) -> Response {
    let Ok(c) = db.lock() else { return err(StatusCode::SERVICE_UNAVAILABLE, "Busy, please retry".into()) };
    let t = match horeca::table_by_token(&c, &token) {
        Ok(t) => t,
        Err(m) => return err(StatusCode::NOT_FOUND, m),
    };
    let shop = db::get_settings(&c).ok().and_then(|s| s.get("shop_name").cloned()).unwrap_or_default();
    let items: Vec<MenuItem> = db::list_items(&c)
        .unwrap_or_default()
        .into_iter()
        .filter(|i| i.kind == "menu")
        .map(|i| MenuItem { id: i.id, name: i.name, cat: i.cat, price: i.price, gst: i.gst, veg: i.veg })
        .collect();
    Json(serde_json::json!({ "shop": shop, "table": t.name, "items": items })).into_response()
}

#[derive(Deserialize)]
struct OrderIn {
    #[serde(default)]
    name: String,
    #[serde(default)]
    phone: String,
    lines: Vec<horeca::QrLine>,
}

async fn order(State(db): State<Db>, Path(token): Path<String>, Json(body): Json<OrderIn>) -> Response {
    let Ok(c) = db.lock() else { return err(StatusCode::SERVICE_UNAVAILABLE, "Busy, please retry".into()) };
    match horeca::create_qr_request(&c, &token, &body.name, &body.phone, body.lines) {
        Ok(id) => Json(serde_json::json!({ "ok": true, "id": id })).into_response(),
        Err(m) => err(StatusCode::BAD_REQUEST, m),
    }
}
