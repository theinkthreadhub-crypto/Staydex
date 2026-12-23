//! Automatic WhatsApp messages (Settings → WhatsApp → Automatic messages):
//! - owner alerts the moment money or food leaves the books (bill cancelled or deleted, an item removed after the
//!   KOT, an order cancelled, a big discount, a low rating);
//! - birthday / anniversary greetings and a "we miss you" message to customers who stopped coming (once a day);
//! - a feedback link after a bill (a while later), answered on the cloud page `/fb/<HOTEL>/<token>`; a good rating
//!   is offered the Google review link, a low one goes to the owner;
//! - a welcome message at hotel check-in (Wi-Fi, checkout time, front desk).
//! Every message goes through the WhatsApp queue, so nothing is sent while WhatsApp is not linked; all of it is
//! off unless the owner turns it on, and every kind can be turned off.

use crate::cloud;
use crate::db::{self, e, now_iso, Res};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

fn setting(conn: &Connection, k: &str) -> String {
    conn.query_row("SELECT value FROM settings WHERE key=?1", params![k], |r| r.get(0)).unwrap_or_default()
}
fn on(conn: &Connection, k: &str) -> bool {
    setting(conn, k) == "1"
}
fn wa(conn: &Connection) -> bool {
    crate::licence::on(conn, "whatsapp")
}
fn shop(conn: &Connection) -> String {
    let s = setting(conn, "shop_name");
    if s.trim().is_empty() { "HoReCa One".into() } else { s }
}
fn rupees(p: i64) -> String {
    format!("₹{}", crate::horeca::rupees(p))
}

/// The owner's WhatsApp number: Settings `alert_phone`, else the owner user's mobile.
pub fn owner_phone(conn: &Connection) -> Option<String> {
    let p = db::phone10(&setting(conn, "alert_phone"));
    if p.len() == 10 {
        return Some(p);
    }
    conn.query_row("SELECT phone FROM users WHERE role='owner' AND active=1 ORDER BY id LIMIT 1", [], |r| r.get::<_, String>(0))
        .ok()
        .map(|p| db::phone10(&p))
        .filter(|p| p.len() == 10)
}

fn alert(conn: &Connection, text: &str) -> Res<()> {
    if !on(conn, "alerts_on") || !wa(conn) {
        return Ok(());
    }
    let Some(to) = owner_phone(conn) else { return Ok(()) };
    let at = chrono::Local::now().format("%-I:%M %p");
    db::wa_queue(conn, &format!("91{to}"), &format!("*Alert · {}*\n{text}\n_{at}_", shop(conn)), "alert")
}

