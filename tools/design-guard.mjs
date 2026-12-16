#!/usr/bin/env node
// Design guard for HoReCa One / Setu: the look of the app is frozen (see DESIGN.md).
//
//   node tools/design-guard.mjs                 check: every locked design file still matches design-lock.json
//   node tools/design-guard.mjs --diff <range>  also check the lines added in a git range (CI uses this)
//   node tools/design-guard.mjs --update        rewrite design-lock.json (ONLY in a commit the owner approved,
//                                               whose message contains [design-approved])
//
// Locked = the design tokens, the shared UI components, the design-system kit, DESIGN.md, and the <style> blocks
// of the phone / guest / attendance pages, and the native Android kit (Theme.kt, Ui.kt, themes.xml). Features may change everything else,
// including the scripts inside those pages.
import { createHash } from 'node:crypto'
import { execSync } from 'node:child_process'
import { existsSync, readFileSync, readdirSync, statSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

const ROOT = new URL('..', import.meta.url).pathname
const LOCK = join(ROOT, 'design-lock.json')

/** Whole files that carry the design. */
const WHOLE = [
  'DESIGN.md',
  'src/index.css',
  'src/components/ui.tsx',
  'src/components/Clickable.tsx',
  'src/components/Toast.tsx',
  'src/components/TopNav.tsx',
  'android/app/src/main/java/com/aghanya/horecaone/Theme.kt',
  'android/app/src/main/java/com/aghanya/horecaone/Ui.kt',
  'android/app/src/main/res/values/themes.xml',
  'android/app/src/main/res/values-night/themes.xml',
]
/** Folders whose every file is locked. */
const FOLDERS = ['design-system']
/** Pages where only the <style> block is locked (their scripts may change for features). */
const STYLES = [
  'src-tauri/src/mobile.html',
  'src-tauri/src/guest.html',
  'src-tauri/src/attendance.html',
]

const sha = (s) => createHash('sha256').update(s).digest('hex')
const walk = (dir) =>
  readdirSync(join(ROOT, dir)).flatMap((n) => {
    const p = `${dir}/${n}`
    return statSync(join(ROOT, p)).isDirectory() ? walk(p) : [p]
  })
const styleOf = (text) => (text.match(/<style>[\s\S]*?<\/style>/g) || []).join('\n')

function current() {
  const out = {}
  for (const f of [...WHOLE, ...FOLDERS.flatMap(walk)].sort()) if (existsSync(join(ROOT, f))) out[f] = sha(readFileSync(join(ROOT, f)))
  for (const f of STYLES) if (existsSync(join(ROOT, f))) out[`${f}#style`] = sha(styleOf(readFileSync(join(ROOT, f), 'utf8')))
  return out
}

const args = process.argv.slice(2)
if (args[0] === '--update') {
  writeFileSync(LOCK, JSON.stringify({ note: 'Design lock. Changed only in a commit approved by the owner ([design-approved]). See DESIGN.md §10.', files: current() }, null, 2) + '\n')
  console.log('design-lock.json updated. Commit it with [design-approved] in the message, only if the owner approved this design change.')
  process.exit(0)
}

const problems = []
const lock = existsSync(LOCK) ? JSON.parse(readFileSync(LOCK, 'utf8')).files : {}
const now = current()
for (const [f, h] of Object.entries(lock)) {
  if (!(f in now)) problems.push(`Locked design file removed: ${f}`)
  else if (now[f] !== h) problems.push(`Locked design changed: ${f}`)
}
for (const f of Object.keys(now)) if (!(f in lock)) problems.push(`New design file not in the lock: ${f}`)

// Added lines in screens: no hard-coded colours or fonts (use the tokens in src/index.css)
const range = args[0] === '--diff' ? args[1] : ''
if (range) {
  let diff = ''
  try {
    diff = execSync(`git diff --unified=0 ${range} -- 'src/pages/*.tsx' 'src/components/*.tsx' 'src/App.tsx'`, { cwd: ROOT, encoding: 'utf8', maxBuffer: 64 << 20 })
  } catch { diff = '' }
  let file = ''
  for (const line of diff.split('\n')) {
    if (line.startsWith('+++ ')) { file = line.slice(6); continue }
    if (!line.startsWith('+') || line.startsWith('+++')) continue
    const code = line.slice(1)
    if (/(?:bg|text|border|ring|from|to|via|fill|stroke|shadow)-\[#|['"`]#[0-9a-fA-F]{3,8}['"`]|\brgba?\(|\bhsla?\(/.test(code)) problems.push(`Hard-coded colour in ${file}: ${code.trim().slice(0, 120)}`)
    if (/font-family|fontFamily|@fontsource|text-\[\d+px\]\s*font-\[/.test(code)) problems.push(`Font change in ${file}: ${code.trim().slice(0, 120)}`)
  }
}

if (problems.length) {
  console.error('\nDESIGN GUARD: the HoReCa One design is frozen (DESIGN.md).\n')
  for (const p of problems) console.error('  - ' + p)
  console.error('\nBuild features with the existing components and tokens; do not restyle.')
  console.error('A design change needs the owner\'s written approval: then run `node tools/design-guard.mjs --update`')
  console.error('and put [design-approved] in that commit message.\n')
  process.exit(1)
}
console.log('Design guard: OK (design unchanged).')
