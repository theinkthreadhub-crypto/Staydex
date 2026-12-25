# Deployment — making the building ready to use

Last updated: 11 Dec 2026

## Desktop (Windows)

1. Bump the version in **three** files: `src-tauri/tauri.conf.json`, `package.json`, `src-tauri/Cargo.toml`.
2. Run the checks in `TESTING.md`; commit; `git push origin HEAD:setu-desktop` (repo `theinkthreadhub-crypto/Staydex`).
   Never push to `main` of that repo.
3. **Build Windows installer** (`.github/workflows/build-windows.yml`) builds the WhatsApp engine, runs the Rust
   tests and makes `HoReCa-One-Setup-<ver>.exe` and `HoReCa-One-Setup-<ver>-Offline.exe` (WebView2 inside),
   published as release `horeca-v<ver>`.
4. Clients get it by **Settings → Updates** (`check_update` reads the Staydex releases) or the installer link.
   Installing never touches the data folder.

## Phone app (Android)

- `android/` → **Build HoReCa One app** (`build-android.yml`, no Gradle) → release `horeca-app-v<versionName>`,
  `HoReCa-One-App-<ver>.apk`. Bump `versionCode` and `versionName` in `android/AndroidManifest.xml`.
- Signing uses repo secrets `HORECA_APP_KEYSTORE` / `HORECA_APP_KSPASS`. **Not set yet:** each build signs with a
  one-time key, so a new APK needs the old app uninstalled first. Set the secrets (owner decision) to fix this.
- Most phone changes need **no new APK**: the page (`mobile.html`) comes from the PC (and the cloud copy).
  Update the download link in `src/pages/SettingsPhone.tsx` (`APP_URL`) when a new APK is released.

## Setu Pro Admin (vendor only): one Super Admin, phone + Windows

- There is **one** Super Admin: the cloud page `/admin` (`hotel-erp/cloud/static/admin.html`). The phone app and the
  Windows app only show that page in their own window, so every screen (clients, renewals, plan keys and business type,
  live status, tickets, remote support) is the same everywhere and a cloud deploy updates both at once.
- Phone (v3+): `admin-android/` is a native app (Kotlin + Jetpack Compose, package `com.aghanya.setuadmin`) that calls the cloud
  `/api/admin/*` directly: clients, renewals, plan keys with plan length (1 month to lifetime, added after the current end) and
  the shop PC status, controls (lock, warning, message, owner password, suspend), tickets, remote support, activity log and
  App update (GitHub releases `setu-admin-v*`). Admin Key and authenticator session encrypted with the Android Keystore,
  phone lock on open → **Build Setu Pro Admin app** (`build-admin-android.yml`).
  Bump `versionCode` and `versionName` in `admin-android/app/build.gradle.kts`. Signed with `SETU_ADMIN_KEYSTORE` /
  `SETU_ADMIN_KSPASS` when set; otherwise a one-time key (uninstall the old app first).
- Windows (v3+): `admin-desktop/` is its own app — React screens in the Setu design (`src/`) and a Tauri shell
  (`src-tauri/`) that holds the Admin Key and authenticator session in Windows Credential Manager and calls
  `/api/admin/*`; full-screen help ships RustDesk as `remote-desktop.exe` (`--connect <id>` only, never `--password`).
  → **Build Setu Pro Admin for Windows** (`build-admin-desktop.yml`). Bump `version` in `admin-desktop/package.json`,
  `src-tauri/tauri.conf.json` and `src-tauri/Cargo.toml`. Develop in a browser with
  `ADMIN_PROXY=http://127.0.0.1:8799 npm run dev` against a local `wrangler dev`.
- Web: the same screens are served by the cloud at `/super-admin/` (any browser; "Remember on this PC" keeps the key in
  that browser). After changing `admin-desktop/src`, run `npm run build` there and copy `dist/` to
  `hotel-erp/cloud/static/super-admin/`, then deploy the cloud. The same screens work on a phone (bottom tabs); the old `/admin` page still works in a browser.
- Releases: `setu-admin-v<version>` (`Setu-Pro-Admin-<ver>.apk` from the phone app, `Setu-Pro-Admin-Setup-<ver>.exe`
  from the Windows app; the Windows app has its own version line from 3.0.0).

## Cloud

- Repo `theinkthreadhub-crypto/hotel-erp`, folder `cloud/`. A push to branch `ccr-89eaafa4-mxbfj2`
  (`git -c push.negotiate=true push origin ccr-live:ccr-89eaafa4-mxbfj2`) deploys worker `setu-cloud` through
  `setu-cloud-deploy.yml`. Secrets stay in Cloudflare (`keep_vars`).
- New page paths need `run_worker_first` in `cloud/wrangler.toml` (`/o/*`, `/r/*`, `/m/*` are there).
- Deploy only with the owner's go-ahead; check the live route after the run.

## Commit rules

Imperative summary, a body that says why, and the trailer lines used in this repo. Secrets never in git.
