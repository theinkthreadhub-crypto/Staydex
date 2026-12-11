# Testing — checking the building is strong

Last updated: 11 Dec 2026

## Run before every push

| Check | Command | Covers |
| --- | --- | --- |
| Design guard | `node tools/design-guard.mjs` | The frozen design is unchanged (`../DESIGN.md` §10) |
| Docs check | `node tools/docs-check.mjs` | Every command, route and migration is documented here |
| Rust tests | `cd src-tauri && cargo test --lib` | Bill totals and GST, bill numbering, cancel / delete records, register filters and totals, sold out, guest prices = billed prices, app-bill import once, permissions, cloud envelope, importer, printing layouts, salary |
| TypeScript | `npx tsc -b` | Every screen and API type |
| Build | `npx vite build` | The frontend bundle |

GitHub runs the Rust tests in **Build Windows installer**, and **Design guard** / **Docs check** on every push.

## Live tests (ignored by default; need a local cloud)

Start the cloud: in `hotel-erp/cloud`, `npx wrangler dev --port 8799 --local --var ADMIN_KEY:<test key>` and create
a test hotel with `POST /api/admin/create`. Then, with `CLOUD_TEST_URL`, `CLOUD_TEST_HOTEL`, `CLOUD_TEST_PW`
(`CLOUD_TEST_NEWPW`):

- `cargo test --lib live_relay_round_trip -- --ignored` — cloud QR order and call reach the PC.
- `cargo test --lib live_owner_view -- --ignored` — owner link opens, wrong key refused, sign-out closes it.

## Phone app by hand

`cargo run --example mobile_demo -- /tmp/m.db` starts the phone server with a sample shop (owner 9876543210 / PIN
1234, waiter 9876500001 / 1111). With `CLOUD_URL`, `CLOUD_HOTEL`, `CLOUD_PW` it also links the local cloud and runs
the internet and PC-off flows. Open `http://127.0.0.1:8787/m` (or the cloud `/m/<HOTEL>`) at phone size.

## Screens

Every new screen is checked by eye next to an existing one, in light and dark mode (Playwright screenshots are
fine). Things only a real shop can prove — Windows printer status, a real thermal printer, WhatsApp on a real
number, the APK on a real phone — are checked on the client's PC before release notes call them done.
