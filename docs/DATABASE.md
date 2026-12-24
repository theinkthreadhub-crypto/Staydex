# Database — the store room

Last updated: 24 Dec 2026 (migrations up to v28)

SQLite, one file: `%APPDATA%\in.setu.business\` (Windows). Bundled inside the app; no server.

## Rules

- Money is integer **paise**. Item prices are stored **before GST**; `gst_incl` only remembers how it was typed.
- Shared tables carry `uid` (UUID v7), `updated_at`, `deleted_at` for cloud sync.
- Schema changes **only** by adding a new entry at the end of `MIGRATIONS` in `src-tauri/src/db.rs` (never edit
  an old one). A migration starting with `-- nofk` runs with foreign keys off and is checked after.
- Bills are never deleted from the table (`deleted_at` = cancelled; `hidden = 1` = deleted by the owner).
- Secrets in `settings` (`cloud_key`, `feature_key`) are never sent to screens; `save_settings` refuses protected keys.

## Tables

| Area | Tables |
| --- | --- |
| Settings | `settings` (key / value; printing `print_*`, cloud `cloud_*`, bill numbering `bill_seq*`, permissions `perm_*`) |
| Menu and items | `items` (kind menu / goods / service, price before GST, GST %, veg, stock, `off` = sold out) |
| Bills | `bills`, `bill_lines`, `bill_payments` (split), `bill_edits` (history), `credit_balances` (dues) |
| Restaurant / hotel | `hrc_tables`, `hrc_orders`, `hrc_order_lines`, `hrc_kots`, `kot_log`, `hrc_qr_requests`, `hrc_calls`, `hrc_rooms`, `hrc_stays` |
| People | `users` (mobile, PIN hash, role), `customers`, `reservations`, `employees`, `attendance`, `att_punches`, `emp_advances`, `salaries` |
| Money | `cashbook` (other income and expenses) |
| Inventory | `materials`, `recipes`, `suppliers`, `purchases`, `purchase_lines`, `stock_moves`, `tokens` |
| Phone app | `mobile_sessions` (token hash, user, device, `remote_hash`), `app_bills_in` (APP bills already added) |
| Records and support | `audit_log`, `error_log` (newest 2000), `print_log` (newest 500), `documents` (licences, certificates), `wa_outbox` (with optional `file`) |

## Migrations

| v | Change |
| --- | --- |
| v1 | Base schema: settings, items, bills, bill_lines, credit_balances |
| v2 | HoReCa: menu flags, tables, orders, KOTs, QR requests, rooms, stays, WhatsApp outbox, audit log, users |
| v3 | Split payments, customers, reservations, cash book, staff and salary |
| v4 | Customers known by name only |
| v5 | `items.gst_incl` |
| v6 | Bill edit / cancel history, KOT log |
| v7 | Inventory, online channel, tokens |
| v8 | Waiter role allowed in users |
| v9 | `bills.hidden` (deleted bills kept for the record) |
| v10 | Counter running bills (open orders with no table / room) |
| v11 | Business documents inside the database |
| v12 | Guest calls, staff IN / OUT punches, attendance PINs |
| v13 | Print log and error log |
| v14 | `wa_outbox.file` (WhatsApp documents) |
| v15 | `mobile_sessions` (phone app sign-ins, token hashes only) |
| v16 | `items.off` (sold out) |
| v17 | `mobile_sessions.remote_hash` (owner "from anywhere" link) |
| v18 | `app_bills_in` (bills made in the app while the PC was off, added once) |
| v19 | `item_options` (sizes and add-ons, price before GST, removed ones kept), `combo_parts` (items inside a combo); `opts` on `bill_lines` and `hrc_order_lines` |
| v20 | `kot_log.lines` (each KOT line with its kitchen station), `kot_status` (ready / served per KOT and station), `loyalty_points` (+ earned / − used per bill, by mobile) |
| v21 | Hotel PMS: `hrc_rooms.floor`, `capacity`; `hrc_stays.id_type`, `address`, `rate`, `resv_id`, `group_name`; `reservations.group_name`, `source`, `rate`; `room_moves` |
| v22 | Hotel PMS 2–5: `folio_items`, `folio_payments`, `hrc_stays.company`, `company_gstin`, `company_pays`, `company_bill_id`, `hrc_rooms.hk_by`, `maint_tickets`, `lost_found`, `night_audits` |
| v23 | Banquet, agents, guest ID: `halls`, `events`, `event_payments`, `agents`, `reservations.agent_id`, `hrc_stays.agent_id`, `agent_commissions` (unique per stay), `guest_ids` (ID photo blob per stay) |
| v24 | 10-year speed (indexes only): `idx_bills_phone_day` (phone, day, total where not cancelled: customer visits, spend, last visit without reading bills), `idx_bills_day_all` (register incl. cancelled), `idx_bills_deleted`, `idx_hrc_kots_at`, `idx_audit_action_at`, `idx_wa_created`, `idx_qr_req_at`. Every connection runs `PRAGMA optimize=0x10002` after opening. `db::housekeeping` (daily) deletes delivered / failed WhatsApp messages older than 90 days and print / error logs older than a year; bills, KOTs, stock, cash and audit are never removed |
| v25 | Police guest register and online check-in: `hrc_stays` gets `gender`, `age`, `nationality` ('' = Indian), `coming_from`, `going_to`, `purpose`, `foreign_doc` (JSON: passport, visa, arrival in India, date of birth, address abroad — Form C); `reservations` gets `ci_token` (online check-in link; the cloud keeps only SHA-256 of `checkin|token`), `ci_data` (what the guest filled, JSON, cleaned by `precheck::clean`), `ci_at`; new `precheck_ids` (ID photo the guest sent, moved to `guest_ids` at check-in); index `idx_stays_check_in` |
| v26 | `reservations.reminded` (WhatsApp reminder sent once: table about 2 hours before, room on the morning of arrival; set back to 0 when the time changes) |
| v27 | `feedback` (one row per feedback link: kind bill / stay, bill number, token — the cloud keeps only SHA-256 of `feedback|token` —, phone, name, stars, comment, due / sent / answered times) and `auto_sent` (which greeting went to which mobile on which day: birthday, anniversary, miss) |
| v28 | Subscriptions: setting `basic_free` = 1 on a PC that already had users (set up before subscriptions: keeps the basic software without a key). Plan settings (protected, never from the screens): `feature_until` (last day of a kind 10 key, days from 1 Jan 2026), `trial_start`, `clock_max` (the latest date seen, so a date set back stops billing), `vendor_lock` / `vendor_lock_msg` / `vendor_status` (Super Admin's Lock / Warning / Suspend through the cloud) |

## Backups

Daily copy in the app data folder (newest 7 kept, `db::KEEP_BACKUPS`), an optional second folder (pen drive), and
the cloud copy / Google Drive backup when the cloud is connected. Restore: Settings → Backup.
