import hashlib
from html import escape
import hmac
import json
import re
import secrets
import time
import os
import sqlite3
from contextlib import closing
from datetime import date
from http.cookies import CookieError, SimpleCookie
from urllib.parse import urlsplit
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

ROOT = Path(__file__).resolve().parent
POS_PORT = int(os.environ.get("STAYDEX_POS_PORT", "17950"))
POS_ORIGIN = os.environ.get("STAYDEX_POS_ORIGIN", "")
if POS_ORIGIN:
    origin = urlsplit(POS_ORIGIN)
    if origin.scheme not in ("http", "https") or not origin.hostname or origin.username or origin.password or origin.path not in ("", "/") or origin.query or origin.fragment:
        raise ValueError("STAYDEX_POS_ORIGIN must be an HTTP(S) origin")

LAUNCHER_ASSETS = {
    "/launcher/manifest.webmanifest": "application/manifest+json",
    "/launcher/sw.js": "text/javascript; charset=utf-8",
    "/launcher/launcher.js": "text/javascript; charset=utf-8",
    "/launcher/icon-192.png": "image/png",
    "/launcher/icon-512.png": "image/png",
}
DB = Path(os.environ.get("HOTEL_DB", ROOT / "hotel.sqlite3"))


def initialize_property(path, demo=False):
    with closing(sqlite3.connect(path)) as db, db:
        db.executescript("""
            CREATE TABLE IF NOT EXISTS rooms (
                id INTEGER PRIMARY KEY, kind TEXT NOT NULL, rate INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS bookings (
                id INTEGER PRIMARY KEY, room INTEGER NOT NULL REFERENCES rooms(id),
                guest TEXT NOT NULL, arrival TEXT NOT NULL, departure TEXT NOT NULL,
                status TEXT NOT NULL DEFAULT 'Reserved'
            );
            CREATE TABLE IF NOT EXISTS payments (
                id INTEGER PRIMARY KEY, booking INTEGER NOT NULL REFERENCES bookings(id),
                amount INTEGER NOT NULL, method TEXT NOT NULL, recorded TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
            );
        """)


        for table, column, definition in (
            ("rooms", "service", "TEXT NOT NULL DEFAULT 'Clean'"),
            ("rooms", "active", "INTEGER NOT NULL DEFAULT 1"),
            ("bookings", "rate", "INTEGER"),
            ("bookings", "contact", "TEXT NOT NULL DEFAULT ''"),
        ):
            if column not in {row[1] for row in db.execute(f"PRAGMA table_info({table})")}:
                db.execute(f"ALTER TABLE {table} ADD COLUMN {column} {definition}")
        db.execute("""UPDATE bookings SET rate=(SELECT rate FROM rooms WHERE rooms.id=bookings.room)
                      WHERE rate IS NULL""")
        if demo:
            db.executemany("INSERT OR IGNORE INTO rooms (id,kind,rate) VALUES (?,?,?)", [
                (101, "Deluxe King", 4500), (102, "Deluxe King", 4500),
                (201, "Garden Suite", 6200), (202, "Garden Suite", 6200),
                (301, "Classic Twin", 3200), (302, "Classic Twin", 3200),
            ])


ACCOUNTS = DB.with_name(DB.stem + "-accounts.sqlite3")


def initialize():
    with closing(sqlite3.connect(ACCOUNTS)) as db, db:
        db.executescript("""
            CREATE TABLE IF NOT EXISTS hotels (id INTEGER PRIMARY KEY, name TEXT, slug TEXT UNIQUE);
            CREATE TABLE IF NOT EXISTS users (
                id INTEGER PRIMARY KEY, hotel INTEGER, email TEXT UNIQUE, password TEXT, role TEXT
            );
            CREATE TABLE IF NOT EXISTS sessions (token TEXT PRIMARY KEY, user INTEGER, expires INTEGER);
        """)


