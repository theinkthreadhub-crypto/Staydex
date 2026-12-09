// Baileys 7 loads two WebAssembly files from disk next to its own code. A single compiled .exe has no such
// folder (and Bun's embedded-file paths are not readable this way on Windows), so before compiling we put the
// WASM bytes into the library's code itself (base64). Run after `npm ci`, before `bun build --compile`.
import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'

const targets = ['node_modules/@whiskeysockets/baileys-core/dist/index.js', 'node_modules/baileys-core/dist/index.js']
let patched = 0
for (const f of targets) {
  if (!existsSync(f)) continue
  let s = readFileSync(f, 'utf8')
  if (s.includes('__setuWasm')) { patched++; continue }
  const wasm = (n) => readFileSync(join(dirname(f), 'wasm', `${n}.wasm`)).toString('base64')
  const locations = /var wasmLocations = \{\s*simd: new URL\("\.\/wasm\/simd\.wasm", import\.meta\.url\),\s*nosimd: new URL\("\.\/wasm\/nosimd\.wasm", import\.meta\.url\)\s*\};/
  const reader = 'function readWasm(location) {'
  if (!locations.test(s) || !s.includes(reader)) throw new Error(`WASM loader not found in ${f}: Baileys changed, update embed-wasm.mjs`)
  s = s
    .replace(locations, `var __setuWasm = { simd: "${wasm('simd')}", nosimd: "${wasm('nosimd')}" };\nvar wasmLocations = { simd: Buffer.from(__setuWasm.simd, "base64"), nosimd: Buffer.from(__setuWasm.nosimd, "base64") };`)
    .replace(reader, `${reader}\n  if (location instanceof Uint8Array) return location;`)
  writeFileSync(f, s)
  patched++
}
if (!patched) throw new Error('baileys-core not found')
console.log(`embedded WASM in ${patched} file(s)`)
