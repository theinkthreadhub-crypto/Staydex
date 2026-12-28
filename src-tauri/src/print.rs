//! Printing: bills and KOTs on thermal printers (58 mm / 80 mm, ESC/POS) and full-page A4 invoices.
//! Thermal printers are reached through the Windows printer queue (RAW data) or over the network (IP:9100).
//! Printer settings live in the settings table (keys starting with print_).

use crate::db::{self, e, Res};
use crate::horeca::rupees;
use rusqlite::{params, Connection};
use serde::Serialize;
use std::collections::HashMap;

// ================================================================ printers

#[derive(Serialize, Debug, Clone)]
pub struct PrinterInfo {
    pub name: String,
    pub is_default: bool,
    pub kind: String, // thermal | page | unknown
    pub width: u32,   // 58 | 80 for thermal
}

/// Guesses the printer type and paper width from its name ("XP-58", "TVS RP3160", "EPSON TM-T82" …).
pub fn guess(name: &str) -> (String, u32) {
    let n = name.to_lowercase();
    let page = ["pdf", "xps", "onenote", "fax", "laserjet", "deskjet", "officejet", "inkjet", "lbp", "brother", "kyocera", "ricoh", "canon mf", "epson l", "epson et", "smart tank", "ink tank"];
    let thermal = ["pos", "thermal", "receipt", "tm-", "tm ", "tvs", "rp3", "rp-", "xp-", "xprinter", "bixolon", "citizen", "sewoo", "rongta", "hoin", "gprinter", "posiflex", "atpos", "retsol", "everycom", "58mm", "80mm", "kot", "billing"];
    let width = if n.contains("58") { 58 } else { 80 };
    if thermal.iter().any(|k| n.contains(k)) || n.contains("58") || n.contains("80mm") {
        return ("thermal".into(), width);
    }
    if page.iter().any(|k| n.contains(k)) {
        return ("page".into(), 80);
    }
    ("unknown".into(), width)
}

pub fn list_printers() -> Vec<PrinterInfo> {
    let (names, default) = os::printers();
    names
        .into_iter()
        .map(|name| {
            let (kind, width) = guess(&name);
            PrinterInfo { is_default: Some(&name) == default.as_ref(), name, kind, width }
        })
        .collect()
}

/// Sends raw bytes to a printer: "IP:192.168.1.50" (port 9100) or a Windows printer name.
pub fn send(printer: &str, data: &[u8]) -> Res<()> {
    let printer = printer.trim();
    if printer.is_empty() {
        return Err("No printer chosen. Open Settings → Printing.".into());
    }
    if let Some(addr) = printer.strip_prefix("IP:").or_else(|| printer.strip_prefix("ip:")) {
        use std::io::Write;
        use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
        let addr = if addr.contains(':') { addr.to_string() } else { format!("{addr}:9100") };
        let sock: SocketAddr = addr.to_socket_addrs().map_err(|_| format!("Invalid printer address {addr}"))?.next().ok_or("Invalid printer address")?;
        let mut s = TcpStream::connect_timeout(&sock, std::time::Duration::from_secs(3)).map_err(|err| format!("Printer {addr} not reachable: {err}"))?;
        s.set_write_timeout(Some(std::time::Duration::from_secs(5))).ok();
        s.write_all(data).map_err(e)?;
        return Ok(());
    }
    os::send_raw(printer, data)
}

#[derive(Serialize, Debug, Clone, Default)]
pub struct PrintJob {
    pub id: u32,
    pub document: String,
    pub status: String,
    pub pages: u32,
    pub submitted: String,
}

#[derive(Serialize, Debug, Clone, Default)]
pub struct PrinterHealth {
    pub name: String,
    pub port: String,
    pub driver: String,
    pub is_default: bool,
    /// ready | offline | paused | error | busy
    pub state: String,
    /// plain words for each problem Windows reports (paper out, door open…)
    pub problems: Vec<String>,
    pub jobs: Vec<PrintJob>,
}

/// Every printer with its state and waiting jobs (Windows print queue).
pub fn health() -> Vec<PrinterHealth> {
    os::health()
}

/// Removes waiting jobs from a printer's queue (all when `ids` is empty). Returns how many were removed.
pub fn clear_jobs(printer: &str, ids: &[u32]) -> Res<usize> {
    os::clear_jobs(printer, ids)
}

