import { Building2, ChevronDown, Menu, KeyRound, LayoutDashboard, LogOut, Moon, Plus, RefreshCw, Search, Sun, Ticket } from 'lucide-react'
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { AdminError, api, isApp, otpSignIn, savedKey, signIn, signOut, type Hotel, type Meta } from './lib/api'
import { AdminCtx, type Admin, type Page } from './lib/store'
import { Button, Card, Input } from './components/ui'
import { Dialog, Field, Toggle } from './components/kit'
import { cn } from './lib/utils'
import { Dashboard } from './pages/Dashboard'
import { Clients } from './pages/Clients'
import { Client } from './pages/Client'
import { NewClient } from './pages/NewClient'
import { Keys } from './pages/Keys'
import { Tickets } from './pages/Tickets'
import { Activity, AppUpdate, Backups, Blocked, Drive, Security, SetuAI, Updates } from './pages/More'

declare const __APP_VERSION__: string

type Nav = { page: Page; code?: string; tab?: string; search?: string; n: number }

const TABS: [Page, string, typeof LayoutDashboard][] = [
  ['dashboard', 'Dashboard', LayoutDashboard],
  ['clients', 'Clients', Building2],
  ['keys', 'Keys', KeyRound],
  ['tickets', 'Tickets', Ticket],
]
const MORE: [Page, string, string][] = [
  ['new', 'New client', 'Create a client and its login card'],
  ['backups', 'Backups', 'Every client: last sync and backup'],
  ['updates', 'Software updates', 'Release or pause the newest version'],
  ['activity', 'Activity log', 'What changed and when'],
  ['blocked', 'Blocked computers', 'PCs blocked when a client was deleted'],
  ['ai', 'Setu AI', 'Gemini key and daily limit'],
  ['drive', 'Google Drive backup', 'Every client backed up nightly'],
  ['security', 'Sign-in security', 'Authenticator app (2-step sign-in)'],
  ['appupdate', 'App update', 'Get the newest Setu Pro Admin'],
]

