# Contributing

1. Read `AGENTS.md` and `DESIGN.md` fully. The design (UI, UX, look and flow) is frozen.
2. Build features with the existing components, layouts, patterns and tokens only.
3. Read `docs/` for the part you change and update it in the same commit.
4. Before you push: `node tools/design-guard.mjs`, `node tools/docs-check.mjs`, `npx tsc -b`, `cargo test --lib`.
5. Design changes only with the owner's written approval (`DESIGN.md` §10).
