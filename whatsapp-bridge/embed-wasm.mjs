// Baileys 7 loads two WebAssembly files from disk next to its own code. A single compiled .exe has no such
// folder, so before compiling we make the library import them as embedded files (Bun `type: "file"`).
// Run after `npm ci`, before `bun build --compile`.
import { readFileSync, writeFileSync, existsSync } from 'node:fs'

const targets = ['node_modules/@whiskeysockets/baileys-core/dist/index.js', 'node_modules/baileys-core/dist/index.js']
let patched = 0
for (const f of targets) {
  if (!existsSync(f)) continue
  let s = readFileSync(f, 'utf8')
  if (s.includes('__setuSimd')) { patched++; continue }
  const from = /var wasmLocations = \{\s*simd: new URL\("\.\/wasm\/simd\.wasm", import\.meta\.url\),\s*nosimd: new URL\("\.\/wasm\/nosimd\.wasm", import\.meta\.url\)\s*\};/
  if (!from.test(s)) throw new Error(`WASM loader not found in ${f}: Baileys changed, update embed-wasm.mjs`)
  s = 'import __setuSimd from "./wasm/simd.wasm" with { type: "file" };\nimport __setuNoSimd from "./wasm/nosimd.wasm" with { type: "file" };\n' +
    s.replace(from, 'var wasmLocations = { simd: __setuSimd, nosimd: __setuNoSimd };')
  writeFileSync(f, s)
  patched++
}
if (!patched) throw new Error('baileys-core not found')
console.log(`embedded WASM in ${patched} file(s)`)
