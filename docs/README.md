# HoReCa One — project handbook

The whole system explained like a building. Every developer and AI agent reads these files (and `../AGENTS.md`,
`../DESIGN.md`) before work, and **updates the matching file in the same commit** whenever that part changes.

| File | Building analogy | What it covers |
| --- | --- | --- |
| [ARCHITECTURE.md](ARCHITECTURE.md) | The building's plan (map) | Parts of the system and how they fit: PC app, phone app, cloud, printers, WhatsApp |
| [UI.md](UI.md) | The building's beauty | How it looks: colours, fonts, components (frozen, master copy in `../DESIGN.md`) |
| [UX.md](UX.md) | Comfort of living in it | How it feels to use: flows, keys, messages, permissions in the screen |
| [FRONTEND.md](FRONTEND.md) | Doors, windows and switches | React screens, phone pages, Android shell |
| [BACKEND.md](BACKEND.md) | Electricity and water inside the walls | Rust modules, background threads, business rules |
| [DATABASE.md](DATABASE.md) | The store room | SQLite tables, money rules, migrations v1… |
| [API.md](API.md) | What connects the parts | Desktop commands, phone API, guest API, cloud relay API |
| [SECURITY.md](SECURITY.md) | Locks and CCTV | Sign-in, permissions, secrets, tokens, limits, audit |
| [TESTING.md](TESTING.md) | Checking the building is strong | Automatic tests, live tests, screen checks, guards |
| [DEPLOYMENT.md](DEPLOYMENT.md) | Making the building ready to use | Builds, releases, installers, APK, cloud deploy, updates |
| [MAINTENANCE.md](MAINTENANCE.md) | Regular care | Backups, logs, printer health, support, known gaps, routine |

## Keep these files up to date (rule for everyone)

- Changed a table or added a migration → `DATABASE.md`.
- Added or changed a command, route or cloud endpoint → `API.md`.
- New module, thread or flow → `BACKEND.md` and, if it changes the big picture, `ARCHITECTURE.md`.
- New screen or page → `FRONTEND.md` (and `UX.md` for its flow). The look follows `DESIGN.md` and never changes.
- Anything about sign-in, permissions, secrets or limits → `SECURITY.md`.
- New tests or checks → `TESTING.md`. Build or release change → `DEPLOYMENT.md`. Backups, logs, support → `MAINTENANCE.md`.
- Put the date of the change in the file's "Last updated" line.

`node tools/docs-check.mjs` (also run in GitHub) fails when a desktop command, phone / guest route or database
migration is missing from these files.