/// Called by `db::audit` for every audit line: the actions that take money or food off the books alert the owner.
pub fn on_audit(conn: &Connection, action: &str, detail: &str, user: &str) -> Res<()> {
    if !on(conn, "alerts_on") {
        return Ok(());
    }
    let by = if user.trim().is_empty() { String::new() } else { format!(" by {user}") };
    let text = match action {
        "bill_cancelled" | "bill_deleted" => {
            let (no, reason) = detail.split_once(": ").unwrap_or((detail, ""));
            let total: i64 = conn.query_row("SELECT total FROM bills WHERE no=?1", params![no], |r| r.get(0)).unwrap_or(0);
            format!("Bill {no} ({}) {}{by}.{}", rupees(total), if action == "bill_cancelled" { "cancelled" } else { "deleted" }, if reason.trim().is_empty() { String::new() } else { format!("\nReason: {}", reason.trim()) })
        }
        "kot_item_cancelled" => {
            // detail: "order <id> line <id>"
            let line: Option<i64> = detail.rsplit(' ').next().and_then(|v| v.parse().ok());
            let Some(line) = line else { return Ok(()) };
            let row: Option<(String, i64, i64, Option<String>)> = conn
                .query_row(
                    "SELECT l.name, l.qty, l.price * l.qty, t.name FROM hrc_order_lines l JOIN hrc_orders o ON o.id = l.order_id LEFT JOIN hrc_tables t ON t.id = o.table_id WHERE l.id=?1",
                    params![line],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .optional()
                .map_err(e)?;
            let Some((name, qty, amount, table)) = row else { return Ok(()) };
            format!("{qty} × {name} ({}) removed after the KOT{}{by}.", rupees(amount), table.map(|t| format!(" at table {t}")).unwrap_or_default())
        }
        "order_cancelled" => format!("Running order cancelled{by}: {detail}"),
        _ => return Ok(()),
    };
    alert(conn, &text)
}

/// Called after a bill is written: a discount at or over Settings `alert_discount_pct` (default 20 %) alerts the owner.
pub fn on_bill(conn: &Connection, no: &str, subtotal: i64, discount: i64, user: &str) -> Res<()> {
    if discount <= 0 || subtotal <= 0 || !on(conn, "alerts_on") {
        return Ok(());
    }
    let pct: i64 = setting(conn, "alert_discount_pct").parse().unwrap_or(20).clamp(1, 100);
    if discount * 100 >= pct * subtotal {
        let by = if user.trim().is_empty() { String::new() } else { format!(" by {user}") };
        alert(conn, &format!("Discount {} ({}%) on bill {no}{by}.", rupees(discount), discount * 100 / subtotal))?;
    }
    Ok(())
}

// ================================================================ feedback after a bill

fn token() -> String {
    use rand_core::{OsRng, RngCore};
    const A: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789";
    (0..22).map(|_| A[(OsRng.next_u32() as usize) % A.len()] as char).collect()
}
fn hash(t: &str) -> String {
    hex::encode(Sha256::digest(format!("feedback|{t}").as_bytes()))
}

/// Called after a bill is written: with feedback on, a link goes to the customer `fb_delay_min` minutes later
/// (default 60), at most once a week per customer, never for Zomato / Swiggy orders.
pub fn queue_feedback(conn: &Connection, bill_no: &str, phone: &str, customer: &str, source: &str) -> Res<()> {
    let phone = db::phone10(phone);
    if !on(conn, "fb_on") || phone.len() != 10 || source == "zomato" || source == "swiggy" {
        return Ok(());
    }
    let week = (chrono::Local::now() - chrono::Duration::days(7)).to_rfc3339();
    let recent: bool = conn.query_row("SELECT 1 FROM feedback WHERE phone=?1 AND created_at > ?2", params![phone, week], |_| Ok(())).optional().map_err(e)?.is_some();
    if recent {
        return Ok(());
    }
    let delay: i64 = setting(conn, "fb_delay_min").parse().unwrap_or(60).clamp(0, 24 * 60);
    let due = (chrono::Local::now() + chrono::Duration::minutes(delay)).to_rfc3339();
    conn.execute(
        "INSERT INTO feedback(kind, ref, token, phone, name, created_at, due_at) VALUES (?1,?2,?3,?4,?5,?6,?7)",
        params![if source == "room" { "stay" } else { "bill" }, bill_no, token(), phone, customer, now_iso(), due],
    )
    .map_err(e)?;
    Ok(())
}

fn post(conn: &Connection, path: &str, body: &Value) -> Res<Value> {
    let cfg = cloud::config(conn);
    if !cfg.on || cfg.hotel.is_empty() || cfg.key.is_empty() {
        return Err("cloud off".into());
    }
    let r = ureq::post(&format!("{}{path}", cfg.url))
        .set("X-Setu-Hotel", &cfg.hotel)
        .set("X-Setu-Sync", &cfg.key)
        .set("User-Agent", "HoReCa-One-Desktop/1.0")
        .timeout(std::time::Duration::from_secs(20))
        .send_json(body.clone());
    match r {
        Ok(x) => x.into_json::<Value>().map_err(e),
        Err(ureq::Error::Status(_, x)) => Err(x.into_json::<Value>().ok().and_then(|v| v["error"].as_str().map(String::from)).unwrap_or("The cloud refused it".into())),
        Err(_) => Err("No internet".into()),
    }
}

/// Sends the feedback links that are due (opens each on the cloud first). Run while WhatsApp is linked.
pub fn send_due_feedback(conn: &Connection) -> Res<usize> {
    if !on(conn, "fb_on") || !wa(conn) {
        return Ok(0);
    }
    let now = chrono::Local::now().to_rfc3339();
    let due: Vec<(i64, String, String, String, String)> = {
        let mut st = conn.prepare("SELECT id, kind, token, phone, name FROM feedback WHERE sent_at='' AND due_at <= ?1 ORDER BY id LIMIT 10").map_err(e)?;
        let v = st.query_map(params![now], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).map_err(e)?.collect::<Result<Vec<_>, _>>().map_err(e)?;
        v
    };
    if due.is_empty() {
        return Ok(0);
    }
    let cfg = cloud::config(conn);
    let shop = shop(conn);
    let review = setting(conn, "google_review_url");
    let review = if review.starts_with("https://") { review } else { String::new() };
    let mut n = 0;
    for (id, kind, tok, phone, name) in due {
        post(conn, "/api/relay/fb/open", &json!({ "h": hash(&tok), "info": { "shop": shop, "kind": kind, "review": review } }))?;
        let first = name.split_whitespace().next().filter(|f| !f.eq_ignore_ascii_case("walk-in")).unwrap_or("").to_string();
        let msg = format!(
            "Dear {}, thank you for {} {shop}! How was it? Please rate us in 10 seconds:\n{}/fb/{}/{tok}",
            if first.is_empty() { "guest".to_string() } else { first },
            if kind == "stay" { "staying at" } else { "visiting" },
            cfg.url,
            cfg.hotel
        );
        db::wa_queue(conn, &format!("91{phone}"), &msg, "feedback")?;
        conn.execute("UPDATE feedback SET sent_at=?1 WHERE id=?2", params![now_iso(), id]).map_err(e)?;
        n += 1;
    }
    Ok(n)
}

/// Collects the ratings guests gave (only while some link waits, at most every 2 minutes); a rating of 3 or less
/// alerts the owner.
pub fn pull_feedback(conn: &Connection) -> Res<usize> {
    let week = (chrono::Local::now() - chrono::Duration::days(8)).to_rfc3339();
    let waiting: i64 = conn.query_row("SELECT COUNT(*) FROM feedback WHERE sent_at != '' AND answered_at = '' AND sent_at > ?1", params![week], |r| r.get(0)).map_err(e)?;
    if waiting == 0 {
        return Ok(0);
    }
    {
        static LAST: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
        let mut last = LAST.lock().map_err(|_| "busy".to_string())?;
        if cfg!(not(test)) && last.is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(120)) {
            return Ok(0);
        }
        *last = Some(std::time::Instant::now());
    }
    let got = post(conn, "/api/relay/fb/pending", &json!({}))?;
    let items = got["items"].as_array().cloned().unwrap_or_default();
    if items.is_empty() {
        return Ok(0);
    }
    let open: Vec<(i64, String, String, String)> = {
        let mut st = conn.prepare("SELECT id, token, ref, name FROM feedback WHERE sent_at != '' AND answered_at = ''").map_err(e)?;
        let v = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).map_err(e)?.collect::<Result<Vec<_>, _>>().map_err(e)?;
        v
    };
    let mut done = vec![];
    let mut n = 0;
    for it in items {
        let h = it["h"].as_str().unwrap_or("").to_string();
        done.push(json!(h));
        let Some((id, _, rf, name)) = open.iter().find(|o| hash(&o.1) == h) else { continue };
        let stars = it["stars"].as_i64().unwrap_or(0).clamp(1, 5);
        let comment: String = it["comment"].as_str().unwrap_or("").trim().chars().filter(|c| !c.is_control() || *c == '\n').take(500).collect();
        conn.execute("UPDATE feedback SET stars=?1, comment=?2, answered_at=?3 WHERE id=?4", params![stars, comment, now_iso(), id]).map_err(e)?;
        if stars <= 3 {
            let star = "★".repeat(stars as usize);
            alert(conn, &format!("Low rating {star} from {} (bill {rf}).{}", if name.trim().is_empty() { "a customer".to_string() } else { name.clone() }, if comment.is_empty() { String::new() } else { format!("\n\"{comment}\"") }))?;
        }
        n += 1;
    }
    post(conn, "/api/relay/fb/done", &json!({ "hs": done }))?;
    Ok(n)
}

