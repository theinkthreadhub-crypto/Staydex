//! Database layer — SQLite bundled inside the app.
//! Rules: money is always integer paise. Every table has uid (UUID v7), updated_at, deleted_at for cloud sync.

use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

pub type Res<T> = Result<T, String>;


/// Highest quantity on one line (owner rule: no practical limit; this only stops a mistyped huge number).
pub const MAX_QTY: i64 = 999_999;
pub fn e<E: std::fmt::Display>(err: E) -> String {
    err.to_string()
}

/// Opens the database with fast and safe settings.
pub fn open(path: &Path) -> Res<Connection> {
    let conn = Connection::open(path).map_err(e)?;
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;      -- readers keep working while a bill is saved
         PRAGMA synchronous = NORMAL;    -- safe and fast with WAL
         PRAGMA foreign_keys = ON;
         PRAGMA busy_timeout = 5000;
         PRAGMA temp_store = MEMORY;
         PRAGMA cache_size = -16000;     -- ~16 MB cache",
    )
    .map_err(e)?;
    migrate(&conn)?;
    // keeps the query planner's statistics fresh as the data grows (cheap; SQLite's advice for every new connection)
    let _ = conn.execute_batch("PRAGMA optimize=0x10002;");
    Ok(conn)
}

/// Versioned migrations. Existing data is never broken: new steps are only appended.
const MIGRATIONS: &[&str] = &[
    // v1 — base schema
    "CREATE TABLE settings (
        key   TEXT PRIMARY KEY,
        value TEXT NOT NULL
     );
     CREATE TABLE items (
        id         INTEGER PRIMARY KEY,
        uid        TEXT NOT NULL UNIQUE,
        code       TEXT NOT NULL UNIQUE,
        name       TEXT NOT NULL,
        hsn        TEXT NOT NULL DEFAULT '',
        cat        TEXT NOT NULL DEFAULT 'Grocery',
        price      INTEGER NOT NULL CHECK (price >= 0),   -- paise, before GST
        gst        INTEGER NOT NULL DEFAULT 0,            -- percent
        stock      INTEGER NOT NULL DEFAULT 0,
        updated_at TEXT NOT NULL,
        deleted_at TEXT
     );
     CREATE TABLE bills (
        id         INTEGER PRIMARY KEY,
        uid        TEXT NOT NULL UNIQUE,
        no         TEXT NOT NULL UNIQUE,
        customer   TEXT NOT NULL,
        mode       TEXT NOT NULL CHECK (mode IN ('Cash','UPI','Card','Credit')),
        subtotal   INTEGER NOT NULL,
        discount   INTEGER NOT NULL DEFAULT 0,
        gst        INTEGER NOT NULL DEFAULT 0,
        round_off  INTEGER NOT NULL DEFAULT 0,
        total      INTEGER NOT NULL,
        day        TEXT NOT NULL,      -- YYYY-MM-DD (local), for reports
        created_at TEXT NOT NULL,      -- ISO time
        synced     INTEGER NOT NULL DEFAULT 0,
        updated_at TEXT NOT NULL,
        deleted_at TEXT
     );
     CREATE TABLE bill_lines (
        id      INTEGER PRIMARY KEY,
        bill_id INTEGER NOT NULL REFERENCES bills(id),
        item_id INTEGER NOT NULL REFERENCES items(id),
        name    TEXT NOT NULL,
        qty     INTEGER NOT NULL CHECK (qty > 0),
        price   INTEGER NOT NULL,
        gst     INTEGER NOT NULL,
        amount  INTEGER NOT NULL
     );
     -- Running credit balance: one row per customer, so the dashboard stays instant even at 1 crore bills.
     CREATE TABLE credit_balances (
        customer   TEXT PRIMARY KEY,
        amount     INTEGER NOT NULL DEFAULT 0,
        updated_at TEXT NOT NULL
     );
     -- indexes keep search fast even at 1 crore bills
     -- (day, mode, total) covering index: day/month reports never touch the table
     CREATE INDEX idx_bills_day      ON bills(day, mode, total) WHERE deleted_at IS NULL;
     CREATE INDEX idx_bills_customer ON bills(customer);
     CREATE INDEX idx_bills_unsynced ON bills(synced) WHERE synced = 0;
     CREATE INDEX idx_lines_bill     ON bill_lines(bill_id);
     CREATE INDEX idx_lines_item     ON bill_lines(item_id);
     CREATE INDEX idx_items_name     ON items(name);",
    // v2 — HoReCa: menu flags, tables, orders, KOTs, QR requests, rooms, stays, WhatsApp outbox
    "ALTER TABLE items ADD COLUMN kind TEXT NOT NULL DEFAULT 'goods';       -- goods | menu | service
     ALTER TABLE items ADD COLUMN veg INTEGER NOT NULL DEFAULT 1;
     ALTER TABLE items ADD COLUMN track_stock INTEGER NOT NULL DEFAULT 1;
     ALTER TABLE bills ADD COLUMN phone TEXT NOT NULL DEFAULT '';
     ALTER TABLE bills ADD COLUMN source TEXT NOT NULL DEFAULT 'counter';   -- counter | table | room
     ALTER TABLE bills ADD COLUMN user TEXT NOT NULL DEFAULT '';           -- cashier who saved it
     CREATE TABLE hrc_tables (
        id         INTEGER PRIMARY KEY,
        uid        TEXT NOT NULL UNIQUE,
        name       TEXT NOT NULL UNIQUE,
        area       TEXT NOT NULL DEFAULT 'Ground',
        seats      INTEGER NOT NULL DEFAULT 4,
        qr_token   TEXT NOT NULL UNIQUE,
        sort       INTEGER NOT NULL DEFAULT 0,
        updated_at TEXT NOT NULL,
        deleted_at TEXT
     );
     CREATE TABLE hrc_rooms (
        id         INTEGER PRIMARY KEY,
        uid        TEXT NOT NULL UNIQUE,
        no         TEXT NOT NULL UNIQUE,
        type       TEXT NOT NULL,
        rate       INTEGER NOT NULL,              -- paise per night, before GST
        gst        INTEGER NOT NULL DEFAULT 5,
        status     TEXT NOT NULL DEFAULT 'ready' CHECK (status IN ('ready','cleaning','blocked')),
        updated_at TEXT NOT NULL,
        deleted_at TEXT
     );
     CREATE TABLE hrc_stays (
        id          INTEGER PRIMARY KEY,
        uid         TEXT NOT NULL UNIQUE,
        room_id     INTEGER NOT NULL REFERENCES hrc_rooms(id),
        guest       TEXT NOT NULL,
        phone       TEXT NOT NULL DEFAULT '',
        id_proof    TEXT NOT NULL DEFAULT '',
        guests      INTEGER NOT NULL DEFAULT 1,
        nights      INTEGER NOT NULL DEFAULT 1,
        advance     INTEGER NOT NULL DEFAULT 0,
        check_in    TEXT NOT NULL,
        check_out   TEXT,
        status      TEXT NOT NULL DEFAULT 'in' CHECK (status IN ('in','out')),
        bill_id     INTEGER REFERENCES bills(id),
        updated_at  TEXT NOT NULL
     );
     CREATE UNIQUE INDEX idx_one_stay_per_room ON hrc_stays(room_id) WHERE status = 'in';
     CREATE TABLE hrc_orders (
        id         INTEGER PRIMARY KEY,
        uid        TEXT NOT NULL UNIQUE,
        table_id   INTEGER REFERENCES hrc_tables(id),
        stay_id    INTEGER REFERENCES hrc_stays(id),
        status     TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open','billed','cancelled')),
        guests     INTEGER NOT NULL DEFAULT 1,
        customer   TEXT NOT NULL DEFAULT '',
        phone      TEXT NOT NULL DEFAULT '',
        bill_id    INTEGER REFERENCES bills(id),
        opened_at  TEXT NOT NULL,
        closed_at  TEXT,
        updated_at TEXT NOT NULL,
        CHECK ((table_id IS NULL) <> (stay_id IS NULL))
     );
     CREATE UNIQUE INDEX idx_one_open_order_per_table ON hrc_orders(table_id) WHERE status = 'open' AND table_id IS NOT NULL;
     CREATE INDEX idx_orders_stay ON hrc_orders(stay_id) WHERE stay_id IS NOT NULL;
     CREATE TABLE hrc_kots (
        id         INTEGER PRIMARY KEY,
        no         INTEGER NOT NULL,
        order_id   INTEGER NOT NULL REFERENCES hrc_orders(id),
        created_at TEXT NOT NULL
     );
     CREATE TABLE hrc_order_lines (
        id         INTEGER PRIMARY KEY,
        order_id   INTEGER NOT NULL REFERENCES hrc_orders(id),
        item_id    INTEGER NOT NULL REFERENCES items(id),
        name       TEXT NOT NULL,
        qty        INTEGER NOT NULL CHECK (qty > 0),
        price      INTEGER NOT NULL,
        gst        INTEGER NOT NULL,
        note       TEXT NOT NULL DEFAULT '',
        source     TEXT NOT NULL DEFAULT 'pos',   -- pos | qr
        kot_id     INTEGER REFERENCES hrc_kots(id),
        void       INTEGER NOT NULL DEFAULT 0,
        created_at TEXT NOT NULL
     );
     CREATE INDEX idx_order_lines_order ON hrc_order_lines(order_id);
     CREATE TABLE hrc_qr_requests (
        id         INTEGER PRIMARY KEY,
        uid        TEXT NOT NULL UNIQUE,
        table_id   INTEGER NOT NULL REFERENCES hrc_tables(id),
        name       TEXT NOT NULL DEFAULT '',
        phone      TEXT NOT NULL DEFAULT '',
        lines      TEXT NOT NULL,                 -- JSON [{item_id, qty, note}]
        status     TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending','accepted','rejected')),
        created_at TEXT NOT NULL,
        decided_at TEXT
     );
     CREATE INDEX idx_qr_pending ON hrc_qr_requests(status) WHERE status = 'pending';
     CREATE TABLE wa_outbox (
        id         INTEGER PRIMARY KEY,
        to_number  TEXT NOT NULL,
        body       TEXT NOT NULL,
        kind       TEXT NOT NULL,                 -- kot | bill | test
        status     TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending','sent','failed')),
        attempts   INTEGER NOT NULL DEFAULT 0,
        last_error TEXT NOT NULL DEFAULT '',
        created_at TEXT NOT NULL,
        sent_at    TEXT
     );
     CREATE INDEX idx_wa_pending ON wa_outbox(status) WHERE status = 'pending';
     CREATE TABLE audit_log (
        id     INTEGER PRIMARY KEY,
        at     TEXT NOT NULL,
        action TEXT NOT NULL,
        detail TEXT NOT NULL DEFAULT '',
        user   TEXT NOT NULL DEFAULT ''
     );
     CREATE TABLE users (
        id         INTEGER PRIMARY KEY,
        uid        TEXT NOT NULL UNIQUE,
        phone      TEXT NOT NULL UNIQUE,          -- login id = mobile number
        name       TEXT NOT NULL,
        role       TEXT NOT NULL CHECK (role IN ('owner','manager','cashier')),
        pin_hash   TEXT NOT NULL,
        active     INTEGER NOT NULL DEFAULT 1,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL
     );",
    // v3 — split payments, customers, reservations, cash book, staff and salary
    "ALTER TABLE bills ADD COLUMN split INTEGER NOT NULL DEFAULT 0;      -- 1 = paid in parts, see bill_payments
     CREATE TABLE bill_payments (
        id      INTEGER PRIMARY KEY,
        bill_id INTEGER NOT NULL REFERENCES bills(id),
        mode    TEXT NOT NULL CHECK (mode IN ('Cash','UPI','Card','Credit')),
        amount  INTEGER NOT NULL CHECK (amount > 0)
     );
     CREATE INDEX idx_pay_bill ON bill_payments(bill_id);
     CREATE INDEX idx_bills_phone ON bills(phone) WHERE phone != '';
     CREATE TABLE customers (
        id          INTEGER PRIMARY KEY,
        uid         TEXT NOT NULL UNIQUE,
        phone       TEXT NOT NULL UNIQUE,         -- 10 digits
        name        TEXT NOT NULL DEFAULT '',
        address     TEXT NOT NULL DEFAULT '',
        gstin       TEXT NOT NULL DEFAULT '',
        birthday    TEXT NOT NULL DEFAULT '',     -- MM-DD
        anniversary TEXT NOT NULL DEFAULT '',     -- MM-DD
        notes       TEXT NOT NULL DEFAULT '',
        created_at  TEXT NOT NULL,
        updated_at  TEXT NOT NULL,
        deleted_at  TEXT
     );
     CREATE INDEX idx_customers_name ON customers(name);
     CREATE TABLE reservations (
        id         INTEGER PRIMARY KEY,
        uid        TEXT NOT NULL UNIQUE,
        kind       TEXT NOT NULL CHECK (kind IN ('table','room')),
        guest      TEXT NOT NULL,
        phone      TEXT NOT NULL DEFAULT '',
        party      INTEGER NOT NULL DEFAULT 2,
        table_id   INTEGER REFERENCES hrc_tables(id),
        room_id    INTEGER REFERENCES hrc_rooms(id),
        start_at   TEXT NOT NULL,                 -- YYYY-MM-DDTHH:MM
        nights     INTEGER NOT NULL DEFAULT 1,
        advance    INTEGER NOT NULL DEFAULT 0,
        note       TEXT NOT NULL DEFAULT '',
        status     TEXT NOT NULL DEFAULT 'booked' CHECK (status IN ('booked','arrived','cancelled','no_show')),
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL
     );
     CREATE INDEX idx_resv_start ON reservations(start_at);
     CREATE TABLE cashbook (
        id         INTEGER PRIMARY KEY,
        uid        TEXT NOT NULL UNIQUE,
        day        TEXT NOT NULL,
        kind       TEXT NOT NULL CHECK (kind IN ('income','expense')),
        category   TEXT NOT NULL,
        amount     INTEGER NOT NULL CHECK (amount > 0),
        mode       TEXT NOT NULL CHECK (mode IN ('Cash','UPI','Card','Bank')),
        note       TEXT NOT NULL DEFAULT '',
        ref        TEXT NOT NULL DEFAULT '',      -- e.g. salary:12:2026-12
        user       TEXT NOT NULL DEFAULT '',
        created_at TEXT NOT NULL,
        deleted_at TEXT
     );
     CREATE INDEX idx_cashbook_day ON cashbook(day) WHERE deleted_at IS NULL;
     CREATE TABLE employees (
        id         INTEGER PRIMARY KEY,
        uid        TEXT NOT NULL UNIQUE,
        name       TEXT NOT NULL,
        phone      TEXT NOT NULL DEFAULT '',
        job        TEXT NOT NULL DEFAULT '',
        pay_type   TEXT NOT NULL DEFAULT 'monthly' CHECK (pay_type IN ('monthly','daily')),
        salary     INTEGER NOT NULL DEFAULT 0,    -- paise per month, or per day
        joined     TEXT NOT NULL DEFAULT '',
        active     INTEGER NOT NULL DEFAULT 1,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL
     );
     CREATE TABLE attendance (
        employee_id INTEGER NOT NULL REFERENCES employees(id),
        day         TEXT NOT NULL,
        status      TEXT NOT NULL CHECK (status IN ('P','A','H','L')),  -- present, absent, half day, paid leave
        PRIMARY KEY (employee_id, day)
     ) WITHOUT ROWID;
     CREATE TABLE emp_advances (
        id          INTEGER PRIMARY KEY,
        employee_id INTEGER NOT NULL REFERENCES employees(id),
        day         TEXT NOT NULL,
        amount      INTEGER NOT NULL CHECK (amount > 0),
        note        TEXT NOT NULL DEFAULT '',
        created_at  TEXT NOT NULL
     );
     CREATE TABLE salaries (
        id          INTEGER PRIMARY KEY,
        employee_id INTEGER NOT NULL REFERENCES employees(id),
        month       TEXT NOT NULL,                -- YYYY-MM
        paid_days   REAL NOT NULL,
        gross       INTEGER NOT NULL,
        bonus       INTEGER NOT NULL DEFAULT 0,
        deduction   INTEGER NOT NULL DEFAULT 0,
        advance     INTEGER NOT NULL DEFAULT 0,
        net         INTEGER NOT NULL,
        mode        TEXT NOT NULL,
        paid_at     TEXT NOT NULL,
        UNIQUE (employee_id, month)
     );
     -- phone numbers on older bills: keep the last 10 digits, then build customer records from them
     UPDATE bills SET phone = substr(phone, -10) WHERE length(phone) > 10;
     INSERT OR IGNORE INTO customers(uid, phone, name, created_at, updated_at)
        SELECT lower(hex(randomblob(16))), phone,
               COALESCE((SELECT customer FROM bills b2 WHERE b2.phone = b.phone AND customer != 'Walk-in Customer' ORDER BY id DESC LIMIT 1), ''),
               MIN(created_at), MAX(created_at)
        FROM bills b WHERE phone != '' AND length(phone) = 10 GROUP BY phone;",
    // v4 — customers known by name only (no mobile number)
    "CREATE INDEX idx_bills_customer_nophone ON bills(customer) WHERE phone = '';
     INSERT OR IGNORE INTO customers(uid, phone, name, created_at, updated_at)
        SELECT lower(hex(randomblob(16))), '~' || lower(trim(customer)), MAX(customer), MIN(created_at), MAX(created_at)
        FROM bills WHERE phone = '' AND customer NOT IN ('Walk-in Customer', '') AND source != 'import' GROUP BY lower(trim(customer));",
    // v5 — remember whether an item's price was typed with GST included
    "ALTER TABLE items ADD COLUMN gst_incl INTEGER NOT NULL DEFAULT 0;",
    // v6 — bill edit / cancel history
    "ALTER TABLE bills ADD COLUMN cancel_reason TEXT NOT NULL DEFAULT '';
     CREATE TABLE bill_edits (
        id      INTEGER PRIMARY KEY,
        bill_id INTEGER NOT NULL REFERENCES bills(id),
        at      TEXT NOT NULL,
        user    TEXT NOT NULL DEFAULT '',
        kind    TEXT NOT NULL CHECK (kind IN ('edit','cancel')),
        reason  TEXT NOT NULL DEFAULT '',
        before  TEXT NOT NULL DEFAULT ''
     );
     CREATE INDEX idx_bill_edits_bill ON bill_edits(bill_id);
     CREATE TABLE kot_log (
        id         INTEGER PRIMARY KEY,
        no         INTEGER NOT NULL,
        place      TEXT NOT NULL,
        created_at TEXT NOT NULL,
        items      TEXT NOT NULL,
        qty        INTEGER NOT NULL DEFAULT 0,
        user       TEXT NOT NULL DEFAULT ''
     );
     CREATE INDEX idx_kot_log_at ON kot_log(created_at);
     INSERT INTO kot_log(no, place, created_at, items, qty)
        SELECT k.no, COALESCE('Table ' || t.name, 'Room service'), k.created_at,
               COALESCE((SELECT group_concat(l.qty || ' x ' || l.name, ', ') FROM hrc_order_lines l WHERE l.kot_id = k.id), ''),
               (SELECT COALESCE(SUM(l.qty), 0) FROM hrc_order_lines l WHERE l.kot_id = k.id)
        FROM hrc_kots k JOIN hrc_orders o ON o.id = k.order_id LEFT JOIN hrc_tables t ON t.id = o.table_id;",
    // v7 — inventory (materials, recipes, suppliers, purchase), online channel, tokens
    "CREATE TABLE materials (
        id INTEGER PRIMARY KEY, name TEXT NOT NULL, unit TEXT NOT NULL, stock REAL NOT NULL DEFAULT 0,
        min_stock REAL NOT NULL DEFAULT 0, cost INTEGER NOT NULL DEFAULT 0, updated_at TEXT NOT NULL, deleted_at TEXT
     );
     CREATE TABLE recipes (item_id INTEGER NOT NULL REFERENCES items(id), material_id INTEGER NOT NULL REFERENCES materials(id), qty REAL NOT NULL, PRIMARY KEY (item_id, material_id));
     CREATE TABLE suppliers (
        id INTEGER PRIMARY KEY, name TEXT NOT NULL, phone TEXT NOT NULL DEFAULT '', gstin TEXT NOT NULL DEFAULT '',
        address TEXT NOT NULL DEFAULT '', due INTEGER NOT NULL DEFAULT 0, created_at TEXT NOT NULL, deleted_at TEXT
     );
     CREATE TABLE purchases (
        id INTEGER PRIMARY KEY, supplier_id INTEGER NOT NULL REFERENCES suppliers(id), invoice_no TEXT NOT NULL DEFAULT '', day TEXT NOT NULL,
        subtotal INTEGER NOT NULL, gst INTEGER NOT NULL, total INTEGER NOT NULL, paid INTEGER NOT NULL DEFAULT 0, mode TEXT NOT NULL DEFAULT '',
        note TEXT NOT NULL DEFAULT '', user TEXT NOT NULL DEFAULT '', created_at TEXT NOT NULL, cancelled INTEGER NOT NULL DEFAULT 0
     );
     CREATE TABLE purchase_lines (
        id INTEGER PRIMARY KEY, purchase_id INTEGER NOT NULL REFERENCES purchases(id), kind TEXT NOT NULL, ref_id INTEGER NOT NULL,
        name TEXT NOT NULL, qty REAL NOT NULL, rate INTEGER NOT NULL, gst INTEGER NOT NULL, amount INTEGER NOT NULL
     );
     CREATE TABLE stock_moves (
        id INTEGER PRIMARY KEY, material_id INTEGER, item_id INTEGER, qty REAL NOT NULL, kind TEXT NOT NULL,
        ref TEXT NOT NULL DEFAULT '', note TEXT NOT NULL DEFAULT '', user TEXT NOT NULL DEFAULT '', at TEXT NOT NULL
     );
     CREATE INDEX idx_stock_moves_at ON stock_moves(at);
     CREATE INDEX idx_purchases_day ON purchases(day);
     CREATE TABLE tokens (day TEXT NOT NULL, no INTEGER NOT NULL, bill_no TEXT NOT NULL, status TEXT NOT NULL, at TEXT NOT NULL, PRIMARY KEY (day, no));
     ALTER TABLE bills ADD COLUMN channel TEXT NOT NULL DEFAULT '';
     ALTER TABLE bills ADD COLUMN token INTEGER NOT NULL DEFAULT 0;",
    // v8 — allow the waiter role (users table had a fixed list of roles)
    "CREATE TABLE users_new (
        id         INTEGER PRIMARY KEY,
        uid        TEXT NOT NULL UNIQUE,
        phone      TEXT NOT NULL UNIQUE,
        name       TEXT NOT NULL,
        role       TEXT NOT NULL CHECK (role IN ('owner','manager','cashier','waiter')),
        pin_hash   TEXT NOT NULL,
        active     INTEGER NOT NULL DEFAULT 1,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL
     );
     INSERT INTO users_new(id, uid, phone, name, role, pin_hash, active, created_at, updated_at)
        SELECT id, uid, phone, name, role, pin_hash, active, created_at, updated_at FROM users;
     DROP TABLE users;
     ALTER TABLE users_new RENAME TO users;",
    // v9: a wrong bill the owner deleted: kept for the record, shown nowhere
    "ALTER TABLE bills ADD COLUMN hidden INTEGER NOT NULL DEFAULT 0;",
    // v10: counter running bills = open orders with no table and no room (the old rule needed exactly one)
    "-- nofk
     CREATE TABLE hrc_orders_new (
        id         INTEGER PRIMARY KEY,
        uid        TEXT NOT NULL UNIQUE,
        table_id   INTEGER REFERENCES hrc_tables(id),
        stay_id    INTEGER REFERENCES hrc_stays(id),
        status     TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open','billed','cancelled')),
        guests     INTEGER NOT NULL DEFAULT 1,
        customer   TEXT NOT NULL DEFAULT '',
        phone      TEXT NOT NULL DEFAULT '',
        bill_id    INTEGER REFERENCES bills(id),
        opened_at  TEXT NOT NULL,
        closed_at  TEXT,
        updated_at TEXT NOT NULL,
        CHECK (table_id IS NULL OR stay_id IS NULL)
     );
     INSERT INTO hrc_orders_new(id, uid, table_id, stay_id, status, guests, customer, phone, bill_id, opened_at, closed_at, updated_at)
        SELECT id, uid, table_id, stay_id, status, guests, customer, phone, bill_id, opened_at, closed_at, updated_at FROM hrc_orders;
     DROP TABLE hrc_orders;
     ALTER TABLE hrc_orders_new RENAME TO hrc_orders;
     CREATE UNIQUE INDEX idx_one_open_order_per_table ON hrc_orders(table_id) WHERE status = 'open' AND table_id IS NOT NULL;
     CREATE INDEX idx_orders_stay ON hrc_orders(stay_id) WHERE stay_id IS NOT NULL;
     CREATE INDEX idx_orders_open ON hrc_orders(status) WHERE status = 'open';",
    // v11: business documents (licences, certificates) kept inside the database so backups carry them
    "CREATE TABLE documents (
        id         INTEGER PRIMARY KEY,
        name       TEXT NOT NULL,
        file       TEXT NOT NULL,
        size       INTEGER NOT NULL,
        data       BLOB NOT NULL,
        user       TEXT NOT NULL DEFAULT '',
        created_at TEXT NOT NULL
     );",
    // v12: guest calls from the QR page (waiter / water / bill), staff IN-OUT punches and attendance PINs
    "CREATE TABLE hrc_calls (
        id         INTEGER PRIMARY KEY,
        table_id   INTEGER NOT NULL REFERENCES hrc_tables(id),
        kind       TEXT NOT NULL CHECK (kind IN ('waiter','water','bill')),
        status     TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open','done')),
        created_at TEXT NOT NULL,
        done_at    TEXT
     );
     CREATE INDEX idx_calls_open ON hrc_calls(status) WHERE status = 'open';
     CREATE TABLE att_punches (
        id          INTEGER PRIMARY KEY,
        employee_id INTEGER NOT NULL REFERENCES employees(id),
        day         TEXT NOT NULL,
        kind        TEXT NOT NULL CHECK (kind IN ('in','out','bad')),
        at          TEXT NOT NULL
     );
     CREATE INDEX idx_punch_day ON att_punches(employee_id, day);
     ALTER TABLE employees ADD COLUMN att_pin TEXT NOT NULL DEFAULT '';",
    // v13: printing results and an error log for support / developers
    "CREATE TABLE print_log (
        id      INTEGER PRIMARY KEY,
        at      TEXT NOT NULL,
        printer TEXT NOT NULL DEFAULT '',
        kind    TEXT NOT NULL,
        ref     TEXT NOT NULL DEFAULT '',
        ok      INTEGER NOT NULL,
        error   TEXT NOT NULL DEFAULT ''
     );
     CREATE TABLE error_log (
        id      INTEGER PRIMARY KEY,
        at      TEXT NOT NULL,
        source  TEXT NOT NULL,
        message TEXT NOT NULL,
        detail  TEXT NOT NULL DEFAULT '',
        user    TEXT NOT NULL DEFAULT ''
     );",
    // v14: a WhatsApp message can carry a file (PDF report) sent as a document
    "ALTER TABLE wa_outbox ADD COLUMN file TEXT NOT NULL DEFAULT '';",
    // v15: phones signed in to the HoReCa One app (owner and staff); only a hash of each token is kept
    "CREATE TABLE mobile_sessions (
        id         INTEGER PRIMARY KEY,
        token_hash TEXT NOT NULL UNIQUE,
        user_id    INTEGER NOT NULL REFERENCES users(id),
        device     TEXT NOT NULL DEFAULT '',
        created_at TEXT NOT NULL,
        last_seen  TEXT NOT NULL
     );",
    // v16: a menu item can be marked sold out (hidden from QR menus, cannot be ordered)
    "ALTER TABLE items ADD COLUMN off INTEGER NOT NULL DEFAULT 0;",
    // v17: a phone signed in as owner / manager can also open the shop's numbers from anywhere (through the cloud);
    // only a hash of that link's key is kept, and signing the phone out removes it
    "ALTER TABLE mobile_sessions ADD COLUMN remote_hash TEXT NOT NULL DEFAULT '';",
    // v18: bills made in the phone app while this PC was off, once added here (so none is added twice)
    "CREATE TABLE app_bills_in (
        id      TEXT PRIMARY KEY,
        bill_no TEXT NOT NULL,
        at      TEXT NOT NULL
     );",
    // v19: sizes (half/full) and add-ons for a menu item, combos made of other items
    "CREATE TABLE item_options (
        id         INTEGER PRIMARY KEY,
        item_id    INTEGER NOT NULL REFERENCES items(id),
        kind       TEXT NOT NULL CHECK (kind IN ('size','addon')),
        name       TEXT NOT NULL,
        price      INTEGER NOT NULL DEFAULT 0 CHECK (price >= 0),  -- paise before GST; size = full price, add-on = extra
        sort       INTEGER NOT NULL DEFAULT 0,
        deleted_at TEXT
     );
     CREATE INDEX idx_item_options_item ON item_options(item_id);
     CREATE TABLE combo_parts (
        combo_id INTEGER NOT NULL REFERENCES items(id),
        item_id  INTEGER NOT NULL REFERENCES items(id),
        qty      INTEGER NOT NULL DEFAULT 1 CHECK (qty > 0),
        PRIMARY KEY (combo_id, item_id)
     );
     ALTER TABLE bill_lines ADD COLUMN opts TEXT NOT NULL DEFAULT '';
     ALTER TABLE hrc_order_lines ADD COLUMN opts TEXT NOT NULL DEFAULT '';",
    // v20: kitchen stations on every KOT line, and the kitchen display status (ready / served) per KOT and station
    "ALTER TABLE kot_log ADD COLUMN lines TEXT NOT NULL DEFAULT '';   -- JSON [[name, qty, note, station]]
     CREATE TABLE kot_status (
        no      INTEGER NOT NULL,
        station TEXT NOT NULL,
        status  TEXT NOT NULL CHECK (status IN ('ready','served')),
        at      TEXT NOT NULL,
        PRIMARY KEY (no, station)
     );
     -- loyalty points by mobile number: + earned by a bill, - used on a bill (see loyalty.rs)
     CREATE TABLE loyalty_points (
        id      INTEGER PRIMARY KEY,
        phone   TEXT NOT NULL,
        bill_id INTEGER NOT NULL REFERENCES bills(id),
        points  INTEGER NOT NULL,
        kind    TEXT NOT NULL CHECK (kind IN ('earn','redeem')),
        at      TEXT NOT NULL
     );
     CREATE INDEX idx_loyalty_phone ON loyalty_points(phone);
     CREATE INDEX idx_loyalty_bill ON loyalty_points(bill_id);",
    // v21: hotel PMS phase 1 — room floor and capacity, guest ID details, agreed rate, group bookings, room moves
    "ALTER TABLE hrc_rooms ADD COLUMN floor TEXT NOT NULL DEFAULT '';
     ALTER TABLE hrc_rooms ADD COLUMN capacity INTEGER NOT NULL DEFAULT 2;
     ALTER TABLE hrc_stays ADD COLUMN id_type TEXT NOT NULL DEFAULT '';
     ALTER TABLE hrc_stays ADD COLUMN address TEXT NOT NULL DEFAULT '';
     ALTER TABLE hrc_stays ADD COLUMN rate INTEGER NOT NULL DEFAULT 0;          -- agreed rate per night, 0 = room rate
     ALTER TABLE hrc_stays ADD COLUMN resv_id INTEGER REFERENCES reservations(id);
     ALTER TABLE hrc_stays ADD COLUMN group_name TEXT NOT NULL DEFAULT '';
     ALTER TABLE reservations ADD COLUMN group_name TEXT NOT NULL DEFAULT '';
     ALTER TABLE reservations ADD COLUMN source TEXT NOT NULL DEFAULT '';        -- walk-in, phone, website, OTA, agent
     ALTER TABLE reservations ADD COLUMN rate INTEGER NOT NULL DEFAULT 0;        -- agreed rate per night, 0 = room rate
     CREATE TABLE room_moves (
        id        INTEGER PRIMARY KEY,
        stay_id   INTEGER NOT NULL REFERENCES hrc_stays(id),
        from_room INTEGER NOT NULL REFERENCES hrc_rooms(id),
        to_room   INTEGER NOT NULL REFERENCES hrc_rooms(id),
        reason    TEXT NOT NULL DEFAULT '',
        keep_rate INTEGER NOT NULL DEFAULT 0,
        at        TEXT NOT NULL,
        user      TEXT NOT NULL DEFAULT ''
     );",
    // v22: hotel PMS phases 2–5 — guest folio (charges, payments, company billing), housekeeping,
    // maintenance, lost & found, night audit
    "CREATE TABLE folio_items (
        id      INTEGER PRIMARY KEY,
        stay_id INTEGER NOT NULL REFERENCES hrc_stays(id),
        kind    TEXT NOT NULL,                        -- room, restaurant, laundry, minibar, extra_bed, late_checkout, other
        name    TEXT NOT NULL,
        qty     INTEGER NOT NULL DEFAULT 1 CHECK (qty > 0),
        price   INTEGER NOT NULL CHECK (price >= 0),  -- paise before GST
        gst     INTEGER NOT NULL DEFAULT 0,
        item_id INTEGER REFERENCES items(id),
        opts    TEXT NOT NULL DEFAULT '',
        night   TEXT,                                 -- the night a room charge is for (night audit)
        folio   TEXT NOT NULL DEFAULT 'guest' CHECK (folio IN ('guest','company')),
        void    INTEGER NOT NULL DEFAULT 0,
        void_reason TEXT NOT NULL DEFAULT '',
        at      TEXT NOT NULL,
        user    TEXT NOT NULL DEFAULT ''
     );
     CREATE INDEX idx_folio_stay ON folio_items(stay_id);
     CREATE UNIQUE INDEX idx_folio_night ON folio_items(stay_id, night) WHERE kind = 'room' AND void = 0;
     CREATE TABLE folio_payments (
        id      INTEGER PRIMARY KEY,
        stay_id INTEGER NOT NULL REFERENCES hrc_stays(id),
        kind    TEXT NOT NULL CHECK (kind IN ('advance','payment','refund')),
        mode    TEXT NOT NULL,
        amount  INTEGER NOT NULL CHECK (amount > 0),
        note    TEXT NOT NULL DEFAULT '',
        at      TEXT NOT NULL,
        user    TEXT NOT NULL DEFAULT ''
     );
     CREATE INDEX idx_folio_pay_stay ON folio_payments(stay_id);
     ALTER TABLE hrc_stays ADD COLUMN company TEXT NOT NULL DEFAULT '';
     ALTER TABLE hrc_stays ADD COLUMN company_gstin TEXT NOT NULL DEFAULT '';
     ALTER TABLE hrc_stays ADD COLUMN company_pays TEXT NOT NULL DEFAULT '';   -- '' | room | all
     ALTER TABLE hrc_stays ADD COLUMN company_bill_id INTEGER REFERENCES bills(id);
     ALTER TABLE hrc_rooms ADD COLUMN hk_by TEXT NOT NULL DEFAULT '';           -- housekeeping: who is cleaning it
     CREATE TABLE maint_tickets (
        id         INTEGER PRIMARY KEY,
        room_id    INTEGER REFERENCES hrc_rooms(id),
        issue      TEXT NOT NULL,
        priority   TEXT NOT NULL DEFAULT 'normal' CHECK (priority IN ('low','normal','urgent')),
        status     TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open','done')),
        block      INTEGER NOT NULL DEFAULT 0,
        note       TEXT NOT NULL DEFAULT '',
        created_at TEXT NOT NULL,
        done_at    TEXT,
        user       TEXT NOT NULL DEFAULT ''
     );
     CREATE TABLE lost_found (
        id          INTEGER PRIMARY KEY,
        room_id     INTEGER REFERENCES hrc_rooms(id),
        item        TEXT NOT NULL,
        found_by    TEXT NOT NULL DEFAULT '',
        found_at    TEXT NOT NULL,
        status      TEXT NOT NULL DEFAULT 'kept' CHECK (status IN ('kept','returned','disposed')),
        returned_to TEXT NOT NULL DEFAULT '',
        done_at     TEXT
     );
     CREATE TABLE night_audits (
        day          TEXT PRIMARY KEY,
        at           TEXT NOT NULL,
        user         TEXT NOT NULL DEFAULT '',
        rooms        INTEGER NOT NULL,
        occupied     INTEGER NOT NULL,
        room_revenue INTEGER NOT NULL,
        posted       INTEGER NOT NULL,
        no_shows     INTEGER NOT NULL,
        sales        INTEGER NOT NULL,
        cash         INTEGER NOT NULL,
        online       INTEGER NOT NULL
     );",
    // v23: banquet & events, travel agents and their commission, guest ID photos
    "CREATE TABLE halls (
        id         INTEGER PRIMARY KEY,
        name       TEXT NOT NULL,
        capacity   INTEGER NOT NULL DEFAULT 100,
        rate       INTEGER NOT NULL DEFAULT 0,          -- paise per event, before GST
        gst        INTEGER NOT NULL DEFAULT 18,
        deleted_at TEXT
     );
     CREATE TABLE events (
        id          INTEGER PRIMARY KEY,
        hall_id     INTEGER NOT NULL REFERENCES halls(id),
        title       TEXT NOT NULL,
        kind        TEXT NOT NULL DEFAULT 'Other',
        client      TEXT NOT NULL,
        phone       TEXT NOT NULL DEFAULT '',
        company     TEXT NOT NULL DEFAULT '',
        gstin       TEXT NOT NULL DEFAULT '',
        day         TEXT NOT NULL,                      -- YYYY-MM-DD
        start_time  TEXT NOT NULL,                      -- HH:MM
        end_time    TEXT NOT NULL,
        guests      INTEGER NOT NULL DEFAULT 0,
        status      TEXT NOT NULL DEFAULT 'enquiry' CHECK (status IN ('enquiry','tentative','confirmed','done','cancelled')),
        hall_rate   INTEGER NOT NULL DEFAULT 0,
        hall_gst    INTEGER NOT NULL DEFAULT 18,
        plate_rate  INTEGER NOT NULL DEFAULT 0,         -- food per plate, before GST
        plate_gst   INTEGER NOT NULL DEFAULT 5,
        plates      INTEGER NOT NULL DEFAULT 0,
        extras      TEXT NOT NULL DEFAULT '[]',         -- JSON [{name, amount, gst}]
        menu        TEXT NOT NULL DEFAULT '',
        notes       TEXT NOT NULL DEFAULT '',
        bill_id     INTEGER REFERENCES bills(id),
        created_at  TEXT NOT NULL,
        updated_at  TEXT NOT NULL,
        user        TEXT NOT NULL DEFAULT ''
     );
     CREATE INDEX idx_events_day ON events(day);
     CREATE TABLE event_payments (
        id       INTEGER PRIMARY KEY,
        event_id INTEGER NOT NULL REFERENCES events(id),
        kind     TEXT NOT NULL CHECK (kind IN ('advance','refund')),
        mode     TEXT NOT NULL,
        amount   INTEGER NOT NULL CHECK (amount > 0),
        at       TEXT NOT NULL,
        user     TEXT NOT NULL DEFAULT ''
     );
     CREATE TABLE agents (
        id         INTEGER PRIMARY KEY,
        name       TEXT NOT NULL,
        phone      TEXT NOT NULL DEFAULT '',
        gstin      TEXT NOT NULL DEFAULT '',
        pct        INTEGER NOT NULL DEFAULT 10,         -- commission % of room rent (before GST)
        deleted_at TEXT
     );
     ALTER TABLE reservations ADD COLUMN agent_id INTEGER REFERENCES agents(id);
     ALTER TABLE hrc_stays ADD COLUMN agent_id INTEGER REFERENCES agents(id);
     CREATE TABLE agent_commissions (
        id       INTEGER PRIMARY KEY,
        agent_id INTEGER NOT NULL REFERENCES agents(id),
        stay_id  INTEGER NOT NULL REFERENCES hrc_stays(id),
        bill_id  INTEGER REFERENCES bills(id),
        guest    TEXT NOT NULL DEFAULT '',
        base     INTEGER NOT NULL,
        pct      INTEGER NOT NULL,
        amount   INTEGER NOT NULL,
        status   TEXT NOT NULL DEFAULT 'due' CHECK (status IN ('due','paid','cancelled')),
        at       TEXT NOT NULL,
        paid_at  TEXT,
        mode     TEXT NOT NULL DEFAULT ''
     );
     CREATE UNIQUE INDEX idx_agent_comm_stay ON agent_commissions(stay_id);
     CREATE TABLE guest_ids (
        stay_id INTEGER PRIMARY KEY REFERENCES hrc_stays(id),
        file    TEXT NOT NULL,
        data    BLOB NOT NULL,
        at      TEXT NOT NULL
     );",
    // v24 — 10-year speed: indexes the busy screens need once there are millions of bills
    "CREATE INDEX IF NOT EXISTS idx_bills_phone_day ON bills(phone, day, total) WHERE deleted_at IS NULL; -- customer visits, spend, last visit (index only)
     CREATE INDEX IF NOT EXISTS idx_bills_day_all   ON bills(day);                  -- bill register incl. cancelled bills
     CREATE INDEX IF NOT EXISTS idx_bills_deleted   ON bills(deleted_at) WHERE deleted_at IS NOT NULL;
     CREATE INDEX IF NOT EXISTS idx_hrc_kots_at     ON hrc_kots(created_at);
     CREATE INDEX IF NOT EXISTS idx_audit_action_at ON audit_log(action, at);
     CREATE INDEX IF NOT EXISTS idx_wa_created      ON wa_outbox(created_at);
     CREATE INDEX IF NOT EXISTS idx_qr_req_at       ON hrc_qr_requests(created_at);",
    // v25 — police guest register and Form C details on each stay; online check-in (link sent with the booking)
    "ALTER TABLE hrc_stays ADD COLUMN gender TEXT NOT NULL DEFAULT '';
     ALTER TABLE hrc_stays ADD COLUMN age INTEGER NOT NULL DEFAULT 0;
     ALTER TABLE hrc_stays ADD COLUMN nationality TEXT NOT NULL DEFAULT '';     -- '' = Indian
     ALTER TABLE hrc_stays ADD COLUMN coming_from TEXT NOT NULL DEFAULT '';
     ALTER TABLE hrc_stays ADD COLUMN going_to TEXT NOT NULL DEFAULT '';
     ALTER TABLE hrc_stays ADD COLUMN purpose TEXT NOT NULL DEFAULT '';
     ALTER TABLE hrc_stays ADD COLUMN foreign_doc TEXT NOT NULL DEFAULT '';     -- foreign guest: passport, visa, arrival in India (JSON, Form C)
     ALTER TABLE reservations ADD COLUMN ci_token TEXT NOT NULL DEFAULT '';     -- online check-in link (the cloud keeps only its hash)
     ALTER TABLE reservations ADD COLUMN ci_data TEXT NOT NULL DEFAULT '';      -- what the guest filled (JSON)
     ALTER TABLE reservations ADD COLUMN ci_at TEXT NOT NULL DEFAULT '';
     CREATE TABLE precheck_ids (
        resv_id INTEGER PRIMARY KEY REFERENCES reservations(id),
        file    TEXT NOT NULL,
        data    BLOB NOT NULL,
        at      TEXT NOT NULL
     );
     CREATE INDEX IF NOT EXISTS idx_stays_check_in ON hrc_stays(check_in);",
    // v26 — WhatsApp reminder before a booking (sent once)
    "ALTER TABLE reservations ADD COLUMN reminded INTEGER NOT NULL DEFAULT 0;",
    // v27 — automatic messages: feedback links and ratings, and which greetings went to whom
    "CREATE TABLE feedback (
        id          INTEGER PRIMARY KEY,
        kind        TEXT NOT NULL,                -- bill | stay
        ref         TEXT NOT NULL,                -- bill number
        token       TEXT NOT NULL UNIQUE,         -- link token (the cloud keeps only its hash)
        phone       TEXT NOT NULL,
        name        TEXT NOT NULL DEFAULT '',
        stars       INTEGER NOT NULL DEFAULT 0,
        comment     TEXT NOT NULL DEFAULT '',
        created_at  TEXT NOT NULL,
        due_at      TEXT NOT NULL,
        sent_at     TEXT NOT NULL DEFAULT '',
        answered_at TEXT NOT NULL DEFAULT ''
     );
     CREATE INDEX idx_feedback_phone ON feedback(phone, created_at);
     CREATE TABLE auto_sent (
        phone TEXT NOT NULL,
        kind  TEXT NOT NULL,                      -- birthday | anniversary | miss
        day   TEXT NOT NULL,
        PRIMARY KEY (phone, kind, day)
     );",
    // v28 — subscriptions: a PC set up before this keeps the basic software without a key (no trial end for it)
    "INSERT INTO settings(key, value) SELECT 'basic_free', '1' WHERE EXISTS (SELECT 1 FROM users)
       ON CONFLICT(key) DO NOTHING;",
];

