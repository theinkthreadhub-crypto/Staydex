#!/usr/bin/env node
// Docs check: the handbook in docs/ must keep up with the code.
// Fails when a desktop command (lib.rs generate_handler!), a phone / guest route (mobile.rs, lan.rs) or a database
// migration (db.rs MIGRATIONS) is not in docs/API.md / docs/DATABASE.md, or a handbook file is missing.
import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'

const ROOT = new URL('..', import.meta.url).pathname
const read = (p) => readFileSync(join(ROOT, p), 'utf8')
const problems = []

for (const f of ['README', 'ARCHITECTURE', 'UI', 'UX', 'FRONTEND', 'BACKEND', 'DATABASE', 'API', 'SECURITY', 'TESTING', 'DEPLOYMENT', 'MAINTENANCE'])
  if (!existsSync(join(ROOT, `docs/${f}.md`))) problems.push(`docs/${f}.md is missing`)

const api = existsSync(join(ROOT, 'docs/API.md')) ? read('docs/API.md') : ''
const lib = read('src-tauri/src/lib.rs')
const handler = lib.slice(lib.indexOf('generate_handler![') + 18)
for (const c of handler.slice(0, handler.indexOf(']')).split(',').map((x) => x.trim()).filter(Boolean))
  if (!api.includes('`' + c + '`')) problems.push(`Command \`${c}\` is not in docs/API.md`)

for (const f of ['src-tauri/src/mobile.rs', 'src-tauri/src/lan.rs'])
  for (const m of read(f).matchAll(/\.route\("([^"]+)"/g)) {
    const r = m[1].replace(/\/$/, '') || '/'
    if (!api.includes('`' + r + '`') && !api.includes('`' + m[1] + '`')) problems.push(`Route ${m[1]} (${f}) is not in docs/API.md`)
  }

const db = read('src-tauri/src/db.rs')
const mig = db.slice(db.indexOf('MIGRATIONS'), db.indexOf('\n];', db.indexOf('MIGRATIONS')))
const n = [...mig.matchAll(/^\s*"(?:[^"\\]|\\.)*"\s*,/gms)].length
const dbDoc = existsSync(join(ROOT, 'docs/DATABASE.md')) ? read('docs/DATABASE.md') : ''
for (let v = 1; v <= n; v++) if (!dbDoc.includes(`| v${v} |`)) problems.push(`Migration v${v} is not in docs/DATABASE.md`)

if (problems.length) {
  console.error('\nDOCS CHECK: update the handbook (docs/) in the same commit as the code.\n')
  for (const p of problems) console.error('  - ' + p)
  console.error('')
  process.exit(1)
}
console.log(`Docs check: OK (${n} migrations, commands and routes documented).`)