def hotel_database(hotel):
    return DB if hotel == 1 else DB.with_name(f"{DB.stem}-{hotel}.sqlite3")


def password_hash(password, salt):
    return hashlib.scrypt(password.encode(), salt=bytes.fromhex(salt), n=16384, r=8, p=1).hex()


def short_text(data, key, limit):
    value = data.get(key, "")
    if not isinstance(value, str) or not 0 < len(value.strip()) <= limit:
        raise ValueError(f"Enter a valid {key}.")
    return value.strip()


def credentials(data):
    email = short_text(data, "email", 254).lower()
    if not re.fullmatch(r"[^@\s]+@[^@\s]+\.[^@\s]+", email):
        raise ValueError("Enter a valid email address.")
    password = short_text(data, "password", 128)
    if len(password) < 10:
        raise ValueError("Use a password of at least 10 characters.")
    return email, password


def stored_password(password):
    salt = secrets.token_hex(16)
    return salt + ":" + password_hash(password, salt)


class HotelHandler(BaseHTTPRequestHandler):
    def send_data(self, status, body, content_type="application/json"):
        self.send_response(status)
        self.send_header("Cache-Control", "no-store")
        self.send_header("X-Content-Type-Options", "nosniff")
        if urlsplit(self.path).path == "/launcher/sw.js":
            self.send_header("Service-Worker-Allowed", "/")
        if getattr(self, "cookie", None):
            self.send_header("Set-Cookie", self.cookie)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def send_json(self, status, data):
        self.send_data(status, json.dumps(data).encode())

    def session_token(self):
        try:
            cookie = SimpleCookie(self.headers.get("Cookie", ""))
            return cookie["staydesk"].value if "staydesk" in cookie else ""
        except CookieError:
            return ""

    def current_user(self):
        with closing(sqlite3.connect(ACCOUNTS)) as db:
            db.row_factory = sqlite3.Row
            return db.execute("""SELECT users.id, users.hotel, users.email, users.role,
                                 hotels.name, hotels.slug FROM sessions
                                 JOIN users ON users.id=sessions.user
                                 JOIN hotels ON hotels.id=users.hotel
                                 WHERE sessions.token=? AND expires>?""",
                              (self.session_token(), int(time.time()))).fetchone()

    def public_hotel(self, slug):
        with closing(sqlite3.connect(ACCOUNTS)) as db:
            db.row_factory = sqlite3.Row
            return db.execute("SELECT * FROM hotels WHERE slug=?", (slug,)).fetchone()

    def do_GET(self):
        path = urlsplit(self.path).path
        if path == "/health":
            self.send_json(200, {"status": "ok"})
            return
        if path == "/start":
            page = (ROOT / "start.html").read_text(encoding="utf-8")
            page = page.replace("__POS_PORT__", str(POS_PORT)).replace("__POS_ORIGIN__", escape(POS_ORIGIN, quote=True))
            self.send_data(200, page.encode(), "text/html; charset=utf-8")
            return
        if path in LAUNCHER_ASSETS:
            self.send_data(200, (ROOT / path.lstrip("/")).read_bytes(), LAUNCHER_ASSETS[path])
            return
        if path == "/" or path.startswith("/book/"):
            self.send_data(200, (ROOT / "index.html").read_bytes(), "text/html; charset=utf-8")
            return
        if path.startswith("/api/public/"):
            hotel = self.public_hotel(path.rsplit("/", 1)[1])
            if not hotel:
                self.send_json(404, {"error": "Hotel not found."})
                return
            with closing(sqlite3.connect(hotel_database(hotel["id"]))) as db:
                db.row_factory = sqlite3.Row
                self.send_json(200, {"name": hotel["name"], "rooms": [
                    dict(row) for row in db.execute(
                        "SELECT id,kind,rate FROM rooms WHERE active=1 AND service!='Maintenance'"
                    )
                ]})
            return
        user = self.current_user()
        if not user:
            self.send_json(401, {"error": "Sign in to continue."})
            return
        if path == "/api/state":
            with closing(sqlite3.connect(hotel_database(user["hotel"]))) as db:
                db.row_factory = sqlite3.Row
                self.send_json(200, {
                    "user": dict(user),
                    "rooms": [dict(row) for row in db.execute("SELECT * FROM rooms ORDER BY id")],
                    "bookings": [dict(row) for row in db.execute(
                        "SELECT * FROM bookings ORDER BY arrival DESC, id DESC"
                    )],
                    "payments": [dict(row) for row in db.execute("SELECT * FROM payments ORDER BY id")],
                })
        elif path == "/api/staff" and user["role"] == "owner":
            with closing(sqlite3.connect(ACCOUNTS)) as db:
                db.row_factory = sqlite3.Row
                self.send_json(200, [dict(row) for row in db.execute(
                    "SELECT id,email,role FROM users WHERE hotel=? ORDER BY id", (user["hotel"],)
                )])
        else:
            self.send_json(404, {"error": "Page not found."})

    def do_POST(self):
        try:
            if self.headers.get_content_type() != "application/json":
                self.send_json(415, {"error": "Send an application/json request."})
                return
            length = int(self.headers.get("Content-Length", "0"))
            if not 0 < length <= 16384:
                raise ValueError("Invalid request size.")
            data = json.loads(self.rfile.read(length))
            if not isinstance(data, dict):
                raise ValueError("Invalid request.")
            path = urlsplit(self.path).path
            if path in ("/api/register", "/api/login", "/api/logout"):
                self.account_action(path, data)
                return
            if path.startswith("/api/public/"):
                hotel = self.public_hotel(path.rsplit("/", 1)[1])
                if not hotel:
                    self.send_json(404, {"error": "Hotel not found."})
                    return
                if date.fromisoformat(data["arrival"]) < date.today():
                    raise ValueError("Choose a check-in date today or later.")
                data["contact"] = short_text(data, "contact", 150)
                with closing(sqlite3.connect(hotel_database(hotel["id"]))) as db, db:
                    db.execute("BEGIN IMMEDIATE")
                    booking_id = self.reserve(db, data)
                self.send_json(200, {"id": booking_id})
                return
            user = self.current_user()
            if not user:
                self.send_json(401, {"error": "Sign in to continue."})
                return
            if path in ("/api/staff", "/api/staff/remove", "/api/rooms") and user["role"] != "owner":
                self.send_json(403, {"error": "Only the hotel owner can do this."})
                return
            if path in ("/api/staff", "/api/staff/remove"):
                self.staff_action(path, user, data)
            else:
                with closing(sqlite3.connect(hotel_database(user["hotel"]))) as db, db:
                    db.execute("PRAGMA foreign_keys=ON")
                    db.execute("BEGIN IMMEDIATE")
                    if path == "/api/bookings":
                        self.reserve(db, data)
                    elif path == "/api/status":
                        self.change_status(db, data)
                    elif path == "/api/rooms":
                        self.save_room(db, data)
                    elif path == "/api/housekeeping":
                        self.housekeeping(db, data)
                    elif path == "/api/payments":
                        self.record_payment(db, data)
                    else:
                        self.send_json(404, {"error": "Page not found."})
                        return
        except (TypeError, ValueError, KeyError) as error:
            self.send_json(400, {"error": str(error)})
        except sqlite3.IntegrityError:
            self.send_json(409, {"error": "This email or hotel booking URL is already in use."})
        except sqlite3.Error:
            self.send_json(503, {"error": "Database unavailable. Please try again."})
        else:
            self.send_json(200, {"ok": True})

    def account_action(self, path, data):
        secure = "; Secure" if self.headers.get("X-Forwarded-Proto") == "https" else ""
        cookie_attributes = "; Path=/; HttpOnly; SameSite=Lax" + secure
        with closing(sqlite3.connect(ACCOUNTS)) as db, db:
            if path == "/api/logout":
                db.execute("DELETE FROM sessions WHERE token=?", (self.session_token(),))
                self.cookie = "staydesk=; Max-Age=0" + cookie_attributes
            else:
                email, password = credentials(data)
                if path == "/api/register":
                    name = short_text(data, "name", 100)
                    slug = short_text(data, "slug", 50).lower()
                    if not re.fullmatch(r"[a-z0-9]+(?:-[a-z0-9]+)*", slug):
                        raise ValueError("Use letters, numbers and hyphens for the booking URL.")
                    hotel = db.execute("INSERT INTO hotels (name,slug) VALUES (?,?)", (name, slug)).lastrowid
                    user = db.execute("INSERT INTO users (hotel,email,password,role) VALUES (?,?,?,'owner')",
                                      (hotel, email, stored_password(password))).lastrowid
                    initialize_property(hotel_database(hotel), demo=False)
                else:
                    row = db.execute("SELECT id,password FROM users WHERE email=?", (email,)).fetchone()
                    salt, expected = row[1].split(":") if row else ("0" * 32, "0" * 64)
                    if not hmac.compare_digest(password_hash(password, salt), expected) or not row:
                        self.send_json(401, {"error": "Incorrect email or password."})
                        return
                    user = row[0]
                token = secrets.token_urlsafe(32)
                now = int(time.time())
                db.execute("DELETE FROM sessions WHERE expires<=? OR token=?", (now, self.session_token()))
                db.execute("INSERT INTO sessions VALUES (?,?,?)", (token, user, now + 43200))
                self.cookie = "staydesk=" + token + "; Max-Age=43200" + cookie_attributes
        self.send_json(200, {"ok": True})

    def staff_action(self, path, user, data):
        with closing(sqlite3.connect(ACCOUNTS)) as db, db:
            if path == "/api/staff":
                email, password = credentials(data)
                db.execute("INSERT INTO users (hotel,email,password,role) VALUES (?,?,?,'staff')",
                           (user["hotel"], email, stored_password(password)))
            else:
                db.execute("BEGIN IMMEDIATE")
                staff = db.execute("SELECT id FROM users WHERE id=? AND hotel=? AND role='staff'",
                                   (data["id"], user["hotel"])).fetchone()
                if not staff:
                    raise ValueError("Staff account not found.")
                db.execute("DELETE FROM sessions WHERE user=?", (staff[0],))
                db.execute("DELETE FROM users WHERE id=?", (staff[0],))

    def save_room(self, db, data):
        kind = short_text(data, "kind", 80)
        room, rate, active = data["id"], data["rate"], data["active"]
        if type(room) is not int or not 0 < room <= 999999 or type(rate) is not int or not 0 <= rate <= 10000000 or type(active) is not bool:
            raise ValueError("Enter a valid room number and nightly rate.")
        if not active and db.execute("""SELECT 1 FROM bookings WHERE room=? AND
                                       (status='Checked in' OR (status='Reserved' AND departure>?))""",
                                     (room, date.today().isoformat())).fetchone():
            raise ValueError("This room still has an active reservation.")
        db.execute("""INSERT INTO rooms (id,kind,rate,active) VALUES (?,?,?,?)
                      ON CONFLICT(id) DO UPDATE SET kind=excluded.kind,rate=excluded.rate,active=excluded.active""",
                   (room, kind, rate, active))

    def housekeeping(self, db, data):
        service = data["service"]
        if service not in ("Clean", "Dirty", "Maintenance"):
            raise ValueError("Choose a housekeeping status.")
        if service == "Maintenance" and db.execute("""SELECT 1 FROM bookings WHERE room=? AND
                                      (status='Checked in' OR (status='Reserved' AND departure>?))""",
                                    (data["id"], date.today().isoformat())).fetchone():
            raise ValueError("This room still has an active reservation.")
        if not db.execute("UPDATE rooms SET service=? WHERE id=?", (service, data["id"])).rowcount:
            raise ValueError("Room not found.")

    def record_payment(self, db, data):
        amount, method = data["amount"], data["method"]
        if type(amount) is not int or amount <= 0 or method not in ("Cash", "Card", "UPI", "Bank transfer"):
            raise ValueError("Enter a valid amount and payment method.")
        booking = db.execute("SELECT * FROM bookings WHERE id=?", (data["id"],))
        booking.row_factory = sqlite3.Row
        row = booking.fetchone()
        if not row or row["status"] == "Cancelled":
            raise ValueError("Booking cannot accept payments.")
        gross = (date.fromisoformat(row["departure"]) - date.fromisoformat(row["arrival"])).days * row["rate"]
        paid = db.execute("SELECT COALESCE(SUM(amount),0) FROM payments WHERE booking=?", (row["id"],)).fetchone()[0]
        if amount > gross - paid:
            raise ValueError("Payment exceeds the outstanding balance.")
        db.execute("INSERT INTO payments (booking,amount,method) VALUES (?,?,?)", (row["id"], amount, method))

    def reserve(self, db, data):
        guest = data.get("guest")
        if not isinstance(guest, str) or not 0 < len(guest.strip()) <= 120:
            raise ValueError("Enter a guest name of up to 120 characters.")
        room = data["room"]
        rate = db.execute("SELECT rate FROM rooms WHERE id=? AND active=1 AND service!='Maintenance'", (room,)).fetchone() if type(room) is int else None
        if rate is None:
            raise ValueError("Choose an existing room.")
        arrival = date.fromisoformat(data["arrival"]).isoformat()
        departure = date.fromisoformat(data["departure"]).isoformat()
        if arrival >= departure:
            raise ValueError("Check-out must be after check-in.")
        if db.execute(
            """SELECT 1 FROM bookings WHERE room=? AND status != 'Cancelled'
               AND arrival < ? AND departure > ?""", (room, departure, arrival)
        ).fetchone():
            raise ValueError("That room is already booked for these dates.")
        contact = data.get("contact", "")
        if not isinstance(contact, str) or len(contact) > 150:
            raise ValueError("Enter valid guest contact details.")
        return db.execute(
            "INSERT INTO bookings (room,guest,arrival,departure,rate,contact) VALUES (?,?,?,?,?,?)",
            (room, guest.strip(), arrival, departure, rate[0], contact.strip()),
        ).lastrowid

    def change_status(self, db, data):
        booking = db.execute("SELECT status, room FROM bookings WHERE id=?", (data["id"],)).fetchone()
        transitions = {"Reserved": ("Checked in", "Cancelled"), "Checked in": ("Checked out",)}
        status = data["status"]
        if not booking or status not in transitions.get(booking[0], ()):
            raise ValueError("This reservation cannot move to that status.")
        if status == "Checked in" and db.execute(
            "SELECT 1 FROM bookings WHERE room=? AND status='Checked in'", (booking[1],)
        ).fetchone():
            raise ValueError("Check out the current guest first.")
        if status == "Checked in" and db.execute(
            "SELECT service FROM rooms WHERE id=?", (booking[1],)
        ).fetchone()[0] != "Clean":
            raise ValueError("Mark the room clean before checking in.")
        if status == "Cancelled" and db.execute(
            "SELECT 1 FROM payments WHERE booking=?", (data["id"],)
        ).fetchone():
            raise ValueError("This reservation has a recorded payment and cannot be cancelled here.")
        db.execute("UPDATE bookings SET status=? WHERE id=?", (status, data["id"]))
        if status == "Checked out":
            db.execute("UPDATE rooms SET service='Dirty' WHERE id=?", (booking[1],))


if __name__ == "__main__":
    initialize()
    ThreadingHTTPServer((os.environ.get("HOTEL_BIND", "0.0.0.0"), int(os.environ.get("PORT", "3000"))), HotelHandler).serve_forever()
