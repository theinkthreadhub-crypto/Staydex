// Super Admin API. In the Windows app every call goes through the app (Rust), which holds the Admin Key in
// Windows Credential Manager and talks to the Setu cloud. In a browser (development) the page calls the cloud
// at the same address with the key kept for this tab only.

import { invoke } from '@tauri-apps/api/core'

export const isApp = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window

/** The Setu Pro Admin phone app (Android) gives the page a bridge: Admin Key in the phone's Keystore, app lock,
 * copy, share, save files, haptics. */
type Bridge = { version(): string; ready(): void; haptic(k: string): void; keyGet(): string; keySet(k: string): void; keyClear(): void; lockState(): string; lockSet(on: boolean): void; copy(t: string): void; share(t: string): void; save(name: string, mime: string, b64: string): void }
export const phone: Bridge | null = typeof window !== 'undefined' && (window as unknown as { SA?: Bridge }).SA ? (window as unknown as { SA: Bridge }).SA : null

export type ApiError = { error: string; code: string; status: number; data: unknown }

export class AdminError extends Error {
  code: string
  data: unknown
  constructor(e: ApiError) {
    super(e.error)
    this.code = e.code
    this.data = e.data
  }
}

const asError = (e: unknown) => (e instanceof AdminError ? e : new AdminError(typeof e === 'object' && e && 'error' in e ? (e as ApiError) : { error: String(e), code: '', status: 0, data: null }))

// ----- browser mode (development and tests) -----
// "Remember on this PC" in a browser keeps the key in this browser's storage (like the old web page); otherwise
// only for this tab
let webKey = ''
let webOtp = ''
const store = () => (localStorage.getItem('spa_key') ? localStorage : sessionStorage)
try {
  webKey = (phone && phone.keyGet()) || localStorage.getItem('spa_key') || sessionStorage.getItem('spa_key') || ''
  webOtp = localStorage.getItem('spa_otp') || sessionStorage.getItem('spa_otp') || ''
} catch {
  /* private window */
}

async function webPost(path: string, body: unknown): Promise<Response> {
  let r: Response
  try {
    r = await fetch(path, { method: 'POST', headers: { 'X-Setu-Admin': webKey, 'X-Setu-Otp': webOtp, 'Content-Type': 'application/json' }, body: JSON.stringify(body ?? {}) })
  } catch {
    throw new AdminError({ error: 'No internet. Check the connection and try again.', code: 'OFFLINE', status: 0, data: null })
  }
  if (!r.ok) {
    const j = await r.json().catch(() => ({}))
    const msg = String(j.error || '')
    const code = r.status === 401 && msg === 'otp' ? 'OTP' : r.status === 401 && msg === 'admin key' ? 'KEY' : String(j.code || '')
    throw new AdminError({ error: code === 'OTP' ? 'Authenticator code needed' : code === 'KEY' ? 'This Admin Key is not right' : msg || `The cloud answered ${r.status}`, code, status: r.status, data: j })
  }
  return r
}

// ----- the calls -----

/** Any Super Admin call. Throws AdminError (code OTP = ask for the authenticator code). */
export async function api<T = any>(path: string, body: Record<string, unknown> = {}): Promise<T> {
  if (isApp) {
    try {
      return await invoke<T>('api', { path, body })
    } catch (e) {
      throw asError(e)
    }
  }
  return (await webPost(path, body)).json()
}

export async function savedKey(): Promise<boolean> {
  if (isApp) return invoke<boolean>('saved_key')
  return !!webKey && (!!phone || !!localStorage.getItem('spa_key') || !!sessionStorage.getItem('spa_key'))
}

export async function signIn(key: string, remember: boolean): Promise<Meta> {
  if (isApp) {
    try {
      return await invoke<Meta>('sign_in', { key, remember })
    } catch (e) {
      throw asError(e)
    }
  }
  if (key) webKey = key.trim()
  if (phone) { if (remember) phone.keySet(webKey) } else (remember ? localStorage : sessionStorage).setItem('spa_key', webKey)
  return (await webPost('/api/admin/meta', {})).json()
}

export async function otpSignIn(code: string): Promise<void> {
  if (isApp) {
    try {
      return await invoke('otp_sign_in', { code })
    } catch (e) {
      throw asError(e)
    }
  }
  const r = await (await webPost('/api/admin/totp/login', { code })).json()
  webOtp = r.session
  store().setItem('spa_otp', webOtp)
}

