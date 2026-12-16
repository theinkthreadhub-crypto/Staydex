# AGENTS.md — rules for every AI agent and developer

Read this before changing anything in this repo (Claude, Codex, Cursor, Copilot, Gemini, Windsurf, any developer).

## 1. The design is frozen — you build features, you do not design

The owner's rule: **the UI, the UX and the design of HoReCa One stay exactly as they are.** Nobody changes or
"improves" them.

1. **Read `DESIGN.md` fully before you write any code.** It describes every colour, font, size, component, layout,
   screen, phone page and behaviour. Understand it first, then work.
2. **Do not touch the look or the flow** of anything that exists: colours, fonts, sizes, radius, shadows, spacing,
   icons, the top bar, tabs, bottom nav, button words, the order of things, page layouts, dialogs, the phone app,
   the guest QR pages, the native Android app, print layouts. Not even "small clean-ups".
3. **New features are built only from what exists:** the components in `src/components/`, the layouts in
   `DESIGN.md` §4–§5 and the patterns in §9, and the tokens in `src/index.css`. A new screen must look like it was
   always part of the app.
4. **No new colours or fonts anywhere.** Tokens only. No `#hex`, `rgb()` or `bg-[#…]` in screens.
5. If a feature truly needs something new, **stop and ask the owner**; build nothing new in the design until the
   owner approves it in writing.
6. **Locked files** (`DESIGN.md` §10) are checked in GitHub by **Design guard** (`design-lock.json`,
   `tools/design-guard.mjs`). Never edit them, never edit the lock, never mark your own work `[design-approved]`,
   never weaken or skip the check.
7. UI text: professional English, short, verb first on buttons. Light and dark mode must both work.

Run `node tools/design-guard.mjs` before you finish. If it fails, undo your design change.

## 2. The handbook (`docs/`) — read it, and keep it up to date

`docs/README.md` explains the whole system like a building: Architecture (the plan), UI (beauty), UX (comfort),
Frontend (doors and switches), Backend (wiring and plumbing), Database (store room), API (connections),
Security (locks and CCTV), Testing (strength checks), Deployment (ready to use), Maintenance (regular care).

- Read the files for the part you change before you change it.
- **In the same commit**, update the matching file (and its "Last updated" line) whenever you change that part:
  a migration → `DATABASE.md`; a command / route / cloud endpoint → `API.md`; a module or thread → `BACKEND.md`
  (and `ARCHITECTURE.md` if the big picture moves); a screen or flow → `FRONTEND.md` / `UX.md`; sign-in,
  permissions, secrets or limits → `SECURITY.md`; tests → `TESTING.md`; builds or releases → `DEPLOYMENT.md`;
  backups, logs, support, known gaps → `MAINTENANCE.md`.
- `node tools/docs-check.mjs` (GitHub **Docs check**) fails when a command, route or migration is undocumented.

## 3. Project facts

- Tauri 2 (Rust, SQLite) + React/TypeScript/Tailwind v4. Backend in `src-tauri/src/`, frontend in `src/`.
- Phone app: `src-tauri/src/mobile.rs` (API at `/m/api/*`) + `mobile.html` (page). Guest QR: `guest.html`, `lan.rs`.
  Cloud relay: `relay.rs` (the cloud worker lives in repo `hotel-erp`, folder `cloud/`). Android app: `android/`
  (native Kotlin + Jetpack Compose, Gradle; it calls the same `/m/api/*`).
- Money is stored in paise (integers). Bills are never deleted: cancel / delete keep the record with a reason.
- Permissions: `src-tauri/src/auth.rs` (`PERMS`, `can`). Every new sensitive action checks a permission in the
  backend and hides its button with `usePerms()` in the frontend.
- Database changes only by adding a new entry at the end of `MIGRATIONS` in `src-tauri/src/db.rs`.
- Secrets (`cloud_key`, `feature_key`, Google tokens, `*.pem`, keystores) never go to the UI or into git.

## 4. Before you finish

1. `node tools/design-guard.mjs` (design unchanged) and `node tools/docs-check.mjs` (handbook up to date)
2. `npx tsc -b` and `cargo test --lib`
3. Look at the new screen next to an existing one: same app, same look.
