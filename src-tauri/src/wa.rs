//! Runs the WhatsApp bridge (a separate program shipped next to Setu.exe) and sends the outbox through it.

use crate::db;
use rusqlite::Connection;
use serde::Serialize;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Serialize, Clone, Debug, Default)]
pub struct WaStatus {
    pub available: bool, // bridge program is installed
    pub running: bool,
    pub state: String, // off | connecting | qr | open | logged_out | error
    pub qr: Option<String>,
    pub me: Option<String>,
    pub error: Option<String>,
}

pub struct WaBridge {
    exe: Option<PathBuf>,
    auth_dir: PathBuf,
    status: Mutex<WaStatus>,
    stdin: Mutex<Option<ChildStdin>>,
    child: Mutex<Option<Child>>,
    pending: Mutex<HashMap<u64, Sender<Result<(), String>>>>,
    next_id: AtomicU64,
    wanted: AtomicBool,
}

impl WaBridge {
    pub fn new(auth_dir: PathBuf) -> Arc<Self> {
        let name = if cfg!(windows) { "wa-bridge.exe" } else { "wa-bridge" };
        let exe = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join(name))).filter(|p| p.exists());
        let available = exe.is_some();
        Arc::new(Self {
            exe,
            auth_dir,
            status: Mutex::new(WaStatus { available, state: "off".into(), ..Default::default() }),
            stdin: Mutex::new(None),
            child: Mutex::new(None),
            pending: Mutex::new(HashMap::new()),
            next_id: AtomicU64::new(1),
            wanted: AtomicBool::new(false),
        })
    }

    pub fn status(&self) -> WaStatus {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }

    fn set(&self, f: impl FnOnce(&mut WaStatus)) {
        if let Ok(mut s) = self.status.lock() {
            f(&mut s);
        }
    }

    /// Starts the bridge and keeps it running (restarts after a crash) until `stop`.
    pub fn start(self: &Arc<Self>) {
        let Some(exe) = self.exe.clone() else {
            self.set(|s| s.error = Some("WhatsApp engine is not installed".into()));
            return;
        };
        if self.wanted.swap(true, Ordering::SeqCst) {
            return; // already running
        }
        let me = Arc::clone(self);
        std::thread::spawn(move || {
            while me.wanted.load(Ordering::SeqCst) {
                me.run_once(&exe);
                if me.wanted.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_secs(5));
                }
            }
            me.set(|s| {
                s.running = false;
                s.state = "off".into();
                s.qr = None;
            });
        });
    }

    fn run_once(&self, exe: &PathBuf) {
        let _ = std::fs::create_dir_all(&self.auth_dir);
        let mut cmd = Command::new(exe);
        cmd.arg("--auth").arg(&self.auth_dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(err) => {
                self.set(|s| {
                    s.state = "error".into();
                    s.error = Some(err.to_string());
                });
                return;
            }
        };
        let stdout = child.stdout.take();
        *self.stdin.lock().unwrap() = child.stdin.take();
        *self.child.lock().unwrap() = Some(child);
        self.set(|s| {
            s.running = true;
            s.state = "connecting".into();
            s.error = None;
        });
        if let Some(out) = stdout {
            for line in BufReader::new(out).lines() {
                let Ok(line) = line else { break };
                let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else { continue };
                if let Some(id) = v.get("id").and_then(|x| x.as_u64()) {
                    let ok = v.get("ok").and_then(|x| x.as_bool()).unwrap_or(false);
                    let err = v.get("error").and_then(|x| x.as_str()).unwrap_or("send failed").to_string();
                    if let Some(tx) = self.pending.lock().unwrap().remove(&id) {
                        let _ = tx.send(if ok { Ok(()) } else { Err(err) });
                    }
                    continue;
                }
                match v.get("event").and_then(|x| x.as_str()) {
                    Some("qr") => self.set(|s| {
                        s.state = "qr".into();
                        s.qr = v.get("qr").and_then(|x| x.as_str()).map(String::from);
                    }),
                    Some("status") => {
                        let st = v.get("state").and_then(|x| x.as_str()).unwrap_or("connecting").to_string();
                        self.set(|s| {
                            if st != "connecting" || s.state != "qr" {
                                s.state = st.clone();
                            }
                            if st == "open" {
                                s.qr = None;
                                s.me = v.get("me").and_then(|x| x.as_str()).map(String::from);
                                s.error = None;
                            }
                            if st == "logged_out" {
                                s.me = None;
                            }
                            if let Some(e) = v.get("error").and_then(|x| x.as_str()).filter(|e| !e.is_empty()) {
                                s.error = Some(e.to_string());
                            }
                        });
                    }
                    _ => {}
                }
            }
        }
        // bridge exited
        *self.stdin.lock().unwrap() = None;
        if let Some(mut c) = self.child.lock().unwrap().take() {
            let _ = c.wait();
        }
        for (_, tx) in self.pending.lock().unwrap().drain() {
            let _ = tx.send(Err("WhatsApp engine stopped".into()));
        }
        self.set(|s| {
            s.running = false;
            if s.state != "logged_out" {
                s.state = "connecting".into();
            }
        });
    }

    pub fn stop(&self) {
        self.wanted.store(false, Ordering::SeqCst);
        *self.stdin.lock().unwrap() = None; // closing stdin makes the bridge exit
        if let Some(mut c) = self.child.lock().unwrap().take() {
            let _ = c.kill();
        }
    }

    fn write(&self, v: serde_json::Value) -> Result<(), String> {
        let mut g = self.stdin.lock().map_err(|e| e.to_string())?;
        let w = g.as_mut().ok_or("WhatsApp is not running")?;
        writeln!(w, "{v}").and_then(|_| w.flush()).map_err(|e| e.to_string())
    }

    pub fn send(&self, to: &str, text: &str) -> Result<(), String> {
        self.send_file(to, text, "")
    }

    /// Sends text, or a file (as a document with the text as caption) when `file` is a path.
    pub fn send_file(&self, to: &str, text: &str, file: &str) -> Result<(), String> {
        if self.status().state != "open" {
            return Err("WhatsApp is not connected".into());
        }
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = channel();
        self.pending.lock().unwrap().insert(id, tx);
        if let Err(e) = self.write(serde_json::json!({"id": id, "cmd": "send", "to": to, "text": text, "file": file})) {
            self.pending.lock().unwrap().remove(&id);
            return Err(e);
        }
        rx.recv_timeout(Duration::from_secs(45)).unwrap_or_else(|_| {
            self.pending.lock().unwrap().remove(&id);
            Err("WhatsApp did not answer in time".into())
        })
    }

    pub fn logout(&self) -> Result<(), String> {
        self.write(serde_json::json!({"cmd": "logout"}))
    }
}