export default function App() {
  const [meta, setMeta] = useState<Meta | null>(null)
  const [hotels, setHotels] = useState<Hotel[]>([])
  const [unread, setUnread] = useState(0)
  const [nav, setNav] = useState<Nav>({ page: 'dashboard', n: 0 })
  const [toast, setToast] = useState<{ msg: string; bad: boolean } | null>(null)
  const [otpAsk, setOtpAsk] = useState<((ok: boolean) => void) | null>(null)
  const [more, setMore] = useState(false)
  const [dark, setDark] = useState(() => localStorage.getItem('spa_dark') === '1')
  const [busy, setBusy] = useState(false)
  const toastT = useRef<number>(0)

  useEffect(() => {
    document.documentElement.classList.toggle('dark', dark)
    localStorage.setItem('spa_dark', dark ? '1' : '0')
  }, [dark])

  const notify = useCallback((msg: string, bad = false) => {
    setToast({ msg, bad })
    clearTimeout(toastT.current)
    toastT.current = window.setTimeout(() => setToast(null), bad ? 6000 : 3000)
  }, [])

  // The authenticator code: asked once per PC every 30 days, then the call is tried again
  const askOtp = useCallback(() => new Promise<boolean>((res) => setOtpAsk(() => res)), [])

  const call = useCallback(
    async <T,>(fn: () => Promise<T>): Promise<T> => {
      try {
        return await fn()
      } catch (e) {
        if (e instanceof AdminError && e.code === 'OTP' && (await askOtp())) return fn()
        throw e
      }
    },
    [askOtp],
  )

  const reload = useCallback(async () => {
    const j = await call(() => api<{ hotels: Hotel[]; ticketsUnread: number }>('/api/admin/hotels'))
    setHotels(j.hotels.filter((h) => h.status !== 'deleted'))
    setUnread(j.ticketsUnread || 0)
  }, [call])

  const running = useRef(false)
  const run = useCallback(
    async <T,>(fn: () => Promise<T>): Promise<T | undefined> => {
      if (running.current) return undefined
      running.current = true
      setBusy(true)
      try {
        return await call(fn)
      } catch (e) {
        notify(e instanceof Error ? e.message : String(e), true)
        if (e instanceof AdminError && e.code === 'KEY') setMeta(null)
        return undefined
      } finally {
        running.current = false
        setBusy(false)
      }
    },
    [call, notify],
  )

  const go = useCallback((page: Page, opts: { code?: string; tab?: string; search?: string } = {}) => {
    setMore(false)
    setNav((n) => ({ page, ...opts, n: n.n + 1 }))
    window.scrollTo(0, 0)
  }, [])

  const admin: Admin | null = useMemo(
    () => (meta ? { meta, hotels, unread, reload, notify, run, go, hotel: (code: string) => hotels.find((h) => h.code === code) || ({ code, name: code, created: 0, status: '' } as Hotel) } : null),
    [meta, hotels, unread, reload, notify, run, go],
  )

  useEffect(() => {
    if (!meta) return
    reload().catch((e) => notify(String(e.message || e), true))
    const t = setInterval(() => reload().catch(() => {}), 60000)
    return () => clearInterval(t)
  }, [meta, reload, notify])

  // keyboard: Alt+1..4 tabs, Ctrl+K search clients, Ctrl+N new client
  useEffect(() => {
    if (!meta) return
    const k = (e: KeyboardEvent) => {
      if (e.altKey && /^[1-4]$/.test(e.key)) {
        e.preventDefault()
        go(TABS[+e.key - 1][0])
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault()
        go('clients', { search: '' })
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'n') {
        e.preventDefault()
        go('new')
      }
    }
    window.addEventListener('keydown', k)
    return () => window.removeEventListener('keydown', k)
  }, [meta, go])

  if (!meta || !admin)
    return (
      <>
        <SignIn onIn={setMeta} askOtp={askOtp} />
        {otpAsk && <OtpDialog done={(ok) => { otpAsk(ok); setOtpAsk(null) }} />}
        {toast && <ToastBox {...toast} />}
      </>
    )

  const top = TABS.some((t) => t[0] === nav.page) ? nav.page : nav.page === 'client' || nav.page === 'new' ? 'clients' : 'more'

  return (
    <AdminCtx.Provider value={admin}>
      <header className="sticky top-0 z-30 border-b bg-glass backdrop-blur-xl">
        <div className="mx-auto flex h-16 max-w-[1400px] items-center gap-3 px-4 md:gap-4 md:px-6">
          <button className="flex cursor-pointer items-center gap-3" onClick={() => go('dashboard')}>
            <span className="flex size-10 items-center justify-center rounded-xl bg-primary text-lg font-extrabold text-white">S</span>
            <span className="text-left leading-tight">
              <span className="block text-[15px] font-extrabold">Setu Pro Admin</span>
              <span className="hidden text-[11px] font-semibold text-muted-foreground sm:block">HoReCa One · {hotels.length} clients</span>
            </span>
          </button>
          <nav className="ml-4 hidden items-center gap-1 rounded-full bg-muted p-1 md:flex">
            {TABS.map(([p, label, Icon], i) => (
              <button
                key={p}
                onClick={() => go(p)}
                title={`Alt+${i + 1}`}
                className={cn('flex h-9 cursor-pointer items-center gap-2 rounded-full px-4 text-[13px] font-semibold transition-all', top === p ? 'bg-card text-foreground shadow-[0_1px_3px_rgba(0,0,0,.12)]' : 'text-muted-foreground hover:text-foreground')}
              >
                <Icon className="size-4" />
                {label}
                {p === 'tickets' && unread > 0 && <span className="rounded-full bg-c-pink px-1.5 text-[11px] font-bold text-white">{unread}</span>}
              </button>
            ))}
            <div className="relative">
              <button onClick={() => setMore((m) => !m)} className={cn('flex h-9 cursor-pointer items-center gap-1 rounded-full px-4 text-[13px] font-semibold', top === 'more' ? 'bg-card text-foreground shadow-[0_1px_3px_rgba(0,0,0,.12)]' : 'text-muted-foreground hover:text-foreground')}>
                More <ChevronDown className="size-4" />
              </button>
              {more && (
                <Card className="animate-pop absolute top-11 left-0 z-40 w-80 p-2">
                  {MORE.map(([p, label, sub]) => (
                    <button key={p} onClick={() => go(p)} className="flex w-full cursor-pointer flex-col rounded-2xl px-4 py-2.5 text-left hover:bg-muted">
                      <span className="text-sm font-semibold">{label}</span>
                      <span className="text-xs text-muted-foreground">{sub}</span>
                    </button>
                  ))}
                </Card>
              )}
            </div>
          </nav>
          <div className="ml-auto flex items-center gap-2">
            <button onClick={() => go('clients', { search: '' })} aria-label="Search clients" className="flex h-10 cursor-pointer items-center gap-2 rounded-full bg-muted px-3 text-[13px] font-semibold text-muted-foreground hover:text-foreground lg:px-4">
              <Search className="size-4" /> <span className="hidden lg:inline">Search clients</span> <span className="hidden rounded-md bg-card px-1.5 text-[11px] lg:inline">Ctrl K</span>
            </button>
            <Button size="sm" onClick={() => go('new')} title="Ctrl+N" aria-label="New client">
              <Plus className="size-4" /> <span className="hidden sm:inline">New client</span>
            </Button>
            <Button variant="secondary" size="icon" aria-label="Refresh" className="hidden sm:inline-flex" onClick={() => run(reload).then(() => notify('Updated'))}>
              <RefreshCw className={cn('size-4', busy && 'animate-spin')} />
            </Button>
            <Button variant="secondary" size="icon" aria-label="Dark mode" onClick={() => setDark((d) => !d)}>
              {dark ? <Sun className="size-4" /> : <Moon className="size-4" />}
            </Button>
            <Button variant="secondary" size="icon" aria-label="Sign out" title="Sign out" onClick={async () => { await signOut(); setMeta(null) }}>
              <LogOut className="size-4" />
            </Button>
          </div>
        </div>
      </header>
      <main key={nav.n} className="animate-pop mx-auto max-w-[1400px] px-4 pt-6 pb-28 md:px-6 md:py-8" onClick={() => more && setMore(false)}>
        {nav.page === 'dashboard' && <Dashboard />}
        {nav.page === 'clients' && <Clients initialSearch={nav.search} initialFilter={nav.tab} />}
        {nav.page === 'client' && nav.code && <Client code={nav.code} initialTab={nav.tab} />}
        {nav.page === 'new' && <NewClient />}
        {nav.page === 'keys' && <Keys code={nav.code} />}
        {nav.page === 'tickets' && <Tickets code={nav.code} />}
        {nav.page === 'backups' && <Backups />}
        {nav.page === 'updates' && <Updates />}
        {nav.page === 'activity' && <Activity />}
        {nav.page === 'blocked' && <Blocked />}
        {nav.page === 'security' && <Security />}
        {nav.page === 'ai' && <SetuAI />}
        {nav.page === 'drive' && <Drive />}
        {nav.page === 'appupdate' && <AppUpdate />}
        <p className="pt-10 text-center text-xs text-muted-foreground">Setu Pro Admin v{__APP_VERSION__} · Aghanya Devanya Enterprises · Helpline 92772 08955</p>
      </main>
      {/* phone: tabs at the bottom */}
      <nav className="fixed inset-x-0 bottom-0 z-30 flex border-t bg-glass px-2 pt-1.5 pb-[max(6px,env(safe-area-inset-bottom))] backdrop-blur-xl md:hidden">
        {[...TABS, ['more', 'More', Menu] as [Page | 'more', string, typeof LayoutDashboard]].map(([p, label, Icon]) => (
          <button
            key={p}
            onClick={() => (p === 'more' ? setMore((m) => !m) : go(p as Page))}
            className={cn('relative flex flex-1 cursor-pointer flex-col items-center gap-0.5 rounded-xl py-1.5 text-[11px] font-semibold', top === p ? 'text-primary' : 'text-muted-foreground')}
          >
            <Icon className="size-5" />
            {label}
            {p === 'tickets' && unread > 0 && <span className="absolute top-0 right-1/4 rounded-full bg-c-pink px-1.5 text-[10px] font-bold text-white">{unread}</span>}
          </button>
        ))}
      </nav>
      {more && (
        <div className="fixed inset-0 z-40 flex items-end bg-black/30 md:hidden" onClick={() => setMore(false)}>
          <Card className="animate-pop m-2 mb-20 w-full p-2" onClick={(e) => e.stopPropagation()}>
            {MORE.map(([p, label, sub]) => (
              <button key={p} onClick={() => go(p)} className="flex w-full cursor-pointer flex-col rounded-2xl px-4 py-2.5 text-left hover:bg-muted">
                <span className="text-sm font-semibold">{label}</span>
                <span className="text-xs text-muted-foreground">{sub}</span>
              </button>
            ))}
          </Card>
        </div>
      )}
      {otpAsk && <OtpDialog done={(ok) => { otpAsk(ok); setOtpAsk(null) }} />}
      {toast && <ToastBox {...toast} />}
    </AdminCtx.Provider>
  )
}