#[derive(Serialize, Debug)]
pub struct Feedback {
    pub at: String,
    pub kind: String,
    pub bill: String,
    pub name: String,
    pub phone: String,
    pub stars: i64,
    pub comment: String,
}

#[derive(Serialize, Debug)]
pub struct FeedbackList {
    pub items: Vec<Feedback>,
    pub sent: i64,
    pub answered: i64,
    pub average: f64,
}

pub fn feedback_list(conn: &Connection, from: &str, to: &str) -> Res<FeedbackList> {
    let mut st = conn
        .prepare("SELECT answered_at, kind, ref, name, phone, stars, comment FROM feedback WHERE answered_at != '' AND substr(answered_at,1,10) BETWEEN ?1 AND ?2 ORDER BY answered_at DESC")
        .map_err(e)?;
    let items = st
        .query_map(params![from, to], |r| Ok(Feedback { at: r.get(0)?, kind: r.get(1)?, bill: r.get(2)?, name: r.get(3)?, phone: r.get(4)?, stars: r.get(5)?, comment: r.get(6)? }))
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    let sent: i64 = conn.query_row("SELECT COUNT(*) FROM feedback WHERE sent_at != '' AND substr(sent_at,1,10) BETWEEN ?1 AND ?2", params![from, to], |r| r.get(0)).map_err(e)?;
    let average = if items.is_empty() { 0.0 } else { (items.iter().map(|i| i.stars).sum::<i64>() as f64 * 10.0 / items.len() as f64).round() / 10.0 };
    Ok(FeedbackList { answered: items.len() as i64, sent, average, items })
}