#[cfg(test)]
pub fn migrate_for_tests(conn: &Connection) {
    migrate(conn).unwrap();
    // tests use the plain INV-00001 numbering
    conn.execute("INSERT OR REPLACE INTO settings(key, value) VALUES ('bill_fy', '0')", []).unwrap();
    // tests run with every plan feature (licence tests remove this to check the basic plan)
    conn.execute("INSERT OR REPLACE INTO settings(key, value) VALUES ('feature_key', 'TEST'), ('feature_mask', '65535')", []).unwrap();
}

#[cfg(test)]
pub fn migrate_to_for_tests(conn: &Connection, upto: usize) {
    migrate_upto(conn, upto).unwrap();
}

fn migrate(conn: &Connection) -> Res<()> {
    migrate_upto(conn, MIGRATIONS.len())
}

fn migrate_upto(conn: &Connection, upto: usize) -> Res<()> {
    let current: usize = conn
        .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
        .map_err(e)? as usize;
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(current).take(upto.saturating_sub(current)) {
        // a table rebuild (SQLite's documented 12-step change): foreign keys off while the table is swapped
        let nofk = sql.trim_start().starts_with("-- nofk");
        if nofk {
            conn.execute_batch("PRAGMA foreign_keys = OFF;").map_err(e)?;
        }
        let tx = conn.unchecked_transaction().map_err(e)?;
        tx.execute_batch(sql).map_err(e)?;
        if nofk {
            let bad: i64 = tx.query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |r| r.get(0)).map_err(e)?;
            if bad > 0 {
                return Err(format!("Database update {} stopped: {bad} broken links", i + 1));
            }
        }
        tx.execute_batch(&format!("PRAGMA user_version = {}", i + 1)).map_err(e)?;
        tx.commit().map_err(e)?;
        if nofk {
            conn.execute_batch("PRAGMA foreign_keys = ON;").map_err(e)?;
        }
    }
    Ok(())
}

