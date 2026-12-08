import { useCallback, useEffect, useState } from 'react'
import { Toast } from './components/Toast'
import { TopNav, type Page } from './components/TopNav'
import type { Item } from './data/sample'
import { api, type BillSummary, type Settings, type Stats } from './lib/api'
import { Billing } from './pages/Billing'
import { Dashboard } from './pages/Dashboard'
import { Setup } from './pages/Setup'

export default function App() {
  const [settings, setSettings] = useState<Settings | null>(null)
  const [page, setPage] = useState<Page>('dashboard')
  const [stats, setStats] = useState<Stats | null>(null)
  const [bills, setBills] = useState<BillSummary[]>([])
  const [items, setItems] = useState<Item[]>([])
  const [nextNo, setNextNo] = useState('')
  const [online, setOnline] = useState(false)
  const [syncing, setSyncing] = useState(false)
  const [dark, setDark] = useState(false)
  const [toast, setToast] = useState<string | null>(null)
  const [focusSearch, setFocusSearch] = useState(0)

  const notify = useCallback((msg: string) => setToast(msg), [])

  const refresh = useCallback(async () => {
    const [s, b, i, n] = await Promise.all([api.stats(), api.listBills(6, 0), api.listItems(), api.nextBillNo()])
    setStats(s)
    setBills(b)
    setItems(i)
    setNextNo(n)
  }, [])

  useEffect(() => {
    api.getSettings().then((s) => {
      setSettings(s)
      if (s.theme === 'dark') setDark(true)
    }).catch((err) => notify(String(err)))
  }, [notify])

  useEffect(() => {
    if (settings?.shop_name) refresh().catch((err) => notify(String(err)))
  }, [settings?.shop_name, refresh, notify])

  useEffect(() => {
    document.documentElement.classList.toggle('dark', dark)
  }, [dark])

  useEffect(() => {
    if (!toast) return
    const t = setTimeout(() => setToast(null), 2600)
    return () => clearTimeout(t)
  }, [toast])

  // Hybrid sync (demo): when online, pending bills are marked synced. The real sync server comes in phase 2.
  const pending = stats?.pending_sync ?? 0
  useEffect(() => {
    if (!online || pending === 0) return
    setSyncing(true)
    const t = setTimeout(async () => {
      const n = await api.markAllSynced()
      await refresh()
      setSyncing(false)
      notify(`${n} bills synced to the cloud`)
    }, 1400)
    return () => clearTimeout(t)
  }, [online, pending, notify, refresh])

  const openBilling = useCallback(() => {
    setPage('billing')
    setFocusSearch((n) => n + 1)
  }, [])

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'F2' || ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k')) {
        e.preventDefault()
        openBilling()
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [openBilling])

  const toggleDark = () => {
    const next = !dark
    setDark(next)
    api.saveSettings({ theme: next ? 'dark' : 'light' }).catch(() => {})
  }

  if (!settings) return null // database is opening (a few milliseconds)

  if (!settings.shop_name) {
    return (
      <Setup
        onDone={async (values) => {
          await api.saveSettings(values)
          setSettings(await api.getSettings())
          notify(`Welcome! ${values.shop_name} is ready`)
        }}
      />
    )
  }

  return (
    <div className="min-h-screen">
      <TopNav
        shopName={settings.shop_name}
        page={page}
        onNavigate={setPage}
        online={online}
        syncing={syncing}
        pending={pending}
        onToggleOnline={() => setOnline((o) => !o)}
        dark={dark}
        onToggleDark={toggleDark}
        onSearch={openBilling}
      />
      <main className="mx-auto max-w-[1400px] px-6 pt-8 pb-16">
        {page === 'dashboard' ? (
          <Dashboard stats={stats} bills={bills} settings={settings} onNewBill={openBilling} />
        ) : (
          <Billing
            items={items}
            nextNo={nextNo}
            online={online}
            focusSignal={focusSearch}
            onSaved={refresh}
            notify={notify}
          />
        )}
      </main>
      <Toast message={toast} />
    </div>
  )
}
