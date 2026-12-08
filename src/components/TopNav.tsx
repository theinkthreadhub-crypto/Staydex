import { Cloud, CloudOff, Moon, RefreshCw, Search, Sun } from 'lucide-react'
import { cn } from '../lib/utils'
import { Kbd } from './ui'

export type Page = 'dashboard' | 'billing'

type Props = {
  shopName: string
  page: Page
  onNavigate: (p: Page) => void
  online: boolean
  syncing: boolean
  pending: number
  onToggleOnline: () => void
  dark: boolean
  onToggleDark: () => void
  onSearch: () => void
}

const tabs: { id: Page | null; label: string }[] = [
  { id: 'dashboard', label: 'Overview' },
  { id: 'billing', label: 'Billing' },
  { id: null, label: 'Items' },
  { id: null, label: 'Customers' },
  { id: null, label: 'Reports' },
]

export function TopNav({ shopName, page, onNavigate, online, syncing, pending, onToggleOnline, dark, onToggleDark, onSearch }: Props) {
  return (
    <header className="sticky top-0 z-30 border-b bg-glass backdrop-blur-xl backdrop-saturate-150">
      <div className="mx-auto flex max-w-[1400px] flex-wrap items-center gap-x-6 gap-y-3 px-6 py-3">
        <div className="flex items-center gap-2.5">
          <div className="flex size-9 items-center justify-center rounded-[11px] bg-gradient-to-br from-[#0a84ff] to-[#5e5ce6] text-[17px] font-extrabold text-white shadow-[0_6px_14px_-6px_#0a84ff]">S</div>
          <div className="flex flex-col leading-tight">
            <span className="text-[17px] font-bold tracking-tight">Setu</span>
            <span className="max-w-[160px] truncate text-[11px] font-semibold text-muted-foreground">{shopName}</span>
          </div>
        </div>

        <nav aria-label="Main" className="flex max-w-full overflow-x-auto rounded-full bg-muted p-1">
          {tabs.map((t) => (
            <button
              key={t.label}
              disabled={!t.id}
              title={t.id ? undefined : 'Demo mein abhi nahi'}
              onClick={() => t.id && onNavigate(t.id)}
              className={cn(
                'h-8 shrink-0 whitespace-nowrap rounded-full px-4 text-[13px] font-semibold transition-all duration-200',
                t.id === page ? 'bg-card text-foreground shadow-[0_1px_3px_rgba(0,0,0,.12)]' : 'text-muted-foreground',
                t.id ? 'cursor-pointer hover:text-foreground' : 'cursor-not-allowed opacity-50',
              )}
            >
              {t.label}
            </button>
          ))}
        </nav>

        <div className="ml-auto flex items-center gap-2">
          <button onClick={onSearch} className="flex h-9 cursor-pointer items-center gap-2 rounded-full bg-muted px-3.5 text-[13px] text-muted-foreground hover:text-foreground">
            <Search className="size-4" aria-hidden /> <span className="hidden sm:inline">Search</span> <Kbd className="hidden bg-card whitespace-nowrap sm:inline">Ctrl K</Kbd>
          </button>
          <button
            onClick={onToggleOnline}
            title={online ? 'Internet band karke dekhein' : 'Internet chalu karke dekhein'}
            className={cn(
              'flex h-9 cursor-pointer items-center gap-2 whitespace-nowrap rounded-full px-3.5 text-[13px] font-semibold transition-colors',
              online ? 'bg-success-soft text-success' : 'bg-warning-soft text-warning',
            )}
          >
            {syncing ? <RefreshCw className="size-4 animate-spin" aria-hidden /> : online ? <Cloud className="size-4" aria-hidden /> : <CloudOff className="size-4" aria-hidden />}
            {syncing ? 'Syncing…' : online ? 'Synced' : `Offline · ${pending} pending`}
          </button>
          <button onClick={onToggleDark} aria-label={dark ? 'Light mode' : 'Dark mode'} className="flex size-9 cursor-pointer items-center justify-center rounded-full bg-muted text-muted-foreground hover:text-foreground">
            {dark ? <Sun className="size-4" /> : <Moon className="size-4" />}
          </button>
          <div className="flex size-9 items-center justify-center rounded-full bg-gradient-to-br from-[#ff9500] to-[#ff2d55] text-[13px] font-bold text-white" aria-label="Profile">{initials(shopName)}</div>
        </div>
      </div>
    </header>
  )
}

function initials(name: string) {
  return name.split(/\s+/).filter(Boolean).map((w) => w[0]).slice(0, 2).join('').toUpperCase()
}
