# UX — comfort of living in the building

Last updated: 11 Dec 2026

How the software feels to use. These behaviours are part of the frozen design (`../DESIGN.md` §6); new features
follow them.

## Everyday flows

| Who | Flow |
| --- | --- |
| Cashier | Counter: search (F2) → Enter adds → F6 discount → F10 Charge → Finish dialog (WhatsApp · KOT · Print, remembered) |
| Waiter | Tables → table → items → Send KOT (F4) · on the phone: Tables → table → Add → Send KOT (prints at the counter) |
| Owner | Overview: every number opens its detail · Reports → Day Book / Bill register (All bills, Sale bills only, Cancelled & deleted; PDF, Excel, WhatsApp) · phone: Home, Bills, Menu, Me |
| Owner, shop PC off | Phone app opens in PC-off mode: last numbers, New bill (APP series), Bills; returns to the full app by itself when the PC is back |
| Guest | Scan the table QR → menu → Place order → "Your order so far" → Call waiter / Water / Bill please |
| Staff | Attendance IN / OUT with their PIN (QR page or the phone app on the shop Wi-Fi only) |
| Anyone at the counter | PC left alone a few minutes → idle screen (puppy, clock, festival wish, menu dishes, ready tokens) → any touch, click or key → back exactly where they were |

## Rules

- Keyboard first on the desktop: F2 search · Ctrl K search everything · Enter add · F3 customer · F4 KOT · F6 discount · F10 charge ·
  Esc close. The key shows as a chip on its button.
- Every number and every list row opens its detail.
- Every action ends in a toast; errors say what to do in one plain English sentence.
- Destructive actions ask for a typed reason; nothing disappears (cancelled / deleted bills stay as records).
- Not allowed for a role = the button is hidden and the backend refuses with a plain message.
- Live lists refresh by themselves (tables, QR orders, KOT every 5 s; phone tables every 10 s).
- New QR orders, KOTs and guest calls pop up with a sound on every screen.
- Status colours never change meaning: green paid/sent · orange due/new · red cancelled/non-veg/sold out · blue info.
- Phone: one-hand use, big 50 px buttons, bottom tabs, bottom sheets for forms; works on Wi-Fi, over the internet,
  and (owner) with the PC off, without the person choosing anything.
- Help: Settings → Help & guide (offline search) and the helpline in the footer.