#[cfg(windows)]
mod os {
    use crate::db::Res;
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::Graphics::Printing::*;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    unsafe fn from_wide(p: *const u16) -> String {
        if p.is_null() {
            return String::new();
        }
        let mut len = 0;
        while *p.add(len) != 0 {
            len += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
    }

    pub fn printers() -> (Vec<String>, Option<String>) {
        let mut out = vec![];
        unsafe {
            let flags = PRINTER_ENUM_LOCAL | PRINTER_ENUM_CONNECTIONS;
            let (mut needed, mut count) = (0u32, 0u32);
            EnumPrintersW(flags, std::ptr::null(), 4, std::ptr::null_mut(), 0, &mut needed, &mut count);
            if needed > 0 {
                let mut buf = vec![0u8; needed as usize];
                if EnumPrintersW(flags, std::ptr::null(), 4, buf.as_mut_ptr(), needed, &mut needed, &mut count) != 0 {
                    let info = buf.as_ptr() as *const PRINTER_INFO_4W;
                    for i in 0..count as usize {
                        out.push(from_wide((*info.add(i)).pPrinterName));
                    }
                }
            }
            let mut len = 0u32;
            GetDefaultPrinterW(std::ptr::null_mut(), &mut len);
            let default = if len > 0 {
                let mut b = vec![0u16; len as usize];
                if GetDefaultPrinterW(b.as_mut_ptr(), &mut len) != 0 { Some(from_wide(b.as_ptr())) } else { None }
            } else {
                None
            };
            (out, default)
        }
    }

    const FLAGS: &[(u32, &str)] = &[
        (PRINTER_STATUS_PAUSED, "Paused in Windows"),
        (PRINTER_STATUS_ERROR, "Printer error"),
        (PRINTER_STATUS_PAPER_JAM, "Paper jam"),
        (PRINTER_STATUS_PAPER_OUT, "Out of paper"),
        (PRINTER_STATUS_PAPER_PROBLEM, "Paper problem"),
        (PRINTER_STATUS_OFFLINE, "Offline / not connected"),
        (PRINTER_STATUS_DOOR_OPEN, "Cover open"),
        (PRINTER_STATUS_NOT_AVAILABLE, "Not available"),
        (PRINTER_STATUS_NO_TONER, "No toner / ribbon"),
        (PRINTER_STATUS_OUTPUT_BIN_FULL, "Output tray full"),
        (PRINTER_STATUS_USER_INTERVENTION, "Needs attention"),
        (PRINTER_STATUS_PENDING_DELETION, "Being removed"),
    ];

    pub fn health() -> Vec<super::PrinterHealth> {
        let (names, default) = printers();
        names.into_iter().map(|n| one(&n, default.as_deref() == Some(n.as_str()))).collect()
    }

    fn one(name: &str, is_default: bool) -> super::PrinterHealth {
        let mut out = super::PrinterHealth { name: name.to_string(), is_default, state: "ready".into(), ..Default::default() };
        unsafe {
            let w = wide(name);
            let mut h: HANDLE = std::ptr::null_mut();
            if OpenPrinterW(w.as_ptr(), &mut h, std::ptr::null()) == 0 {
                out.state = "offline".into();
                out.problems.push("Windows cannot open this printer".into());
                return out;
            }
            let mut needed = 0u32;
            GetPrinterW(h, 2, std::ptr::null_mut(), 0, &mut needed);
            if needed > 0 {
                let mut buf = vec![0u8; needed as usize];
                if GetPrinterW(h, 2, buf.as_mut_ptr(), needed, &mut needed) != 0 {
                    let i = &*(buf.as_ptr() as *const PRINTER_INFO_2W);
                    out.port = from_wide(i.pPortName);
                    out.driver = from_wide(i.pDriverName);
                    for (f, label) in FLAGS {
                        if i.Status & f != 0 {
                            out.problems.push((*label).to_string());
                        }
                    }
                    if i.Attributes & PRINTER_ATTRIBUTE_WORK_OFFLINE != 0 {
                        out.problems.push("Set to \"Use printer offline\"".into());
                    }
                }
            }
            let (mut needed, mut count) = (0u32, 0u32);
            EnumJobsW(h, 0, 100, 1, std::ptr::null_mut(), 0, &mut needed, &mut count);
            if needed > 0 {
                let mut buf = vec![0u8; needed as usize];
                if EnumJobsW(h, 0, 100, 1, buf.as_mut_ptr(), needed, &mut needed, &mut count) != 0 {
                    let jobs = buf.as_ptr() as *const JOB_INFO_1W;
                    for k in 0..count as usize {
                        let j = &*jobs.add(k);
                        let st = from_wide(j.pStatus);
                        let flag = j.Status;
                        let status = if !st.is_empty() {
                            st
                        } else if flag & JOB_STATUS_ERROR != 0 {
                            "Error".into()
                        } else if flag & JOB_STATUS_PAUSED != 0 {
                            "Paused".into()
                        } else if flag & JOB_STATUS_PRINTING != 0 {
                            "Printing".into()
                        } else if flag & JOB_STATUS_OFFLINE != 0 {
                            "Printer offline".into()
                        } else if flag & JOB_STATUS_DELETING != 0 {
                            "Removing".into()
                        } else {
                            "Waiting".into()
                        };
                        let t = j.Submitted;
                        out.jobs.push(super::PrintJob {
                            id: j.JobId,
                            document: from_wide(j.pDocument),
                            status,
                            pages: j.TotalPages,
                            submitted: format!("{:04}-{:02}-{:02} {:02}:{:02} UTC", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute),
                        });
                    }
                }
            }
            ClosePrinter(h);
        }
        out.state = if out.problems.iter().any(|p| p.starts_with("Offline") || p.starts_with("Set to") || p.starts_with("Not available")) {
            "offline"
        } else if out.problems.iter().any(|p| p.starts_with("Paused")) {
            "paused"
        } else if !out.problems.is_empty() {
            "error"
        } else if !out.jobs.is_empty() {
            "busy"
        } else {
            "ready"
        }
        .into();
        out
    }

    pub fn clear_jobs(printer: &str, ids: &[u32]) -> Res<usize> {
        let jobs = one(printer, false).jobs;
        let mut n = 0;
        unsafe {
            let w = wide(printer);
            let mut h: HANDLE = std::ptr::null_mut();
            if OpenPrinterW(w.as_ptr(), &mut h, std::ptr::null()) == 0 {
                return Err(format!("Printer \"{printer}\" not found"));
            }
            for j in jobs.iter().filter(|j| ids.is_empty() || ids.contains(&j.id)) {
                if SetJobW(h, j.id, 0, std::ptr::null(), JOB_CONTROL_DELETE) != 0 {
                    n += 1;
                }
            }
            ClosePrinter(h);
        }
        if n == 0 && !jobs.is_empty() {
            return Err("Windows did not allow removing these jobs. Open Windows Settings → Printers and cancel them there.".into());
        }
        Ok(n)
    }

    pub fn send_raw(printer: &str, data: &[u8]) -> Res<()> {
        unsafe {
            let name = wide(printer);
            let mut h: HANDLE = std::ptr::null_mut();
            if OpenPrinterW(name.as_ptr(), &mut h, std::ptr::null()) == 0 {
                return Err(format!("Printer \"{printer}\" not found"));
            }
            let mut doc = wide("HoReCa One");
            let mut dtype = wide("RAW");
            let info = DOC_INFO_1W { pDocName: doc.as_mut_ptr(), pOutputFile: std::ptr::null_mut(), pDatatype: dtype.as_mut_ptr() };
            let result = (|| {
                if StartDocPrinterW(h, 1, &info) == 0 {
                    return Err(format!("Printer \"{printer}\" is not ready"));
                }
                StartPagePrinter(h);
                let mut written = 0u32;
                let ok = WritePrinter(h, data.as_ptr() as *const _, data.len() as u32, &mut written);
                EndPagePrinter(h);
                EndDocPrinter(h);
                if ok == 0 || written as usize != data.len() {
                    return Err(format!("Printer \"{printer}\" did not accept the data"));
                }
                Ok(())
            })();
            ClosePrinter(h);
            result
        }
    }
}

#[cfg(not(windows))]
mod os {
    use crate::db::{e, Res};

