# API — what connects the parts

Last updated: 11 Dec 2026

Four ways the parts talk. Money is always paise; prices and totals are always computed by the PC.

## 1. Desktop screens → Rust (Tauri commands)

Called only through `src/lib/api.ts` (`call(cmd, args)`); defined in `src-tauri/src/lib.rs` and registered in
`generate_handler!`. Each command checks permissions in the backend.

| Area | Commands |
| --- | --- |
| Setup, sign-in, users and permissions | `get_settings`, `save_settings`, `setup_business`, `has_users`, `login`, `logout`, `list_users`, `add_user`, `remove_user`, `permissions`, `set_role_perms`, `set_edition` (refused once the business is set up: the business type then changes only with the plan key from Super Admin), `pick_path`, `open_link` |
| Guest register (`register.rs`) | `guest_register` (from, to: every check-in with gender, age, nationality, trip, foreign passport / visa and what is still missing), `edit_guest` (fix name, mobile, ID, address and register details of a stay; audited `guest_details_changed`). `check_in` takes `reg` too; a foreign guest needs a passport number |
| Owner reports (`owner.rs`) | `owner_report` (kind, from, to; `reports` permission): `cancellations` (bills cancelled / deleted with reason and who, bills changed after printing, items voided after the KOT with who from the audit log, orders cancelled, totals by person), `purchases` (by supplier: invoices, before GST, GST, total, paid, due; by item: qty, average / lowest / highest / last rate), `consumption` (per raw material: opening, bought, used by sales via recipes, wasted, stock-count difference, closing, values at last purchase rate; wastage entries), `item_profit` (qty, sales before GST after the bill discount share, recipe or last purchase cost, profit, food cost %), `dues` (customers from `credit_balances`, suppliers from `suppliers.due`, spread over the newest unpaid bills into 0–30 / 31–60 / 61–90 / 90+ days), `pnl` (sales before GST + cash-book income − purchases before GST − cash-book expenses; `Due received`, `Purchase`, `Supplier payment` never counted; GST shown apart; recipe cost for comparison) |
| Table booking (`biz.rs`, `relay.rs`) | `table_booking_info` / `save_table_booking` (opening and closing time, one sitting in minutes `table_slot_min` 30–480, default 120; WhatsApp reminders on / off; online table page on / off and its link `<cloud>/table/<HOTEL>`). `save_reservation` refuses a table already booked within one sitting. The cloud round publishes free seats per half hour for 30 days (`/api/relay/table/publish`), takes guests' requests (`/api/relay/table/pending`), books the smallest free table that fits (source Website, WhatsApp confirmation) and answers through `/api/relay/book/done`. The WhatsApp worker queues reminders about once a minute (`biz::queue_reminders`) |
| Automatic messages (`auto.rs`) | `auto_settings` / `save_auto_settings` (owner alerts on / number / discount %; feedback on, delay, Google review link — needs the cloud; birthday & anniversary wishes with messages; "we miss you" after N days with message; hotel welcome with Wi-Fi name, password, checkout time), `feedback_list` (from, to: ratings, sent, answered, average; `customers` permission). Alerts come from `db::audit` (bill cancelled / deleted, item removed after the KOT, order cancelled) and `insert_bill` (discount ≥ %), and from a rating of 3 or less; feedback links are made in `insert_bill`, sent by the WhatsApp worker when due (`/api/relay/fb/open`), and ratings pulled on the cloud round (`/api/relay/fb/pending`, `/done`, at most every 2 minutes while a link waits); greetings once a day after 10 AM; the welcome at check-in. Read lists that are polled (`list_qr_requests`, `list_tokens`) give an empty list, not an error, when that feature is not in the plan |
| Online check-in (`precheck.rs`) | `send_checkin_link` (room booking still open: makes the link `<cloud>/ci/<HOTEL>/<token>`, opens it on the cloud (`/api/relay/ci/open`, hash only) and, with WhatsApp in the plan, queues the message; else the desk copies it), `online_checkin` (what the guest sent, ID photo yes / no). The relay round pulls filled forms (`/api/relay/ci/pending`, only while a link still waits for the guest, at most every 2 minutes), keeps them on the booking and tells the cloud to wipe them (`/api/relay/ci/done`) |
| Remote support (`support.rs`) | `support_start` (owner / manager: 6-digit code, 30 min; only its hash goes to the cloud), `support_stop`, `support_state` (minutes left, support's message, what support did), `remote_help` (opens the bundled RustDesk `remote-help.exe` next to the app; else an installed RustDesk; else its download page) |
| Menu and items | `list_items`, `save_item`, `delete_item`, `set_item_off`, `import_items`, `list_item_extras`, `save_item_extras` (sizes, add-ons, combo parts), `import_stock` (Excel/CSV opening stock of items and raw materials; change logged as `opening` in `stock_moves`) |
| Counter billing and bills | `list_bills`, `next_bill_no`, `save_bill`, `stats`, `mark_all_synced`, `cancel_bill`, `delete_bill`, `edit_bill`, `bill_history`, `bill_detail`, `open_counter_order`, `list_running`, `counter_kot`, `fy_sessions`, `import_bills` |
| Tables, orders, KOT and QR | `list_tables` (each open table's `amount` and every `list_running` amount is what the bill will be: GST and round-off included; each table carries `booking`: the next table booking from 30 minutes ago to 3 hours ahead), `add_table`, `open_table`, `get_order`, `add_order_item`, `set_line_qty`, `set_order_customer`, `send_kot`, `bill_order`, `cancel_order`, `list_qr_requests`, `accept_qr_request`, `reject_qr_request`, `lan_info`, `list_kots`, `kots_after`, `latest_kot_no`, `kitchen_display`, `set_kot_status` (ready / served per station), `list_calls`, `done_call`, `qr_links` |
| Rooms and bookings | `list_rooms`, `check_in`, `room_service_order`, `check_out`, `set_room_status`, `save_reservation`, `list_reservations`, `set_reservation_status` (the `bookings` feature is part of every hotel and restaurant plan), `save_room`, `delete_room`, `room_calendar`, `move_booking`, `save_group_booking`, `extend_stay`, `transfer_room` (hotel PMS) |
| Hotel folio, operations and online booking | `get_folio`, `post_charge`, `void_charge`, `folio_payment`, `set_folio_company`, `post_to_room`, `check_out_folio`, `housekeeping`, `hk_assign`, `hk_clean`, `maint_tickets`, `add_maint_ticket`, `close_maint_ticket`, `lost_found`, `add_lost_found`, `close_lost_found`, `night_audit`, `night_audits`, `hotel_report`, `rate_rules`, `save_rate_rules`, `suggest_rate`, `web_booking_info`, `save_web_booking` |
| Reports and exports | `run_report`, `day_book`, `send_day_book`, `bill_register`, `register_summary`, `report_bills`, `send_report_whatsapp`, `export_csv`, `save_download`, `tally_export` (Tally Prime XML), `einvoice_export` (GST e-invoice JSON, B2B bills) |
| Customers, dues, cash and CRM | `global_search` (top-bar search, Ctrl + K: customers, items, bills, bookings, guests, rooms, tables; each kind only for roles that may open it), `list_customers`, `find_customer`, `save_customer`, `customer_bills`, `list_dues`, `receive_due`, `add_cash`, `list_cash`, `delete_cash`, `crm_audience`, `send_offer`, `import_customers` (Excel/CSV: customers by mobile, Due sets today's balance; owner) |
| Staff, attendance and salary | `list_employees`, `save_employee`, `get_attendance`, `mark_attendance`, `add_advance`, `salary_sheet`, `pay_salary`, `attendance_link`, `set_att_pin`, `att_punches` |
| Inventory and purchase | `list_materials`, `save_material`, `delete_material`, `adjust_stock`, `list_moves`, `get_recipe`, `recipe_items`, `save_recipe`, `list_suppliers`, `save_supplier`, `pay_supplier`, `save_purchase`, `list_purchases`, `cancel_purchase` |
| Tokens, outlets, licence and updates | `list_tokens`, `set_token`, `open_token_tv`, `outlet_links`, `set_outlet_links`, `outlets`, `licence_info` (also the plan end date, days left, trial, and `blocked` / `limited` / `warning`: why billing is stopped (support lock or suspend), billing-only mode after the plan or trial ended or the PC date was set back (every other command then answers "Your plan has ended: only billing works…"), or what to warn), `apply_feature_key` (the long `SETU-` key or the 12-character plan code; refuses a key whose end date passed; 5 wrong plan codes lock it for 15 minutes), `check_plan_key` (asks the cloud for a new plan key now and says what happened; the PC also checks every 2 minutes and reports the result once per key to Super Admin), `check_update`, `install_update`, `install_update_file` |
| Printing | `list_printers`, `print_bill`, `print_kot`, `print_order`, `print_test`, `print_preview`, `printer_health`, `clear_print_queue`, `set_printing_paused`, `print_history` |
| Logs and documents | `audit_log`, `error_log`, `log_error`, `clear_error_log`, `list_documents`, `add_document`, `open_document`, `remove_document` |
| Cloud and phone app | `cloud_status`, `cloud_link`, `cloud_save`, `cloud_test`, `cloud_sync_now` (with no bill waiting it still asks the cloud, so a wrong Hotel ID, sync key or a hotel not on the cloud shows as an error, never as connected; `cloud_test` records the result in the status), `cloud_full_backup`, `cloud_full_info`, `cloud_full_restore`, `mobile_info`, `mobile_sign_out` |
| WhatsApp | `wa_status`, `wa_start`, `wa_stop`, `wa_logout`, `wa_recent`, `wa_retry`, `wa_test`, `wa_send_text` |
| Backup | `backup_info`, `backup_now`, `set_backup_dir`, `restore_backup` |
## 2. Phone app → PC (`/m/api/*`, `src-tauri/src/mobile.rs`)

Header `X-Setu-Token` (from login). The same calls come over the cloud as `/api/relay/m/<call>` with
`X-Setu-Hotel`; the PC marks those `X-Setu-Via: cloud`.

| Method | Route | Does | Permission |
| --- | --- | --- | --- |
| GET | `/m` | The phone page | — |
| GET | `/m/api/ping` | Shop name, version, cloud address (open to all, no private data) | — |
| POST | `/m/api/login` | Mobile + PIN → token, name, role, permissions | 5 wrong PINs = 5 min wait |
| POST | `/m/api/logout` | Ends this phone's session | signed in |
| GET | `/m/api/home` | Today (Day Book if allowed), running total, guest calls, own attendance | signed in |
| GET | `/m/api/tables` | Tables with running amount, unsent items, QR waiting; guest calls | signed in |
| GET | `/m/api/menu` | Menu: price + GST, base price, GST %, sold out, `opts` (sizes / add-ons), `combo` | signed in |
| GET | `/m/api/order/:table` | The table's open order | signed in |
| POST | `/m/api/order/:table/kot` | Add lines and send one KOT (printed on the PC) | signed in |
| POST | `/m/api/order/:table/print` | Print the running bill at the counter | signed in |
| POST | `/m/api/order/:table/preview` | Bill totals with a discount | `billing` |
| POST | `/m/api/order/:table/bill` | Settle the bill (Cash / UPI / Card / Due / split) | `billing`, `discount`, `due` |
| POST | `/m/api/line/:id` | Change a line's quantity (sent lines: `kot_cancel`) | signed in |
| POST | `/m/api/call/:id/done` | Clear a guest call | signed in |
| GET | `/m/api/bills` | Bill register + totals + Day Book for a range | `reports` |
| GET | `/m/api/bill/:no` | One bill (without the shop's settings) | `reports` |
| POST | `/m/api/item/:id` | Change an item's price or sold out | `menu` |
| POST | `/m/api/remote` | Owner "from anywhere" link (needs cloud) | `reports`, owner / manager |
| POST | `/m/api/attendance` | IN / OUT with attendance PIN (refused over the cloud) | signed in |
| GET · POST | `/m/api/events` | Banquet: halls and events of the next 60 days · take an event enquiry (hall, date, time, guests) | `bookings` |

## 3. Guests and staff on the Wi-Fi (`src-tauri/src/lan.rs`)

| Method | Route | Does |
| --- | --- | --- |
| GET | `/` | Short text page |
| GET | `/t/:token` | Guest QR page for the table |
| GET | `/api/menu/:token` | Menu for guests (price + GST, sold-out hidden, sizes / add-ons with GST, combo contents) |
| POST | `/api/order/:token` | Guest order → QR request for the staff to accept |
| GET | `/api/status/:token` | The table's order so far |
| POST | `/api/call/:token` | Call waiter / water / bill |
| GET | `/a/:code` | Attendance page (daily code) |
| POST | `/api/att/:code` | IN / OUT with mobile + attendance PIN |

## 4. PC and phones ↔ cloud (`hotel-erp/cloud/src/worker.js`)

PC calls carry `X-Setu-Hotel` + `X-Setu-Sync` (sync key). Public calls carry `X-Setu-Hotel` only.

| Route | Who | Does |
| --- | --- | --- |
| `POST /api/sync/ops` | PC | Bill sync envelope (`cloud.rs`) |
| `POST /api/relay/publish` · `/pull` · `/ack` · `/status` | PC | Cloud QR: menu up, guest orders / calls down, table status up |
| `GET /o/<HOTEL>/<token>`, `/api/relay/g/*` | guest | Cloud QR page and its calls |
| `POST /api/relay/owner` | PC | Snapshot, owner link hashes, owner / manager sign-in hashes, menu |
| `POST /api/relay/page` | PC | Phone page copy for PC-off mode |
| `POST /api/relay/rpc/wait` · `/rpc/reply` | PC | Phone over the internet: wait for calls, answer them |
| `GET /m/<HOTEL>`, `/api/relay/m/*` | phone | Phone app through the cloud (forwarded to the PC) |
| `GET /api/relay/c/state` · `/c/home` · `/c/menu` · `POST /c/bill` · `GET /c/bill/:no` | owner phone | PC-off mode: numbers, menu, APP bills |
| `POST /api/relay/c/pending` · `/c/done` | PC | Collect APP bills and confirm them |
| `POST /api/relay/full/start` · `/full/part` · `/full/finish` | PC | Send the whole database (gzip, 1 MB parts, up to 1 GB); newest 3 kept. 0.9.5+ sends `tree` (SHA-256 of the part hashes) at start and `psha` with every part: each part is checked on arrival and finish checks the hash list and total size, so a big copy never sits in the worker's memory. Older PCs (whole-file SHA only) are accepted up to 48 MB |
| `POST /api/relay/full/latest` · `/full/get` | PC (new or same) | Read the newest full copy and download it part by part for restore |
| `POST /api/relay/book/publish` · `/book/pending` · `/book/done` | PC | Online booking: publish room types, free rooms and rates (120 nights); take guest requests; answer confirmed (rooms, total) or declined |
| `GET /book/<HOTEL>` · `GET /api/relay/b/info` · `POST /api/relay/b/request` · `GET /api/relay/b/status` | Guest (public, 5 requests per phone per day) | Online booking page, room info, booking request, its answer |
| `GET /r/<HOTEL>`, `/api/relay/r/snap` | owner browser | Owner read-only page (`X-Remote-Key`) |
| `POST /api/admin/planKey` | Super Admin | `{code}` → current plan + feature list · `{code, edition, features[], business}` → signs a kind-9 plan key and keeps it for that hotel |
| `POST /api/relay/plan` | PC (every 10 min) | The plan key made for this hotel; the PC applies it when it is new and genuine |
| `POST /api/relay/support/open` · `/support/close` | PC | The shop pressed Allow remote support (`{h}` = SHA-256 of `support|<code>`, 30 min) / Stop |
| `POST /api/admin/support` | Super Admin (Setu Pro Admin app) | `{code, pin, cmd, args}` → handed to the shop PC over the relay queue (`/support/<cmd>`) only while its session is open and the code matches (5 wrong codes close it). Commands: `overview`, `errors`, `settings`, `set_setting` (never secrets, plan, business type, permissions, counters), `sync_now`, `backup_now`, `test_print`, `message`, `end`. Changes are in both audit logs |
| `POST /api/relay/phones` | PC | Mobile numbers of active users (hashed by the cloud, never stored as numbers) so the phone app finds the hotel from a number |
| `POST /api/app/find` | phone app (public, 20 per IP per hour) | Mobile number → the hotels where it is the owner's number or a user's number (code and name only) |
| `POST /api/relay/c/owner-login` | owner phone | PC-off sign-in: the owner's mobile number + cloud password → a 90-day token (lock after 5 wrong tries; cleared when the owner password changes) |

Change a route or command → update this file in the same commit (`node tools/docs-check.mjs`).

## Sizes, add-ons and combos

Every line sent to the PC (counter bill, table order, KOT, phone, guest QR, PC-off app bill) may carry `opts`: the ids of the chosen size and add-ons. The PC (or, while the PC is off, the cloud from the menu the PC last sent) works out the name ("Paneer Tikka (Full) + Extra cheese") and price; prices are never taken from a screen or phone. An item with sizes needs exactly one size. Bill and order lines store the ids in `opts`, so an edited bill keeps the price each line was sold at.

## Kitchen stations, loyalty, Tally and e-invoice

- **Stations** (`kot_stations` setting, Settings → Printing): each station lists menu categories and may have its own printer. A KOT keeps one number; printing makes one slip per station (`print::kot_jobs`). The KOT screen is the kitchen display: filter by station, mark Ready, then Served (`kot_status`).
- **Loyalty** (`loyalty_on`, `loyalty_pct`, `loyalty_min`, Settings → Business): `save_bill` and `bill_order` take `redeem` (points; 1 point = ₹1, added to the discount without the discount permission). Points earned are written with the bill body; an edit earns again on the new total, a cancel or delete takes back earned points and returns used ones.
- **Tally** (`tally_export`): one Sales voucher per bill of the period (bill no. = voucher no.), with the ledgers created first: Cash / UPI Collections / Card Collections / customer (Sundry Debtors) on the debit side; Sales @ n% GST, Output CGST / SGST and Round Off on the credit side. Every voucher balances. Intra-state (CGST + SGST) only.
- **e-invoice** (`einvoice_export`): NIC schema 1.1 JSON array for bills whose customer (by mobile) has a GSTIN, for the e-invoice portal's bulk upload; the IRN comes from the portal. Needs the business GSTIN and a 6-digit PIN code in the business and customer addresses; bills that cannot be made are listed with the reason.

## Hotel PMS (phase 1)

- **Rooms** (`save_room`, `delete_room`, Rooms → Manage rooms): number, type, floor (from the number when empty: 101 → 1), rate before GST, GST, guests. A room with a guest or a booking ahead cannot be removed.
- **Room board** (`list_rooms`): Available, Occupied, Reserved (free room with a booking today), Cleaning, Maintenance (`blocked`), plus check-out today / past check-out day.
- **No double booking** (`pms::check_free`): a room is busy on a night when a booked reservation or an in-house stay covers it; a guest still inside keeps the room until at least tomorrow. Used by new and edited bookings, group bookings, moves, check-in, stay extension and room transfer.
- **Calendar** (`room_calendar`, `move_booking`): rooms × 14 days; bookings can be dragged to another room or day.
- **Group booking** (`save_group_booking`): several rooms for one party, all or none; one WhatsApp confirmation.
- **Check-in** (`check_in`): ID type, ID number, address, agreed rate; a booking being checked in is marked arrived and passes on its group and rate; another guest's booking blocks the room.
- **Stay** (`extend_stay`, `transfer_room`): change nights; move a guest to a ready room, keeping the old rate or taking the new room's rate; the old room goes to cleaning; moves are kept in `room_moves`. Check-out bills the stay's agreed rate when set.
- **Cloud sign-in by mobile**: `cloud_link` takes a Hotel ID or the owner's 10-digit mobile; when the number owns several hotels the error `CHOOSE_HOTEL:[...]` lists them and the screen connects the chosen Hotel ID.

## Hotel PMS (phases 2–8)

- **Folio** (`folio.rs`): charges (`folio_items`: room nights posted by the night audit, restaurant postings, laundry, minibar, extra bed, late check-out, other), money (`folio_payments`: advance, payment, refund) and company billing (`set_folio_company`: company pays the room or everything, its GSTIN on its invoice). Wrong charges are voided with a reason, never deleted. `check_out_folio` makes the guest's bill (paid by the folio payments first, the rest by the mode chosen) and, when a company pays, a second bill in the company's name (Due by default). The guest's money stays with the guest's bill: more paid than the bill must be refunded first. `check_out` (old screens) returns the guest's bill.
- **Restaurant to room** (`post_to_room`): a counter bill or a whole table order goes to an in-house guest's folio (KOT first); paid at check-out.
- **Housekeeping, maintenance, lost & found** (`hk.rs`): rooms to clean (arrivals today first), who is on them, mark clean; tickets per room (an urgent one can take a free room out of sale; fixed → cleaning); found items returned or disposed.
- **Night audit** (`night_audit`): closes business days in order, never in the future: posts each in-house guest's room charge for that night (once, `idx_folio_night`), marks room bookings that never came as no-show (optional), saves the day's figures (`night_audits`). Nights already posted are not billed twice at check-out.
- **Hotel report** (`hotel_report`): occupancy, ADR, RevPAR, room revenue, arrivals / departures, no-shows, cancellations, bookings by source, by day.
- **Rate rules** (`rate_rules`, `save_rate_rules`, `suggest_rate`): weekend (Fri, Sat), busy-night and season percentages, applied night by night; suggested in bookings and check-in, used on the online booking page.
- **Online booking** (`web_booking_info`, `save_web_booking`, `relay::web_booking`): the guest page shows room types with rates and free rooms; a request books free rooms of that type for every night (source Website, WhatsApp confirmation) or is declined; pay at the hotel.
- **Owner views**: the phone app (home, PC-off home) and the owner link show rooms at a glance (`hk::hotel_brief`).

## Banquet, travel agents, guest ID (0.9)

- **Banquet & events** (`banquet.rs`): `list_halls`, `save_hall`, `delete_hall` (refused while events are ahead), `list_events`, `save_event`, `set_event_status` (enquiry → tentative → confirmed, or cancelled; a confirmed event queues a WhatsApp confirmation), `event_payment` (advance / refund), `bill_event`. A hall cannot hold two tentative / confirmed events at overlapping times on a day; enquiries can overlap. The bill (source `banquet`) has hall rent (hall GST), food per plate (plate GST, 5% default) and extras; advances are its first payments, more paid than the bill must be refunded first. Billed events are locked. Bookings screen → Banquet.
- **Travel agents**: `list_agents`, `save_agent`, `delete_agent` (refused while commission is due), `set_agent` (on a booking or an in-house stay; a booking's agent goes to the stay at check-in). At check-out (`folio::check_out`) the agent earns its % of the room rent before GST (`agent_commissions`, once per stay). `agent_commissions` lists them; `pay_agent` pays all due commission and adds a cash book expense "Agent commission".
- **Guest ID photo**: `save_id_photo` (JPG / PNG / WEBP / PDF, max 3 MB, kept in the database so backups carry it), `open_id_photo`. Folio → Company tab.
- **Phone app login by mobile number** (app 1.2): the first screen asks for the mobile number, finds the hotel (`/api/app/find`) and opens it with the number filled in; staff then type their PIN. While the PC is off, the owner signs in with the mobile number and cloud password (`/api/relay/c/owner-login`).
