# AGENTS.md — rules for every AI agent and developer

Read this before changing anything in this repo (Claude, Codex, Cursor, Copilot, any developer).

## Design is frozen

- **`DESIGN.md` is the design standard for this app and for every other software of Aghanya Devanya Enterprises.**
  Read it fully before touching any screen.
- Do **not** change colours, fonts, sizes, radius, shadows, spacing, the top bar, or the look of any existing
  screen unless the owner asked for that exact change.
- New features reuse the components in `src/components/` and the layouts in `DESIGN.md` §4–§5.
  A new kind of component is built in the same style and documented in `DESIGN.md` in the same commit.
- Only token colours (`src/index.css`); no hard-coded hex values in screens.
- UI text: professional English, short, verb first on buttons.
- Light and dark mode must both work.

## Project facts

- Tauri 2 (Rust, SQLite) + React/TypeScript/Tailwind v4. Backend in `src-tauri/src/`, frontend in `src/`.
- Money is stored in paise (integers). Bills are never deleted: cancel keeps the record with a reason.
- Permissions: `src-tauri/src/auth.rs` (`PERMS`, `can`). Every new sensitive action checks a permission in the
  backend and hides its button with `usePerms()` in the frontend.
- Database changes only by adding a new entry at the end of `MIGRATIONS` in `src-tauri/src/db.rs`.
- Before finishing: `npx tsc -b`, `cargo test --lib`, and look at the screen next to an existing one.
