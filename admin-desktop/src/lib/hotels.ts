// What a client's row means: licence days, state, usage, what needs attention. Same rules as the web Super Admin.
import type { Hotel } from './api'

export const DAY = 864e5

export const d8 = (ms?: number) => (ms ? new Date(ms).toLocaleDateString('en-IN', { day: '2-digit', month: 'short', year: 'numeric' }) : '—')
export const dt = (ms?: number) => (ms ? new Date(ms).toLocaleString('en-IN', { day: '2-digit', month: 'short', hour: '2-digit', minute: '2-digit' }) : '—')
export const rs = (n?: number) => '₹' + Math.round(n || 0).toLocaleString('en-IN')
export const ago = (ms?: number) => {
  if (!ms) return 'never'
  const m = Math.round((Date.now() - ms) / 60000)
  return m < 1 ? 'just now' : m < 60 ? `${m} min ago` : m < 1440 ? `${Math.round(m / 60)} hours ago` : `${Math.round(m / 1440)} days ago`
}
export const kb = (n?: number) => (n || 0) > 1048576 ? `${((n || 0) / 1048576).toFixed(1)} MB` : `${Math.max(1, Math.round((n || 0) / 1024))} KB`

export const state = (h: Hotel) => (h.status === 'suspended' ? 'suspended' : (h.paid_until ?? 0) < Date.now() && !h.lifetime ? 'expired' : h.status)
/** Counter licence days left: Infinity = lifetime, null = unknown */
export const licDays = (h: Hotel): number | null => (h.lic === 'lifetime' ? Infinity : h.lic ? Math.ceil((Date.parse(h.lic) - Date.now()) / DAY) : null)
export const payDays = (h: Hotel) => (h.paid_until ? Math.ceil((h.paid_until - Date.now()) / DAY) : null)
const staleH = (h: Hotel) => (h.seen ? (Date.now() - h.seen) / 36e5 : 1e9)
export const offline = (h: Hotel) => !!+(h.offmode || 0)
export const renewDue = (h: Hotel) => {
  if (!offline(h)) return false
  const d = licDays(h)
  return d !== null && d !== Infinity && d <= 15
}

