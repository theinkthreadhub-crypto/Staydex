import { ChevronDown, Cloud, CloudOff, LogOut, MessageCircle, Moon, RefreshCw, Search, Sun } from 'lucide-react'
import { useEffect, useRef, useState } from 'react'
import { cn } from '../lib/utils'
import { Kbd } from './ui'

export type Page = 'dashboard' | 'kitchen' | 'billing' | 'tables' | 'rooms' | 'bills' | 'menu' | 'reports' | 'settings' | 'bookings' | 'customers' | 'accounts' | 'staff' | 'inventory' | 'outlets' | 'help'
export type Tab = { id: Page; label: string; badge?: number }

type Props = {
  shopName: string
  logo?: string
  userName: string
  role: string
  tabs: Tab[]
  more: Tab[]
  page: Page
  onNavigate: (p: Page) => void
  online: boolean
  syncing: boolean
  pending: number
  onToggleOnline: () => void
  dark: boolean
  onToggleDark: () => void
  onSearch: () => void
  onLogout: () => void
  onHome: () => void
  /** WhatsApp link state; null = WhatsApp not used by this business */
  wa: 'open' | 'connecting' | 'off' | null
  onWhatsApp: () => void
  /** current financial year, e.g. 2026-27 */
  session?: string
}

export function TopNav({ shopName, logo, userName, role, tabs, more, page, onNavigate, online, syncing, pending, onToggleOnline, dark, onToggleDark, onSearch, onLogout, onHome, wa, onWhatsApp, session }: Props) {
  return (
    <header className="sticky top-0 z-30 border-b bg-glass backdrop-blur-xl backdrop-saturate-150">
      <div className="mx-auto flex max-w-[1400px] min-[1700px]:max-w-[1640px] flex-wrap items-center gap-x-4 gap-y-3 px-6 py-3">
        <button onClick={onHome} title="Go to Overview" className="flex cursor-pointer items-center gap-2.5 rounded-2xl text-left">
          {logo
            ? <img src={logo} alt="" className="size-9 rounded-[11px] bg-white object-contain p-0.5 shadow-[0_6px_14px_-8px_rgba(0,0,0,.35)]" />
            : <div aria-hidden className="flex size-9 items-center justify-center rounded-[11px] bg-gradient-to-br from-[#0a84ff] to-[#5e5ce6] text-[17px] font-extrabold text-white shadow-[0_6px_14px_-6px_#0a84ff]">{(shopName.trim()[0] ?? 'H').toUpperCase()}</div>}
          <span className="flex min-w-0 flex-col leading-tight">
            <span className="max-w-[220px] truncate text-[17px] font-bold tracking-tight">{shopName || 'My Business'}</span>
            {session && <span className="text-[11px] font-semibold text-muted-foreground">Session {session}</span>}
          </span>
        </button>

        <nav aria-label="Main" className="flex max-w-full overflow-x-auto rounded-full bg-muted p-1">
          {tabs.map((t, i) => (
            <button
              key={t.id}
              title={i < 9 ? `${t.label} · Alt+${i + 1}` : t.label}
              onClick={() => onNavigate(t.id)}
              className={cn(
                'relative flex h-8 shrink-0 cursor-pointer items-center gap-1.5 whitespace-nowrap rounded-full px-3.5 text-[13px] font-semibold transition-all duration-200',
                t.id === page ? 'bg-card text-foreground shadow-[0_1px_3px_rgba(0,0,0,.12)]' : 'text-muted-foreground hover:text-foreground',
              )}
            >
              {t.label}
              {!!t.badge && <span className="flex h-5 min-w-5 items-center justify-center rounded-full bg-[var(--c-pink)] px-1.5 text-[11px] font-bold text-white">{t.badge}</span>}
            </button>
          ))}
          {more.length > 0 && <More items={more} page={page} onNavigate={onNavigate} />}
        </nav>

        <div className="ml-auto flex items-center gap-2">
          <button onClick={onSearch} aria-label="Search and new bill (Ctrl K)" title="Search · Ctrl K" className="flex h-9 cursor-pointer items-center gap-2 rounded-full bg-muted px-3.5 text-[13px] text-muted-foreground hover:text-foreground">
            <Search className="size-4" aria-hidden /> <Kbd className="hidden whitespace-nowrap bg-card 2xl:inline">Ctrl K</Kbd>
          </button>
          <button
            onClick={onToggleOnline}
            title={online ? 'In the cloud. Click to sync now.' : 'Click to send bills to the cloud now'}
            className={cn(
              'flex h-9 cursor-pointer items-center gap-2 whitespace-nowrap rounded-full px-3.5 text-[13px] font-semibold transition-colors',
              online ? 'bg-success-soft text-success' : 'bg-warning-soft text-warning',
            )}
          >
            {syncing ? <RefreshCw className="size-4 animate-spin" aria-hidden /> : online ? <Cloud className="size-4" aria-hidden /> : <CloudOff className="size-4" aria-hidden />}
            {syncing ? 'Syncing…' : online && pending === 0 ? 'Synced' : online ? `Sending · ${pending}` : `Offline · ${pending}`}
          </button>
          {wa && (
            <button
              onClick={onWhatsApp}
              title={wa === 'open' ? 'WhatsApp connected' : wa === 'connecting' ? 'WhatsApp connecting…' : 'WhatsApp not connected · click to connect'}
              aria-label={wa === 'open' ? 'WhatsApp connected' : 'WhatsApp not connected'}
              className={cn('relative flex size-9 cursor-pointer items-center justify-center rounded-full', wa === 'open' ? 'bg-success-soft text-success' : wa === 'connecting' ? 'bg-warning-soft text-warning' : 'bg-danger-soft text-danger')}
            >
              <MessageCircle className="size-4" aria-hidden />
              <span className={cn('absolute top-1.5 right-1.5 size-2 rounded-full ring-2 ring-card', wa === 'open' ? 'bg-success' : wa === 'connecting' ? 'bg-warning' : 'bg-danger')} />
            </button>
          )}
          <button onClick={onToggleDark} aria-label={dark ? 'Light mode' : 'Dark mode'} className="flex size-9 cursor-pointer items-center justify-center rounded-full bg-muted text-muted-foreground hover:text-foreground">
            {dark ? <Sun className="size-4" /> : <Moon className="size-4" />}
          </button>
          <div className="flex items-center gap-2 rounded-full bg-muted py-1 pr-1 pl-3">
            <div className="hidden flex-col text-right leading-tight sm:flex">
              <span className="text-[12px] font-bold">{userName}</span>
              <span className="text-[11px] font-semibold capitalize text-muted-foreground">{role}</span>
            </div>
            <button onClick={onLogout} aria-label="Lock and sign out" title="Lock and sign out" className="flex size-7 cursor-pointer items-center justify-center rounded-full bg-card text-muted-foreground hover:text-foreground">
              <LogOut className="size-3.5" />
            </button>
          </div>
        </div>
      </div>
    </header>
  )
}