pub fn now_iso() -> String {
    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%.3f%:z").to_string()
}

pub fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

pub fn uid() -> String {
    uuid::Uuid::now_v7().to_string()
}

// ---------------------------------------------------------------- settings

pub fn get_settings(conn: &Connection) -> Res<HashMap<String, String>> {
    let mut st = conn.prepare("SELECT key, value FROM settings").map_err(e)?;
    let rows = st
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(e)?
        .collect::<Result<HashMap<String, String>, _>>()
        .map_err(e)?;
    Ok(rows)
}

pub fn save_settings(conn: &mut Connection, values: HashMap<String, String>) -> Res<()> {
    let tx = conn.transaction().map_err(e)?;
    for (k, v) in values {
        tx.execute(
            "INSERT INTO settings(key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![k, v],
        )
        .map_err(e)?;
    }
    tx.commit().map_err(e)
}

// ---------------------------------------------------------------- items

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Item {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub hsn: String,
    pub cat: String,
    pub price: i64,
    pub gst: i64,
    pub stock: i64,
    pub kind: String,
    pub veg: bool,
    pub track_stock: bool,
    /// The price was typed with GST included (it is stored without GST either way).
    pub gst_incl: bool,
    /// Sold out for now: hidden from guest QR menus and cannot be added to orders.
    #[serde(default)]
    pub off: bool,
}