    pub fn health() -> Vec<super::PrinterHealth> {
        let (names, _) = printers();
        names.into_iter().map(|n| super::PrinterHealth { name: n, state: "ready".into(), ..Default::default() }).collect()
    }

    pub fn clear_jobs(_printer: &str, _ids: &[u32]) -> Res<usize> {
        Ok(0)
    }

    /// Development on Linux/macOS: CUPS printers if any. Printing writes the data to a file for checking.
    pub fn printers() -> (Vec<String>, Option<String>) {
        let names = std::process::Command::new("lpstat")
            .arg("-e")
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect())
            .unwrap_or_default();
        (names, None)
    }

    pub fn send_raw(printer: &str, data: &[u8]) -> Res<()> {
        let dir = std::env::temp_dir().join("setu-prints");
        std::fs::create_dir_all(&dir).map_err(e)?;
        let safe: String = printer.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
        let path = dir.join(format!("{}-{safe}.bin", chrono::Local::now().format("%H%M%S%3f")));
        std::fs::write(path, data).map_err(e)
    }
}

// ================================================================ document model

#[derive(Debug, Clone)]
pub enum Ln {
    Text { s: String, center: bool, bold: bool, big: bool },
    Pair { l: String, r: String, bold: bool, big: bool },
    Sep,
    Feed(u8),
    Qr(String),
    /// 1-bit raster image (logo): width in dots (multiple of 8), height, packed rows MSB first
    Image { w: u32, h: u32, bits: Vec<u8> },
}

fn t(s: impl Into<String>) -> Ln {
    Ln::Text { s: s.into(), center: false, bold: false, big: false }
}
fn c(s: impl Into<String>, bold: bool, big: bool) -> Ln {
    Ln::Text { s: s.into(), center: true, bold, big }
}
fn pair(l: impl Into<String>, r: impl Into<String>) -> Ln {
    Ln::Pair { l: l.into(), r: r.into(), bold: false, big: false }
}

pub struct Doc {
    pub width: u32,
    pub lines: Vec<Ln>,
    pub cut: bool,
    pub drawer: bool,
}

pub fn cols(width: u32) -> usize {
    if width == 58 { 32 } else { 48 }
}

/// Printers print plain ASCII: ₹ becomes "Rs", other symbols are replaced.
fn ascii(s: &str) -> String {
    s.replace('₹', "Rs.")
        .replace(['−', '–', '—'], "-")
        .replace('×', "x")
        .replace('·', "-")
        .chars()
        .map(|ch| if ch.is_ascii() && !ch.is_ascii_control() { ch } else { '?' })
        .collect()
}

fn wrap(s: &str, w: usize) -> Vec<String> {
    // lines that already fit keep their spacing (item columns)
    if s.chars().count() <= w {
        return vec![s.trim_end().to_string()];
    }
    let mut out = vec![];
    let mut line = String::new();
    for word in s.split_whitespace() {
        let mut word = word.to_string();
        while word.chars().count() > w {
            let head: String = word.chars().take(w).collect();
            word = word.chars().skip(w).collect();
            if !line.is_empty() {
                out.push(std::mem::take(&mut line));
            }
            out.push(head);
        }
        if line.is_empty() {
            line = word;
        } else if line.chars().count() + 1 + word.chars().count() <= w {
            line.push(' ');
            line.push_str(&word);
        } else {
            out.push(std::mem::replace(&mut line, word));
        }
    }
    if !line.is_empty() || out.is_empty() {
        out.push(line);
    }
    out
}

fn pair_text(l: &str, r: &str, w: usize) -> Vec<String> {
    let rl = r.chars().count();
    let room = w.saturating_sub(rl + 1).max(4);
    let mut rows = wrap(l, room);
    let last = rows.pop().unwrap_or_default();
    let pad = w.saturating_sub(last.chars().count() + rl);
    rows.push(format!("{last}{}{r}", " ".repeat(pad.max(1))));
    rows
}

impl Doc {
    /// Plain text, exactly as the paper will look (used for the on-screen preview).
    pub fn preview(&self) -> String {
        let w = cols(self.width);
        let mut out = String::new();
        for ln in &self.lines {
            match ln {
                Ln::Text { s, center, big, .. } => {
                    let ww = if *big && *center { w / 2 } else { w };
                    for row in wrap(&ascii(s), ww) {
                        let row = if *big && *center { row.chars().flat_map(|ch| [ch, ' ']).collect::<String>().trim_end().to_string() } else { row };
                        if *center {
                            let pad = w.saturating_sub(row.chars().count()) / 2;
                            out.push_str(&" ".repeat(pad));
                        }
                        out.push_str(&row);
                        out.push('\n');
                    }
                }
                Ln::Pair { l, r, .. } => {
                    for row in pair_text(&ascii(l), &ascii(r), w) {
                        out.push_str(&row);
                        out.push('\n');
                    }
                }
                Ln::Sep => {
                    out.push_str(&"-".repeat(w));
                    out.push('\n');
                }
                Ln::Feed(n) => out.push_str(&"\n".repeat(*n as usize)),
                Ln::Qr(_) => out.push_str(&format!("{}[ UPI QR ]\n", " ".repeat(w.saturating_sub(10) / 2))),
                Ln::Image { .. } => out.push_str(&format!("{}[ LOGO ]\n", " ".repeat(w.saturating_sub(8) / 2))),
            }
        }
        out
    }

