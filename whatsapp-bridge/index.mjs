// Setu WhatsApp bridge.
// Links one WhatsApp account the same way WhatsApp Web does (scan a QR from the phone),
// then sends text messages for the desktop app.
//
// Protocol: one JSON object per line.
//   app → bridge (stdin):  {"id":1,"cmd":"send","to":"919876543210","text":"..."}   {"cmd":"logout"}
//   bridge → app (stdout): {"event":"qr","qr":"..."}  {"event":"status","state":"connecting|open|logged_out","me":"91..."}
//                          {"id":1,"ok":true}  {"id":1,"ok":false,"error":"..."}
// Uses the unofficial Baileys library: WhatsApp may restrict numbers that send bulk or spam messages.

import makeWASocket, { DisconnectReason, fetchLatestBaileysVersion, fetchLatestWaWebVersion, useMultiFileAuthState } from 'baileys'
import { readFileSync, rmSync } from 'node:fs'
import { basename } from 'node:path'
import readline from 'node:readline'
import pino from 'pino'

const argAuth = process.argv.indexOf('--auth')
const authDir = argAuth > 0 ? process.argv[argAuth + 1] : './wa-auth'

const out = (o) => process.stdout.write(JSON.stringify(o) + '\n')
// SETU_WA_DEBUG=1 writes the library's log to stderr (for troubleshooting)
const logger = pino({ level: process.env.SETU_WA_DEBUG ? 'debug' : 'silent' }, pino.destination(2))

let sock = null
let ready = false
let retry = 0

// WhatsApp refuses old client versions ("Connection Failure"): ask for the current WhatsApp Web version first
let version
async function currentVersion() {
  if (version) return version
  for (const f of [fetchLatestWaWebVersion, fetchLatestBaileysVersion]) {
    try {
      const r = await f({ signal: AbortSignal.timeout(10000) })
      if (r?.version?.length === 3) return (version = r.version)
    } catch {}
  }
  return undefined // library default
}

async function start() {
  const { state, saveCreds } = await useMultiFileAuthState(authDir)
  const v = await currentVersion()
  sock = makeWASocket({
    ...(v ? { version: v } : {}),
    auth: state,
    logger,
    printQRInTerminal: false,
    browser: ['HoReCa One', 'Desktop', '1.0'],
    markOnlineOnConnect: false,
    syncFullHistory: false,
    generateHighQualityLinkPreview: false,
  })
  sock.ev.on('creds.update', saveCreds)
  sock.ev.on('connection.update', (u) => {
    if (u.qr) out({ event: 'qr', qr: u.qr })
    if (u.connection === 'open') {
      ready = true
      retry = 0
      const me = (sock.user?.id || '').split(':')[0].split('@')[0]
      out({ event: 'status', state: 'open', me })
    }
    if (u.connection === 'close') {
      ready = false
      const code = u.lastDisconnect?.error?.output?.statusCode
      if (code === DisconnectReason.loggedOut) {
        out({ event: 'status', state: 'logged_out' })
        try { rmSync(authDir, { recursive: true, force: true }) } catch {}
        setTimeout(start, 1000)
      } else {
        out({ event: 'status', state: 'connecting', error: u.lastDisconnect?.error?.message || '' })
        retry = Math.min(retry + 1, 8)
        setTimeout(start, 1000 * 2 ** Math.min(retry, 6)) // back off up to ~1 minute
      }
    }
  })
}

async function send(id, to, text, file) {
  if (!ready || !sock) return out({ id, ok: false, error: 'WhatsApp is not connected' })
  try {
    const digits = String(to).replace(/\D/g, '')
    const [hit] = await sock.onWhatsApp(digits + '@s.whatsapp.net')
    if (!hit?.exists) return out({ id, ok: false, error: 'Number is not on WhatsApp' })
    if (file) {
      // a report as a document; the text goes with it as the caption
      const name = basename(String(file))
      const mimetype = name.toLowerCase().endsWith('.pdf') ? 'application/pdf' : name.toLowerCase().endsWith('.csv') ? 'text/csv' : 'application/octet-stream'
      await sock.sendMessage(hit.jid, { document: readFileSync(String(file)), fileName: name, mimetype, caption: String(text).slice(0, 1000) })
    } else {
      await sock.sendMessage(hit.jid, { text: String(text).slice(0, 4000) })
    }
    out({ id, ok: true })
  } catch (e) {
    out({ id, ok: false, error: String(e?.message || e) })
  }
}

const rl = readline.createInterface({ input: process.stdin })
rl.on('line', async (line) => {
  let m
  try { m = JSON.parse(line) } catch { return }
  if (m.cmd === 'send') return send(m.id, m.to, m.text, m.file)
  if (m.cmd === 'logout') {
    ready = false
    try { await sock?.logout() } catch {}
    try { rmSync(authDir, { recursive: true, force: true }) } catch {}
    out({ event: 'status', state: 'logged_out' })
    setTimeout(start, 1000)
  }
})
rl.on('close', () => process.exit(0)) // the app closed: stop too

out({ event: 'status', state: 'connecting' })
start().catch((e) => {
  out({ event: 'status', state: 'error', error: String(e?.message || e) })
  process.exit(1)
})
