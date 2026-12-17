# Frontend — doors, windows and switches

Last updated: 11 Dec 2026

## Desktop (React + TypeScript + Tailwind v4, `src/`)

| Path | What |
| --- | --- |
| `src/main.tsx`, `App.tsx` | Start, sign-in gate, top tabs (`lib/nav.ts`), window error reporting to the error log |
| `src/lib/api.ts` | The only way to the backend: `call(cmd, args)` → Tauri command; failures go to the error log. Types for every command |
| `src/lib/perms.ts` | `usePerms()` / `myRole()` to hide what a role may not do |
| `src/lib/print.ts` | Bill / A4 / PDF layouts (jsPDF), register PDF |
| `src/lib/reportCatalog.ts`, `sound.ts`, `utils.ts` | Report list, alert sounds, `cn`, `inr` |
| `src/components/` | Shared parts: `ui.tsx` (locked), `TopNav` (locked), `Toast`, `Clickable`, `OrderPanel`, `PayBox`, `FinishDialog`, `BillView`, `DateRange`, `RunningStrip`, `LiveAlerts`, `HelpDialog`, `IdleScreen` + the `src/assets/Puppy.tsx` drawing (idle screen after 1–10 min with no use; settings `idle_on`, `idle_min`, `idle_menu`; festival dates in `FESTIVALS`, add each year) |
| `src/pages/` | Screens: `Dashboard` (Overview), `Tables`, `Rooms`, `Billing` (Counter), `Kitchen` (KOT), `Bookings`, `Reports`, `Menu`, `Inventory`, `Customers`, `Accounts`, `Staff`, `Outlets`, `TokenTv`, `Login`, `Setup`, `Help`, `Settings` (+ `SettingsBusiness`, `SettingsMore`, `SettingsLogs`, `SettingsPhone`) |
| `src/lib/extras.ts`, `src/components/OptionPicker.tsx` | Sizes / add-ons / combos shared by Menu, Counter and table orders; the picker opens before an item with options goes on the bill |

Rules: screens call `v2.*` / `v3.*` from `api.ts` only; money arrives in paise and is shown with `inr()`;
hide buttons with `usePerms()`; images only as data URLs (CSP has no `blob:`); look only from existing components.

## Phone and web pages (plain HTML, no build step)

| File | Served at | What |
| --- | --- | --- |
| `src-tauri/src/mobile.html` | PC `/m`; cloud `/m/<HOTEL>` | Phone app. Modes: Wi-Fi, over internet (`window.HO_CLOUD`), PC off (`HO_CLOUD.offline`) |
| `src-tauri/src/guest.html` | PC `/t/<token>`; cloud copy `/o/<HOTEL>/<token>` | Guest QR menu |
| `src-tauri/src/attendance.html` | PC `/a/<code>` | Staff IN / OUT |
| `hotel-erp/cloud/src/owner-page.html` | cloud `/r/<HOTEL>` | Owner read-only page |

## Android (`android/`)

WebView frame, package `com.aghanya.horecaone`. `assets/start.html` finds the shop PC on the Wi-Fi (or takes its
address / shop code) and opens the PC or the cloud each time; the `SA` bridge keeps the PC address, the cloud
address and the sign-in token. Built without Gradle by `.github/workflows/build-android.yml`.
