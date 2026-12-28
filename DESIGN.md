# Setu Design Standard (v1.1, frozen 9 Dec 2026; §8–§11 added 11 Dec 2026, nothing changed)

This is the **one design standard for every software Aghanya Devanya Enterprises builds**: Setu, HoReCa One,
school apps, accounting, kiosks, anything new. Any person or AI that changes or adds a screen follows this file.
Nothing here changes without the owner's written approval.

> **For every AI agent and developer:** read this whole file before you write code. You build features; you do
> not design. The look, feel and behaviour described here stay exactly as they are. A check in GitHub
> (`.github/workflows/design-guard.yml`) fails any change to the locked design files (§10).

Style name to give an AI or a designer: **"Apple / iOS-inspired soft UI: bento cards, pill controls, glass top bar"**.

---

## 0. Freeze rules (read first)

1. **Do not redesign.** Do not change colours, fonts, radius, shadows, spacing, the top bar, or how any existing
   screen looks, unless the owner asks for that exact change.
2. **New features use existing parts.** A new screen is built only from the components in §3 and the layouts in §4.
   If something truly new is needed, build it in the same style and add it to this file in the same commit.
3. **Tokens only.** Never hard-code a colour or size in a screen. Use the CSS variables in `src/index.css`
   (copied in `design-system/tokens.css`) and the Tailwind names mapped to them.
4. **Same words, same places.** Buttons, labels and the order of things stay as they are. Primary action at the
   bottom right of a panel or top right of a page.
5. **English only in the UI**, short and plain, verb first on buttons ("Send KOT to kitchen", "Save bill").
6. **Light and dark mode both work** for every new screen.
7. **Check before you finish:** the new screen sits next to an old one and looks like the same app.

---

## 1. Principles

