import { useCallback, useEffect, useRef, useState } from 'react'
import { Toast } from './components/Toast'
import { LiveAlerts } from './components/LiveAlerts'
import { IdleScreen } from './components/IdleScreen'
import { SupportBand } from './components/RemoteSupport'
import { BILLING_ONLY_PAGES, BillingOnly, PlanBanner, usePlan } from './components/PlanBanner'
import { PlanFeatures } from './pages/SettingsMore'
import { KeyboardLayer } from './components/Keyboard'
import { HelpDialog, HELPLINE_TEXT } from './components/HelpDialog'
import { play, setSoundMuted } from './lib/sound'
import { TopNav, type Page, type Tab } from './components/TopNav'
import type { Go, NavOpts } from './lib/nav'
import { has, loadFeatures, loadPerms, useFeatures, usePerms } from './lib/perms'
import { Inventory } from './pages/Inventory'
import { Outlets } from './pages/Outlets'
import { TokenTv } from './pages/TokenTv'
import type { Item } from './data/sample'
import { api, isDesktop, v2, v3, type BillSummary, type Edition, type RunningView, type Settings as S, type Stats, type User } from './lib/api'
import { Accounts } from './pages/Accounts'
import { Billing } from './pages/Billing'
import { Bookings } from './pages/Bookings'
import { Kitchen } from './pages/Kitchen'
import { POWERED_BY } from './version'
import { Customers } from './pages/Customers'
import { Dashboard } from './pages/Dashboard'
import { Login } from './pages/Login'
import { Menu } from './pages/Menu'
import { Reports } from './pages/Reports'
import { Rooms, type CheckInPrefill } from './pages/Rooms'
import { Settings } from './pages/Settings'
import { Setup, type SetupValues } from './pages/Setup'
import { Staff } from './pages/Staff'
import { Help } from './pages/Help'
import { Tables } from './pages/Tables'

type Phase = 'loading' | 'setup' | 'login' | 'app'

