# Maintenance — regular care

Last updated: 11 Dec 2026

## Data safety

- **Daily backup** on the PC (newest 7) and an optional second folder (Settings → Backup); restore there.
- **Cloud:** bills sync every few minutes; Google Drive backup (vendor's Drive, `drive.file`) once connected.
- The data folder survives installs and updates.

## Health checks (what to look at when a client calls)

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
- Phone: when a staff member leaves, remove the user (all their phones are signed out).
- Keep these docs and `../DESIGN.md` §9 up to date in the same commit as the change.

## Known gaps (as of 11 Dec 2026)

- Full restore of menu, stock and customers on a new PC from the cloud (only bills are synced today).
- APK signing secrets not set (new APK = uninstall the old one).
- Table bills cannot use a past bill date.
- Phone billing while the PC is off: owner / manager only, no printing from the phone (WhatsApp instead).
- Windows printer health checked on build machines only; confirm on each client PC.