pub const ITEM_COLS: &str = "id, code, name, hsn, cat, price, gst, stock, kind, veg, track_stock, gst_incl, off";

pub fn item_from_row(r: &rusqlite::Row) -> rusqlite::Result<Item> {
    Ok(Item {
        id: r.get(0)?,
        code: r.get(1)?,
        name: r.get(2)?,
        hsn: r.get(3)?,
        cat: r.get(4)?,
        price: r.get(5)?,
        gst: r.get(6)?,
        stock: r.get(7)?,
        kind: r.get(8)?,
        veg: r.get::<_, i64>(9)? == 1,
        track_stock: r.get::<_, i64>(10)? == 1,
        gst_incl: r.get::<_, i64>(11)? == 1,
        off: r.get::<_, i64>(12)? == 1,
    })
}

/// Sellable items (goods and menu). Hidden service items such as room charges are excluded.
pub fn list_items(conn: &Connection) -> Res<Vec<Item>> {
    let mut st = conn
        .prepare(&format!("SELECT {ITEM_COLS} FROM items WHERE deleted_at IS NULL AND kind != 'service' ORDER BY cat, name"))
        .map_err(e)?;
    let items = st.query_map([], item_from_row).map_err(e)?.collect::<Result<Vec<_>, _>>().map_err(e)?;
    Ok(items)
}

pub fn get_item(conn: &Connection, id: i64) -> Res<Item> {
    conn.query_row(&format!("SELECT {ITEM_COLS} FROM items WHERE id = ?1 AND deleted_at IS NULL"), params![id], item_from_row)
        .map_err(|_| format!("Item {id} not found"))
}

#[derive(Deserialize, Debug)]
pub struct ItemInput {
    pub id: Option<i64>,
    pub name: String,
    pub cat: String,
    pub price: i64,
    pub gst: i64,
    pub veg: bool,
    pub kind: String,
    pub code: Option<String>,
    /// `price` includes GST; it is converted to the price before GST.
    #[serde(default)]
    pub gst_incl: bool,
}

/// Price the guest pays (GST added), rounded to the paisa. Item prices are stored before GST.
pub fn with_gst(price: i64, gst: i64) -> i64 {
    (price * (100 + gst) + 50) / 100
}

/// Price before GST from a price that includes GST (paise, rounded).
pub fn ex_gst(price: i64, gst: i64) -> i64 {
    ((price as f64) * 100.0 / (100 + gst) as f64).round() as i64
}

/// Add or edit an item (used by the Menu screen).
pub fn save_item(conn: &Connection, it: ItemInput) -> Res<Item> {
    let name = it.name.trim();
    if name.is_empty() || name.len() > 80 {
        return Err("Item name is required (max 80 characters)".into());
    }
    if it.price < 0 || it.price > 100_000_000 {
        return Err("Price is out of range".into());
    }
    if !crate::importer::GST_RATES.contains(&it.gst) {
        return Err("GST must be 0, 3, 5, 12, 18, 28 or 40".into());
    }
    let price = if it.gst_incl { ex_gst(it.price, it.gst) } else { it.price };
    let incl = it.gst_incl as i64;
    let kind = if it.kind == "menu" { "menu" } else { "goods" };
    let track = if kind == "menu" { 0 } else { 1 };
    let now = now_iso();
    match it.id {
        Some(id) => {
            conn.execute(
                "UPDATE items SET name=?1, cat=?2, price=?3, gst=?4, veg=?5, updated_at=?6, gst_incl=?8 WHERE id=?7 AND deleted_at IS NULL",
                params![name, it.cat.trim(), price, it.gst, it.veg as i64, now, id, incl],
            )
            .map_err(e)?;
            get_item(conn, id)
        }
        None => {
            let code = it.code.filter(|c| !c.trim().is_empty()).unwrap_or_else(|| format!("M{}", &uid()[24..32]));
            conn.execute(
                "INSERT INTO items(uid, code, name, cat, price, gst, stock, kind, veg, track_stock, updated_at, gst_incl) VALUES (?1,?2,?3,?4,?5,?6,0,?7,?8,?9,?10,?11)",
                params![uid(), code.trim(), name, it.cat.trim(), price, it.gst, kind, it.veg as i64, track, now, incl],
            )
            .map_err(|err| if err.to_string().contains("UNIQUE") { "That code is already used".to_string() } else { err.to_string() })?;
            get_item(conn, conn.last_insert_rowid())
        }
    }
}

/// Marks a menu item sold out (or back on). Audited.
pub fn set_item_off(conn: &Connection, id: i64, off: bool) -> Res<Item> {
    let it = get_item(conn, id)?;
    conn.execute("UPDATE items SET off=?1, updated_at=?2 WHERE id=?3", params![off as i64, now_iso(), id]).map_err(e)?;
    audit(conn, if off { "item_sold_out" } else { "item_available" }, &it.name)?;
    get_item(conn, id)
}

pub fn delete_item(conn: &Connection, id: i64) -> Res<()> {
    conn.execute("UPDATE items SET deleted_at = ?1, updated_at = ?1 WHERE id = ?2", params![now_iso(), id]).map_err(e)?;
    Ok(())
}

/// Starter items on first run (the client adds their own items later).
pub fn seed_items(conn: &mut Connection) -> Res<()> {
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM items", [], |r| r.get(0)).map_err(e)?;
    if count > 0 {
        return Ok(());
    }
    let rows: &[(&str, &str, &str, &str, i64, i64, i64)] = &[
        ("R101", "Basmati Rice 5kg", "1006", "Grocery", 54000, 5, 42),
        ("G201", "Amul Ghee 1L", "0405", "Dairy", 62000, 12, 18),
        ("S301", "Tata Salt 1kg", "2501", "Grocery", 2800, 0, 120),
        ("D401", "Surf Excel 2kg", "3402", "Home Care", 39800, 18, 6),
        ("B501", "Parle-G Family Pack", "1905", "Snacks", 8500, 18, 64),
        ("O601", "Fortune Mustard Oil 1L", "1514", "Grocery", 17500, 5, 3),
        ("T701", "Tata Tea Gold 500g", "0902", "Grocery", 31000, 5, 25),
        ("A801", "Aashirvaad Atta 10kg", "1101", "Grocery", 46500, 0, 14),
        ("C901", "Colgate Strong Teeth 200g", "3306", "Personal", 11800, 18, 2),
        ("M110", "Maggi Noodles 12 Pack", "1902", "Snacks", 16800, 12, 30),
    ];
    let tx = conn.transaction().map_err(e)?;
    let now = now_iso();
    for (code, name, hsn, cat, price, gst, stock) in rows {
        tx.execute(
            "INSERT INTO items(uid, code, name, hsn, cat, price, gst, stock, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![uid(), code, name, hsn, cat, price, gst, stock, now],
        )
        .map_err(e)?;
    }
    tx.commit().map_err(e)
}

// ---------------------------------------------------------------- bills

#[derive(Serialize, Clone, Debug)]
pub struct BillSummary {
    pub no: String,
    pub customer: String,
    pub mode: String,
    pub total: i64,
    pub created_at: String,
    pub synced: bool,
    /// token number for the token TV (0 = none)
    #[serde(default)]
    pub token: i64,
}

#[derive(Deserialize, Debug)]
pub struct NewLine {
    pub item_id: i64,
    pub qty: i64,
    /// chosen size / add-on ids (see options.rs)
    #[serde(default)]
    pub opts: Vec<i64>,
}

#[derive(Deserialize, Debug)]
pub struct NewBill {
    pub customer: String,
    #[serde(default)]
    pub phone: Option<String>,
    pub mode: String,
    pub discount: i64, // paise
    pub lines: Vec<NewLine>,
    #[serde(default)]
    pub split: Vec<Pay>,
    /// send the bill to the customer's WhatsApp (when a number is given); default yes
    #[serde(default)]
    pub whatsapp: Option<bool>,
    /// online order channel: "zomato" | "swiggy" (the platform owes the money until it settles)
    #[serde(default)]
    pub channel: Option<String>,
    /// bill date YYYY-MM-DD when it is not today (needs the bill_date permission)
    #[serde(default)]
    pub day: Option<String>,
    /// loyalty points the customer uses on this bill (1 point = ₹1)
    #[serde(default)]
    pub redeem: i64,
}

thread_local! {
    /// Date of the bill being written (None = today). Set only around one save, inside its transaction.
    static BILL_DAY: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
    /// Number and time of a bill made in the phone app while this PC was off (it keeps them). Set only around one save.
    static BILL_FIXED: std::cell::RefCell<Option<(String, String)>> = const { std::cell::RefCell::new(None) };
}

/// Day the next bill is written on.
pub fn bill_day() -> String {
    BILL_DAY.with(|d| d.borrow().clone()).unwrap_or_else(today)
}

