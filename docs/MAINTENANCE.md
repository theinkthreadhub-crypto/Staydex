# Maintenance — regular care

Last updated: 11 Dec 2026

## Data safety

- **Daily backup** on the PC (newest 7; newest 4 once the database is over 500 MB) and an optional second folder (Settings → Backup); restore there.
- **Full cloud copy:** whole database once a day (newest 3 on the cloud, weekly/monthly to Drive). New PC: Setup → connect cloud → Restore all data; or Settings → Cloud sync → Restore from cloud.
- **Cloud:** bills sync every few minutes; Google Drive backup (vendor's Drive, `drive.file`) once connected.
- **Full copy to the cloud:** daily; once the compressed copy is over 64 MB (a busy shop after a few years), weekly. It is compressed and sent file to file (never the whole copy in memory), and the Drive copy is streamed.
- **10-year load test** (`src-tauri/src/loadtest.rs`, run by hand: `LOADTEST_YEARS=10 LOADTEST_PER_DAY=300 cargo test --release --lib loadtest -- --ignored --nocapture`). Result on 20 Dec 2026 for 300 bills a day for 10 years (1.1 million bills, 3.8 million bill lines, 20,000 customers): database 1.74 GB (about 175 MB a year; 100 bills a day ≈ 60 MB a year); a new bill 0.9 ms; app open 7 ms (the first open after an update builds statistics once, about 2 s); today's screens, bill register, day book and customer list under 25 ms; a year's item report 0.6 s; an all-10-years item report 8 s; daily backup copy 2 s.
- The data folder survives installs and updates.

## Health checks (what to look at when a client calls)

- **Remote support first:** ask the shop for Help → Allow remote support and the 6-digit code; in Setu Pro Admin open the client → Remote support. Overview shows version, sync, backups, printers, errors; Settings lets you fix an ordinary setting; Sync now / Back up now / Test print / Message. For Windows or drivers: Help → Full-screen help on the PC (RustDesk comes with HoReCa One, nothing to download) and RustDesk on your phone or PC. RustDesk version: `RUSTDESK_VERSION` in `build-windows.yml`.

| Where | Shows |
| --- | --- |
| Settings → Printer health | Each printer's state, stuck jobs (Remove), Stop / Start printing, last 100 prints |
| Settings → Logs → Error log | Printer, cloud, WhatsApp, phone-over-internet, app-bill and screen errors; Copy all for support |
| Settings → Logs → Audit log | Who did what (cancel, delete, edit, price change, sold out, logins) |
| Settings → Cloud sync | Linked hotel, last sync, pending bills |
| Settings → Phone app | This PC's address, shop code, internet mode, phones signed in |
| Settings → WhatsApp | Link state, recent messages, retry |
| Footer | Version + helpline 92772 08955 |

## Routine

- Each release: version bump in three files, tests, installer + update; tell clients the version.
- Monthly: check the Error log of active clients, old installs (Settings → Updates), licence / feature keys due.
- **Subscriptions (owner rule, 24 Dec 2026):** every plan key has a length: 30 days (trial / 1 month), 3, 6, 12, 24 months, custom days or lifetime (Super Admin → client → Plan & key → How long does the plan run?). A renewal adds the days after the current end. On the shop PC the last 7 days show a renew warning; after the last day the PC goes into **billing-only mode** (owner rule, 28 Dec 2026): bills, table/counter orders, KOT, printing and room check-in / check-out go on; everything else (dashboard figures, reports, bill history, day close, stock, staff, customers, menu, exports, settings, backups, WhatsApp, phone app and every paid feature) is closed for every role, the owner too, until a new key is entered — online it arrives by itself, offline paste it. Each printed bill then ends with "Plan expired - HoReCa One" and each saved bill shows a renew reminder. Data is kept and everything opens again with the key. Enforced in the backend: `licence::LIMITED_COMMANDS` (the only desktop commands that answer), `auth::perms_of` (only `licence::LIMITED_PERMS`, also for waiter phones) and `licence::on` (no paid feature). The free trial ending and a PC date set back give the same mode. Without any key a new install runs a 30-day free trial; PCs set up before this rule keep the basic software. Super Admin Lock / Suspend stop billing on an online HoReCa One PC within 2 minutes; Warning shows the message. Old kind 9 keys have no end date. **Plan code (owner request, 30 Dec 2026):** with every plan key the cloud also makes a 12-character plan code (e.g. `7K4M-Q2XP-9WRT`, Crockford Base32) to read out on the phone; HoReCa One accepts it in the same box. It carries the features, business type and last day and is bound to the owner mobile by a 31-bit check with `SHORT_PEPPER` (same value in `licence.rs` and `cloud/src/worker.js`, never change it). It is weaker than the signed key (the secret is inside the software), so 5 wrong codes lock the box for 15 minutes; the long key stays the safest way.
- **Selling a plan:** Super Admin → hotel → **Features & type**: choose Shop / Restaurant / Hotel, tick the features the client paid for, check the Business ID (owner's mobile, shown on the PC in Settings → Plan & features) → **Make key & send**. With Cloud sync on the PC switches it on within 2 minutes (or at once with Settings → Plan & features → **Check for a new key**) and Super Admin shows "applied" or the reason it did not apply; offline clients: copy the key and enter it in Settings → Plan & features (or `tools/feature_key.py --type …`). Without a key only basic runs. Before giving 0.9.2 to an existing client, send their key first (else their extra modules stop until it arrives).
- Phone: when a staff member leaves, remove the user (all their phones are signed out).
- **Setu Pro Admin** (vendor's phone app and Windows app, the same screens as the `/admin` page): Home = money collected in 30 days, live PCs, renewals due, PCs not
  syncing, errors, tickets. Client → call / WhatsApp, renewal reminder, Renew (days + amount received, recorded once
  even on a double tap) or a renewal key for an offline PC, Features & type (plan key), payments, suspend / activate.
  New client (with internet: login card on WhatsApp; offline PC: Install ID + licence key). Support = client tickets
  with reply / resolve. Remote support from the client's sheet. More → Activity log, clear Admin Key locks, phone lock on/off.
- Keep these docs and `../DESIGN.md` §9 up to date in the same commit as the change.

## Known gaps (as of 16 Dec 2026)

- APK signing secrets not set (new APK = uninstall the old one).
- Table bills cannot use a past bill date.
- Zomato / Swiggy orders come in by hand (Order from: Zomato / Swiggy); a live feed needs an integrator account (UrbanPiper or similar).
- e-invoice: the app makes the JSON for bulk upload; the IRN and signed QR come from the e-invoice portal (no direct GSP link). Tally export is intra-state (CGST + SGST) only.
- Hotel PMS: OTA channel manager (MakeMyTrip, Booking.com, Goibibo, Agoda) needs a channel-manager partner account (for example STAAH, eZee Centrix, AxisRooms); not built. Online payment on the booking page is not built (pay at the hotel). An AI assistant needs a paid AI service; not built. Several properties: use Outlets (one PC per property). Guest ID photos are stored as picked (no OCR / auto-read of the ID). Banquet: no kitchen-quantity planner or menu costing yet.
- Native phone app 2.1: works from anywhere (shop Wi-Fi first, else the internet through the cloud). Sign-in by mobile number, home, tables, KOT with sizes / add-ons, settle, bills, sold out; while the PC is off: numbers, owner sign-in with the cloud password, and New bill (owner / manager, APP/… series, goes into the PC's books when it is on; WhatsApp instead of printing). Still only in the browser page `/m`: staff attendance, banquet enquiry entry, item price change, split payment.
- Loyalty points cannot be used from the phone app yet (desktop Counter and table bills only).
- Phone billing while the PC is off: owner / manager only, no printing from the phone (WhatsApp instead).
- Windows printer health checked on build machines only; confirm on each client PC.