/// Background worker: every few seconds sends pending outbox messages when WhatsApp is connected.
pub fn start_outbox_worker(db: Arc<Mutex<Connection>>, wa: Arc<WaBridge>) {
    let mut tick = 0u32;
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(6));
        if wa.status().state != "open" {
            continue;
        }
        // booking reminders, about once a minute (10 rounds of 6 s)
        tick = (tick + 1) % 10;
        if tick == 1 {
            if let Ok(c) = db.lock() {
                if let Err(m) = crate::biz::queue_reminders(&c) {
                    db::log_error(&c, "booking reminder", &m, "");
                }
                if let Err(m) = crate::auto::daily(&c) {
                    db::log_error(&c, "greetings", &m, "");
                }
                if let Err(m) = crate::auto::send_due_feedback(&c) {
                    if m != "No internet" && m != "cloud off" {
                        db::log_error(&c, "feedback link", &m, "");
                    }
                }
            }
        }
        let batch = match db.lock() {
            Ok(c) => db::wa_pending(&c, 10).unwrap_or_default(),
            Err(_) => continue,
        };
        for m in batch {
            let r = wa.send_file(&m.to_number, &m.body, &m.file);
            if let Ok(c) = db.lock() {
                let _ = db::wa_mark(&c, m.id, r.is_ok(), r.as_ref().err().map(String::as_str).unwrap_or(""));
            }
            std::thread::sleep(Duration::from_millis(1500)); // gentle pace to avoid looking like spam
        }
    });
}
