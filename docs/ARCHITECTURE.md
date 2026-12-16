# Architecture — the building's plan

Last updated: 16 Dec 2026 (HoReCa One 0.9.0, phone app 2.0 native)

## 1. The parts

```
                 ┌─────────────────────────── Shop (Wi-Fi) ───────────────────────────┐
                 │                                                                   │
  Thermal / A4 ◄─┤  HoReCa One desktop (Windows, Tauri)                              │
  printers       │   • React screens (src/)  ◄─IPC─►  Rust core (src-tauri/src/)      │
                 │   • SQLite database (one file, all data)                          │
  WhatsApp ◄─────┤   • WhatsApp bridge (separate program, Baileys)                   │
                 │   • LAN server :8787  ── /m (phone app) · /t (guest QR) · /a (attendance)
                 │            ▲                         ▲                             │
                 │   Staff / owner phones          Guests' phones (shop Wi-Fi)        │
                 └────────────┼─────────────────────────┼─────────────────────────────┘
                              │ internet (HTTPS)        │
                 ┌────────────▼─────────────────────────▼────────────┐
                 │  HoReCa One cloud — Cloudflare Worker `setu-cloud` │
                 │  (repo hotel-erp, folder cloud/; one Durable        │
                 │   Object per hotel)                                 │
                 │  • bill sync · Google Drive backup                  │
                 │  • cloud QR relay (/o/…)  · phone relay (/m/…)       │
                 │  • owner view (/r/…) · PC-off owner app + APP bills │
                 └─────────────────────────────────────────────────────┘
```

| Part | Where | Job |
| --- | --- | --- |
| Desktop app | `src/` (React) + `src-tauri/` (Rust) | The register. Billing, tables, KOT, rooms, stock, staff, reports, settings. Works fully offline |
| Database | SQLite file in `%APPDATA%\in.setu.business\` | All data. Money in paise. Daily backups |
| LAN server | `src-tauri/src/lan.rs` + `mobile.rs` (axum, port 8787) | Phone app, guest QR ordering and staff attendance on the shop Wi-Fi |
| Phone app | `android/` (native Android, Kotlin + Compose) and `src-tauri/src/mobile.html` (browser page, same API) | One app for owner and staff; role decides what shows. Both call `/m/api/*` on the Wi-Fi or `/api/relay/m/*` through the cloud |
| WhatsApp bridge | `whatsapp-bridge/` (built to a single exe) | Sends bills, Day Book and reports from the shop's own WhatsApp number |
| Cloud | repo `hotel-erp`, `cloud/src/worker.js` | Sync, backups, and every "over the internet" feature |
| Printers | Windows printer queue (RAW) or network IP:9100 | Bills, KOTs, A4 invoices |

## 2. Main flows

- **Billing (counter or table):** screen → Rust command → SQLite transaction (bill + lines + stock + due) →
  print job → optional WhatsApp → bill waits in the sync queue → cloud.
- **Phone on Wi-Fi:** phone → `http://<pc>:8787/m` → same Rust functions as the desktop, run as the phone's user.
- **Phone over the internet:** phone → cloud `/m/<HOTEL>` → the cloud holds the call → the PC, which long-polls the
  cloud (`relay.rs` `start_phone`), runs it on its own LAN server and returns the answer.
- **Shop PC off:** the cloud serves the last phone page in PC-off mode; owner / manager phones (token hashes sent by
  the PC) see the last numbers and make bills in the APP series; the PC adds them when it is back
  (`relay.rs` `pull_app_bills`, `db::import_app_bill`).
- **Guest QR:** Wi-Fi: `/t/<token>` on the PC. Internet: cloud `/o/<HOTEL>/<token>`; the PC publishes the menu and
  pulls orders and calls every 8 s.
- **Owner read-only page:** cloud `/r/<HOTEL>` with a private key in the link; the PC sends a snapshot.

## 3. Background threads on the PC

| Thread | Code | Every |
| --- | --- | --- |
| Scheduler: daily backup, extra backup folder, automatic Day Book on WhatsApp | `lib.rs` `start_scheduler` | 60 s check |
| Cloud sync of bills | `cloud.rs` | `cloud_every` minutes (default 2) |
| Cloud QR relay + owner snapshot + app bills | `relay.rs` `start` | 8 s (30 s when idle); owner part about every 24 s |
| Phone over the internet | `relay.rs` `start_phone` | long-poll, up to 20 s per wait |
| WhatsApp outbox | `wa.rs` `start_outbox_worker` | continuous queue |
| LAN server | `lib.rs` `start_lan` | always (restaurant / hotel editions) |

## 4. Principles that shape everything

1. Offline first: the PC never waits for the internet; the cloud is a helper.
2. One source of truth: the PC database. The cloud keeps copies, snapshots and waiting items only.
3. Prices and totals are always computed from the database, never trusted from a screen or a phone.
4. Nothing is really deleted: cancelled / deleted bills stay as records.
5. The design is frozen (`../DESIGN.md`).
