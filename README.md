# Setu — Business Suite (Desktop)

> **Developers and AI agents:** read `AGENTS.md` and `DESIGN.md` before any work. The UI, UX and design are frozen;
> build features with the existing components only. The **Design guard** check fails any design change.


Offline-first billing software for Windows. **Tauri 2 + Rust + SQLite + React/TypeScript/Tailwind.**
The client receives one `Setu-Setup.exe`; the app, database, fonts and icons are all inside it.

## Getting the installer

GitHub Actions builds the installers on Windows for every push to `main` or `setu-desktop`:

1. GitHub → **Actions** → "Build Windows installer" → latest run
2. **Artifacts** → download `Setu-Windows-Installers`
3. It contains:
   - `Setu-Setup-<version>.exe` (~4 MB) — small enough for WhatsApp; downloads WebView2 only if missing.
   - `Setu-Setup-<version>-Offline.exe` (~300 MB) — for PCs without internet; WebView2 included.

Pushing a version tag (`git tag v0.1.0 && git push --tags`) also creates a GitHub **Release** with download links.

## On the client's PC
- Double-click → Install (no admin password needed)
- Desktop and Start menu shortcuts
- First run: business name, GSTIN, daily target
- Data: `%APPDATA%\in.setu.business\setu.db`
- Daily backup: `%APPDATA%\in.setu.business\backups\` (last 7 days)
- Uninstall from Control Panel (data is kept unless "Delete app data" is ticked)
- Windows 10 / 11 (64-bit)

## Developer commands
```bash
npm install
npm run dev        # UI only, in the browser (sample data)
npm run desktop    # real desktop app with SQLite (needs Rust)
npm run installer  # builds Setup.exe on Windows
cd src-tauri && cargo test --lib     # bill totals + database tests
cargo run --release --example scale -- 10000000 /tmp/scale.db   # 1 crore bills load test
```

## Folders
| Path | Contents |
|---|---|
| `src/` | Frontend (React + TS + Tailwind) |
| `src/index.css` | Design tokens — Setu Design System |
| `src/lib/api.ts` | Frontend ↔ database (Tauri); sample data in the browser |
| `src-tauri/src/db.rs` | Database: schema, migrations, bill save, reports, backup |
| `src-tauri/src/lib.rs` | Tauri commands and app start-up |
| `src-tauri/tauri.conf.json` | Installer settings |
| `.github/workflows/build-windows.yml` | Installer CI |

## Database rules
- Money is always **integer paise** (`54000` = ₹540.00)
- Saving a bill is one transaction (bill + lines + stock + credit) — never half-saved
- Rates come from the database, never from the screen
- Every table has `uid` (UUID v7), `updated_at`, `deleted_at`, ready for cloud sync
- Versioned migrations (`PRAGMA user_version`) keep old data safe across updates
- WAL mode + covering indexes — fast even at 1 crore bills

## Language
All UI text, messages, code comments and documentation are in English.

## Next (Phase 1)
Users and roles, items CRUD, parties and ledger, purchases and returns, printing, GST reports, licence, compressed and cloud backup, code signing.