    /// ESC/POS bytes for thermal printers.
    pub fn escpos(&self) -> Vec<u8> {
        let w = cols(self.width);
        let mut b: Vec<u8> = vec![0x1B, 0x40]; // initialise
        let size = |b: &mut Vec<u8>, n: u8| b.extend_from_slice(&[0x1D, 0x21, n]);
        let bold = |b: &mut Vec<u8>, on: bool| b.extend_from_slice(&[0x1B, 0x45, on as u8]);
        let align = |b: &mut Vec<u8>, n: u8| b.extend_from_slice(&[0x1B, 0x61, n]);
        for ln in &self.lines {
            match ln {
                Ln::Text { s, center, bold: bd, big } => {
                    align(&mut b, *center as u8);
                    bold(&mut b, *bd);
                    // big + centred = double width and height (titles); big left = double height only (KOT items)
                    let (sz, ww) = match (*big, *center) {
                        (true, true) => (0x11, w / 2),
                        (true, false) => (0x01, w),
                        _ => (0x00, w),
                    };
                    size(&mut b, sz);
                    for row in wrap(&ascii(s), ww) {
                        b.extend_from_slice(row.as_bytes());
                        b.push(b'\n');
                    }
                    size(&mut b, 0);
                    bold(&mut b, false);
                    align(&mut b, 0);
                }
                Ln::Pair { l, r, bold: bd, big } => {
                    bold(&mut b, *bd);
                    size(&mut b, if *big { 0x01 } else { 0 });
                    for row in pair_text(&ascii(l), &ascii(r), w) {
                        b.extend_from_slice(row.as_bytes());
                        b.push(b'\n');
                    }
                    size(&mut b, 0);
                    bold(&mut b, false);
                }
                Ln::Sep => {
                    b.extend_from_slice("-".repeat(w).as_bytes());
                    b.push(b'\n');
                }
                Ln::Feed(n) => b.extend_from_slice(&[0x1B, 0x64, *n]),
                Ln::Image { w: iw, h: ih, bits } => {
                    // GS v 0: raster bit image, centred
                    let bw = iw / 8;
                    if bw > 0 && *ih > 0 && bits.len() == (bw * ih) as usize {
                        align(&mut b, 1);
                        b.extend_from_slice(&[0x1D, 0x76, 0x30, 0x00, (bw & 0xFF) as u8, (bw >> 8) as u8, (ih & 0xFF) as u8, (ih >> 8) as u8]);
                        b.extend_from_slice(bits);
                        b.push(b'\n');
                        align(&mut b, 0);
                    }
                }
                Ln::Qr(data) => {
                    let d = data.as_bytes();
                    let len = d.len() + 3;
                    align(&mut b, 1);
                    b.extend_from_slice(&[0x1D, 0x28, 0x6B, 0x04, 0x00, 0x31, 0x41, 0x32, 0x00]); // model 2
                    b.extend_from_slice(&[0x1D, 0x28, 0x6B, 0x03, 0x00, 0x31, 0x43, if self.width == 58 { 5 } else { 6 }]); // module size
                    b.extend_from_slice(&[0x1D, 0x28, 0x6B, 0x03, 0x00, 0x31, 0x45, 0x31]); // error correction M
                    b.extend_from_slice(&[0x1D, 0x28, 0x6B, (len % 256) as u8, (len / 256) as u8, 0x31, 0x50, 0x30]);
                    b.extend_from_slice(d);
                    b.extend_from_slice(&[0x1D, 0x28, 0x6B, 0x03, 0x00, 0x31, 0x51, 0x30]); // print
                    b.push(b'\n');
                    align(&mut b, 0);
                }
            }
        }
        b.extend_from_slice(&[0x1B, 0x64, 4]); // feed past the cutter
        if self.cut {
            b.extend_from_slice(&[0x1D, 0x56, 0x42, 0x00]);
        }
        if self.drawer {
            b.extend_from_slice(&[0x1B, 0x70, 0x00, 0x19, 0xFA]);
        }
        b
    }
}

// ================================================================ bill data (shared by thermal and A4)

#[derive(Serialize, Debug, Clone)]
pub struct BillLine {
    #[serde(default)]
    pub item_id: i64,
    pub name: String,
    pub qty: i64,
    pub price: i64,
    pub gst: i64,
    pub amount: i64,
    /// chosen size / add-on ids ("3,7"); the bill edit screen sends them back
    #[serde(default)]
    pub opts: String,
}

#[derive(Serialize, Debug, Clone)]
pub struct GstRow {
    pub rate: i64,
    pub taxable: i64,
    pub tax: i64,
}

#[derive(Serialize, Debug, Clone)]
pub struct BillDetail {
    pub no: String,
    pub created_at: String,
    pub customer: String,
    pub phone: String,
    pub customer_gstin: String,
    pub customer_address: String,
    pub place: String, // "Table T1" / "Room 101" / ""
    pub user: String,
    pub lines: Vec<BillLine>,
    pub subtotal: i64,
    pub discount: i64,
    pub gst: i64,
    pub round_off: i64,
    pub total: i64,
    pub gst_rows: Vec<GstRow>,
    pub payments: Vec<(String, i64)>,
    pub shop: HashMap<String, String>,
    pub mode: String,
    pub source: String,
    pub cancelled: bool,
    /// a wrong bill the owner deleted (kept as a record only)
    #[serde(default)]
    pub deleted: bool,
    pub cancel_reason: String,
    #[serde(default)]
    pub token: i64,
    #[serde(default)]
    pub channel: String,
}

/// Shop settings for a bill, plus `plan_note` = 1 in billing-only mode (the plan or trial ended).
fn shop_for_print(conn: &Connection) -> Res<HashMap<String, String>> {
    let mut s: HashMap<String, String> = db::get_settings(conn)?.into_iter().collect();
    if crate::licence::limited(conn) {
        s.insert("plan_note".into(), "1".into());
    }
    Ok(s)
}