export async function keepOtp(session: string) {
  if (isApp) return invoke('keep_otp', { session })
  webOtp = session
  store().setItem('spa_otp', session)
}

export async function signOut() {
  if (isApp) return invoke('sign_out')
  webKey = ''
  webOtp = ''
  phone?.keyClear()
  for (const k of ['spa_key', 'spa_otp']) { localStorage.removeItem(k); sessionStorage.removeItem(k) }
}

/** Saves a file from the cloud into Downloads\Setu Pro Admin (the app) or downloads it (browser). */
export async function download(path: string, body: Record<string, unknown>, name: string): Promise<string> {
  if (isApp) {
    try {
      return await invoke<string>('download', { path, body, name })
    } catch (e) {
      throw asError(e)
    }
  }
  const blob = await (await webPost(path, body)).blob()
  if (phone) return phoneSave(name, blob)
  const a = document.createElement('a')
  a.href = URL.createObjectURL(blob)
  a.download = name
  a.click()
  setTimeout(() => URL.revokeObjectURL(a.href), 4000)
  return name
}

export async function saveText(name: string, text: string): Promise<string> {
  if (isApp) return invoke<string>('save_text', { name, text })
  if (phone) return phoneSave(name, new Blob([text], { type: 'text/plain' }))
  const a = document.createElement('a')
  a.href = URL.createObjectURL(new Blob([text], { type: 'text/plain' }))
  a.download = name
  a.click()
  return name
}

export async function openUrl(url: string) {
  if (isApp) {
    try {
      return await invoke('open_url', { url })
    } catch (e) {
      throw asError(e)
    }
  }
  // the phone app opens WhatsApp, calls and web links outside itself
  if (phone) location.href = url
  else window.open(url, '_blank', 'noopener')
}

async function phoneSave(name: string, blob: Blob): Promise<string> {
  const b64 = await new Promise<string>((res) => { const r = new FileReader(); r.onload = () => res(String(r.result).split(',')[1] || ''); r.readAsDataURL(blob) })
  phone!.save(name, blob.type || 'application/octet-stream', b64)
  return name
}

/** Full-screen help: opens RustDesk with the shop's ID (RustDesk then asks for the shop's password). */
export async function remoteDesktop(id: string) {
  if (!isApp) throw new AdminError({ error: 'Full-screen help works in the Windows app', code: 'NO_RUSTDESK', status: 0, data: null })
  try {
    return await invoke('remote_desktop', { id })
  } catch (e) {
    throw asError(e)
  }
}

export async function copy(text: string) {
  if (phone) return phone.copy(text)
  await navigator.clipboard.writeText(text)
}

// ----- types (registry rows and answers of the cloud) -----

export type Meta = {
  features: Record<string, string>
  tiers: Record<string, { label: string }>
  templates: Record<string, { label: string; tier: string }>
  plans: Record<string, { tier: string; days: number; price: number; label?: string }>
  trialDays: number
}

/** One client in the registry (Super Admin list). Times in ms. */
export type Hotel = {
  code: string
  name: string
  owner?: string
  phone?: string
  email?: string
  created: number
  paid_until?: number
  lifetime?: number
  status: string
  plan?: string
  tier?: string
  btype?: string
  iid?: string
  lic?: string
  notice?: string
  store?: string
  lockv?: number
  appv?: string
  bdays?: string
  ball?: number
  lastbill?: string
  seen?: number
  tickets?: number
  errs?: number
  lasterr?: string
  offmode?: number
  lastbk?: string
  bkn?: number
  bksize?: number
  dsize?: number
}

export type PlanInfo = {
  plan: { key: string; short?: string; edition: string; features: string[]; business: string; at: number; until?: number | null; pulled?: number; report?: { at: number; ok: boolean; error: string } } | null
  features: [string, string][]
}

export type Ticket = { id: string; code: string; subject: string; status: string; updated: number; unread_admin?: number; hotel_name?: string; msgs?: { by: string; text: string; at: number }[] }

export type ErrorRow = { id: string; kya: string; kahan?: string; kaise?: string; dev?: string; user?: string; at: number; n?: number; ver?: string; cleared?: boolean }