function More({ items, page, onNavigate }: { items: Tab[]; page: Page; onNavigate: (p: Page) => void }) {
  const [open, setOpen] = useState(false)
  const ref = useRef<HTMLDivElement>(null)
  const cur = items.find((i) => i.id === page)
  useEffect(() => {
    if (!open) return
    const close = (e: MouseEvent) => { if (!ref.current?.contains(e.target as Node)) setOpen(false) }
    window.addEventListener('mousedown', close)
    return () => window.removeEventListener('mousedown', close)
  }, [open])
  return (
    <div ref={ref} className="relative shrink-0">
      <button
        onClick={() => setOpen((o) => !o)}
        aria-expanded={open}
        className={cn('flex h-8 cursor-pointer items-center gap-1 whitespace-nowrap rounded-full px-3.5 text-[13px] font-semibold transition-all', cur ? 'bg-card text-foreground shadow-[0_1px_3px_rgba(0,0,0,.12)]' : 'text-muted-foreground hover:text-foreground')}
      >
        More <ChevronDown className="size-3.5" aria-hidden />
      </button>
      {open && (
        <div className="fixed z-50 mt-2 flex min-w-[180px] flex-col rounded-2xl bg-card p-1.5 shadow-[0_12px_40px_-8px_rgba(0,0,0,.3)]">
          {items.map((i) => (
            <button key={i.id} title={i.label} onClick={() => { onNavigate(i.id); setOpen(false) }} className={cn('cursor-pointer rounded-xl px-3 py-2 text-left text-sm font-semibold hover:bg-muted', i.id === page && 'text-primary')}>{i.label}</button>
          ))}
        </div>
      )}
    </div>
  )
}
