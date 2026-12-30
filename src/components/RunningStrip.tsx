import { BedDouble, Clock, ShoppingBag, UtensilsCrossed } from 'lucide-react'
import { useEffect, useState, type ReactNode } from 'react'
import { isDesktop, v3, type RunningView } from '../lib/api'
import { cn, inr } from '../lib/utils'
import { Card } from './ui'

const since = (iso: string | null) => {
  if (!iso) return ''
  const m = Math.max(0, Math.round((Date.now() - new Date(iso).getTime()) / 60000))
  return m < 60 ? `${m}m` : `${Math.floor(m / 60)}h ${m % 60}m`
}

/** Title used on the order screen for a running order. */
// an unnamed counter customer is already called "Counter 3": no "Counter · Counter 3"
export const runningTitle = (r: RunningView) => (r.kind === 'table' ? `Table ${r.name}` : r.kind === 'counter' ? (/^Counter\b/.test(r.name) ? r.name : `Counter · ${r.name}`) : r.name)

/** Tell every Running list to read again now (after a KOT, a bill or a closed order) instead of within 5 seconds. */
export const runningChanged = () => window.dispatchEvent(new Event('setu:running'))

/** Running tables, counter customers and room service, refreshed every 5 seconds and right after a change. */
export function RunningStrip({ onOpen, action, size = 'md' }: { onOpen: (r: RunningView) => void; action?: ReactNode; size?: 'sm' | 'md' }) {
  const [running, setRunning] = useState<RunningView[]>([])
  useEffect(() => {
    if (!isDesktop) return
    const load = () => v3.listRunning().then(setRunning).catch(() => {})
    load()
    const t = setInterval(load, 5000)
    window.addEventListener('setu:running', load)
    return () => { clearInterval(t); window.removeEventListener('setu:running', load) }
  }, [])
  const big = size === 'md'
  return (
    <Card className={cn('animate-pop flex items-center gap-3 overflow-x-auto', big ? 'flex-wrap p-4' : 'p-3')}>
      <span className={cn('flex shrink-0 items-center gap-2 pl-1 font-extrabold', big ? 'text-[15px]' : 'text-sm')}><UtensilsCrossed className={cn('text-primary', big ? 'size-5' : 'size-4')} aria-hidden /> Running</span>
      <span className="shrink-0 rounded-full bg-muted px-2.5 py-0.5 text-xs font-bold">{running.length}</span>
      {running.map((r) => {
        const Icon = r.kind === 'counter' ? ShoppingBag : r.kind === 'room' ? BedDouble : null
        return (
          <button key={r.order_id} onClick={() => onOpen(r)} title="Open to add items or settle" className={cn('flex shrink-0 cursor-pointer items-center gap-2.5 rounded-2xl bg-muted text-left transition-transform hover:-translate-y-0.5', big ? 'px-4 py-2.5' : 'px-3.5 py-2')}>
            {Icon && <Icon className="size-4 text-muted-foreground" aria-hidden />}
            <span className={cn('max-w-[140px] truncate font-extrabold', big ? 'text-lg' : 'text-[15px]')}>{r.name}</span>
            <span className="flex flex-col leading-tight">
              <span className="num text-[13px] font-bold">{inr(r.amount)}</span>
              <span className="flex items-center gap-1 text-[11px] font-semibold text-muted-foreground"><Clock className="size-3" aria-hidden />{since(r.opened_at)}{r.unsent > 0 && <span className="text-warning"> · {r.unsent} new</span>}{r.pending_qr > 0 && <span className="text-[var(--c-pink)]"> · QR</span>}</span>
            </span>
          </button>
        )
      })}
      {!running.length && <span className="text-sm text-muted-foreground">Nothing is running right now.</span>}
      {action && <span className="ml-auto shrink-0">{action}</span>}
    </Card>
  )
}