function ToastBox({ msg, bad }: { msg: string; bad: boolean }) {
  return (
    <div role="status" className={cn('animate-toast fixed bottom-24 left-1/2 md:bottom-6 z-50 flex max-w-[640px] -translate-x-1/2 items-center gap-3 rounded-full px-5 py-3 text-sm font-semibold shadow-[0_16px_40px_rgba(0,0,0,.25)]', bad ? 'bg-danger text-white' : 'bg-[#1d1d1f] text-white dark:bg-[#f5f5f7] dark:text-[#1d1d1f]')}>
      {msg}
    </div>
  )
}

function SignIn({ onIn, askOtp }: { onIn: (m: Meta) => void; askOtp: () => Promise<boolean> }) {
  const [key, setKey] = useState('')
  const [remember, setRemember] = useState(true)
  const [err, setErr] = useState('')
  const [busy, setBusy] = useState(false)
  const [saved, setSaved] = useState(false)

  const go = useCallback(
    async (k: string) => {
      setBusy(true)
      setErr('')
      try {
        try {
          onIn(await signIn(k, remember))
        } catch (e) {
          if (e instanceof AdminError && e.code === 'OTP' && (await askOtp())) onIn(await signIn(k, remember))
          else throw e
        }
      } catch (e) {
        setErr(e instanceof Error ? e.message : String(e))
      } finally {
        setBusy(false)
      }
    },
    [remember, onIn, askOtp],
  )

  useEffect(() => {
    savedKey().then((s) => {
      setSaved(s)
      if (s) go('')
    })
    // only once, at start
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  return (
    <div className="flex min-h-screen items-center justify-center p-6">
      <Card className="animate-pop flex w-full max-w-md flex-col gap-5 p-8">
        <div className="flex items-center gap-3">
          <span className="flex size-12 items-center justify-center rounded-2xl bg-primary text-xl font-extrabold text-white">S</span>
          <div>
            <h1 className="text-2xl font-extrabold">Setu Pro Admin</h1>
            <p className="text-sm text-muted-foreground">Super Admin for HoReCa One · vendor only</p>
          </div>
        </div>
        <form
          className="flex flex-col gap-4"
          onSubmit={(e) => {
            e.preventDefault()
            if (key.trim()) go(key)
          }}
        >
          <Field label="Admin Key">
            <Input type="password" autoFocus value={key} onChange={(e) => setKey(e.target.value)} placeholder={saved ? 'Saved on this PC — signing in…' : 'Type the Super Admin Key'} autoComplete="off" />
          </Field>
          <Toggle on={remember} onChange={setRemember} label="Remember on this PC" hint={isApp ? 'Kept safely in Windows Credential Manager' : 'Kept in this browser. Use only on your own computer.'} />
          {err && <p className="text-sm font-semibold text-danger">{err}</p>}
          <Button type="submit" size="lg" disabled={busy || !key.trim()}>{busy ? 'Signing in…' : 'Sign in'}</Button>
        </form>
        <p className="text-center text-xs text-muted-foreground">Aghanya Devanya Enterprises · Helpline 92772 08955</p>
      </Card>
    </div>
  )
}

function OtpDialog({ done }: { done: (ok: boolean) => void }) {
  const [code, setCode] = useState('')
  const [err, setErr] = useState('')
  const submit = async () => {
    try {
      await otpSignIn(code)
      done(true)
    } catch (e) {
      setErr(e instanceof Error ? e.message : String(e))
    }
  }
  return (
    <Dialog title="Authenticator code" onClose={() => done(false)} actions={<><Button variant="secondary" onClick={() => done(false)}>Cancel</Button><Button onClick={submit} disabled={code.length !== 6}>Verify</Button></>}>
      <p className="text-sm text-muted-foreground">Open the Authenticator app on your phone and type the 6-digit code for Setu Super Admin. This PC is then trusted for 30 days.</p>
      <Input autoFocus inputMode="numeric" maxLength={6} value={code} onChange={(e) => setCode(e.target.value.replace(/\D/g, ''))} onKeyDown={(e) => e.key === 'Enter' && code.length === 6 && submit()} className="text-center text-2xl tracking-[.4em]" />
      {err && <p className="text-sm font-semibold text-danger">{err}</p>}
    </Dialog>
  )
}