// ================================================================ greetings and "we miss you"

const BDAY: &str = "Happy birthday, {name}! 🎂 Celebrate with us at {shop}: show this message for a special treat this week.";
const ANNIV: &str = "Happy anniversary, {name}! 💐 Make it special at {shop}: show this message for a treat this week.";
const MISS: &str = "Hi {name}, we miss you at {shop}! Come back this week and show this message for 10% off your bill.";

fn fill(t: &str, name: &str, shop: &str) -> String {
    let first = name.split_whitespace().next().unwrap_or("").to_string();
    t.replace("{name}", if first.is_empty() { "there" } else { &first }).replace("{shop}", shop)
}

/// Once a day after 10 AM: greetings on birthdays and anniversaries (MM-DD), and a "we miss you" message to
/// customers whose last visit was `miss_days` ago (default 15), each customer at most once in 60 days for it.
pub fn daily(conn: &Connection) -> Res<usize> {
    if !wa(conn) || !(on(conn, "auto_bday") || on(conn, "auto_miss")) {
        return Ok(0);
    }
    let now = chrono::Local::now();
    let today = now.format("%Y-%m-%d").to_string();
    if now.format("%H").to_string() < "10".to_string() || setting(conn, "auto_day") == today {
        return Ok(0);
    }
    conn.execute("INSERT INTO settings(key,value) VALUES ('auto_day',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![today]).map_err(e)?;
    let shop = shop(conn);
    let md = now.format("%m-%d").to_string();
    let mut n = 0;
    let mut send = |phone: &str, name: &str, kind: &str, text: &str, gap_days: i64| -> Res<()> {
        let since = (now - chrono::Duration::days(gap_days)).format("%Y-%m-%d").to_string();
        let sent: bool = conn.query_row("SELECT 1 FROM auto_sent WHERE phone=?1 AND kind=?2 AND day > ?3", params![phone, kind, since], |_| Ok(())).optional().map_err(e)?.is_some();
        if sent || db::phone10(phone).len() != 10 {
            return Ok(());
        }
        db::wa_queue(conn, &format!("91{}", db::phone10(phone)), &fill(text, name, &shop), kind)?;
        conn.execute("INSERT OR REPLACE INTO auto_sent(phone, kind, day) VALUES (?1,?2,?3)", params![phone, kind, today]).map_err(e)?;
        n += 1;
        Ok(())
    };
    if on(conn, "auto_bday") {
        let tb = setting(conn, "auto_bday_msg");
        let ta = setting(conn, "auto_anniv_msg");
        let rows: Vec<(String, String, String, String)> = {
            let mut st = conn.prepare("SELECT phone, name, birthday, anniversary FROM customers WHERE deleted_at IS NULL AND phone NOT LIKE '~%' AND (substr(birthday,-5)=?1 OR substr(anniversary,-5)=?1)").map_err(e)?;
            let v = st.query_map(params![md], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).map_err(e)?.collect::<Result<Vec<_>, _>>().map_err(e)?;
            v
        };
        for (phone, name, b, a) in rows {
            if b.ends_with(&md) {
                send(&phone, &name, "birthday", if tb.trim().len() > 5 { &tb } else { BDAY }, 300)?;
            }
            if a.ends_with(&md) {
                send(&phone, &name, "anniversary", if ta.trim().len() > 5 { &ta } else { ANNIV }, 300)?;
            }
        }
    }
    if on(conn, "auto_miss") {
        let days: i64 = setting(conn, "miss_days").parse().unwrap_or(15).clamp(7, 180);
        let tm = setting(conn, "auto_miss_msg");
        let day = (now - chrono::Duration::days(days)).format("%Y-%m-%d").to_string();
        // last bill exactly `days` days ago, and at least 2 visits (regulars, not one-time walk-ins)
        let rows: Vec<(String, String)> = {
            let mut st = conn
                .prepare("SELECT b.phone, MAX(b.customer) FROM bills b WHERE b.deleted_at IS NULL AND length(b.phone)=10 GROUP BY b.phone HAVING MAX(b.day)=?1 AND COUNT(*) >= 2 LIMIT 100")
                .map_err(e)?;
            let v = st.query_map(params![day], |r| Ok((r.get(0)?, r.get(1)?))).map_err(e)?.collect::<Result<Vec<_>, _>>().map_err(e)?;
            v
        };
        for (phone, name) in rows {
            send(&phone, &name, "miss", if tm.trim().len() > 5 { &tm } else { MISS }, 60)?;
        }
    }
    Ok(n)
}

// ================================================================ hotel welcome

/// At check-in: a welcome with the Wi-Fi, checkout time and front desk number (Settings `welcome_on`).
pub fn welcome(conn: &Connection, guest: &str, phone: &str, room: &str, nights: i64) -> Res<()> {
    let phone = db::phone10(phone);
    if !on(conn, "welcome_on") || !wa(conn) || phone.len() != 10 {
        return Ok(());
    }
    let first = guest.split_whitespace().next().unwrap_or("").to_string();
    let (wifi, pass, desk) = (setting(conn, "wifi_name"), setting(conn, "wifi_password"), setting(conn, "phone"));
    let checkout = { let c = setting(conn, "checkout_time"); if c.len() == 5 { c } else { "11:00".into() } };
    let mut t = format!("*Welcome to {}* 🙏\n\nDear {}, your room {room} is ready for {nights} night(s).", shop(conn), if first.is_empty() { "guest" } else { &first });
    if !wifi.trim().is_empty() {
        t.push_str(&format!("\nWi-Fi: {}{}", wifi.trim(), if pass.trim().is_empty() { String::new() } else { format!(" · Password: {}", pass.trim()) }));
    }
    t.push_str(&format!("\nCheckout time: {checkout}"));
    if !desk.trim().is_empty() {
        t.push_str(&format!("\nFront desk: {}", desk.trim()));
    }
    t.push_str("\n\nNeed anything? Just reply to this message.");
    db::wa_queue(conn, &format!("91{phone}"), &t, "welcome")
}

// ================================================================ settings

#[derive(Serialize, Deserialize, Debug, Default, Clone, PartialEq)]
#[serde(default)]
pub struct AutoSettings {
    pub alerts_on: bool,
    pub alert_phone: String,
    pub alert_discount_pct: i64,
    pub fb_on: bool,
    pub fb_delay_min: i64,
    pub google_review_url: String,
    pub auto_bday: bool,
    pub auto_bday_msg: String,
    pub auto_anniv_msg: String,
    pub auto_miss: bool,
    pub miss_days: i64,
    pub auto_miss_msg: String,
    pub welcome_on: bool,
    pub wifi_name: String,
    pub wifi_password: String,
    pub checkout_time: String,
}

pub fn get_settings(conn: &Connection) -> AutoSettings {
    let n = |k: &str, d: i64| setting(conn, k).parse().unwrap_or(d);
    let t = |k: &str, d: &str| { let v = setting(conn, k); if v.trim().is_empty() { d.to_string() } else { v } };
    AutoSettings {
        alerts_on: on(conn, "alerts_on"),
        alert_phone: setting(conn, "alert_phone"),
        alert_discount_pct: n("alert_discount_pct", 20),
        fb_on: on(conn, "fb_on"),
        fb_delay_min: n("fb_delay_min", 60),
        google_review_url: setting(conn, "google_review_url"),
        auto_bday: on(conn, "auto_bday"),
        auto_bday_msg: t("auto_bday_msg", BDAY),
        auto_anniv_msg: t("auto_anniv_msg", ANNIV),
        auto_miss: on(conn, "auto_miss"),
        miss_days: n("miss_days", 15),
        auto_miss_msg: t("auto_miss_msg", MISS),
        welcome_on: on(conn, "welcome_on"),
        wifi_name: setting(conn, "wifi_name"),
        wifi_password: setting(conn, "wifi_password"),
        checkout_time: t("checkout_time", "11:00"),
    }
}

pub fn save_settings(conn: &Connection, s: &AutoSettings) -> Res<()> {
    crate::auth::can(conn, "settings")?;
    let phone = db::phone10(&s.alert_phone);
    if !s.alert_phone.trim().is_empty() && phone.len() != 10 {
        return Err("Owner alert number: 10 digits".into());
    }
    let url = s.google_review_url.trim();
    if !url.is_empty() && !url.starts_with("https://") {
        return Err("Google review link starts with https://".into());
    }
    if s.fb_on && !{ let c = cloud::config(conn); c.on && !c.hotel.is_empty() && !c.key.is_empty() } {
        return Err("Feedback needs the cloud for the rating page. Connect it in Settings → Cloud sync.".into());
    }
    if chrono::NaiveTime::parse_from_str(s.checkout_time.trim(), "%H:%M").is_err() {
        return Err("Checkout time like 11:00".into());
    }
    let b = |v: bool| if v { "1".to_string() } else { "0".to_string() };
    let cut = |v: &str, n: usize| v.trim().chars().take(n).collect::<String>();
    for (k, v) in [
        ("alerts_on", b(s.alerts_on)),
        ("alert_phone", phone),
        ("alert_discount_pct", s.alert_discount_pct.clamp(1, 100).to_string()),
        ("fb_on", b(s.fb_on)),
        ("fb_delay_min", s.fb_delay_min.clamp(0, 1440).to_string()),
        ("google_review_url", cut(url, 300)),
        ("auto_bday", b(s.auto_bday)),
        ("auto_bday_msg", cut(&s.auto_bday_msg, 500)),
        ("auto_anniv_msg", cut(&s.auto_anniv_msg, 500)),
        ("auto_miss", b(s.auto_miss)),
        ("miss_days", s.miss_days.clamp(7, 180).to_string()),
        ("auto_miss_msg", cut(&s.auto_miss_msg, 500)),
        ("welcome_on", b(s.welcome_on)),
        ("wifi_name", cut(&s.wifi_name, 60)),
        ("wifi_password", cut(&s.wifi_password, 60)),
        ("checkout_time", cut(&s.checkout_time, 5)),
    ] {
        conn.execute("INSERT INTO settings(key,value) VALUES (?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![k, v]).map_err(e)?;
    }
    db::audit(conn, "auto_messages", &format!("alerts {} · feedback {} · greetings {} · miss you {} · welcome {}", s.alerts_on, s.fb_on, s.auto_bday, s.auto_miss, s.welcome_on))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        db::migrate_for_tests(&c);
        c.execute("INSERT INTO settings(key,value) VALUES ('feature_mask','32767') ON CONFLICT(key) DO UPDATE SET value=excluded.value", []).unwrap();
        c.execute("INSERT INTO settings(key,value) VALUES ('shop_name','Shubh Cafe') ON CONFLICT(key) DO UPDATE SET value=excluded.value", []).unwrap();
        c.execute("INSERT INTO settings(key,value) VALUES ('alerts_on','1'),('alert_phone','9876500001'),('auto_bday','1'),('auto_miss','1'),('welcome_on','1'),('wifi_name','Shubh-Guest'),('wifi_password','tea12345')", []).unwrap();
        c.execute("INSERT INTO items(uid,code,name,cat,price,gst,kind,updated_at) VALUES ('i1','P1','Tea','Drinks',10000,5,'menu','2026-01-01')", []).unwrap();
        c
    }
    fn outbox(c: &Connection, kind: &str) -> Vec<(String, String)> {
        let mut st = c.prepare("SELECT to_number, body FROM wa_outbox WHERE kind=?1 ORDER BY id").unwrap();
        st.query_map(params![kind], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(|x| x.unwrap()).collect()
    }

    #[test]
    fn owner_hears_of_cancels_and_big_discounts() {
        let mut c = setup();
        let bill = |c: &mut Connection, disc: i64| db::save_bill(c, serde_json::from_value(json!({ "customer": "Walk-in Customer", "mode": "Cash", "discount": disc, "lines": [{ "item_id": 1, "qty": 2 }] })).unwrap()).unwrap();
        bill(&mut c, 1000); // 5 % of ₹200: no alert
        let b = bill(&mut c, 6000); // 30 %
        db::cancel_bill(&mut c, &b.no, "Customer left").unwrap();
        let a = outbox(&c, "alert");
        assert_eq!(a.len(), 2, "{a:?}");
        assert_eq!(a[0].0, "919876500001");
        assert!(a[0].1.contains("Discount ₹60 (30%)") && a[1].1.contains("cancelled") && a[1].1.contains("Customer left"), "{a:?}");
        // turned off: nothing more
        c.execute("UPDATE settings SET value='0' WHERE key='alerts_on'", []).unwrap();
        let no = bill(&mut c, 0).no;
        db::cancel_bill(&mut c, &no, "Wrong order").unwrap();
        assert_eq!(outbox(&c, "alert").len(), 2);
    }

    #[test]
    fn greetings_and_miss_you_go_once() {
        let c = setup();
        let md = chrono::Local::now().format("%m-%d").to_string();
        c.execute("INSERT INTO customers(uid,phone,name,birthday,created_at,updated_at) VALUES ('c1','9876500002','Ravi Kumar',?1,'x','x')", params![md]).unwrap();
        let old = (chrono::Local::now() - chrono::Duration::days(15)).format("%Y-%m-%d").to_string();
        let older = (chrono::Local::now() - chrono::Duration::days(40)).format("%Y-%m-%d").to_string();
        for (i, d) in [older.clone(), old.clone()].iter().enumerate() {
            c.execute("INSERT INTO bills(uid,no,customer,mode,subtotal,discount,gst,round_off,total,day,created_at,updated_at,phone,source,user,split) VALUES (?1,?1,'Asha','Cash',100,0,0,0,100,?2,'x','x','9876500003','counter','',0)", params![format!("B{i}"), d]).unwrap();
        }
        let at10 = chrono::Local::now().format("%H").to_string() >= "10".to_string();
        let n = daily(&c).unwrap();
        if !at10 {
            assert_eq!(n, 0);
            return;
        }
        assert_eq!(n, 2);
        assert!(outbox(&c, "birthday")[0].1.starts_with("Happy birthday, Ravi!"));
        assert!(outbox(&c, "miss")[0].1.contains("Hi Asha, we miss you at Shubh Cafe"));
        assert_eq!(daily(&c).unwrap(), 0); // once a day
        c.execute("DELETE FROM settings WHERE key='auto_day'", []).unwrap();
        assert_eq!(daily(&c).unwrap(), 0); // once per customer
    }

    #[test]
    fn feedback_is_queued_once_a_week_and_welcome_has_the_wifi() {
        let c = setup();
        c.execute("INSERT INTO settings(key,value) VALUES ('fb_on','1')", []).unwrap();
        queue_feedback(&c, "B1", "9876500004", "Mina", "counter").unwrap();
        queue_feedback(&c, "B2", "9876500004", "Mina", "counter").unwrap();
        queue_feedback(&c, "B3", "9876500005", "Zed", "zomato").unwrap();
        let n: i64 = c.query_row("SELECT COUNT(*) FROM feedback", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1);
        welcome(&c, "Anil Sharma", "9876500006", "204", 2).unwrap();
        let w = &outbox(&c, "welcome")[0].1;
        assert!(w.contains("room 204") && w.contains("Wi-Fi: Shubh-Guest · Password: tea12345") && w.contains("Checkout time: 11:00"), "{w}");
        assert_eq!(fill(MISS, "", "X"), "Hi there, we miss you at X! Come back this week and show this message for 10% off your bill.");
    }

    /// Against a running cloud: CLOUD_TEST_URL, CLOUD_TEST_HOTEL, CLOUD_TEST_PW.
    #[test]
    #[ignore]
    fn live_feedback() {
        let (url, hotel, pw) = (std::env::var("CLOUD_TEST_URL").unwrap(), std::env::var("CLOUD_TEST_HOTEL").unwrap(), std::env::var("CLOUD_TEST_PW").unwrap());
        let c = setup();
        cloud::link(&c, &url, &hotel, &pw, "NewPass-77xy").or_else(|_| cloud::link(&c, &url, &hotel, "NewPass-77xy", "")).unwrap();
        c.execute("INSERT INTO settings(key,value) VALUES ('fb_on','1'),('fb_delay_min','0'),('google_review_url','https://g.page/r/test/review')", []).unwrap();
        queue_feedback(&c, "B7", "9876500009", "Mina Devi", "counter").unwrap();
        assert_eq!(send_due_feedback(&c).unwrap(), 1);
        let msg = &outbox(&c, "feedback")[0].1;
        let tok = msg.rsplit('/').next().unwrap().trim().to_string();
        assert!(msg.starts_with("Dear Mina, thank you for visiting Shubh Cafe!"), "{msg}");
        let api = |m: &str, p: &str, b: Option<Value>| -> (u16, Value) {
            let rq = ureq::request(m, &format!("{url}{p}")).set("X-Setu-Hotel", &hotel);
            let r = match b { Some(b) => rq.send_json(b), None => rq.call() };
            match r { Ok(x) => (x.status(), x.into_json().unwrap()), Err(ureq::Error::Status(s, x)) => (s, x.into_json().unwrap_or(json!({}))), Err(e) => panic!("{e}") }
        };
        let (s, i) = api("GET", &format!("/api/relay/f/info?t={tok}"), None);
        assert_eq!((s, i["shop"].as_str(), i["done"].as_bool()), (200, Some("Shubh Cafe"), Some(false)));
        let (s, r) = api("POST", "/api/relay/f/submit", Some(json!({ "t": tok, "stars": 2, "comment": "Cold food" })));
        assert_eq!((s, r["review"].as_str()), (200, Some("")), "{r}");
        assert_eq!(api("POST", "/api/relay/f/submit", Some(json!({ "t": tok, "stars": 5 }))).0, 409);
        assert_eq!(pull_feedback(&c).unwrap(), 1);
        let f = feedback_list(&c, "2000-01-01", "2100-01-01").unwrap();
        assert_eq!((f.answered, f.items[0].stars, f.items[0].comment.as_str()), (1, 2, "Cold food"));
        assert!(outbox(&c, "alert").iter().any(|a| a.1.contains("Low rating ★★ from Mina Devi") && a.1.contains("Cold food")));
        assert_eq!(pull_feedback(&c).unwrap(), 0);
    }
}
