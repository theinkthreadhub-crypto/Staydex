# UI — the building's beauty

Last updated: 11 Dec 2026

**The master copy of the look is `../DESIGN.md`. It is frozen and locked by the Design guard check.**
This file is a short map; if anything here differs from `DESIGN.md`, `DESIGN.md` wins.

- Style: Apple / iOS-inspired soft UI — bento cards, pill controls, glass top bar.
- Desktop: Plus Jakarta Sans; page `#f5f5f7`, white cards radius 24 px, one accent blue `#0071e3`; green / orange /
  red only for money and status; dark mode for everything. Tokens in `src/index.css`.
- Components: `src/components/ui.tsx` (Button, Card, Input, Segmented, Badge, Kbd, IconTile, Toggle …),
  `Clickable`, `Toast`, `TopNav`; the kit to copy into new products is `design-system/`.
- Phone, guest, attendance, owner and Android start pages: system font, same palette (DESIGN.md §8).
- Branding: the client's business name and logo on top; ours only as the grey footer
  `HoReCa One · v<version> · Help 92772 08955`.

Rules: no new colours, fonts, sizes, radius or shadows; no restyling; new screens only from existing parts.
Check: `node tools/design-guard.mjs`.
