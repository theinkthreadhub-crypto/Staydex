# Security — locks and CCTV

Last updated: 11 Dec 2026

## Locks (who can get in)

- **Sign-in:** mobile number + 4–6 digit PIN, Argon2-hashed (`auth.rs`). 5 wrong PINs for a number = 5 minutes wait
  (desktop and phone).
- **Roles and permissions:** Owner, Manager, Cashier, Waiter; the owner sets each role's permissions (Settings →
  Users & roles). Every sensitive command checks `auth::can` in the backend; the screen also hides the button.
  Cancel bill = owner / manager; delete bill = owner.
- **Phone app:** a random 32-byte token per phone; the PC stores only its SHA-256 hash (`mobile_sessions`).
  Removing a user or "Sign out" in Settings → Phone app ends it at once. Phone actions run as that person
  (`auth::as_user`), so permissions and the audit log name them.
- **Attendance** only on the shop Wi-Fi (refused when the call came through the cloud).
- **Guests:** a random token per table QR; prices from the PC; sold-out items refused; cloud limits orders per
  table and calls per IP.
- **Cloud:** the PC uses a per-hotel sync key; new hotels get a temporary password that must be changed. Owner
  "from anywhere" links and PC-off sign-ins are checked against hashes the PC sends; signing the phone out closes
  them at the next update (≈ 24 s). Wrong keys and too many calls are limited per IP.
- **Licence / features:** a vendor-signed plan key (ECDSA P-256, `licence.rs`; features + business type, basic only without one); the private key never leaves the
  vendor and is never in git.
- **Remote support:** nothing without the shop: it presses Help → Allow remote support and reads out a 6-digit code (the cloud keeps only its hash; 30 minutes; 5 wrong codes close it; Stop ends it at once). A blue band shows on every screen while it is open. Support reaches only `support.rs` commands, never the PC's files or screen: no passwords, PINs, keys, tokens, plan, business type, permissions or counters, no bill amounts beyond today's count. Every change is written to the PC's audit log (shown to the shop on the Help card) and the Super Admin activity log. Full-screen help is RustDesk (official signed Windows build, unmodified, AGPL-3.0) installed with HoReCa One as `remote-help.exe`; CI refuses the download unless its Authenticode signature is valid. It is never installed as a service and never starts by itself: it runs only while the shop keeps it open, with its own ID and one-time password.
- **Guest details and ID photos:** the register details stay on the PC (`hrc_stays`, `guest_ids`). Online check-in: the link token is random (24 characters) and the cloud stores only its SHA-256; the guest's form and photo wait on the cloud only until the PC collects them, then the cloud wipes them, and every link ends 4 days after the arrival date. The public routes are rate-limited (20 tries a day per IP), accept only a JPEG photo (≤ 1.5 MB base64) and 8 KB of text; the PC cleans every field again and keeps only JPEG bytes. Form C is never submitted by the software.
- **Setu Pro Admin (vendor, phone and Windows):** the Windows app shows only the cloud `/admin` page (other links open in the browser, no app commands open to the page; the Admin Key stays in that window's storage on the PC). The phone app signs in with the Super Admin Key (+ authenticator code when that is on), the same
  lock-out after wrong keys as the web page. The key and the 30-day authenticator session are stored encrypted with an
  Android Keystore key (cannot be copied off the phone), no backup, screenshots blocked, and the phone's own screen
  lock (fingerprint / PIN) is asked each time it opens. Only https to the cloud. Never install it on a client's phone.

## Safe (what is protected)

- Secrets (`cloud_key`, `feature_key`, Google Drive token, `*.pem`, keystores) never go to a screen, a phone or git.
  `save_settings` refuses protected keys. The bill detail sent to phones has the shop's settings removed.
- Google Drive backup token lives only in the cloud registry, scope `drive.file`.
- The full cloud copy has `cloud_key` removed before upload; restore keeps the new PC's own cloud link and is owner-only.
- The desktop window has a strict CSP (no remote scripts, no `blob:`).
- Reports use fixed dimensions — no user text reaches SQL. All SQL uses parameters.
- The LAN server answers only the phone app, guest QR and attendance routes; the cloud forwarder only `/m` paths.
- One copy of the app at a time (local port lock).

## CCTV (what is recorded)

- **Audit log:** cancels, deletes, edits, price changes, sold out, logins, phone sign-outs, app bills, settings.
  Settings → Logs (owner / manager), searchable, copyable.
- **Error log:** printer, cloud, WhatsApp, screen and command failures (newest 2000).
- **Print log:** every print and why it failed.

## Report a problem

Never paste secrets in issues or chats. Security problems go to the owner (Help 92772 08955).