/// Checks a chosen bill date: up to 365 days back or 30 days ahead, and the bill_date permission.
fn check_bill_day(conn: &Connection, day: &str) -> Res<Option<String>> {
    let t = today();
    if day.is_empty() || day == t {
        return Ok(None);
    }
    let d = chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d").map_err(|_| "Choose a valid bill date".to_string())?;
    let now = chrono::NaiveDate::parse_from_str(&t, "%Y-%m-%d").map_err(e)?;
    let diff = (d - now).num_days();
    if !(-365..=30).contains(&diff) {
        return Err("The bill date can be up to 1 year back or 30 days ahead".into());
    }
    crate::auth::can(conn, "bill_date")?;
    Ok(Some(day.to_string()))
}

/// One part of a split payment (paise).
#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct Pay {
    pub mode: String,
    pub amount: i64,
}

pub const MODES: [&str; 4] = ["Cash", "UPI", "Card", "Credit"];

/// Last 10 digits of a phone number, or empty.
pub fn phone10(p: &str) -> String {
    let d: String = p.chars().filter(|c| c.is_ascii_digit()).collect();
    if d.len() >= 10 { d[d.len() - 10..].to_string() } else { String::new() }
}

/// Split payment: every part except the last is taken as entered; the last part gets the rest of the bill.
/// Returns (primary mode, parts) — parts is empty for a single-mode bill.
pub fn settle_parts(mode: &str, split: &[Pay], total: i64) -> Res<(String, Vec<Pay>)> {
    if split.len() < 2 {
        let m = split.first().map(|p| p.mode.as_str()).unwrap_or(mode);
        if !MODES.contains(&m) {
            return Err("Invalid payment mode".into());
        }
        return Ok((m.to_string(), vec![]));
    }
    let (fixed, last) = split.split_at(split.len() - 1);
    if fixed.iter().any(|p| p.amount < 0) {
        return Err("Payment amounts cannot be negative".into());
    }
    let rest = total - fixed.iter().map(|p| p.amount).sum::<i64>();
    if rest < 0 {
        return Err(format!("Payment parts are ₹{:.2} more than the bill", -rest as f64 / 100.0));
    }
    let mut merged: Vec<Pay> = vec![];
    for p in fixed.iter().cloned().chain(std::iter::once(Pay { mode: last[0].mode.clone(), amount: rest })).filter(|p| p.amount > 0) {
        if !MODES.contains(&p.mode.as_str()) {
            return Err("Invalid payment mode".into());
        }
        match merged.iter_mut().find(|m| m.mode == p.mode) {
            Some(m) => m.amount += p.amount,
            None => merged.push(p),
        }
    }
    merged.sort_by(|a, b| b.amount.cmp(&a.amount));
    match merged.len() {
        0 => Ok((mode.to_string(), vec![])),
        1 => Ok((merged[0].mode.clone(), vec![])),
        _ => Ok((merged[0].mode.clone(), merged)),
    }
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Totals {
    pub subtotal: i64,
    pub discount: i64,
    pub gst: i64,
    pub round_off: i64,
    pub total: i64,
}

/// Bill totals. Discount applies before GST (it reduces taxable value). Total rounds to the nearest rupee.
/// Takes a list of (price paise, qty, gst%).
pub fn compute_totals(lines: &[(i64, i64, i64)], discount: i64) -> Totals {
    let subtotal: i64 = lines.iter().map(|(p, q, _)| p * q).sum();
    let discount = discount.clamp(0, subtotal);
    let factor = if subtotal > 0 { (subtotal - discount) as f64 / subtotal as f64 } else { 0.0 };
    let gst_raw: f64 = lines.iter().map(|(p, q, g)| (p * q) as f64 * *g as f64 / 100.0).sum();
    let gst = (gst_raw * factor).round() as i64;
    let raw = subtotal - discount + gst;
    let total = ((raw as f64) / 100.0).round() as i64 * 100;
    Totals { subtotal, discount, gst, round_off: total - raw, total }
}

/// Financial year (1 April – 31 March) of a YYYY-MM-DD day: (start year, "26-27").
pub fn fy_of(day: &str) -> (i32, String) {
    let y: i32 = day.get(0..4).and_then(|v| v.parse().ok()).unwrap_or(2026);
    let m: u32 = day.get(5..7).and_then(|v| v.parse().ok()).unwrap_or(4);
    let start = if m >= 4 { y } else { y - 1 };
    (start, format!("{:02}-{:02}", start % 100, (start + 1) % 100))
}

fn setting(conn: &Connection, key: &str) -> Res<Option<String>> {
    conn.query_row("SELECT value FROM settings WHERE key = ?1", params![key], |r| r.get(0)).optional().map_err(e)
}

/// Bill prefix from Settings (letters, digits and '-' only; "INV" when empty).
pub fn bill_prefix(conn: &Connection) -> Res<String> {
    let p: String = setting(conn, "bill_prefix")?.unwrap_or_default().chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(8).collect();
    Ok(if p.is_empty() { "INV".into() } else { p.to_uppercase() })
}

/// Next bill number. With financial-year numbering (default) it is INV/26-27/00001 and starts again
/// every 1 April; otherwise INV-00001 running for ever. `save` stores the new counter.
fn bill_no(conn: &Connection, save: bool) -> Res<String> {
    let prefix = bill_prefix(conn)?;
    if setting(conn, "bill_fy")?.as_deref() == Some("0") {
        let n = setting(conn, "bill_seq")?.and_then(|v| v.parse::<i64>().ok()).unwrap_or(0) + 1;
        if save {
            conn.execute("INSERT INTO settings(key, value) VALUES ('bill_seq', ?1) ON CONFLICT(key) DO UPDATE SET value = excluded.value", params![n.to_string()]).map_err(e)?;
        }
        return Ok(if prefix == "INV" { format!("INV-{n:05}") } else { format!("{prefix}-{n:05}") });
    }
    let (start, fy) = fy_of(&bill_day());
    let key = format!("bill_seq_fy_{start}");
    let mut n = match setting(conn, &key)?.and_then(|v| v.parse::<i64>().ok()) {
        Some(v) => v + 1,
        // first bill of this numbering in the year: carry on from the bills already made this year
        None => conn
            .query_row(
                "SELECT COUNT(*) FROM bills WHERE day BETWEEN ?1 AND ?2 AND source != 'import' AND no NOT LIKE 'APP/%'",
                params![format!("{start}-04-01"), format!("{}-03-31", start + 1)],
                |r| r.get::<_, i64>(0),
            )
            .map_err(e)?
            + 1,
    };
    let mut no = format!("{prefix}/{fy}/{n:05}");
    while conn.query_row("SELECT 1 FROM bills WHERE no = ?1", params![no], |_| Ok(())).optional().map_err(e)?.is_some() {
        n += 1;
        no = format!("{prefix}/{fy}/{n:05}");
    }
    if save {
        conn.execute("INSERT INTO settings(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value", params![key, n.to_string()]).map_err(e)?;
    }
    Ok(no)
}

pub fn next_no(tx: &Transaction) -> Res<String> {
    bill_no(tx, true)
}

pub fn peek_next_no(conn: &Connection) -> Res<String> {
    bill_no(conn, false)
}

/// Bills and sales per financial year, newest first: (FY label, from, to, bills, sales).
pub fn fy_sessions(conn: &Connection) -> Res<Vec<(String, String, String, i64, i64)>> {
    let mut st = conn
        .prepare("SELECT CASE WHEN CAST(substr(day,6,2) AS INTEGER) >= 4 THEN CAST(substr(day,1,4) AS INTEGER) ELSE CAST(substr(day,1,4) AS INTEGER) - 1 END AS fy, COUNT(*), COALESCE(SUM(total),0) FROM bills WHERE deleted_at IS NULL GROUP BY fy ORDER BY fy DESC")
        .map_err(e)?;
    let mut out: Vec<(String, String, String, i64, i64)> = st
        .query_map([], |r| Ok((r.get::<_, i32>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?)))
        .map_err(e)?
        .filter_map(|x| x.ok())
        .map(|(s, n, t)| (fy_of(&format!("{s}-04-01")).1, format!("{s}-04-01"), format!("{}-03-31", s + 1), n, t))
        .collect();
    let (cur, label) = fy_of(&today());
    if !out.iter().any(|x| x.0 == label) {
        out.insert(0, (label, format!("{cur}-04-01"), format!("{}-03-31", cur + 1), 0, 0));
    }
    Ok(out)
}

/// A priced bill line. Price and GST always come from the database, never from the screen.
#[derive(Debug, Clone)]
pub struct PricedLine {
    pub item_id: i64,
    pub name: String,
    pub qty: i64,
    pub price: i64,
    pub gst: i64,
    pub track_stock: bool,
    /// chosen option ids ("3,7"), empty for a plain item
    pub opts: String,
}

/// Writes one bill inside an existing transaction: bill + lines + stock + credit ledger.
pub fn insert_bill(
    tx: &Transaction,
    customer: &str,
    phone: &str,
    mode: &str,
    source: &str,
    lines: &[PricedLine],
    discount: i64,
    split: &[Pay],
) -> Res<(i64, BillSummary)> {
    if lines.is_empty() {
        return Err("The bill has no items".into());
    }
    crate::auth::can(tx, "billing")?;
    // the subscription: no new bill after the plan or the trial ended (a bill already made in the owner app still lands)
    if BILL_FIXED.with(|f| f.borrow().is_none()) {
        crate::licence::billing_allowed(tx)?;
    }
    if discount > crate::loyalty::REDEEMED.with(|r| r.get()) {
        crate::auth::can(tx, "discount")?;
    }
    let t = compute_totals(&lines.iter().map(|l| (l.price, l.qty, l.gst)).collect::<Vec<_>>(), discount);
    let (mode, parts) = settle_parts(mode, split, t.total)?;
    let mode = mode.as_str();
    let fixed = BILL_FIXED.with(|f| f.borrow().clone());
    let no = match &fixed {
        Some((n, _)) => n.clone(),
        None => next_no(tx)?,
    };
    let day = bill_day();
    // a back- or forward-dated bill keeps the time of day it was made
    let now = match fixed {
        Some((_, at)) => at,
        None => {
            let n = now_iso();
            if day == today() { n } else { format!("{day}{}", &n[10..]) }
        }
    };
    let customer = if customer.trim().is_empty() { "Walk-in Customer".to_string() } else { customer.trim().to_string() };
    let phone = phone10(phone);
    tx.execute(
        "INSERT INTO bills(uid, no, customer, mode, subtotal, discount, gst, round_off, total, day, created_at, updated_at, phone, source, user, split)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?11,?12,?13,?14,?15)",
        params![uid(), no, customer, mode, t.subtotal, t.discount, t.gst, t.round_off, t.total, day, now, phone, source, current_user(), !parts.is_empty() as i64],
    )
    .map_err(e)?;
    let bill_id = tx.last_insert_rowid();
    write_bill_body(tx, bill_id, &customer, &phone, mode, &parts, lines, t.total, &now)?;
    // automatic messages: big-discount alert to the owner, feedback link to the customer later (never stop the bill)
    let _ = crate::auto::on_bill(tx, &no, t.subtotal, t.discount, &current_user());
    let _ = crate::auto::queue_feedback(tx, &no, &phone, &customer, source);
    Ok((bill_id, BillSummary { no, customer, mode: if parts.is_empty() { mode.to_string() } else { "Split".into() }, total: t.total, created_at: now, synced: false, token: 0 }))
}


/// `insert_bill`, with loyalty points used as part of the discount (they need no discount permission).
#[allow(clippy::too_many_arguments)]
pub fn insert_bill_points(tx: &Transaction, customer: &str, phone: &str, mode: &str, source: &str, lines: &[PricedLine], discount: i64, split: &[Pay], redeem: i64) -> Res<(i64, BillSummary)> {
    let subtotal: i64 = lines.iter().map(|l| l.price * l.qty).sum();
    let value = crate::loyalty::check_redeem(tx, phone, redeem, subtotal - discount.max(0))?;
    crate::loyalty::REDEEMED.with(|r| r.set(value));
    let saved = insert_bill(tx, customer, phone, mode, source, lines, discount.max(0) + value, split);
    crate::loyalty::REDEEMED.with(|r| r.set(0));
    let (id, bill) = saved?;
    if value > 0 {
        crate::loyalty::record_redeem(tx, id, phone, redeem)?;
        audit(tx, "points_used", &format!("{} · {redeem} points", bill.no))?;
    }
    Ok((id, bill))
}

/// Lines, payments, stock, customer and due of a bill whose header row already exists.
#[allow(clippy::too_many_arguments)]
fn write_bill_body(tx: &Connection, bill_id: i64, customer: &str, phone: &str, mode: &str, parts: &[Pay], lines: &[PricedLine], total: i64, now: &str) -> Res<()> {
    for p in parts {
        tx.execute("INSERT INTO bill_payments(bill_id, mode, amount) VALUES (?1,?2,?3)", params![bill_id, p.mode, p.amount]).map_err(e)?;
    }
    if !phone.is_empty() {
        upsert_customer(tx, phone, customer)?;
    } else if customer != "Walk-in Customer" {
        upsert_customer(tx, &name_key(customer), customer)?;
    }
    crate::loyalty::record_earn(tx, bill_id, phone, total)?;
    for l in lines {
        tx.execute(
            "INSERT INTO bill_lines(bill_id, item_id, name, qty, price, gst, amount, opts) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            params![bill_id, l.item_id, l.name, l.qty, l.price, l.gst, l.price * l.qty, l.opts],
        )
        .map_err(e)?;
        if l.track_stock {
            tx.execute("UPDATE items SET stock = stock - ?1, updated_at = ?2 WHERE id = ?3", params![l.qty, now, l.item_id]).map_err(e)?;
        }
    }
    crate::ops::consume(tx, bill_id, -1.0)?;
    let due = if parts.is_empty() { if mode == "Credit" { total } else { 0 } } else { parts.iter().filter(|p| p.mode == "Credit").map(|p| p.amount).sum() };
    if due > 0 && customer == "Walk-in Customer" {
        return Err("Enter the customer's name for a due (credit) bill".into());
    }
    if due > 0 {
        crate::auth::can(tx, "due")?;
        tx.execute(
            "INSERT INTO credit_balances(customer, amount, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(customer) DO UPDATE SET amount = amount + excluded.amount, updated_at = excluded.updated_at",
            params![customer, due, now],
        )
        .map_err(e)?;
    }
    Ok(())
}

/// Undo what a bill did: put stock back and take its due off the customer's balance. Lines and payments are deleted.
fn undo_bill_body(tx: &Connection, bill_id: i64, delete_lines: bool) -> Res<()> {
    let now = now_iso();
    let (customer, mode, total): (String, String, i64) =
        tx.query_row("SELECT customer, mode, total FROM bills WHERE id=?1", params![bill_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(e)?;
    let split_due: i64 = tx.query_row("SELECT COALESCE(SUM(amount),0) FROM bill_payments WHERE bill_id=?1 AND mode='Credit'", params![bill_id], |r| r.get(0)).map_err(e)?;
    let due = if mode == "Credit" { total } else { split_due };
    if due > 0 {
        tx.execute("UPDATE credit_balances SET amount = amount - ?1, updated_at = ?2 WHERE customer = ?3", params![due, now, customer]).map_err(e)?;
    }
    tx.execute(
        "UPDATE items SET stock = stock + (SELECT COALESCE(SUM(l.qty),0) FROM bill_lines l WHERE l.bill_id=?1 AND l.item_id=items.id), updated_at=?2
         WHERE track_stock = 1 AND id IN (SELECT item_id FROM bill_lines WHERE bill_id=?1)",
        params![bill_id, now],
    )
    .map_err(e)?;
    crate::ops::consume(tx, bill_id, 1.0)?;
    // edit: earned points are written again on the new total; cancel / delete: used points come back too
    if delete_lines { crate::loyalty::undo_earn(tx, bill_id)? } else { crate::loyalty::undo_all(tx, bill_id)? }
    if delete_lines {
        tx.execute("DELETE FROM bill_payments WHERE bill_id=?1", params![bill_id]).map_err(e)?;
        tx.execute("DELETE FROM bill_lines WHERE bill_id=?1", params![bill_id]).map_err(e)?;
    }
    Ok(())
}

fn open_bill(tx: &Connection, no: &str) -> Res<(i64, String)> {
    tx.query_row("SELECT id, source FROM bills WHERE no=?1 AND deleted_at IS NULL", params![no], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(|_| format!("Bill {no} not found (or already cancelled)"))
}

/// Cancels a saved bill: the number stays used, stock and due are reversed, the bill leaves all totals.
pub fn cancel_bill(conn: &mut Connection, no: &str, reason: &str) -> Res<()> {
    let tx = conn.transaction().map_err(e)?;
    crate::auth::can(&tx, "bill_cancel")?;
    // owner's rule: only the owner or a manager cancels a bill, whatever the role permissions say
    let role = crate::auth::current_role();
    if !(role.is_empty() || role == "owner" || role == "manager") {
        return Err("Only the owner or a manager can cancel a bill".into());
    }
    if reason.trim().len() < 3 {
        return Err("Write a reason for cancelling".into());
    }
    let (id, _) = open_bill(&tx, no)?;
    let snapshot = bill_snapshot(&tx, id)?;
    // lines stay on the cancelled bill for the record
    undo_bill_body(&tx, id, false)?;
    let now = now_iso();
    tx.execute("UPDATE bills SET deleted_at=?1, updated_at=?1, synced=0, cancel_reason=?2 WHERE id=?3", params![now, reason.trim(), id]).map_err(e)?;
    tx.execute("INSERT INTO bill_edits(bill_id, at, user, kind, reason, before) VALUES (?1,?2,?3,'cancel',?4,?5)", params![id, now, current_user(), reason.trim(), snapshot]).map_err(e)?;
    audit(&tx, "bill_cancelled", &format!("{no}: {}", reason.trim()))?;
    tx.commit().map_err(e)
}

/// Deletes a wrong bill (owner): stock and due are reversed like a cancel, and the bill disappears from every
/// list, register and report. A copy stays in the edit history and the audit log; the number is not reused.
pub fn delete_bill(conn: &mut Connection, no: &str, reason: &str) -> Res<()> {
    let tx = conn.transaction().map_err(e)?;
    crate::auth::can(&tx, "bill_delete")?;
    if reason.trim().len() < 3 {
        return Err("Write why this bill is being deleted".into());
    }
    let (id, cancelled): (i64, bool) = tx
        .query_row("SELECT id, deleted_at IS NOT NULL FROM bills WHERE no=?1 AND hidden=0", params![no], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(|_| format!("Bill {no} not found"))?;
    let snapshot = bill_snapshot(&tx, id)?;
    let now = now_iso();
    if !cancelled {
        undo_bill_body(&tx, id, false)?;
        tx.execute("UPDATE bills SET deleted_at=?1, cancel_reason=?2 WHERE id=?3", params![now, reason.trim(), id]).map_err(e)?;
    }
    tx.execute("UPDATE bills SET hidden=1, updated_at=?1, synced=0 WHERE id=?2", params![now, id]).map_err(e)?;
    tx.execute("INSERT INTO bill_edits(bill_id, at, user, kind, reason, before) VALUES (?1,?2,?3,'cancel',?4,?5)", params![id, now, current_user(), format!("Deleted: {}", reason.trim()), snapshot]).map_err(e)?;
    audit(&tx, "bill_deleted", &format!("{no}: {}", reason.trim()))?;
    tx.commit().map_err(e)
}

/// Text copy of a bill (header + lines) kept in the edit history.
fn bill_snapshot(tx: &Connection, id: i64) -> Res<String> {
    let (customer, mode, total): (String, String, i64) =
        tx.query_row("SELECT customer, mode, total FROM bills WHERE id=?1", params![id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(e)?;
    let mut st = tx.prepare("SELECT qty, name, amount FROM bill_lines WHERE bill_id=?1 ORDER BY id").map_err(e)?;
    let lines: Vec<String> = st
        .query_map(params![id], |r| Ok(format!("{} x {} = {:.2}", r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)? as f64 / 100.0)))
        .map_err(e)?
        .filter_map(|x| x.ok())
        .collect();
    Ok(format!("{customer} · {mode} · total {:.2}\n{}", total as f64 / 100.0, lines.join("\n")))
}

#[derive(Deserialize, Debug)]
pub struct EditBill {
    pub no: String,
    pub customer: String,
    #[serde(default)]
    pub phone: Option<String>,
    pub mode: String,
    pub discount: i64,
    pub lines: Vec<NewLine>,
    #[serde(default)]
    pub split: Vec<Pay>,
    #[serde(default)]
    pub reason: String,
}

/// Changes a saved bill in place (same number and date). Old lines keep their old rate; new items use today's rate.
pub fn edit_bill(conn: &mut Connection, input: EditBill) -> Res<BillSummary> {
    let tx = conn.transaction().map_err(e)?;
    crate::auth::can(&tx, "bill_edit")?;
    if input.lines.is_empty() {
        return Err("The bill has no items. Cancel the bill instead.".into());
    }
    let (id, source) = open_bill(&tx, &input.no)?;
    if source == "import" {
        return Err("Imported old bills cannot be edited".into());
    }
    // lines already on the bill keep the name and price they were sold at (same item + same options)
    let mut old: std::collections::HashMap<(i64, String), (String, i64, i64)> = std::collections::HashMap::new();
    {
        let mut st = tx.prepare("SELECT item_id, opts, name, price, gst FROM bill_lines WHERE bill_id=?1").map_err(e)?;
        for r in st.query_map(params![id], |r| Ok(((r.get::<_, i64>(0)?, r.get::<_, String>(1)?), (r.get::<_, String>(2)?, r.get::<_, i64>(3)?, r.get::<_, i64>(4)?)))).map_err(e)? {
            let (k, v) = r.map_err(e)?;
            old.entry(k).or_insert(v);
        }
    }
    let snapshot = bill_snapshot(&tx, id)?;
    let mut lines = Vec::with_capacity(input.lines.len());
    for l in &input.lines {
        if l.qty <= 0 || l.qty > MAX_QTY {
            return Err("Quantity must be at least 1".into());
        }
        let track: bool = tx.query_row("SELECT track_stock FROM items WHERE id=?1", params![l.item_id], |r| r.get::<_, i64>(0)).map(|v| v == 1).unwrap_or(false);
        let mut ids = l.opts.clone();
        ids.sort_unstable();
        ids.dedup();
        let key = ids.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",");
        match old.get(&(l.item_id, key.clone())) {
            Some((name, price, gst)) => lines.push(PricedLine { item_id: l.item_id, name: name.clone(), qty: l.qty, price: *price, gst: *gst, track_stock: track, opts: key }),
            None => {
                let it = get_item(&tx, l.item_id)?;
                let (name, price, opts) = crate::options::priced(&tx, &it, &l.opts)?;
                lines.push(PricedLine { item_id: it.id, name, qty: l.qty, price, gst: it.gst, track_stock: it.track_stock, opts });
            }
        }
    }
    undo_bill_body(&tx, id, true)?;
    if input.discount > 0 {
        crate::auth::can(&tx, "discount")?;
    }
    let t = compute_totals(&lines.iter().map(|l| (l.price, l.qty, l.gst)).collect::<Vec<_>>(), input.discount);
    let (mode, parts) = settle_parts(&input.mode, &input.split, t.total)?;
    let now = now_iso();
    let customer = if input.customer.trim().is_empty() { "Walk-in Customer".to_string() } else { input.customer.trim().to_string() };
    let phone = phone10(input.phone.as_deref().unwrap_or(""));
    tx.execute(
        "UPDATE bills SET customer=?1, phone=?2, mode=?3, subtotal=?4, discount=?5, gst=?6, round_off=?7, total=?8, split=?9, updated_at=?10, synced=0 WHERE id=?11",
        params![customer, phone, mode, t.subtotal, t.discount, t.gst, t.round_off, t.total, !parts.is_empty() as i64, now, id],
    )
    .map_err(e)?;
    write_bill_body(&tx, id, &customer, &phone, &mode, &parts, &lines, t.total, &now)?;
    tx.execute("INSERT INTO bill_edits(bill_id, at, user, kind, reason, before) VALUES (?1,?2,?3,'edit',?4,?5)", params![id, now, current_user(), input.reason.trim(), snapshot]).map_err(e)?;
    audit(&tx, "bill_edited", &format!("{}: {}", input.no, input.reason.trim()))?;
    let created: String = tx.query_row("SELECT created_at FROM bills WHERE id=?1", params![id], |r| r.get(0)).map_err(e)?;
    tx.commit().map_err(e)?;
    Ok(BillSummary { no: input.no, customer, mode: if parts.is_empty() { mode } else { "Split".into() }, total: t.total, created_at: created, synced: false, token: 0 })
}

/// Edit / cancel history of one bill: (when, who, kind, reason, bill before the change).
pub fn bill_history(conn: &Connection, no: &str) -> Res<Vec<(String, String, String, String, String)>> {
    let mut st = conn
        .prepare("SELECT h.at, h.user, h.kind, h.reason, h.before FROM bill_edits h JOIN bills b ON b.id=h.bill_id WHERE b.no=?1 ORDER BY h.id DESC")
        .map_err(e)?;
    let rows = st.query_map(params![no], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).map_err(e)?.collect::<Result<Vec<_>, _>>().map_err(e)?;
    Ok(rows)
}

/// Customers without a mobile number are kept under "~" + their name in lower case.
pub fn name_key(name: &str) -> String {
    format!("~{}", name.trim().to_lowercase())
}

/// Adds the customer on first bill; keeps the saved name unless a real name is given.
pub fn upsert_customer(conn: &Connection, phone: &str, name: &str) -> Res<()> {
    let name = if name == "Walk-in Customer" { "" } else { name };
    let now = now_iso();
    conn.execute(
        "INSERT INTO customers(uid, phone, name, created_at, updated_at) VALUES (?1,?2,?3,?4,?4)
         ON CONFLICT(phone) DO UPDATE SET name = CASE WHEN excluded.name != '' THEN excluded.name ELSE name END,
                                          updated_at = excluded.updated_at, deleted_at = NULL",
        params![uid(), phone, name, now],
    )
    .map_err(e)?;
    Ok(())
}

/// Counter bill. One bill = one transaction: bill + lines + stock + credit. A power cut never leaves a half-saved bill.
pub fn save_bill(conn: &mut Connection, input: NewBill) -> Res<BillSummary> {
    if input.lines.is_empty() {
        return Err("The bill has no items".into());
    }
    let tx = conn.transaction().map_err(e)?;
    let mut lines = Vec::with_capacity(input.lines.len());
    for l in &input.lines {
        if l.qty <= 0 || l.qty > MAX_QTY {
            return Err("Quantity must be at least 1".into());
        }
        let item = get_item(&tx, l.item_id)?;
        let (name, price, opts) = crate::options::priced(&tx, &item, &l.opts)?;
        lines.push(PricedLine { item_id: item.id, name, qty: l.qty, price, gst: item.gst, track_stock: item.track_stock, opts });
    }
    let channel = input.channel.as_deref().filter(|c| !c.is_empty());
    let (customer, mode) = match channel {
        Some(c) => {
            crate::licence::need(&tx, "online")?;
            let name = match c { "zomato" => "Zomato", "swiggy" => "Swiggy", _ => return Err("Unknown online channel".into()) };
            (name.to_string(), "Credit".to_string())
        }
        None => (input.customer.clone(), input.mode.clone()),
    };
    let split = if channel.is_some() { vec![] } else { input.split.clone() };
    let day = check_bill_day(&tx, input.day.as_deref().unwrap_or(""))?;
    BILL_DAY.with(|d| *d.borrow_mut() = day.clone());
    let saved = insert_bill_points(&tx, &customer, input.phone.as_deref().unwrap_or(""), &mode, "counter", &lines, input.discount, &split, if channel.is_some() { 0 } else { input.redeem });
    BILL_DAY.with(|d| *d.borrow_mut() = None);
    let (bill_id, mut bill) = saved?;
    if let Some(d) = &day {
        audit(&tx, "bill_dated", &format!("{} dated {d}", bill.no))?;
    }
    if let Some(c) = channel {
        tx.execute("UPDATE bills SET channel=?1 WHERE id=?2", params![c, bill_id]).map_err(e)?;
    }
    bill.token = crate::ops::assign_token(&tx, bill_id)?;
    tx.commit().map_err(e)?;
    Ok(bill)
}

/// A bill the owner made in the phone app while this PC was off (kept by the cloud, numbered APP/26-27/00001).
#[derive(Deserialize, Debug, Clone)]
pub struct AppBill {
    pub id: String,
    pub no: String,
    pub day: String,
    pub at: String,
    pub user: String,
    pub role: String,
    pub mode: String,
    #[serde(default)]
    pub discount: i64,
    #[serde(default)]
    pub customer: String,
    #[serde(default)]
    pub phone: String,
    #[serde(default)]
    pub split: Vec<Pay>,
    pub lines: Vec<AppLine>,
    pub total: i64,
}

#[derive(Deserialize, Debug, Clone)]
pub struct AppLine {
    pub item_id: i64,
    pub qty: i64,
    /// price before GST and GST % as charged (from the menu the PC last sent the cloud)
    pub price: i64,
    pub gst: i64,
    /// name with size / add-ons ("Paneer Tikka (Full) + Cheese") and their ids ("3,7"); empty for a plain item
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub opts: String,
}

/// Adds an app bill with its own number, day and time, the prices it was charged at, and its stock and due.
/// Done once per bill (app_bills_in); a bill already added returns its number again.
pub fn import_app_bill(conn: &mut Connection, b: &AppBill) -> Res<String> {
    if let Some(no) = conn.query_row("SELECT bill_no FROM app_bills_in WHERE id=?1", params![b.id], |r| r.get::<_, String>(0)).optional().map_err(e)? {
        return Ok(no);
    }
    let ok_no = b.no.starts_with("APP/") || b.no.starts_with("APP-");
    if !ok_no || b.no.len() > 30 || chrono::NaiveDate::parse_from_str(&b.day, "%Y-%m-%d").is_err() || b.at.len() < 16 || !b.at.starts_with(&b.day) {
        return Err(format!("App bill {} is not valid", b.no));
    }
    if b.lines.is_empty() || b.lines.len() > 200 || b.lines.iter().any(|l| l.qty < 1 || l.qty > MAX_QTY || l.price < 0 || !(0..=40).contains(&l.gst)) {
        return Err(format!("App bill {} has invalid items", b.no));
    }
    let tx = conn.transaction().map_err(e)?;
    if tx.query_row("SELECT 1 FROM bills WHERE no=?1", params![b.no], |_| Ok(())).optional().map_err(e)?.is_none() {
        let mut lines = Vec::with_capacity(b.lines.len());
        for l in &b.lines {
            let item = get_item(&tx, l.item_id).map_err(|_| format!("App bill {}: an item was deleted on the PC", b.no))?;
            let opts: String = l.opts.chars().filter(|c| c.is_ascii_digit() || *c == ',').take(200).collect();
            let name = if opts.is_empty() || l.name.trim().is_empty() { item.name } else { l.name.trim().chars().take(160).collect() };
            lines.push(PricedLine { item_id: item.id, name, qty: l.qty, price: l.price, gst: l.gst, track_stock: item.track_stock, opts });
        }
        BILL_DAY.with(|d| *d.borrow_mut() = Some(b.day.clone()));
        BILL_FIXED.with(|f| *f.borrow_mut() = Some((b.no.clone(), b.at.clone())));
        let saved = crate::auth::as_user(&b.user, &b.role, || insert_bill(&tx, &b.customer, &b.phone, &b.mode, "counter", &lines, b.discount, &b.split));
        BILL_DAY.with(|d| *d.borrow_mut() = None);
        BILL_FIXED.with(|f| *f.borrow_mut() = None);
        let (_, bill) = saved?;
        if bill.total != b.total {
            log_error(&tx, "app bill", &format!("{} total differs: app ₹{:.2}, PC ₹{:.2}", b.no, b.total as f64 / 100.0, bill.total as f64 / 100.0), "");
        }
        crate::auth::as_user(&b.user, &b.role, || audit(&tx, "app_bill_added", &format!("{} made in the phone app while the PC was off", b.no)))?;
    }
    tx.execute("INSERT INTO app_bills_in(id, bill_no, at) VALUES (?1,?2,?3)", params![b.id, b.no, now_iso()]).map_err(e)?;
    tx.commit().map_err(e)?;
    Ok(b.no.clone())
}

/// Recent bills — always paged (limit/offset), never all at once.
pub fn list_bills(conn: &Connection, limit: i64, offset: i64) -> Res<Vec<BillSummary>> {
    let mut st = conn
        .prepare(
            "SELECT no, customer, mode, total, created_at, synced FROM bills
             WHERE deleted_at IS NULL ORDER BY id DESC LIMIT ?1 OFFSET ?2",
        )
        .map_err(e)?;
    let rows = st
        .query_map(params![limit.clamp(1, 500), offset.max(0)], |r| {
            Ok(BillSummary {
                no: r.get(0)?,
                customer: r.get(1)?,
                mode: r.get(2)?,
                total: r.get(3)?,
                created_at: r.get(4)?,
                synced: r.get::<_, i64>(5)? == 1,
                token: 0,
            })
        })
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    Ok(rows)
}

#[derive(Serialize, Debug)]
pub struct DayTotal {
    pub day: String,
    pub amount: i64,
}

#[derive(Serialize, Debug)]
pub struct Stats {
    pub today_sales: i64,
    pub today_bills: i64,
    pub yesterday_sales: i64,
    pub credit_total: i64,
    pub credit_customers: i64,
    pub low_stock: Vec<String>,
    pub pending_sync: i64,
    pub week: Vec<DayTotal>,
    pub mix: HashMap<String, i64>,
}

pub fn stats(conn: &Connection) -> Res<Stats> {
    let today = today();
    let yesterday = (chrono::Local::now() - chrono::Duration::days(1)).format("%Y-%m-%d").to_string();
    let (today_sales, today_bills): (i64, i64) = conn
        .query_row(
            "SELECT COALESCE(SUM(total),0), COUNT(*) FROM bills WHERE day = ?1 AND deleted_at IS NULL",
            params![today],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(e)?;
    let yesterday_sales: i64 = conn
        .query_row("SELECT COALESCE(SUM(total),0) FROM bills WHERE day = ?1 AND deleted_at IS NULL", params![yesterday], |r| r.get(0))
        .map_err(e)?;
    let (credit_total, credit_customers): (i64, i64) = conn
        .query_row(
            "SELECT COALESCE(SUM(amount),0), COUNT(*) FROM credit_balances WHERE amount > 0",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(e)?;
    let pending_sync: i64 = conn
        .query_row("SELECT COUNT(*) FROM bills WHERE synced = 0", [], |r| r.get(0))
        .map_err(e)?;

    let mut st = conn
        .prepare("SELECT name FROM items WHERE stock <= 6 AND deleted_at IS NULL AND track_stock = 1 AND kind = 'goods' ORDER BY stock")
        .map_err(e)?;
    let low_stock = st.query_map([], |r| r.get(0)).map_err(e)?.collect::<Result<Vec<String>, _>>().map_err(e)?;

    let mut week = Vec::with_capacity(7);
    let mut st = conn
        .prepare("SELECT COALESCE(SUM(total),0) FROM bills WHERE day = ?1 AND deleted_at IS NULL")
        .map_err(e)?;
    for back in (0..7).rev() {
        let d = (chrono::Local::now() - chrono::Duration::days(back)).format("%Y-%m-%d").to_string();
        let amount: i64 = st.query_row(params![d], |r| r.get(0)).map_err(e)?;
        week.push(DayTotal { day: d, amount });
    }

    let mut st = conn
        .prepare(
            "SELECT k, COALESCE(SUM(amt),0) FROM (
                SELECT mode AS k, total AS amt FROM bills WHERE day >= ?1 AND deleted_at IS NULL AND split=0
                UNION ALL
                SELECT p.mode, p.amount FROM bill_payments p JOIN bills b ON b.id=p.bill_id WHERE b.day >= ?1 AND b.deleted_at IS NULL AND b.split=1
             ) GROUP BY k",
        )
        .map_err(e)?;
    let from = (chrono::Local::now() - chrono::Duration::days(29)).format("%Y-%m-%d").to_string();
    let mix = st
        .query_map(params![from], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(e)?
        .collect::<Result<HashMap<String, i64>, _>>()
        .map_err(e)?;

    Ok(Stats { today_sales, today_bills, yesterday_sales, credit_total, credit_customers, low_stock, pending_sync, week, mix })
}

/// Demo: cloud sync. The real sync server call goes here in phase 2.
pub fn mark_all_synced(conn: &Connection) -> Res<i64> {
    let n = conn.execute("UPDATE bills SET synced = 1 WHERE synced = 0", []).map_err(e)?;
    Ok(n as i64)
}

/// Number of daily backups kept. Limited so large data (1 crore bills ≈ 4 GB) does not fill the disk.
pub const KEEP_BACKUPS: usize = 7;
/// Above this size (bytes) only the newest KEEP_BACKUPS_BIG daily copies are kept.
pub const BIG_DB: u64 = 500 * 1024 * 1024;
pub const KEEP_BACKUPS_BIG: usize = 4;

/// Once a day: removes old delivery and print logs that nobody reads again, so the file grows only with real data.
/// Bills, KOTs, stock, cash and the audit log are never removed.
pub fn housekeeping(conn: &Connection) -> Res<i64> {
    let mut n = 0;
    n += conn.execute("DELETE FROM wa_outbox WHERE status != 'pending' AND created_at < datetime('now', '-90 days')", []).map_err(e)? as i64;
    n += conn.execute("DELETE FROM print_log WHERE at < datetime('now', '-365 days')", []).map_err(e)? as i64;
    n += conn.execute("DELETE FROM error_log WHERE at < datetime('now', '-365 days')", []).map_err(e)? as i64;
    Ok(n)
}

/// Daily backup while the app runs (SQLite online backup API). Runs on a background thread.
pub fn daily_backup(conn: &Connection, dir: &Path) -> Res<Option<String>> {
    std::fs::create_dir_all(dir).map_err(e)?;
    let name = format!("setu-{}.db", today());
    let target = dir.join(&name);
    if !target.exists() {
        // write to a .part file first and rename when complete, so a half backup never remains
        let part = dir.join(format!("{name}.part"));
        let _ = std::fs::remove_file(&part);
        let mut dst = Connection::open(&part).map_err(e)?;
        let backup = rusqlite::backup::Backup::new(conn, &mut dst).map_err(e)?;
        backup
            .run_to_completion(1024, std::time::Duration::from_millis(2), None)
            .map_err(e)?;
        drop(backup);
        drop(dst);
        std::fs::rename(&part, &target).map_err(e)?;
    }
    // remove old backups
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .map_err(e)?
        .filter_map(|f| f.ok())
        .filter(|f| {
            let n = f.file_name().to_string_lossy().to_string();
            n.starts_with("setu-") && n.ends_with(".db")
        })
        .collect();
    files.sort_by_key(|f| f.file_name());
    // a very large database (many years of a busy shop) keeps fewer daily copies so the disk does not fill up
    let big = std::fs::metadata(&target).map(|m| m.len() > BIG_DB).unwrap_or(false);
    let keep = if big { KEEP_BACKUPS_BIG } else { KEEP_BACKUPS };
    while files.len() > keep {
        let old = files.remove(0);
        let _ = std::fs::remove_file(old.path());
    }
    Ok(Some(target.to_string_lossy().to_string()))
}

/// Copies the live database to a file safely (online backup API, .part then rename).
pub fn backup_to(conn: &Connection, target: &Path) -> Res<()> {
    if let Some(dir) = target.parent() {
        std::fs::create_dir_all(dir).map_err(|err| format!("Cannot write to {}: {err}", dir.display()))?;
    }
    let part = target.with_extension("db.part");
    let _ = std::fs::remove_file(&part);
    let mut dst = Connection::open(&part).map_err(|err| format!("Cannot write to {}: {err}", part.display()))?;
    let backup = rusqlite::backup::Backup::new(conn, &mut dst).map_err(e)?;
    backup.run_to_completion(1024, std::time::Duration::from_millis(1), None).map_err(e)?;
    drop(backup);
    drop(dst);
    std::fs::rename(&part, target).map_err(e)
}

#[derive(Serialize, Debug)]
pub struct BackupFile {
    pub path: String,
    pub name: String,
    pub size: u64,
    pub modified: String,
}

pub fn list_backups(dir: &Path) -> Vec<BackupFile> {
    let mut out: Vec<BackupFile> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(|f| f.ok())
                .filter(|f| {
                    let n = f.file_name().to_string_lossy().to_string();
                    n.starts_with("setu-") && n.ends_with(".db")
                })
                .filter_map(|f| {
                    let m = f.metadata().ok()?;
                    let modified: chrono::DateTime<chrono::Local> = m.modified().ok()?.into();
                    Some(BackupFile {
                        path: f.path().to_string_lossy().to_string(),
                        name: f.file_name().to_string_lossy().to_string(),
                        size: m.len(),
                        modified: modified.format("%Y-%m-%dT%H:%M").to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort_by(|a, b| b.modified.cmp(&a.modified));
    out
}

/// Replaces the live data with a backup file. The current data is saved first (setu-before-restore-….db).
pub fn restore_from(conn: &mut Connection, file: &Path, safety_dir: &Path) -> Res<String> {
    {
        let src = Connection::open_with_flags(file, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|_| "This file cannot be opened".to_string())?;
        let ok: String = src.query_row("PRAGMA quick_check", [], |r| r.get(0)).map_err(|_| "This is not a HoReCa One backup file".to_string())?;
        if ok != "ok" {
            return Err("The backup file is damaged".into());
        }
        let tables: i64 = src
            .query_row("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('bills','settings','items')", [], |r| r.get(0))
            .map_err(|_| "This is not a HoReCa One backup file".to_string())?;
        if tables != 3 {
            return Err("This is not a HoReCa One backup file".into());
        }
        let version: i64 = src.query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(e)?;
        if version as usize > MIGRATIONS.len() {
            return Err("This backup is from a newer version. Update HoReCa One first.".into());
        }
    }
    let safety = safety_dir.join(format!("setu-before-restore-{}.db", chrono::Local::now().format("%Y-%m-%d-%H%M%S")));
    backup_to(conn, &safety)?;
    conn.restore(rusqlite::DatabaseName::Main, file, None::<fn(rusqlite::backup::Progress)>).map_err(|err| format!("Restore failed: {err}"))?;
    migrate(conn)?;
    audit(conn, "restored", &file.to_string_lossy())?;
    Ok(safety.to_string_lossy().to_string())
}

/// Append-only audit log for sensitive actions.
pub fn audit(conn: &Connection, action: &str, detail: &str) -> Res<()> {
    let user = current_user();
    conn.execute("INSERT INTO audit_log(at, action, detail, user) VALUES (?1,?2,?3,?4)", params![now_iso(), action, detail, user]).map_err(e)?;
    // owner alert on WhatsApp for cancels and voids (never stops the action itself)
    let _ = crate::auto::on_audit(conn, action, detail, &user);
    Ok(())
}

/// Name of the signed-in user, recorded on bills and in the audit log.
pub static CURRENT_USER: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// Keeps an error for the Error log (Settings → Logs). Old rows beyond 2,000 are dropped.
pub fn log_error(conn: &Connection, source: &str, message: &str, detail: &str) {
    let msg: String = message.chars().take(600).collect();
    let det: String = detail.chars().take(4000).collect();
    let _ = conn.execute("INSERT INTO error_log(at, source, message, detail, user) VALUES (?1,?2,?3,?4,?5)", params![now_iso(), source.chars().take(60).collect::<String>(), msg, det, current_user()]);
    let _ = conn.execute("DELETE FROM error_log WHERE id <= (SELECT MAX(id) - 2000 FROM error_log)", []);
}

pub fn current_user() -> String {
    if let Some((name, _)) = crate::auth::AS_USER.with(|a| a.borrow().clone()) {
        return name;
    }
    CURRENT_USER.lock().map(|u| u.clone()).unwrap_or_default()
}

// ---------------------------------------------------------------- WhatsApp outbox

/// Queues a WhatsApp message. The bridge sends it when WhatsApp is linked and online.
pub fn wa_queue(conn: &Connection, to: &str, body: &str, kind: &str) -> Res<()> {
    if !crate::licence::on(conn, "whatsapp") {
        return Ok(()); // WhatsApp is not in this client's plan
    }
    let to: String = to.chars().filter(|c| c.is_ascii_digit()).collect();
    if to.len() < 10 {
        return Err("Invalid WhatsApp number".into());
    }
    conn.execute("INSERT INTO wa_outbox(to_number, body, kind, created_at) VALUES (?1,?2,?3,?4)", params![to, body, kind, now_iso()]).map_err(e)?;
    Ok(())
}

/// Queues a WhatsApp message with a file (sent as a document, the text as its caption).
pub fn wa_queue_file(conn: &Connection, to: &str, body: &str, kind: &str, file: &str) -> Res<()> {
    if !crate::licence::on(conn, "whatsapp") {
        return Err("WhatsApp is not in this plan".into());
    }
    let to: String = to.chars().filter(|c| c.is_ascii_digit()).collect();
    if to.len() < 10 {
        return Err("Invalid WhatsApp number".into());
    }
    conn.execute("INSERT INTO wa_outbox(to_number, body, kind, created_at, file) VALUES (?1,?2,?3,?4,?5)", params![to, body, kind, now_iso(), file]).map_err(e)?;
    Ok(())
}

#[derive(Serialize, Debug, Clone)]
pub struct WaMsg {
    pub id: i64,
    pub to_number: String,
    pub body: String,
    pub kind: String,
    pub status: String,
    pub attempts: i64,
    pub last_error: String,
    pub created_at: String,
    pub file: String,
}

pub fn wa_pending(conn: &Connection, limit: i64) -> Res<Vec<WaMsg>> {
    wa_list(conn, "WHERE status='pending' ORDER BY id LIMIT ?1", limit)
}

pub fn wa_recent(conn: &Connection, limit: i64) -> Res<Vec<WaMsg>> {
    wa_list(conn, "ORDER BY id DESC LIMIT ?1", limit)
}

fn wa_list(conn: &Connection, tail: &str, limit: i64) -> Res<Vec<WaMsg>> {
    let mut st = conn
        .prepare(&format!("SELECT id, to_number, body, kind, status, attempts, last_error, created_at, file FROM wa_outbox {tail}"))
        .map_err(e)?;
    let rows = st
        .query_map(params![limit], |r| {
            Ok(WaMsg {
                id: r.get(0)?,
                to_number: r.get(1)?,
                body: r.get(2)?,
                kind: r.get(3)?,
                status: r.get(4)?,
                attempts: r.get(5)?,
                last_error: r.get(6)?,
                created_at: r.get(7)?,
                file: r.get(8)?,
            })
        })
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    Ok(rows)
}

/// Records a send attempt. After 5 failures a message is marked failed and stops retrying.
pub fn wa_mark(conn: &Connection, id: i64, ok: bool, err: &str) -> Res<()> {
    if ok {
        conn.execute("UPDATE wa_outbox SET status='sent', sent_at=?1, attempts=attempts+1 WHERE id=?2", params![now_iso(), id]).map_err(e)?;
    } else {
        conn.execute(
            "UPDATE wa_outbox SET attempts=attempts+1, last_error=?1, status=CASE WHEN attempts+1>=5 THEN 'failed' ELSE 'pending' END WHERE id=?2",
            params![err, id],
        )
        .map_err(e)?;
        let failed: bool = conn.query_row("SELECT status='failed' FROM wa_outbox WHERE id=?1", params![id], |r| r.get(0)).unwrap_or(false);
        if failed {
            log_error(conn, "whatsapp", err, &format!("message {id} stopped after 5 tries"));
        }
    }
    Ok(())
}

pub fn wa_retry(conn: &Connection, id: i64) -> Res<()> {
    conn.execute("UPDATE wa_outbox SET status='pending', attempts=0 WHERE id=?1 AND status='failed'", params![id]).map_err(e)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_and_restore() {
        let dir = std::env::temp_dir().join(format!("setu-test-{}", uid()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut conn = open(&dir.join("live.db")).unwrap();
        seed_items(&mut conn).unwrap();
        let id: i64 = conn.query_row("SELECT id FROM items WHERE code='R101'", [], |r| r.get(0)).unwrap();
        save_bill(&mut conn, NewBill { redeem: 0, customer: "".into(), phone: None, mode: "Cash".into(), discount: 0, lines: vec![NewLine { item_id: id, qty: 1, opts: vec![] }], whatsapp: None, split: vec![], channel: None, day: None }).unwrap();
        let file = dir.join("copy").join("setu-test.db");
        backup_to(&conn, &file).unwrap();
        assert_eq!(list_backups(&dir.join("copy")).len(), 1);
        // more bills after the backup, then restore: back to one bill
        save_bill(&mut conn, NewBill { redeem: 0, customer: "".into(), phone: None, mode: "Cash".into(), discount: 0, lines: vec![NewLine { item_id: id, qty: 1, opts: vec![] }], whatsapp: None, split: vec![], channel: None, day: None }).unwrap();
        let safety = restore_from(&mut conn, &file, &dir.join("safety")).unwrap();
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM bills", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1);
        assert!(std::path::Path::new(&safety).exists());
        // a random file is refused
        std::fs::write(dir.join("junk.db"), b"not a database").unwrap();
        assert!(restore_from(&mut conn, &dir.join("junk.db"), &dir.join("safety")).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn bill_on_another_date() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate_for_tests(&conn);
        seed_items(&mut conn).unwrap();
        let id: i64 = conn.query_row("SELECT id FROM items WHERE code='R101'", [], |r| r.get(0)).unwrap();
        let y = (chrono::Local::now() - chrono::Duration::days(1)).format("%Y-%m-%d").to_string();
        let mk = |day: &str| NewBill { redeem: 0, customer: "".into(), phone: None, mode: "Cash".into(), discount: 0, lines: vec![NewLine { item_id: id, qty: 1, opts: vec![] }], whatsapp: None, split: vec![], channel: None, day: Some(day.to_string()) };
        let b = save_bill(&mut conn, mk(&y)).unwrap();
        let (day, created): (String, String) = conn.query_row("SELECT day, created_at FROM bills WHERE no=?1", params![b.no], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!(day, y);
        assert!(created.starts_with(&y));
        assert!(save_bill(&mut conn, mk("2020-01-01")).is_err(), "too far back");
        assert!(save_bill(&mut conn, mk("bad")).is_err());
        assert_eq!(bill_day(), today(), "override cleared after the save");
    }

    #[test]
    fn totals_match_ui() {
        // 3× Basmati (540, 5%) + Ghee (620, 12%) + Surf (398, 18%)
        let lines = [(54000, 3, 5), (62000, 1, 12), (39800, 1, 18)];
        let t = compute_totals(&lines, 5000);
        assert_eq!(t.subtotal, 263800);
        assert_eq!(t.discount, 5000);
        assert_eq!(t.gst, 22274);
        assert_eq!(t.total, 281100); // ₹2,811 — same as the demo screen
        assert_eq!(t.round_off, 26);
    }

    #[test]
    fn edit_and_cancel_bill_reverse_stock_and_due() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate_for_tests(&conn);
        seed_items(&mut conn).unwrap();
        let id: i64 = conn.query_row("SELECT id FROM items WHERE code='R101'", [], |r| r.get(0)).unwrap();
        let ghee: i64 = conn.query_row("SELECT id FROM items WHERE code='G201'", [], |r| r.get(0)).unwrap();
        let stock = |c: &Connection, i: i64| -> i64 { c.query_row("SELECT stock FROM items WHERE id=?1", [i], |r| r.get(0)).unwrap() };
        let due = |c: &Connection| -> i64 { c.query_row("SELECT COALESCE(SUM(amount),0) FROM credit_balances WHERE customer='Ravi'", [], |r| r.get(0)).unwrap() };
        let s0 = stock(&conn, id);
        let b = save_bill(&mut conn, NewBill { redeem: 0, customer: "Ravi".into(), phone: None, mode: "Credit".into(), discount: 0, lines: vec![NewLine { item_id: id, qty: 2, opts: vec![] }], whatsapp: None, split: vec![], channel: None, day: None }).unwrap();
        assert_eq!(stock(&conn, id), s0 - 2);
        assert_eq!(due(&conn), b.total);
        // edit: 1 rice + 1 ghee, paid cash → due gone, stock back by 1
        let e2 = edit_bill(&mut conn, EditBill { no: b.no.clone(), customer: "Ravi".into(), phone: None, mode: "Cash".into(), discount: 0, lines: vec![NewLine { item_id: id, qty: 1, opts: vec![] }, NewLine { item_id: ghee, qty: 1, opts: vec![] }], split: vec![], reason: "wrong qty".into() }).unwrap();
        assert_eq!(e2.no, b.no);
        assert_eq!(stock(&conn, id), s0 - 1);
        assert_eq!(due(&conn), 0);
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM bill_lines l JOIN bills b ON b.id=l.bill_id WHERE b.no=?1", [&b.no], |r| r.get(0)).unwrap();
        assert_eq!(n, 2);
        cancel_bill(&mut conn, &b.no, "guest left").unwrap();
        assert_eq!(stock(&conn, id), s0);
        let live: i64 = conn.query_row("SELECT COUNT(*) FROM bills WHERE deleted_at IS NULL", [], |r| r.get(0)).unwrap();
        assert_eq!(live, 0);
        assert_eq!(bill_history(&conn, &b.no).unwrap().len(), 2);
        assert!(cancel_bill(&mut conn, &b.no, "again").is_err());
    }

    #[test]
    fn save_bill_updates_stock_atomically() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&conn).unwrap();
        seed_items(&mut conn).unwrap();
        let before: i64 = conn.query_row("SELECT stock FROM items WHERE code='R101'", [], |r| r.get(0)).unwrap();
        let id: i64 = conn.query_row("SELECT id FROM items WHERE code='R101'", [], |r| r.get(0)).unwrap();
        let b = save_bill(
            &mut conn,
            NewBill { redeem: 0, customer: "".into(), phone: None, mode: "UPI".into(), discount: 0, lines: vec![NewLine { item_id: id, qty: 2, opts: vec![] }], whatsapp: None, split: vec![], channel: None, day: None },
        )
        .unwrap();
        // default: a new series every financial year
        assert_eq!(b.no, format!("INV/{}/00001", fy_of(&today()).1));
        assert_eq!(b.customer, "Walk-in Customer");
        let after: i64 = conn.query_row("SELECT stock FROM items WHERE code='R101'", [], |r| r.get(0)).unwrap();
        assert_eq!(after, before - 2);
        // unknown item → nothing is saved
        let err = save_bill(
            &mut conn,
            NewBill { redeem: 0, customer: "X".into(), phone: None, mode: "UPI".into(), discount: 0, lines: vec![NewLine { item_id: 99999, qty: 1, opts: vec![] }], whatsapp: None, split: vec![], channel: None, day: None },
        );
        assert!(err.is_err());
        let bills: i64 = conn.query_row("SELECT COUNT(*) FROM bills", [], |r| r.get(0)).unwrap();
        assert_eq!(bills, 1);
        assert_eq!(peek_next_no(&conn).unwrap(), format!("INV/{}/00002", fy_of(&today()).1));
        assert_eq!(fy_of("2027-03-31").1, "26-27");
        assert_eq!(fy_of("2027-04-01").1, "27-28");
        assert_eq!(ex_gst(10000, 5), 9524);
        // credit bill → added to credit_balances
        save_bill(&mut conn, NewBill { redeem: 0, customer: "Sharma Traders".into(), phone: None, mode: "Credit".into(), discount: 0, lines: vec![NewLine { item_id: id, qty: 1, opts: vec![] }], whatsapp: None, split: vec![], channel: None, day: None }).unwrap();
        let st = stats(&conn).unwrap();
        assert_eq!(st.credit_total, 56700); // 540 + 5% GST = 567
        assert_eq!(st.credit_customers, 1);
    }
}

#[cfg(test)]
mod upgrade_tests {
    #[test]
    #[ignore]
    fn upgrade_existing_file() {
        let p = std::env::var("UPGRADE_DB").unwrap();
        let c = super::open(std::path::Path::new(&p)).unwrap();
        let v: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        let lines: i64 = c.query_row("SELECT COUNT(*) FROM hrc_order_lines l JOIN hrc_orders o ON o.id=l.order_id", [], |r| r.get(0)).unwrap();
        let fk: i64 = c.query_row("PRAGMA foreign_keys", [], |r| r.get(0)).unwrap();
        println!("version {v} lines {lines} fk {fk}");
        assert_eq!(lines, 1);
        assert_eq!(fk, 1);
    }
}
