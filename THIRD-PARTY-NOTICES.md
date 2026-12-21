# Third-party software in the HoReCa One installer

## RustDesk (Full-screen help)

- File: `remote-help.exe`, installed next to `HoReCa One.exe`.
- What it is: the official, unmodified RustDesk Windows build (`rustdesk-<version>-x86_64.exe`) from https://github.com/rustdesk/rustdesk/releases. The version is `RUSTDESK_VERSION` in `.github/workflows/build-windows.yml`.
- Licence: GNU Affero General Public License v3.0 (https://github.com/rustdesk/rustdesk/blob/master/LICENCE). Source code: https://github.com/rustdesk/rustdesk.
- HoReCa One only starts this program when the shop presses Help → Full-screen help. It is a separate program; HoReCa One does not link to it or change it.
