# Setu design system kit

Copy this folder into any new React + Tailwind v4 project to start in the Setu standard (see ../DESIGN.md).

1. `npm i tailwindcss @tailwindcss/vite class-variance-authority clsx tailwind-merge lucide-react @fontsource-variable/plus-jakarta-sans`
2. Use `tokens.css` as the app stylesheet (it imports the font and Tailwind).
3. Import components from `components/` (Button, Card, Input, Segmented, Badge, Kbd, IconTile, Clickable, Toast) and `utils.ts` (`cn`, `inr`).

Keep this folder in sync with `src/index.css` and `src/components/ui.tsx`.
