# Setu — Business Suite (Desktop)

Offline-first billing software for Windows. **Tauri 2 + Rust + SQLite + React/TypeScript/Tailwind.**
Client ko sirf ek `Setu-Setup.exe` bhejni hai: software, database, font, icons sab usi ke andar.

## Installer kaise milta hai (aapko kuch install nahi karna)

Har `main` branch push par GitHub Actions Windows machine par installer banata hai:

1. GitHub repo → **Actions** → "Build Windows installer" → latest run
2. Neeche **Artifacts** → `Setu-Windows-Installers` download karein
3. Andar 2 files:
   - `Setu-Setup-<version>.exe` (~12 MB) — WhatsApp par bhejne layak. WebView2 na ho to apne aap download karta hai.
   - `Setu-Setup-<version>-Offline.exe` (~140 MB) — pen drive ke liye, bina internet ke bhi install.

Version tag (`git tag v0.1.0 && git push --tags`) par GitHub **Release** bhi banti hai — wahan se seedha download link.

## Client ke PC par
- Double-click → Install (admin password ki zaroorat nahi)
- Desktop + Start menu icon
- Pehli baar: dukaan ka naam, GSTIN, target
- Data: `%APPDATA%\in.setu.business\setu.db`
- Roz ka backup: `%APPDATA%\in.setu.business\backups\` (pichhle 7 din)
- Uninstall: Control Panel se (data rehta hai, jab tak "delete app data" tick na karein)
- Windows 10 / 11 (64-bit)

## Developer commands
```bash
npm install
npm run dev        # sirf browser mein UI (sample data)
npm run desktop    # asli desktop app, SQLite ke saath (Rust chahiye)
npm run installer  # Windows par Setup.exe banata hai
cd src-tauri && cargo test --lib     # bill hisaab + database tests
cargo run --release --example scale -- 10000000 /tmp/scale.db   # 1 crore bills load test
```

## Folder
| Path | Kya |
|---|---|
| `src/` | Frontend (React + TS + Tailwind) |
| `src/index.css` | Design tokens — Setu Design System |
| `src/lib/api.ts` | Frontend ↔ database (Tauri) — browser mein sample data |
| `src-tauri/src/db.rs` | Database: schema, migrations, bill save, reports, backup |
| `src-tauri/src/lib.rs` | Tauri commands + app start |
| `src-tauri/tauri.conf.json` | Installer settings |
| `.github/workflows/build-windows.yml` | Installer banane wala CI |

## Database niyam
- Paisa hamesha **integer paise** (`54000` = ₹540.00)
- Bill save = ek transaction (bill + lines + stock + udhaar) — aadha kabhi save nahi
- Rate database se aata hai, screen se nahi
- Har table mein `uid` (UUID v7), `updated_at`, `deleted_at` — cloud sync ke liye taiyaar
- Migrations versioned (`PRAGMA user_version`) — update mein purana data surakshit
- WAL mode + indexes — 1 crore bills par bhi tez

## Abhi baaki (next steps)
- Asli cloud sync server (PostgreSQL) — abhi sync button demo hai
- Bill print (thermal 58/80mm + A4)
- Items / Customers / Reports screens
- License key, auto-update (signing keys ke saath)
- Code signing certificate (Windows "Unknown publisher" warning hatane ke liye)