const istDay = (ms = Date.now()) => new Date(ms + 330 * 60000).toISOString().slice(0, 10)
export const bdays = (h: Hotel): Record<string, number> => {
  try {
    return JSON.parse(h.bdays || '{}') || {}
  } catch {
    return {}
  }
}
export const billsToday = (h: Hotel) => +bdays(h)[istDay()] || 0
export const bills7 = (h: Hotel) => {
  const b = bdays(h)
  const from = istDay(Date.now() - 6 * DAY)
  return Object.keys(b).filter((k) => k >= from).reduce((a, k) => a + (+b[k] || 0), 0)
}
/** Bills per day for the last 7 days, oldest first */
export const last7 = (list: Hotel[]) =>
  [...Array(7)].map((_, i) => {
    const d = istDay(Date.now() - (6 - i) * DAY)
    return { day: d, label: ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'][new Date(d + 'T12:00:00Z').getUTCDay()], n: list.reduce((a, h) => a + (+bdays(h)[d] || 0), 0) }
  })
export const idleDays = (h: Hotel) => (h.lastbill ? Math.floor((Date.parse(istDay()) - Date.parse(h.lastbill)) / DAY) : null)
export const notUsing = (h: Hotel) => !offline(h) && state(h) !== 'suspended' && Date.now() - h.created > 3 * DAY && (idleDays(h) === null || (idleDays(h) as number) >= 3)
export const lastErr = (h: Hotel): { kya: string; at: number } | null => {
  try {
    return h.lasterr ? JSON.parse(h.lasterr) : null
  } catch {
    return null
  }
}

export type Tone = 'success' | 'warning' | 'danger' | 'neutral' | 'primary'

/** One plain word for how the client's software is now */
export function appState(h: Hotel): [string, Tone] {
  if (h.status === 'pending' || state(h) === 'pending') return ['Pending activation', 'warning']
  const d = licDays(h)
  if (state(h) === 'suspended') return ['Suspended', 'neutral']
  if (+(h.lockv || 0) === 2) return ['Locked', 'danger']
  if (d !== null && d !== Infinity && d < 0) return ['Licence expired', 'danger']
  if (+(h.lockv || 0) === 1) return ['Warning', 'warning']
  return ['Active', 'success']
}

/** Clients that need the vendor come first */
export function urgency(h: Hotel) {
  const d = licDays(h)
  const p = payDays(h)
  let u = 0
  if (d !== null && d !== Infinity) u = d < 0 ? 200 : d <= 5 ? 150 - d : 0
  if (p !== null && state(h) !== 'suspended' && h.plan !== 'counter') u = Math.max(u, p < 0 ? 120 : p <= 5 ? 100 - p : 0)
  if (renewDue(h)) u = Math.max(u, 140 - Math.max(0, d || 0))
  if (h.tickets) u = Math.max(u, 90)
  if (staleH(h) > 48 && h.seen) u = Math.max(u, 50)
  if (notUsing(h)) u = Math.max(u, 60)
  if (+(h.errs || 0)) u = Math.max(u, 55)
  return u
}

/** The one line that says what to do about this client, if anything */
export function alertLine(h: Hotel): [Tone, string] | null {
  const d = licDays(h)
  if (d !== null && d !== Infinity && d < 0) return ['danger', `Licence ended ${d8(Date.parse(h.lic || ''))}`]
  if (renewDue(h)) return ['warning', `Offline client: licence ends in ${d} days — make a renewal key`]
  if (d !== null && d !== Infinity && d <= 5) return ['warning', `Licence ends in ${d} days (${d8(Date.parse(h.lic || ''))})`]
  if (h.tickets) return ['warning', `${h.tickets} new ticket message${h.tickets > 1 ? 's' : ''}`]
  if (+(h.errs || 0)) {
    const e = lastErr(h)
    return ['danger', `${h.errs} errors in 24 hours${e ? ' · ' + e.kya : ''}`]
  }
  if (notUsing(h)) return ['danger', idleDays(h) === null ? 'No bill made yet' : `No bills for ${idleDays(h)} days — talk to the client`]
  if (h.seen && staleH(h) > 48) return ['warning', `No data from the PC since ${ago(h.seen)}`]
  return null
}

export const verNum = (v?: string) => String(v || '').split('.').map((n) => +n || 0).reduce((a, n) => a * 10000 + n, 0)
export const newestVer = (list: Hotel[]) => list.reduce((m, h) => (verNum(h.appv) > verNum(m) ? h.appv || '' : m), '')

export const FILTERS: Record<string, [string, (h: Hotel) => boolean]> = {
  all: ['All clients', () => true],
  need: ['Needs attention', (h) => urgency(h) > 0],
  pending: ['Pending activation', (h) => h.status === 'pending' || state(h) === 'pending'],
  renew: ['Renewal due', (h) => renewDue(h) || ((licDays(h) ?? 99) <= 7 && licDays(h) !== Infinity)],
  locked: ['Locked or suspended', (h) => +(h.lockv || 0) === 2 || state(h) === 'suspended'],
  tickets: ['Tickets', (h) => (h.tickets || 0) > 0],
  idle: ['No bills (3+ days)', notUsing],
  errors: ['Errors (24 hours)', (h) => +(h.errs || 0) > 0],
  stale: ['No backup', (h) => staleH(h) > 48],
}

export function bkState(h: Hotel): [string, string, Tone] {
  const seen = +(h.seen || 0)
  const bkAge = h.lastbk ? (Date.now() - Date.parse(h.lastbk)) / DAY : null
  if (!seen) return ['never', 'Never synced', 'danger']
  if (offline(h)) return ['offline', 'Offline client', 'warning']
  if (Date.now() - seen > 3 * DAY) return ['offline', `Offline ${Math.floor((Date.now() - seen) / DAY)} days`, 'danger']
  if (bkAge === null || bkAge > 3) return ['failed', 'No recent backup', 'danger']
  if (Date.now() - seen > 2 * 3600e3) return ['delayed', 'Sync delayed', 'warning']
  return ['ok', 'Backup OK', 'success']
}

export const telHref = (p?: string) => 'tel:' + String(p || '').replace(/[^\d+]/g, '')
export const waHref = (p?: string, text = '') => {
  let d = String(p || '').replace(/\D/g, '')
  if (d.length === 10) d = '91' + d
  return `https://wa.me/${d}?text=${encodeURIComponent(text)}`
}

export const PUBLIC = 'https://hotel.setupro.in'
export const HELPLINE = '92772 08955'
const AV = ['var(--c-blue)', 'var(--c-purple)', 'var(--c-pink)', 'var(--c-orange)', 'var(--c-teal)', 'var(--c-indigo)', 'var(--c-green)']
export const avatarColor = (code: string) => AV[[...code].reduce((a, c) => a + c.charCodeAt(0), 0) % AV.length]