function MainApp() {
  const [phase, setPhase] = useState<Phase>('loading')
  const [user, setUser] = useState<User | null>(null)
  const [settings, setSettings] = useState<S>({})
  const [page, setPage] = useState<Page>('dashboard')
  const [nav, setNav] = useState<{ key: number; opts: NavOpts }>({ key: 0, opts: {} })
  const go: Go = (p, opts = {}) => { setNav((n) => ({ key: n.key + 1, opts })); setPage(p); window.scrollTo(0, 0) }
  const [stats, setStats] = useState<Stats | null>(null)
  const [bills, setBills] = useState<BillSummary[]>([])
  const [items, setItems] = useState<Item[]>([])
  const [nextNo, setNextNo] = useState('')
  const [online, setOnline] = useState(false)
  const [syncing, setSyncing] = useState(false)
  const [dark, setDark] = useState(false)
  const [toast, setToast] = useState<string | null>(null)
  const [focusSearch, setFocusSearch] = useState(0)
  const [searchOpen, setSearchOpen] = useState(0)
  const [qrCount, setQrCount] = useState(0)
  const [prefill, setPrefill] = useState<CheckInPrefill | null>(null)
  const [openOrder, setOpenOrder] = useState<RunningView | null>(null)

  const edition = (settings.edition as Edition) || 'retail'
  const horeca = edition !== 'retail'
  const notify = useCallback((msg: string) => setToast(msg.replace(/^Error: /, '')), [])
  const plan = usePlan()
  const limited = plan?.limited ?? ''
  // billing-only mode: a reminder after every bill
  const afterBill = async () => { if (limited) setTimeout(() => notify('Plan ended: only billing works. Renew with HoReCa One support 92772 08955.'), 1500); await refresh() }

  const loadSettings = useCallback(async () => {
    const s = await api.getSettings()
    setSettings(s)
    setSoundMuted(s.sound_off === '1')
    if (s.theme === 'dark') setDark(true)
    return s
  }, [])

  const refresh = useCallback(async () => {
    // in billing-only mode (plan ended) the dashboard figures are closed: items and the next number still load
    const [s, b, i, n] = await Promise.all([api.stats().catch(() => null), api.listBills(6, 0).catch(() => [] as BillSummary[]), api.listItems(), api.nextBillNo()])
    if (s) setStats(s)
    setBills(b)
    setItems(i)
    setNextNo(n)
  }, [])

  // start-up: setup on a new PC, otherwise the login screen
  useEffect(() => {
    ;(async () => {
      try {
        await loadSettings()
        const has = await v2.hasUsers()
        if (!has) return setPhase('setup')
        if (!isDesktop) {
          setUser(await v2.login('9999999999', '0000'))
          return setPhase('app')
        }
        setPhase('login')
      } catch (err) {
        notify(String(err))
      }
    })()
  }, [loadSettings, notify])

  useEffect(() => {
    if (phase === 'app') refresh().catch((err) => notify(String(err)))
  }, [phase, refresh, notify])

  useEffect(() => {
    document.documentElement.classList.toggle('dark', dark)
  }, [dark])

  useEffect(() => {
    if (!toast) return
    const t = setTimeout(() => setToast(null), 3200)
    return () => clearTimeout(t)
  }, [toast])

  // Cloud sync: the desktop app sends bills on its own every few minutes (Settings → Cloud sync); this only shows the state.
  const [cloudPending, setCloudPending] = useState(0)
  const [help, setHelp] = useState<{ title?: string; message?: string; tone?: 'danger' } | null>(null)
  const expiredShown = useRef(false)
  useEffect(() => {
    if (phase !== 'app' || !isDesktop) return
    const load = () => v3.cloudStatus().then((c) => {
      const fresh = c.last_ok && Date.now() - new Date(c.last_ok).getTime() < 15 * 60000
      setOnline(Boolean(c.configured && c.on && !c.last_error && fresh))
      setCloudPending(c.pending)
      // plan over: tell once per start, with the helpdesk number and the payment QR (billing keeps working)
      if (!expiredShown.current && /expired|suspended/i.test(c.last_error || '')) {
        expiredShown.current = true
        play('error')
        setHelp({ title: 'Your HoReCa One plan needs renewal', message: `${c.last_error}. Billing on this PC keeps working; the cloud, backups and phone app start again after renewal.`, tone: 'danger' })
      }
    }).catch(() => {})
    load()
    const t = setInterval(load, 20000)
    return () => clearInterval(t)
  }, [phase])
  const pending = isDesktop ? cloudPending : stats?.pending_sync ?? 0
  const syncNow = async () => {
    if (!isDesktop) return setOnline((o) => !o)
    const c = await v3.cloudStatus().catch(() => null)
    if (!c?.configured) { go('settings'); return notify('Connect the cloud in Settings → Cloud sync') }
    setSyncing(true)
    try {
      const n = await v3.cloudSyncNow()
      notify(n ? `${n} bills sent to the cloud` : 'Everything is in the cloud')
      setOnline(true)
      setCloudPending(0)
    } catch (err) {
      notify(String(err))
      setOnline(false)
    } finally {
      setSyncing(false)
    }
  }

  const openBilling = useCallback(() => {
    setPage(can('billing') ? 'billing' : horeca ? 'tables' : 'dashboard')
    setFocusSearch((n) => n + 1)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [horeca])

  useEffect(() => {
    if (phase !== 'app') return
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'F2') {
        e.preventDefault()
        setPage('billing')
        setFocusSearch((n) => n + 1)
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [phase])

  // QR order badge on the Tables tab, even when another page is open
  useEffect(() => {
    if (phase !== 'app' || !horeca || !isDesktop || !has('qr')) return
    const poll = () => v2.listQrRequests().then((q) => setQrCount(q.length)).catch(() => {})
    poll()
    const t = setInterval(poll, 5000)
    return () => clearInterval(t)
  }, [phase, horeca])

  // WhatsApp link state for the top bar
  const [waState, setWaState] = useState<'open' | 'connecting' | 'off' | null>(null)
  const waOn = has('whatsapp')
  useEffect(() => {
    if (phase !== 'app' || !isDesktop || !waOn) { setWaState(null); return }
    const load = () => v2.waStatus().then((w) => setWaState(!w.available ? null : w.state === 'open' ? 'open' : w.state === 'connecting' || (w.running && w.state === 'qr') ? 'connecting' : 'off')).catch(() => {})
    load()
    const t = setInterval(load, 15000)
    return () => clearInterval(t)
  }, [phase, waOn])

  const role = user?.role ?? ''
  const can = usePerms()
  useFeatures()
  useEffect(() => { if (phase === 'app') { loadPerms(); loadFeatures() } }, [phase, user])
  // owner: tell once per start when a new version is out
  useEffect(() => {
    if (phase !== 'app' || role !== 'owner' || !isDesktop) return
    v3.checkUpdate().then((u) => { if (u.available) notify(`New version v${u.latest} is ready · Settings → Updates`) }).catch(() => {})
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [phase, role])
  const [tabs, more] = ((): [Tab[], Tab[]] => {
    const t: Tab[] = [{ id: 'dashboard', label: 'Overview' }]
    if (horeca) t.push({ id: 'tables', label: 'Tables', badge: qrCount })
    if (edition === 'hotel') t.push({ id: 'rooms', label: 'Rooms' })
    if (can('billing')) t.push({ id: 'billing', label: horeca ? 'Counter' : 'Billing' })
    if (horeca) t.push({ id: 'kitchen', label: 'KOT' })
    if (horeca) { if (can('bookings') && has('bookings')) t.push({ id: 'bookings', label: 'Bookings' }) }
    else if (can('menu')) t.push({ id: 'menu', label: 'Items' })
    if (can('reports')) t.push({ id: 'reports', label: 'Reports' })
    if (can('settings') || role === 'owner') t.push({ id: 'settings', label: 'Settings' })
    const m: Tab[] = []
    if (horeca && can('menu')) m.push({ id: 'menu', label: 'Menu' })
    if (can('menu') && has('inventory')) m.push({ id: 'inventory', label: 'Stock & purchase' })
    if (can('customers')) m.push({ id: 'customers', label: 'Customers' })
    if (can('accounts') && has('accounts')) m.push({ id: 'accounts', label: 'Income & expenses' })
    if (can('staff') && has('staff')) m.push({ id: 'staff', label: 'Staff & salary' })
    if (can('reports') && has('outlets')) m.push({ id: 'outlets', label: 'Outlets' })
    m.push({ id: 'help', label: 'Help' })
    return [t, m]
  })()

  const openTableFromBooking = useCallback(async (tableId: number) => {
    try {
      await v2.openTable(tableId, 2)
      setPage('tables')
    } catch (err) {
      notify(String(err))
    }
  }, [notify])

  const toggleDark = () => {
    const next = !dark
    setDark(next)
    api.saveSettings({ theme: next ? 'dark' : 'light' }).catch(() => {})
  }

  const onSetup = async (v: SetupValues) => {
    const u = await v2.setupBusiness({
      edition: v.edition,
      owner_name: v.owner_name,
      owner_phone: v.phone,
      pin: v.pin,
      values: { shop_name: v.shop_name.trim(), gstin: v.gstin.trim().toUpperCase(), daily_goal: String((Number(v.daily_goal) || 25000) * 100) },
    })
    try { localStorage.setItem('setu.lastPhone', v.phone) } catch { /* storage unavailable */ }
    await loadSettings()
    setUser(u)
    setPage(v.edition === 'retail' ? 'dashboard' : 'tables')
    setPhase('app')
    notify(`Welcome! ${v.shop_name} is ready`)
  }

  const onLogin = async (phone: string, pin: string) => {
    const u = await v2.login(phone, pin)
    setUser(u)
    setPage('dashboard')
    setPhase('app')
  }

  const logout = async () => {
    await v2.logout()
    setUser(null)
    setPhase('login')
  }

  if (phase === 'loading') return <Toast message={toast} />
  if (phase === 'setup') return (<><Setup onDone={onSetup} /><Footer /><Toast message={toast} /></>)
  if (phase === 'login') return (<><Login shopName={settings.shop_name || 'Welcome'} onLogin={onLogin} /><Footer /><Toast message={toast} /></>)

  const sellable = items.filter((i) => (horeca ? i.kind === 'menu' : i.kind !== 'menu'))

  return (
    <div className="min-h-screen">
      <TopNav
        shopName={settings.shop_name ?? ''}
        logo={settings.logo_png ?? ''}
        userName={user?.name ?? ''}
        role={user?.role ?? ''}
        tabs={tabs}
        more={more}
        page={page}
        onNavigate={(p) => go(p)}
        online={online}
        syncing={syncing}
        pending={pending}
        onToggleOnline={syncNow}
        dark={dark}
        onToggleDark={toggleDark}
        onSearch={() => setSearchOpen((n) => n + 1)}
        onLogout={logout}
        onHome={() => go('dashboard')}
        wa={waState}
        onWhatsApp={() => go('settings', { tab: 'WhatsApp' })}
        session={fySession()}
      />
      <PlanBanner info={plan} onRenew={() => go('settings', { tab: 'Plan & features' })} />
      <main className="mx-auto max-w-[1400px] min-[1700px]:max-w-[1640px] px-6 pt-8 pb-16">
        {limited && page === 'settings' && <div className="mx-auto max-w-2xl"><PlanFeatures role={role} notify={notify} /></div>}
        {limited && page !== 'settings' && !BILLING_ONLY_PAGES.includes(page) && <BillingOnly message={limited} onBilling={openBilling} onRenew={() => go('settings', { tab: 'Plan & features' })} />}
        {(!limited || BILLING_ONLY_PAGES.includes(page)) && <>
        {page === 'dashboard' && <Dashboard stats={stats} bills={bills} settings={{ ...settings, owner_name: user?.name ?? settings.owner_name }} horeca={horeca} onNewBill={openBilling} onOpenOrder={(r) => { setOpenOrder(r); setPage('billing') }} onTables={() => setPage('tables')} go={go} />}
        {page === 'billing' && <Billing editNo={nav.opts.edit ?? null} key={nav.opts.edit ? `e${nav.key}` : 'billing'} go={go} items={sellable} nextNo={nextNo} online={online} focusSignal={focusSearch} horeca={horeca} settings={settings} openOrder={openOrder} onTableOpened={() => setOpenOrder(null)} onSaved={afterBill} notify={notify} />}
        {page === 'tables' && <Tables items={items} settings={settings} notify={notify} onChanged={afterBill} onQrCount={setQrCount} />}
        {page === 'rooms' && <Rooms items={items} settings={settings} prefill={prefill} notify={notify} onChanged={() => { setPrefill(null); refresh() }} />}
        {page === 'bookings' && <Bookings key={nav.key} initialSearch={nav.opts.search} edition={edition} notify={notify} onCheckIn={(p) => { setPrefill(p); setPage('rooms') }} onOpenTable={openTableFromBooking} />}
        {page === 'kitchen' && <Kitchen notify={notify} />}
        {page === 'inventory' && <Inventory items={items} notify={notify} />}
        {page === 'outlets' && <Outlets owner={role === 'owner'} notify={notify} />}
          {page === 'customers' && <Customers key={nav.key} initial={nav.opts} notify={notify} settings={settings} go={go} />}
        {page === 'accounts' && <Accounts key={nav.key} initial={nav.opts} role={role} notify={notify} />}
        {page === 'staff' && <Staff key={nav.key} initial={nav.opts.tab} notify={notify} />}
        {page === 'help' && <Help go={go} />}
        {page === 'menu' && <Menu key={nav.key} initialSearch={nav.opts.search} items={items} edition={edition} notify={notify} onChanged={refresh} />}
        {page === 'reports' && <Reports key={nav.key} initial={nav.opts} go={go} edition={edition} role={role} settings={settings} notify={notify} />}
        {page === 'settings' && !limited && <Settings key={nav.key} initial={nav.opts.tab} settings={settings} edition={edition} role={role} notify={notify} onSaved={loadSettings} onChanged={refresh} />}
        </>}
      </main>
      <Footer onHelp={() => go('help')} />
      {help && <HelpDialog title={help.title} message={help.message} tone={help.tone} onClose={() => setHelp(null)} />}
      {isDesktop && horeca && <LiveAlerts settings={settings} notify={notify} showKot={settings.popup_kot !== '0'} showQr={has('qr') && settings.popup_qr !== '0'} />}
      <IdleScreen settings={settings} items={items} horeca={horeca} />
      <SupportBand />
      <KeyboardLayer pages={[...tabs, ...more]} go={go} onNewBill={openBilling} openSearch={searchOpen} />
      <Toast message={toast} />
    </div>
  )
}

/** Financial year of today, e.g. 2026-27 (bills are numbered per year, the new one starts on 1 April). */
function fySession() {
  const d = new Date()
  const y = d.getMonth() >= 3 ? d.getFullYear() : d.getFullYear() - 1
  return `${y}-${String((y + 1) % 100).padStart(2, '0')}`
}

/** Our only branding: small text at the bottom. The client's business name is on top. */
function Footer({ onHelp }: { onHelp?: () => void }) {
  return (
    <footer className="flex flex-wrap items-center justify-center gap-x-2 pb-6 text-center text-xs font-semibold text-muted-foreground">
      <span>{POWERED_BY}</span>
      <span aria-hidden>·</span>
      {onHelp
        ? <button onClick={onHelp} className="cursor-pointer font-semibold hover:text-foreground">Help {HELPLINE_TEXT}</button>
        : <span>Help {HELPLINE_TEXT}</span>}
    </footer>
  )
}

/** The token TV window shows only the token display; every other window is the full app. */
export default function App() {
  return typeof location !== 'undefined' && location.hash === '#tokens' ? <TokenTv /> : <MainApp />
}