1. Light grey page (#f5f5f7), white floating cards, radius 24 px, soft wide shadow, no card borders.
2. Pills everywhere: buttons, tabs, chips, segmented controls. Large main actions use radius 16 px.
3. One accent: blue #0071e3. Green, orange and red only mean money or status (paid, due, cancelled).
4. Vivid icon tiles: 40 px squares, radius 12 px, iOS colours, white icon.
5. Numbers are the hero: big, extra-bold, tight letter-spacing, tabular figures. Labels above numbers small and grey.
6. Calm density: 24–28 px padding in cards, 24 px gaps, one idea per card.
7. Everything clickable shows it: cards lift 2 px with a soft blue ring; a chevron sits at the right.
   **Every number opens its detail.**
8. Keyboard first for billing; the key shows as a small chip on the button.
9. Money in Indian format: ₹1,23,456. 0 decimals on tiles, 2 decimals in bills and tables.

---

## 2. Tokens (exact values)

### Colours

| Token | Light | Dark | Use |
| --- | --- | --- | --- |
| `--background` | #f5f5f7 | #000000 | Page |
| `--card` | #ffffff | #1c1c1e | Cards, dialogs, active tab |
| `--foreground` | #1d1d1f | #f5f5f7 | Text |
| `--muted` | #f2f2f7 | #2c2c2e | Inputs, secondary buttons, nav track, chips |
| `--muted-foreground` | #6e6e73 | #98989d | Labels, hints |
| `--border` | #e8e8ed | #38383a | Table lines, dividers |
| `--primary` | #0071e3 | #0a84ff | Primary button, links, focus ring |
| `--primary-soft` / `-foreground` | #e8f2fd / #0058b0 | #0a2540 / #6cb4ff | Selected rows, info |
| `--success` / `-soft` | #1a7f37 / #e9f8ee | #30d158 / #0d2e18 | Paid, sent, online |
| `--warning` / `-soft` | #b25000 / #fff4e5 | #ff9f0a / #2e2006 | Due, new, offline, editing |
| `--danger` / `-soft` | #d70015 / #ffebee | #ff453a / #331210 | Cancel, non-veg, low stock |
| `--glass` | rgba(255,255,255,.72) | rgba(28,28,30,.72) | Top bar + blur |

Accents: `--c-blue` #007aff · `--c-green` #34c759 · `--c-orange` #ff9500 · `--c-pink` #ff2d55 ·
`--c-purple` #af52de · `--c-teal` #30b0c7 · `--c-indigo` #5856d6 (dark: #0a84ff #30d158 #ff9f0a #ff375f #bf5af2 #40c8e0 #5e5ce6).
Branding: the **client’s business name** sits top-left (with its first letter in the gradient tile). Our brand appears only as small grey footer text on every screen: `HoReCa One · v<version>`. No HoReCa logo inside the app (the logo is only the desktop/taskbar icon).

### Type — Plus Jakarta Sans (variable), fallback system-ui, letter-spacing −0.011em, tabular numbers

| Role | Size / weight |
| --- | --- |
| Greeting | 40 px / 800, tracking −0.035em |
| Page title | 34 px / 800, tracking −0.035em |
| Hero number | 52 px / 800 |
| Bill total | 40 px / 800 |
| Stat number | 24–26 px / 800 |
| Card title | 18–20 px / 800 |
| Body, tables | 14 px / 400–600 |
| Labels | 13 px / 600 grey |
| Hints, table headers | 11–12 px / 600–700 |

### Shape, depth, motion

Card radius 24 px · big button/tile 16 px · input 12 px · pills full · card padding 20–28 px · gaps 24 px ·
shadow `0 1px 2px rgba(0,0,0,.04), 0 8px 24px rgba(0,0,0,.06)` · primary glow `0 6px 16px -6px primary` ·
dialog shadow `0 24px 80px -12px rgba(0,0,0,.45)` on black 40% + blur · page max 1400 px, side padding 24 px ·
entrance "pop" 260 ms fade + 6 px rise, cards stagger 40 ms · toast 220 ms · buttons scale .98 on press.

---

## 3. Components (`src/components/ui.tsx` and friends)

| Component | Spec |
| --- | --- |
| Button | Pill, semibold. `primary` blue + glow · `secondary` grey · `ghost` grey text. sm 36 px · md 44 px · lg 56 px radius 16 · icon 36 px circle. Danger = primary with `bg-danger` |
| Card | White, radius 24, shadow, no border |
| Clickable | Card as a button: hover lift 2 px + 2 px ring primary/30, chevron |
| Input | Grey fill, radius 12, 44 px; focus = white + 4 px ring primary/25; label above 13 px grey |
| Big search | 56 px, radius 16, icon left, key chips right |
| Segmented | Grey pill track, white selected pill, 36 px, 13 px semibold |
| Badge | Small pill: success, warning, danger, primary, neutral (soft bg + strong text) |
| Filter chip | Pill; off white/grey, on black with white text; category chips have an 8 px dot |
| Kbd | 11 px grey box; on blue buttons white 20% |
| Icon tile | 40 px, radius 12, accent fill, white icon |
| Toggle | iOS switch, green on; bold title + grey hint |
| Table | Grey header 11–12 px, 1 px row lines, numbers right, row hover grey, ghost icon actions at row end, clickable rows open detail |
| Dialog | Centered card radius 24, 420–560 px, blurred dark backdrop; header = grey context line + bold title + X; Esc closes, Enter confirms |
| Option tile | Row radius 16: icon tile, title, hint, round tick; selected = 2 px blue border + primary-soft |
| Toast | Black pill bottom centre, white text, green check; 3.2 s |
| Notice strip | Soft colour block radius 12–16, one sentence |
| KPI tile | Icon tile + 13 px label + 24 px value + 12 px sub-line, clickable |
| Charts | Area line (blue + soft fill), rings, donut; dotted guides; legend dots |
| Avatar | 40 px coloured circle, white initials |
| Veg mark | 16 px square with dot: green veg, red non-veg |

---

## 4. Layout

- **Top bar** (sticky glass, 1 px bottom line): logo tile + name + business name · grey pill track of tabs
  (active = white pill, pink count badge) · **More ▾** dropdown · right: search pill (Ctrl K: searches everything), sync pill
  (green Synced / orange Offline · n), dark-mode button, user pill (name, role, lock).
- **Page header:** small grey context line → 34 px title → actions right (primary button or segmented tabs).
  Date-range bar under it where periods matter: Today · Yesterday · Last 7 days · This month · Last 30 days ·
  This FY · Last FY · From · To.
- **Work screens:** grid left (flex 999, min 560 px) + sticky right panel 360–430 px.
- KPI rows `auto-fit minmax(200–240px,1fr)`; item tiles `auto-fill minmax(160–180px,1fr)`.
- **Settings:** left section menu (icon tiles) + content.
- No sidebars. Everything wraps; below ~1000 px the right panel drops under the grid.

---

## 5. Module map (how every product is organised)

Top tabs, in this order (hide what an edition or role does not have):
**Overview · Tables · Rooms · Counter · KOT · Bookings · Reports · Settings · More ▾ (Menu, Stock & purchase,
Customers, Income & expenses, Staff & salary, Outlets)**. A tab is hidden when the client's plan (feature key) or the
user's role does not include it.

| Module | Must have |
| --- | --- |
| Setup / Login | Centered 480 px card, edition tiles, owner mobile + PIN, lockout after 5 wrong PINs |
| Overview | Greeting + New Bill · running tables strip · Today's sales hero + 7-day chart · Daily goals rings · 4 KPI tiles · Recent bills · Payment mix. Every number clickable |
| Tables | Table cards by area (free / running / QR waiting), QR orders card with Accept/Reject |
| Order panel | Search + category chips + menu tiles left; right: lines with KOT/New/QR badges, Send KOT (F4), reprint, KOTs sent chips, customer, totals, PayBox, Settle (F10), Cancel order with reason |
| Counter | Same layout; Charge (F10); KOT, Print last, Clear; edit mode with reason |
| Finish dialog | WhatsApp · KOT · Print option tiles; remembers choices |
| KOT | Today's KOT cards (number, time, place, items, reprint), live every 5 s |
| Rooms / Bookings | Room cards by floor; check-in/out forms; bookings list by day + form |
| Reports | Day Book (clickable stats) · Reports (list left, detailed table right with all columns, totals, sort, click row → its bills) · Bill register (filters, row → bill detail) · KOT register |
| Bill detail | Dialog: customer + payment boxes, items, totals, history; Print · A4 · PDF · Cancel (reason) · Edit |
| Customers | Customers \| Dues; table + form; Receive dues |
| Income & expenses | 4 stats, entries list, Expense \| Income form |
| Staff & salary | Attendance, salary sheet, staff list, advance |
| Menu | Table with Before GST / GST / Customer pays; form with GST included \| GST extra |
| Stock & purchase | Stock (materials, wastage, correct) · Purchase (supplier bill → stock up, unpaid → supplier due) · Suppliers (pay) · Recipes (one plate uses …; every bill uses up stock) · Stock log |
| Outlets | This outlet + other outlets read from their backup files; totals across outlets |
| Token TV | Separate window: Preparing \| Ready, huge numbers, dark; tokens marked Ready/Served on the KOT page |
| Settings | Printing · WhatsApp · Backup · Bulk upload · QR ordering · Users & roles (permission matrix) · Business (+ business type) · Bill number & year · Cloud sync (status, test, sync now, hotel code + sync key) · Plan & features (business ID, feature key) · Updates |

---

## 6. Behaviour rules

- Keys: F2 search · Enter add · F3 customer · F4 KOT · F6 discount · F10 charge/settle/update ·
  Enter confirm · Esc close/back.
- Every number opens its detail; every list row opens its record.
- Save → Finish dialog; destructive actions (cancel bill, cancel order, edit bill) need a typed reason inline;
  nothing is deleted, cancelled records stay struck through with history.
- Permissions: owner sets per role (Manager, Cashier, Waiter). Not allowed = hidden in the UI and refused by
  the backend with a plain message.
- Status colours fixed: green paid/sent · orange due/new/editing · red cancelled/non-veg/low stock · blue info.
- Empty state: one grey sentence + what to do. Every action ends in a toast.
- Live lists (running tables, QR orders, KOT) refresh every 5 s.
- Bill numbers: PREFIX/26-27/00001, new series every financial year.

---

## 7. Tech that carries the design

React + TypeScript · Tailwind CSS v4 with CSS variables (`@theme inline`) · shadcn-style components we own,
variants with `cva` · lucide-react icons · `@fontsource-variable/plus-jakarta-sans`. A new product starts by
copying `design-system/` (tokens + components) — never by restyling from scratch.

---

## 8. Phone and web pages (outside the desktop window)

These pages are plain HTML (no React) and use the system font, so they open fast on any phone. They share one
Apple-style palette. Their `<style>` blocks are locked (§10); their scripts may change for features.

**Palette (light only):** page `#F5F5F7` · card `#FFFFFF` · text `#1D1D1F` · grey text `#6E6E73` · lines `#E8E8ED` ·
blue `#0071E3` (soft `#E8F2FD`) · green `#1A7F37` (soft `#E8F5EC`) · red `#D70015` (soft `#FDECEE`/`#FFEBEE`) ·
orange `#C93400` (soft `#FFF4E5`). Font: `-apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif`,
letter-spacing −0.01em, antialiased.

**Shared shapes:** cards radius 20 px, padding 16 px, shadow `0 1px 2px rgba(0,0,0,.04), 0 6px 18px rgba(0,0,0,.05)` ·
main button 50 px high, radius 16 px, 16 px bold, full width (blue; secondary = white with shadow; green = settle /
IN; red = OUT) · chips 34 px pills, off white/grey text, on = black with white text · inputs 50 px, radius 14 px ·
badges 11 px bold pills on soft colour · page title 28 px / 800, tracking −0.035em, small grey line above it ·
bottom sheets white, radius 24 px top corners, on black 35 % · toast black pill at the top · veg mark 12 px square
with dot (green veg, red non-veg) · status colours as in §6.

| Page | File | Layout (keep it) |
| --- | --- | --- |
| Phone app (owner + staff) | `src-tauri/src/mobile.html`, served at `/m` and through the cloud | Sticky glass header (shop name · grey line, 28 px title) · content max width of the phone · fixed bottom nav 60 px, white 94 % + blur: **Home · Tables · Bills · Menu · Me** (owner / manager; staff see fewer). PC-off mode: **Home · New bill · Bills · Me** with an orange "shop PC off" line and an orange notice card. Tables = 3-column grid of 86 px cards (running = soft blue, amount + time, orange count dot). Order screen = "On the table" card with KOT badges, search, category chips, item rows (veg mark, name, price, Add / − n + pill), blue floating bar "Send KOT · n items · ₹". Sign-in = big shop initial tile, mobile field, PIN dots, 3×4 keypad of 56 px white keys |
| Guest QR menu | `src-tauri/src/guest.html` (Wi-Fi) and the cloud copy | Menu list, cart bar, "Your order so far" with status badges, Call waiter / Water / Bill please |
| Staff attendance | `src-tauri/src/attendance.html` | One card: name, PIN, big green IN / red OUT |
| Owner read-only page | cloud `owner-page.html` (repo hotel-erp) | Same cards as the phone Home: Sale today, Yesterday / This month pair, Running now, Bills today, orange note when the PC is quiet for 5 min |
| Android app (native, 2.0) | `android/app/src/main/java/com/aghanya/horecaone/` (Kotlin + Jetpack Compose) | See the native kit below |

**Product logo (owner-approved 16 Dec 2026): "Cloche One".** A white serving cloche whose knob is a 1, on a Setu-blue
(`#0071E3`) tile with radius 27/120; wordmark "HoReCa **One**" in Plus Jakarta Sans 800 (One in blue), tagline "Hotel ·
Restaurant · Café". Files in `brand/` (SVG mark, app icon SVG and 1024 px PNG); used for the Windows app and installer
icons (`src-tauri/icons`), the Android launcher icon and connect screen (`res/drawable/ic_logo.xml`) and the favicon.
One-colour version: the same mark on `#1D1D1F`. The client's own shop logo still goes on bills and the top bar.

**Native Android app (2.0, owner-approved 16 Dec 2026).** The phone app is a real Android app, not a web page: same tokens
and the same look as the desktop, drawn with Compose. Kit (`Theme.kt`, `Ui.kt`): page `#F5F5F7` / black, cards white /
`#1C1C1E` radius 24 dp with the soft shadow (none in dark), Plus Jakarta Sans (`res/font/jakarta.ttf`), accent `#0071E3` /
`#0A84FF`, status green / orange / red, iOS icon tiles 40 dp radius 12. Components: `SCard` (press = 98.5 % scale),
`PillButton` (52 dp pill; Primary, Secondary grey, Ghost, Success, Danger; haptic tick), `Chip` (38 dp pill, on = blue),
`Segmented` (grey track, white thumb), `Field` (grey 50 / 58 dp, radius 16, leading icon), `Badge`, `IconTile`, `Header`
(grey context line + 30 sp / 800 title + right action), `RoundIcon` back button, `Empty`, `KV`, `VegDot`, `Stepper` (− n +
pill; sent KOT lines show only a red "cancel one" button). Layout: edge-to-edge, floating white tab bar 64 dp pill with
**Home · Tables · Bills · More** (Bills only with Reports), slide transitions, one black toast pill at the top after
every action, bottom sheets for size / add-ons. Screens: Connect (mobile number card + shop Wi-Fi card that finds the PC
by itself), Sign-in (mobile field, PIN dots, 3 × 4 round keypad 76 dp; PC off = cloud password), Home (greeting, today's
sales hero 52 sp, payment modes, Running tables / Guest calls tiles, Rooms and Banquet cards for hotels), Tables (3-column
tiles, area chips, badges), Order (Menu / Order segmented, search, category chips, item rows, blue floating "Send KOT"
bar), Settle (hero amount, Paid by segmented, discount, customer, WhatsApp / print switches, green Confirm), Bills (range
segmented, search, totals card, rows → bill detail), New bill while the PC is off (the Tables tab becomes **New bill**:
orange note, menu rows, blue "Next" bar, Payment card, green "Save bill" bar, then a green check screen with Send on
WhatsApp / New bill), More (profile, Menu sold-out switches, connection, help, sign out).

---

## 9. Patterns added after v1.0 (use them as they are)

| Where | Pattern |
| --- | --- |
| Bill register | Filter chips (All bills · Sale bills only · Cash · UPI · Card · Due · Cancelled & deleted) and place chips; a grey totals bar above the table (big total, "n bills in sale · GST", "Not in sale: Cancelled n · Deleted n") with **PDF · Excel** (secondary, small) and **WhatsApp** (primary, small) on the right; cancelled / deleted rows struck through with a red badge |
| Send on WhatsApp | Dialog 420 px: title, one grey sentence, one 10-digit number field, Cancel / Send |
| Menu (desktop) | Row action "Mark sold out" (ban icon) / "Mark available" (green check); red "Sold out" pill after the name; in billing a sold-out tile is 50 % faded with red "Sold out" text and cannot be added |
| Settings → Phone app | Three cards: download QR + what each role gets · this PC's address (Wi-Fi icon tile) · phone app over the internet (globe tile, shop code, Turn on / off) · phones signed in (avatar tile, name + role badge, Sign out) |
| Settings → Printer health / Logs | Stop / Start printing banner, printer cards with state badge and job list; Audit log / Error log segmented, date chips, search, Copy all |
| Day Book | "Cancelled & deleted" card next to the sales cards; Billed, Cancelled, Deleted and Net shown apart |
| Footer | Grey `HoReCa One · v<version> · Help 92772 08955` on every screen; the client's business name and logo on top |
| Idle screen | `IdleScreen` over everything after 1/3/5/10 min with no use (Settings → Printing, on by default): page background, shop name top left, our puppy (`src/assets/Puppy.tsx`, an illustration like an image, so its colours are fixed; its looks: morning chai, monsoon umbrella, winter cap, festival diya / Holi colours / Eid moon / Christmas cap, night = dark mode and asleep), 96 px clock and date, and a pulsing white pill "Move the mouse or touch the screen to continue". Restaurants: dish cards (category chip, 60 px name, veg dot, blue price, dots) take turns with the puppy; ready tokens take over (blue big token + green ready / grey preparing grids). Any touch, click or key closes it; the first click does nothing else. Never while typing or with a dialog open; never shows sales |
| Remote support | Help → Helpdesk card: "Remote support" section (shield icon, grey text, primary "Allow remote support"; then a primary-soft box with the code in 44 px tabular digits, minutes left, "What support did", secondary Stop; below a secondary "Full-screen help"). While a session is open: a full-width `bg-primary` white band at the bottom of every screen, "HoReCa One support is connected · n min left" with a white pill Stop; support's message opens as the standard dialog |
| Guest register | Rooms → segmented tab "Guest register": header card (ShieldCheck icon, title, grey text, secondary "Excel (CSV)", primary "Print register"), the standard `DateRange`, neutral / warning / primary count badges, then the standard table card (muted head row) with a warning badge "Missing: …" or success "Complete", ghost "Form C" (foreign guests) and ghost edit icon. Edit opens a card with the usual fields. The check-in form and the edit card get a "Police register" block (grey 13 px label, 3-column grid of the usual select / input fields; foreign guests add a passport and visa block) and, for an online check-in, a success badge above it |
| Online check-in | Bookings → list row of a room booking: secondary small "Check-in link" button (Link2 icon) before Check in; the grey detail line adds "check-in link sent" / "online check-in received". The guest's page `/ci/<HOTEL>/<token>` is the same card style as the cloud booking page (cloud repo, `checkin-page.html`) |
| Owner reports | Reports → segmented tab "Owner reports": a `Segmented` of six reports, a grey note line, a row of four stat cards (13 px grey label, 26 px bold number, red / green only for a problem / profit), then table cards: bold 15 px title, neutral count badge, ghost "Excel (CSV)" on the right, the standard muted head row and a bold total row. Read-only; cashiers see a note instead |
| Table booking card | Bookings → List: a card like Online booking (Globe icon, grey text, warning strip without cloud, 3-column grid Opens / Closes / One sitting, note field, two `Toggle`s, link row with copy, secondary Save). The guest page `/table/<HOTEL>` is the same card style as the cloud check-in page (cloud repo `table-page.html`) |
| Bookings list | One list of every booking from yesterday on, of any date (no 7 / 30 day switch), grouped by day; a search field (guest or mobile) sits where the switch was; while searching, the past year is included |
| Booked table tile | Tables screen: a free table with a booking in the next 3 hours shows a small `Booked` pill top-left (warning-soft, like the QR pill top-right) and the line "Booked 8:00 PM · Ravi (4)" in warning text in place of "Free · N seats" |
| Business type card (locked) | Settings → Business: after setup the type buttons and "Change business type" are always disabled with the support line; the type changes only with the plan key from Super Admin |
| Plan key check | Settings → Plan & features → Feature key card: a secondary "Check for a new key" button above the key field; the answer shows under it in success or danger text; a pasted value that does not start with SETU- shows a danger hint under the field |
| Running on Tables | The same Running strip (small) as on the Counter bill sits under the Tables header; a counter order opens in the order screen with its counter title |
| Counter KOT | KOT / F4 on the Counter bill sends the KOT and keeps the order running (it shows in Running at once and opens in the order screen to add items or bill); a KOT sent while saving a bill does not |
| Cloud sync status | "Connected" only after the cloud confirmed the Hotel ID and sync key; otherwise "Not connected" with the reason; saving a sync key checks it at once |
| Quantity box (`QtyInput`) | The number between − and + on the bill cart and the order screen is a box: click it and type any quantity (up to 999,999); Enter or leaving applies it, Esc undoes, 0 removes the line; on the bill cart it applies as you type; a line already on a KOT keeps a fixed number |
| Plan banner (`PlanBanner`) | A full-width strip under the top bar on every screen: warning-soft when the plan or trial ends in 7 days or support sent a warning; danger-soft with a lock icon and "Billing is stopped. …" when support locked or suspended, or the billing-only text when the plan or trial ended or the PC date is behind; an "Enter plan key" secondary button opens Settings → Plan & features. Hidden when all is fine |
| Billing only (`BillingOnly`) | In billing-only mode (plan or trial ended) every page except Billing, Tables and Rooms shows one centred card (max 576 px): orange icon tile with a lock, "Only billing works now", the reason in muted text, primary "Open billing" and secondary "Enter plan key". Settings shows only the Plan & features card. A toast after each bill reminds to renew; printed bills end with "Plan expired - HoReCa One" |
| Plan status (Plan & features) | At the top of the Features card a rounded strip: success "Plan valid till … · N days left" / "Free trial · N days left", or the warning / stop text in warning or danger colours |
| Keyboard | Alt + 1…9 open the top-bar screens (tab tooltips say so); Ctrl + K, Ctrl + G or the search pill open "Search" (screens and settings, then customers, items, bills, bookings, guests, rooms and tables found in the data) (centered dialog like Help: search field with Esc chip, rows with the group on the right, muted selected row, footer with key chips); F1 opens "Keyboard shortcuts" (two columns of rows with `Kbd` chips). Rows, tiles and cards with a click get `tabindex` and open with Enter / Space, ↑ ↓ move between rows; `Segmented` moves with ← → Home End. A 2 px primary outline shows only on keyboard focus |
| Automatic messages | Settings → WhatsApp: a card under the WhatsApp card (Zap icon, grey text), one `Toggle` per message kind with its fields in 2- or 3-column grids shown only when on, secondary Save. Customers → segmented tab "Feedback": `DateRange`, three stat cards, the standard table card with a success / warning / danger star badge. The guest rating page `/fb/<HOTEL>/<token>` is the same card style as the cloud check-in page |

---

## 10. Design lock (what is locked and how a change is approved)

Locked (any change fails the GitHub check **Design guard**):

- `DESIGN.md`, `src/index.css` (all tokens), `src/components/ui.tsx`, `Clickable.tsx`, `Toast.tsx`, `TopNav.tsx`
- everything in `design-system/`
- the `<style>` blocks of `src-tauri/src/mobile.html`, `guest.html`, `attendance.html`
- the native Android kit: `android/app/src/main/java/com/aghanya/horecaone/Theme.kt`, `Ui.kt` and
  `android/app/src/main/res/values*/themes.xml`
- in any screen (`src/pages`, `src/components`, `src/App.tsx`): new hard-coded colours (`#hex`, `rgb()`, `bg-[#…]`)
  or fonts

The fingerprints live in `design-lock.json`, checked by `tools/design-guard.mjs` (run it yourself:
`node tools/design-guard.mjs`).

**Only the owner approves a design change.** With the owner's written approval for that exact change:
make it, run `node tools/design-guard.mjs --update`, and put `[design-approved]` and the owner's words in the
commit message. Never mark your own change as approved, never edit `design-lock.json` by hand, never weaken or
skip the guard.

---

## 11. Checklist before you finish (every agent, every feature)

1. I read this file and `AGENTS.md` first.
2. I used existing components (§3), layouts (§4), patterns (§9) and tokens only; no new colours, fonts, sizes,
   radius or shadows; no restyling of anything that exists.
3. Button words follow §0.5; status colours follow §6; every number and row opens its detail.
4. Light and dark mode both look right; the new screen sits next to an old one and looks like the same app.
5. `node tools/design-guard.mjs` passes; `npx tsc -b` and `cargo test --lib` pass.

