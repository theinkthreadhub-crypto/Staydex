# Backend — electricity and water inside the walls

Last updated: 11 Dec 2026

Rust (Tauri 2) in `src-tauri/src/`. Every screen action is a Tauri command in `lib.rs`; the work is done in the
modules below. One SQLite connection behind a mutex for commands; background threads open their own connection.

| Module | Job |
| --- | --- |
| `lib.rs` | App start, single-instance lock, all Tauri commands (`generate_handler!`), scheduler, `printed_on` (print + print log) |
| `db.rs` | Schema and migrations, settings, items, bills (`insert_bill`, `save_bill`, `compute_totals`, bill numbers, cancel / delete / edit), backups, audit log, error log, WhatsApp outbox, app-bill import |
| `horeca.rs` | Tables, orders, KOTs, QR requests, rooms and stays, counter running bills, `bill_order` |
| `biz.rs` | Customers and dues, reservations, cash book, staff, attendance, advances, salary |
| `folio.rs` | Guest folio: charges, payments, refunds, company billing, restaurant posting, check-out into one or two bills |
| `hk.rs` | Housekeeping, maintenance tickets, lost & found, night audit, hotel report, rooms at a glance |
| `banquet.rs` | Banquet halls and events (enquiry → confirmed → billed, advances, overlap check), travel agents and commission, guest ID photos |
| `pms.rs` | Hotel PMS: rooms, room calendar, double-booking check, group bookings, booking moves, stay extension, room transfer, rate rules, availability for online booking |
| `tally.rs` | Tally Prime import XML (sales vouchers + ledgers) and GST e-invoice JSON (B2B bills) |
| `loyalty.rs` | Loyalty points: earn on bills with a mobile number, use as money off, undone with the bill |
| `options.rs` | Sizes (Half / Full), add-ons and combos: saved per item, priced on the PC for every line; combo contents on the KOT and in recipe stock |
| `ops.rs` | Inventory (materials, recipes, purchase, stock moves), online channels, tokens, outlets, updates |
| `reports.rs` | Report engine (fixed dimensions, no user SQL), Day Book, bill register and its totals |
| `print.rs` | ESC/POS thermal and A4 jobs, Windows printer queue / IP:9100, printer health, bill detail |
| `auth.rs` | Users (mobile + PIN, Argon2), roles and permissions (`PERMS`, `can`, `perms_of`), per-request phone user (`as_user`) |
| `licence.rs` | Plan key (vendor-signed, ECDSA P-256): which features a client has and the business type. No key = basic only (billing, tables and KOT, menu, customers, reports, printing, backups). Kind 8 = features, kind 9 = features + business type; once a key is on the PC the owner cannot change the business type. Hotel edition always has bookings |
| `cloud.rs` | Cloud link (hotel code, temporary-password flow), bill sync, cloud status |
| `fullbackup.rs` | Daily full database copy to the cloud (sync key removed, gzip, SHA-256) and restore on a new PC (keeps the new PC's own cloud link, safety copy first) |
| `relay.rs` | Cloud QR relay, owner snapshot and PC-off data, app-bill pull, phone-over-internet forwarder |
| `lan.rs` | LAN server (axum :8787): guest QR, attendance; mounts `mobile.rs` |
| `mobile.rs` | Phone app API `/m/api/*`, sessions, owner snapshot builder |
| `guestx.rs` | Guest calls, table status for guests, attendance codes and punches |
| `importer.rs` | Bulk upload from Excel / CSV (menu, old bills, customers with their due, opening stock) |
| `support.rs` | Remote support: session code, the band on screen, commands from Setu Pro Admin over the cloud relay |
| `register.rs` | Police guest register and Form C details: `clean` (limits, gender, nationality, foreign fields only for foreign guests), `check` (passport needed), `save` on a stay, `edit`, `register` (rows + missing details) |
| `precheck.rs` | Online check-in: link token (cloud keeps its hash), WhatsApp message, `pull` from the cloud with `clean` of untrusted input (JPEG only, ≤ 3 MB), `view` for the check-in form |
| `owner.rs` | Owner reports, read-only: cancellations / voids, purchase summary, consumption and wastage, item profit, dues ageing, simple P&L. Dates on ISO timestamps are compared with `substr(x,1,10)` (never `date()`, which shifts to UTC) |
| `auto.rs` | Automatic WhatsApp messages: owner alerts (`on_audit`, `on_bill`), feedback links and ratings, daily greetings and "we miss you", hotel welcome; every send goes through the WhatsApp queue and none stops the bill, cancel or check-in it belongs to |
| `search.rs` | Top-bar search (Ctrl + K): customers, items, bills, bookings, guests, rooms and tables matching the words typed, each kind only when the role may open it; `%` and `_` are plain letters |
| `loadtest.rs` | 10-year load test (tests only, run by hand) |
| `wa.rs` | WhatsApp bridge process and outbox worker (text and documents) |

## Business rules the backend enforces

- Money in integer paise; prices before GST are stored; totals via `db::compute_totals` (discount before GST,
  total rounded to the rupee). Guests see price + GST (`db::with_gst`).
- Prices always come from the database (desktop, phone, QR). The cloud's APP bills use the menu the PC last sent.
- Every sensitive action checks a permission in the backend (`auth::can`), whatever the screen shows.
- Bills: never removed. Cancel (owner / manager) keeps them as Cancelled; delete (owner) keeps them hidden but in
  the register's "Cancelled & deleted". Neither counts in sales.
- Bill numbers: `PREFIX/26-27/00001`, new series every financial year; phone bills made while the PC was off keep
  their own `APP/26-27/00001` series.
- Audit log for every change that matters (who, when, what).
- Printing is skipped while "Stop printing" is on; every print result goes to the print log.