pub fn bill_detail(conn: &Connection, no: &str) -> Res<BillDetail> {
    let (id, created_at, customer, phone, user, subtotal, discount, gst, round_off, total, mode, split): (i64, String, String, String, String, i64, i64, i64, i64, i64, String, i64) = conn
        .query_row(
            "SELECT id, created_at, customer, phone, user, subtotal, discount, gst, round_off, total, mode, split FROM bills WHERE no=?1",
            params![no],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?, r.get(10)?, r.get(11)?)),
        )
        .map_err(|_| format!("Bill {no} not found"))?;
    let (source, cancelled, cancel_reason, token, channel): (String, bool, String, i64, String) = conn
        .query_row("SELECT source, deleted_at IS NOT NULL, cancel_reason, token, channel FROM bills WHERE id=?1", params![id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
        .map_err(|_| format!("Bill {no} not found"))?;
    let mut st = conn.prepare("SELECT name, qty, price, gst, amount, item_id, opts FROM bill_lines WHERE bill_id=?1 ORDER BY id").map_err(e)?;
    let lines: Vec<BillLine> = st
        .query_map(params![id], |r| Ok(BillLine { item_id: r.get(5)?, name: r.get(0)?, qty: r.get(1)?, price: r.get(2)?, gst: r.get(3)?, amount: r.get(4)?, opts: r.get(6)? }))
        .map_err(e)?
        .collect::<Result<_, _>>()
        .map_err(e)?;
    let factor = if subtotal > 0 { (subtotal - discount) as f64 / subtotal as f64 } else { 0.0 };
    let mut rates: Vec<i64> = lines.iter().map(|l| l.gst).collect();
    rates.sort();
    rates.dedup();
    let gst_rows = rates
        .into_iter()
        .map(|rate| {
            let base: i64 = lines.iter().filter(|l| l.gst == rate).map(|l| l.amount).sum();
            let taxable = (base as f64 * factor).round() as i64;
            GstRow { rate, taxable, tax: (taxable as f64 * rate as f64 / 100.0).round() as i64 }
        })
        .collect();
    let payments: Vec<(String, i64)> = if split == 1 {
        let mut st = conn.prepare("SELECT mode, amount FROM bill_payments WHERE bill_id=?1 ORDER BY amount DESC").map_err(e)?;
        let v = st.query_map(params![id], |r| Ok((r.get(0)?, r.get(1)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
        v
    } else {
        vec![(mode.clone(), total)]
    };
    let place: String = conn
        .query_row(
            "SELECT COALESCE((SELECT 'Table ' || t.name FROM hrc_orders o JOIN hrc_tables t ON t.id=o.table_id WHERE o.bill_id=?1 LIMIT 1),
                             (SELECT 'Room ' || r.no FROM hrc_stays s JOIN hrc_rooms r ON r.id=s.room_id WHERE s.bill_id=?1 LIMIT 1), '')",
            params![id],
            |r| r.get(0),
        )
        .map_err(e)?;
    let (customer_gstin, customer_address): (String, String) = conn
        // a company (no mobile) is kept under its name
        .query_row("SELECT gstin, address FROM customers WHERE phone = CASE WHEN ?1 != '' THEN ?1 ELSE ?2 END", params![phone, db::name_key(&customer)], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap_or_default();
    let deleted: bool = conn.query_row("SELECT hidden=1 FROM bills WHERE id=?1", params![id], |r| r.get(0)).unwrap_or(false);
    Ok(BillDetail {
        deleted,
        no: no.into(),
        created_at,
        customer,
        phone,
        customer_gstin,
        customer_address,
        place,
        user,
        lines,
        subtotal,
        discount,
        gst,
        round_off,
        total,
        gst_rows,
        payments,
        shop: shop_for_print(conn)?.into_iter().filter(|(k, _)| !k.starts_with("wa_") && k != "bill_seq" && k != "kot_seq").collect(),
        mode: mode.clone(),
        source,
        cancelled,
        cancel_reason,
        token,
        channel,
    })
}

/// Pre-bill for a running table: what the guest will pay, printed before payment. Nothing is saved.
pub fn order_detail(conn: &Connection, order_id: i64, discount: i64) -> Res<BillDetail> {
    let o = crate::horeca::get_order(conn, order_id)?;
    if o.lines.is_empty() {
        return Err("The order has no items".into());
    }
    let mut merged: Vec<BillLine> = vec![];
    for l in &o.lines {
        match merged.iter_mut().find(|m| m.name == l.name && m.price == l.price) {
            Some(m) => {
                m.qty += l.qty;
                m.amount += l.price * l.qty;
            }
            None => merged.push(BillLine { item_id: l.item_id, name: l.name.clone(), qty: l.qty, price: l.price, gst: l.gst, amount: l.price * l.qty, opts: l.opts.clone() }),
        }
    }
    let t = db::compute_totals(&merged.iter().map(|l| (l.price, l.qty, l.gst)).collect::<Vec<_>>(), discount);
    let factor = if t.subtotal > 0 { (t.subtotal - t.discount) as f64 / t.subtotal as f64 } else { 0.0 };
    let mut rates: Vec<i64> = merged.iter().map(|l| l.gst).collect();
    rates.sort();
    rates.dedup();
    let gst_rows = rates
        .into_iter()
        .map(|rate| {
            let taxable = (merged.iter().filter(|l| l.gst == rate).map(|l| l.amount).sum::<i64>() as f64 * factor).round() as i64;
            GstRow { rate, taxable, tax: (taxable as f64 * rate as f64 / 100.0).round() as i64 }
        })
        .collect();
    Ok(BillDetail {
        no: "PRE-BILL".into(),
        created_at: db::now_iso(),
        customer: if o.customer.is_empty() { "Walk-in Customer".into() } else { o.customer },
        phone: crate::db::phone10(&o.phone),
        customer_gstin: String::new(),
        customer_address: String::new(),
        place: o.table.map(|t| format!("Table {t}")).or(o.room.map(|r| format!("Room {r}"))).unwrap_or_default(),
        user: db::current_user(),
        lines: merged,
        subtotal: t.subtotal,
        discount: t.discount,
        gst: t.gst,
        round_off: t.round_off,
        total: t.total,
        gst_rows,
        payments: vec![],
        shop: shop_for_print(conn)?,
        mode: String::new(),
        source: "table".into(),
        cancelled: false,
        deleted: false,
        cancel_reason: String::new(),
        token: 0,
        channel: String::new(),
    })
}

pub fn order_job(conn: &Connection, order_id: i64, discount: i64) -> Res<(String, Vec<u8>, usize)> {
    let d = order_detail(conn, order_id, discount)?;
    let printer = d.shop.get("print_bill_printer").cloned().unwrap_or_default();
    Ok((printer, bill_doc(&d).escpos(), 1))
}

fn on(s: &HashMap<String, String>, key: &str, default: bool) -> bool {
    s.get(key).map(|v| v == "1").unwrap_or(default)
}

fn width_of(s: &HashMap<String, String>, key: &str) -> u32 {
    if s.get(key).map(String::as_str) == Some("58") { 58 } else { 80 }
}

fn pay_name(m: &str) -> &str {
    if m == "Credit" { "Due" } else { m }
}

/// The business logo for thermal bills (Settings → Business), when it is set and turned on.
fn logo(s: &HashMap<String, String>, width: u32) -> Option<Ln> {
    if !on(s, "print_logo", true) {
        return None;
    }
    let w: u32 = s.get("logo_raster_w")?.parse().ok()?;
    let h: u32 = s.get("logo_raster_h")?.parse().ok()?;
    let bits = hex::decode(s.get("logo_raster")?).ok()?;
    let max = if width == 58 { 384 } else { 576 };
    if w == 0 || w % 8 != 0 || w > max || h == 0 || h > 400 || bits.len() != (w / 8 * h) as usize {
        return None;
    }
    Some(Ln::Image { w, h, bits })
}

pub fn bill_doc(d: &BillDetail) -> Doc {
    let s = &d.shop;
    let width = width_of(s, "print_bill_width");
    let w = cols(width);
    let mut l = vec![];
    if let Some(img) = logo(s, width) {
        l.push(img);
    }
    l.push(c(s.get("shop_name").cloned().unwrap_or_default(), true, true));
    if let Some(a) = s.get("address").filter(|a| !a.trim().is_empty()) {
        l.push(c(a.trim(), false, false));
    }
    if let Some(p) = s.get("phone").filter(|p| !p.trim().is_empty()) {
        l.push(c(format!("Ph: {}", p.trim()), false, false));
    }
    for h in s.get("print_header").map(String::as_str).unwrap_or("").lines().filter(|x| !x.trim().is_empty()) {
        l.push(c(h.trim(), false, false));
    }
    if let Some(g) = s.get("gstin").filter(|g| !g.is_empty()) {
        l.push(c(format!("GSTIN: {g}"), false, false));
    }
    if let Some(f) = s.get("fssai").filter(|g| !g.trim().is_empty()) {
        l.push(c(format!("FSSAI Lic. No: {}", f.trim()), false, false));
    }
    let pre = d.no == "PRE-BILL";
    l.push(c(if pre { "PRE-BILL (NOT PAID)" } else if s.get("gstin").map(|g| !g.is_empty()).unwrap_or(false) { "TAX INVOICE" } else { "BILL" }, true, false));
    if d.token > 0 {
        l.push(c(format!("TOKEN {}", d.token), true, true));
    }
    if !d.channel.is_empty() {
        l.push(c(format!("{} ORDER", d.channel.to_uppercase()), true, false));
    }
    l.push(Ln::Sep);
    let when = format!("{} {}", &d.created_at[8..10], &d.created_at[11..16]);
    let date = format!("{}-{}-{}", &d.created_at[8..10], &d.created_at[5..7], &d.created_at[..4]);
    l.push(pair(if pre { "Please check and pay".to_string() } else { format!("Bill: {}", d.no) }, date));
    let _ = when;
    l.push(pair(if d.place.is_empty() { "Counter".to_string() } else { d.place.clone() }, format!("Time: {}", &d.created_at[11..16])));
    if d.customer != "Walk-in Customer" || !d.phone.is_empty() {
        l.push(t(format!("Customer: {}{}", d.customer, if d.phone.is_empty() { String::new() } else { format!(" ({})", d.phone) })));
    }
    if !d.customer_gstin.is_empty() {
        l.push(t(format!("Cust. GSTIN: {}", d.customer_gstin)));
    }
    if !d.user.is_empty() && on(s, "print_show_cashier", true) {
        l.push(t(format!("Cashier: {}", d.user)));
    }
    l.push(Ln::Sep);
    if w >= 48 {
        l.push(t(format!("{:<24}{:>5}{:>9}{:>10}", "Item", "Qty", "Rate", "Amount")));
        l.push(Ln::Sep);
        for x in &d.lines {
            let name = wrap(&ascii(&x.name), 23);
            for (i, part) in name.iter().enumerate() {
                if i + 1 == name.len() {
                    l.push(t(format!("{:<24}{:>5}{:>9}{:>10}", part, x.qty, money(x.price), money(x.amount))));
                } else {
                    l.push(t(part.clone()));
                }
            }
        }
    } else {
        for x in &d.lines {
            l.push(t(x.name.clone()));
            l.push(pair(format!("  {} x {}", x.qty, money(x.price)), money(x.amount)));
        }
    }
    l.push(Ln::Sep);
    let items: i64 = d.lines.iter().map(|x| x.qty).sum();
    l.push(pair(format!("Subtotal ({items} items)"), money(d.subtotal)));
    if d.discount > 0 {
        l.push(pair("Discount", format!("-{}", money(d.discount))));
    }
    if on(s, "print_gst_breakup", true) {
        for g in d.gst_rows.iter().filter(|g| g.rate > 0) {
            let half = g.rate as f64 / 2.0;
            let h1 = g.tax / 2;
            l.push(pair(format!("CGST {half}% on {}", money(g.taxable)), money(h1)));
            l.push(pair(format!("SGST {half}%"), money(g.tax - h1)));
        }
    } else if d.gst > 0 {
        l.push(pair("GST", money(d.gst)));
    }
    if d.round_off != 0 {
        l.push(pair("Round off", money(d.round_off)));
    }
    l.push(Ln::Pair { l: "TOTAL".into(), r: format!("Rs.{}", rupees(d.total)), bold: true, big: true });
    l.push(Ln::Sep);
    if d.payments.len() > 1 {
        for (m, a) in &d.payments {
            l.push(pair(format!("Paid by {}", pay_name(m)), money(*a)));
        }
    } else if let Some((m, _)) = d.payments.first() {
        l.push(t(format!("Payment: {}", pay_name(m))));
    }
    let upi = s.get("upi_id").map(|u| u.trim().to_string()).unwrap_or_default();
    let unpaid_upi = pre || d.payments.iter().any(|(m, _)| m == "UPI");
    if on(s, "print_upi_qr", false) && !upi.is_empty() && (unpaid_upi || on(s, "print_upi_always", false)) {
        let amount = d.payments.iter().find(|(m, _)| m == "UPI").map(|(_, a)| *a).unwrap_or(d.total);
        let pn: String = s.get("shop_name").cloned().unwrap_or_default().chars().filter(|ch| ch.is_ascii_alphanumeric() || *ch == ' ').collect();
        l.push(Ln::Feed(1));
        l.push(Ln::Qr(format!("upi://pay?pa={upi}&pn={}&am={:.2}&cu=INR&tn={}", pn.replace(' ', "%20"), amount as f64 / 100.0, d.no)));
        l.push(c(format!("Scan to pay Rs.{} by UPI", rupees(amount)), false, false));
    }
    let footer = s.get("print_footer").cloned().unwrap_or_else(|| "Thank you! Please visit again.".into());
    for f in footer.lines().filter(|x| !x.trim().is_empty()) {
        l.push(c(f.trim(), false, false));
    }
    if s.get("plan_note").map(String::as_str) == Some("1") {
        l.push(c("Plan expired - HoReCa One", false, false));
    }
    let cash = d.payments.iter().any(|(m, _)| m == "Cash");
    Doc { width, lines: l, cut: on(s, "print_cut", true), drawer: cash && on(s, "print_drawer", false) }
}

fn money(p: i64) -> String {
    format!("{:.2}", p as f64 / 100.0)
}

// ================================================================ KOT

/// A KOT's place, time, lines with their kitchen station, and whether a guest ordered it by QR.
type KotRows = (String, String, Vec<(String, i64, String, String)>, bool);

fn kot_rows(conn: &Connection, kot_no: i64) -> Res<KotRows> {
    let found: Option<(i64, String)> = conn
        .query_row("SELECT order_id, created_at FROM hrc_kots WHERE no=?1 ORDER BY id DESC LIMIT 1", params![kot_no], |r| Ok((r.get(0)?, r.get(1)?)))
        .ok();
    let Some((order_id, created_at)) = found else {
        // counter KOT: only in the KOT register
        let (place, at, items, lines): (String, String, String, String) = conn
            .query_row("SELECT place, created_at, items, lines FROM kot_log WHERE no=?1 ORDER BY id DESC LIMIT 1", params![kot_no], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .map_err(|_| format!("KOT #{kot_no} not found"))?;
        let rows = crate::horeca::kot_log_lines(&items, &lines).into_iter().map(|l| (l.name, l.qty, l.note, l.station)).collect();
        return Ok((place, at, rows, false));
    };
    let place = crate::horeca::order_label(conn, order_id)?;
    let sts = crate::horeca::stations(&db::get_settings(conn)?);
    let mut st = conn
        .prepare("SELECT l.name, l.qty, l.note, l.source, l.item_id FROM hrc_order_lines l JOIN hrc_kots k ON k.id=l.kot_id WHERE k.no=?1 AND l.void=0 ORDER BY l.id")
        .map_err(e)?;
    let rows: Vec<(String, i64, String, String, i64)> = st.query_map(params![kot_no], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    let qr = rows.iter().any(|r| r.3 == "qr");
    let rows = rows
        .into_iter()
        .map(|r| {
            let note = crate::horeca::kitchen_note(conn, r.4, &r.2);
            (r.0, r.1, note, crate::horeca::station_of(conn, &sts, r.4))
        })
        .collect();
    Ok((place, created_at, rows, qr))
}

/// The whole KOT on one slip (preview, reprint when no stations are set).
pub fn kot_doc(conn: &Connection, kot_no: i64) -> Res<Doc> {
    let s = db::get_settings(conn)?;
    let (place, at, rows, qr) = kot_rows(conn, kot_no)?;
    let rows: Vec<(String, i64, String)> = rows.into_iter().map(|r| (r.0, r.1, r.2)).collect();
    Ok(kot_lines_doc(&s, kot_no, &place, &at, &rows, qr))
}

/// Print jobs of a KOT: one slip per kitchen station, each on that station's printer
/// (the KOT printer when the station has none). Without stations: one slip, as always.
pub fn kot_jobs(conn: &Connection, kot_no: i64) -> Res<Vec<(String, Vec<u8>, usize)>> {
    let s = db::get_settings(conn)?;
    let (main_printer, copies) = kot_printer(&s);
    // kitchen stations (a KOT per counter) are part of the "kitchen" plan feature; otherwise one KOT
    let sts = if crate::licence::on(conn, "kitchen") { crate::horeca::stations(&s) } else { vec![] };
    let (place, at, rows, qr) = kot_rows(conn, kot_no)?;
    if sts.is_empty() {
        let rows: Vec<(String, i64, String)> = rows.into_iter().map(|r| (r.0, r.1, r.2)).collect();
        return Ok(vec![(main_printer, kot_lines_doc(&s, kot_no, &place, &at, &rows, qr).escpos(), copies)]);
    }
    let mut order: Vec<String> = vec![];
    for r in &rows {
        if !order.contains(&r.3) {
            order.push(r.3.clone());
        }
    }
    let mut jobs = vec![];
    for station in order {
        let part: Vec<(String, i64, String)> = rows.iter().filter(|r| r.3 == station).map(|r| (r.0.clone(), r.1, r.2.clone())).collect();
        let printer = sts.iter().find(|x| x.name.trim() == station).map(|x| x.printer.clone()).filter(|p| !p.is_empty()).unwrap_or_else(|| main_printer.clone());
        let title = format!("{place} · {}", station.to_uppercase());
        jobs.push((printer, kot_lines_doc(&s, kot_no, &title, &at, &part, qr).escpos(), copies));
    }
    Ok(jobs)
}

/// KOT layout shared by table, room and counter orders.
pub fn kot_lines_doc(s: &HashMap<String, String>, kot_no: i64, place: &str, created_at: &str, rows: &[(String, i64, String)], qr: bool) -> Doc {
    // KOT on the bill printer ("same as bill printer") uses the bill printer's paper width
    let same = s.get("print_kot_printer").map(|p| p.is_empty()).unwrap_or(true);
    let width = width_of(s, if same { "print_bill_width" } else { "print_kot_width" });
    let big = on(s, "print_kot_big", true);
    let mut l = vec![c(format!("KOT #{kot_no}"), true, true), c(place, true, true)];
    l.push(pair(format!("{}-{}-{}", &created_at[8..10], &created_at[5..7], &created_at[..4]), format!("Time: {}", &created_at[11..16])));
    let user = db::current_user();
    if !user.is_empty() {
        l.push(t(format!("By: {user}")));
    }
    if qr {
        l.push(t("Ordered by guest (QR)"));
    }
    l.push(Ln::Sep);
    for (name, qty, note) in rows {
        l.push(Ln::Text { s: format!("{qty} x {name}"), center: false, bold: true, big });
        if !note.is_empty() {
            l.push(t(format!("   >> {note}")));
        }
    }
    l.push(Ln::Sep);
    l.push(t(format!("{} items", rows.iter().map(|r| r.1).sum::<i64>())));
    Doc { width, lines: l, cut: on(s, "print_cut", true), drawer: false }
}

pub fn test_doc(conn: &Connection, width: u32) -> Res<Doc> {
    let s = db::get_settings(conn)?;
    let w = cols(width);
    let mut l = vec![c(s.get("shop_name").cloned().unwrap_or_else(|| "HoReCa One".into()), true, true), c(format!("Test print - {width} mm paper"), false, false), Ln::Sep];
    l.push(t(format!("{w} characters per line:")));
    l.push(t("1234567890".repeat(5).chars().take(w).collect::<String>()));
    l.push(pair("Left text", "Right"));
    l.push(Ln::Text { s: "Bold text".into(), center: false, bold: true, big: false });
    l.push(Ln::Text { s: "Large text (KOT)".into(), center: false, bold: true, big: true });
    l.push(Ln::Sep);
    l.push(c("If every line fits, the paper width is right.", false, false));
    Ok(Doc { width, lines: l, cut: on(&s, "print_cut", true), drawer: false })
}

fn copies(s: &HashMap<String, String>, key: &str) -> usize {
    s.get(key).and_then(|v| v.parse().ok()).unwrap_or(1usize).clamp(1, 5)
}

/// Builds the bill print job (printer, bytes, copies) while the database is locked; sending happens after.
pub fn bill_job(conn: &Connection, no: &str) -> Res<(String, Vec<u8>, usize)> {
    let d = bill_detail(conn, no)?;
    let printer = d.shop.get("print_bill_printer").cloned().unwrap_or_default();
    let n = copies(&d.shop, "print_bill_copies");
    Ok((printer, bill_doc(&d).escpos(), n))
}

/// Printer and copies for KOTs (falls back to the bill printer).
pub fn kot_printer(s: &HashMap<String, String>) -> (String, usize) {
    let printer = s.get("print_kot_printer").filter(|p| !p.is_empty()).or_else(|| s.get("print_bill_printer")).cloned().unwrap_or_default();
    (printer, copies(s, "print_kot_copies"))
}

pub fn run_job(job: (String, Vec<u8>, usize)) -> Res<()> {
    let (printer, bytes, n) = job;
    for _ in 0..n {
        send(&printer, &bytes)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guesses_printers() {
        assert_eq!(guess("XP-58IIH"), ("thermal".into(), 58));
        assert_eq!(guess("TVS RP 3160 GOLD"), ("thermal".into(), 80));
        assert_eq!(guess("EPSON TM-T82 Receipt"), ("thermal".into(), 80));
        assert_eq!(guess("Microsoft Print to PDF").0, "page");
        assert_eq!(guess("HP LaserJet M1005").0, "page");
    }

    #[test]
    fn bill_receipt_fits_paper() {
        let mut c = Connection::open_in_memory().unwrap();
        db::migrate_for_tests(&c);
        crate::horeca::seed(&mut c, false).unwrap();
        c.execute("INSERT INTO settings(key,value) VALUES ('shop_name','Cafe Aroma'),('gstin','09ABCDE1234F1Z5'),('upi_id','aroma@upi'),('print_upi_qr','1')", []).unwrap();
        let id: i64 = c.query_row("SELECT id FROM items WHERE kind='menu' ORDER BY id LIMIT 1", [], |r| r.get(0)).unwrap();
        let b = db::save_bill(
            &mut c,
            db::NewBill {
                redeem: 0,
                customer: "Asha".into(),
                phone: Some("9000000001".into()),
                mode: "Cash".into(),
                discount: 1000,
                lines: vec![db::NewLine { item_id: id, qty: 3, opts: vec![] }],
                whatsapp: None, split: vec![db::Pay { mode: "Cash".into(), amount: 99_999 }, db::Pay { mode: "UPI".into(), amount: 0 }], channel: None, day: None },
        );
        // split must match the total: compute the real total and retry
        assert!(b.is_err()); // cash part alone is more than the bill
        let d0 = {
            let price: i64 = c.query_row("SELECT price FROM items WHERE id=?1", params![id], |r| r.get(0)).unwrap();
            db::compute_totals(&[(price, 3, 5)], 1000).total
        };
        let b = db::save_bill(
            &mut c,
            db::NewBill {
                redeem: 0,
                customer: "Asha".into(),
                phone: Some("9000000001".into()),
                mode: "Cash".into(),
                discount: 1000,
                lines: vec![db::NewLine { item_id: id, qty: 3, opts: vec![] }],
                whatsapp: None, split: vec![db::Pay { mode: "Cash".into(), amount: 2000 }, db::Pay { mode: "UPI".into(), amount: d0 - 2000 }], channel: None, day: None },
        )
        .unwrap();
        for width in ["58", "80"] {
            c.execute("INSERT INTO settings(key,value) VALUES ('print_bill_width',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![width]).unwrap();
            let d = bill_detail(&c, &b.no).unwrap();
            let doc = bill_doc(&d);
            let p = doc.preview();
            let w = cols(doc.width);
            assert!(p.lines().all(|l| l.chars().count() <= w), "{p}");
            assert!(p.contains("TOTAL") && p.contains("Paid by UPI") && p.contains("CGST 2.5%"), "{p}");
            let bytes = doc.escpos();
            assert!(bytes.windows(3).any(|x| x == [0x1D, 0x28, 0x6B])); // UPI QR present
        }
    }
}
