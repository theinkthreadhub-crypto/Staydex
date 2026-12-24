# Third-party software in Setu Pro Admin

## RustDesk (full-screen help)

Setu Pro Admin ships the official, unmodified Windows build of RustDesk as `remote-desktop.exe` next to the app.
It is started only when the vendor presses **Open screen** with the ID the shop reads out; RustDesk then asks for the
shop's one-time password. Setu Pro Admin never sets RustDesk's own password.

- Licence: GNU Affero General Public License v3.0 (AGPL-3.0)
- Source code: https://github.com/rustdesk/rustdesk (release 1.5.4 or the newest at build time)
- Copyright © Purslane Ltd. and the RustDesk contributors
