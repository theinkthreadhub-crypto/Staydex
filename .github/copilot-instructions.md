# Instructions for GitHub Copilot and coding agents

Before any change, read `AGENTS.md` and `DESIGN.md` in full.

- The UI, UX and design of HoReCa One are **frozen**. Do not change colours, fonts, sizes, radius, shadows,
  spacing, layouts, components, button words or the flow of any existing screen, phone page or Android screen.
- Build features only from the existing components (`src/components/`), layouts and patterns (`DESIGN.md` §4, §5,
  §9) and the tokens in `src/index.css`. No hard-coded colours or fonts.
- Locked files are checked by the **Design guard** workflow (`design-lock.json`, `tools/design-guard.mjs`).
  Do not edit them, the lock or the guard, and never add `[design-approved]` yourself.
- If a feature needs anything new in the design, stop and ask the owner.
- Read the handbook in `docs/` for the part you change, and update the matching file in the same commit
  (`node tools/docs-check.mjs` must pass).
