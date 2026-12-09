import { AlertTriangle, ArrowDownRight, ArrowUpRight, ChevronRight, Clock, Plus, ReceiptText, ShoppingBag, UtensilsCrossed, Wallet } from 'lucide-react'
import { useEffect, useState } from 'react'
import { Badge, Button, Card, IconTile } from '../components/ui'
import { Clickable } from '../components/Clickable'
import { PRESETS } from '../components/DateRange'
import type { Go } from '../lib/nav'
import { isDesktop, v2, type BillSummary, type Settings, type Stats, type TableView } from '../lib/api'
import { cn, inr } from '../lib/utils'

const avatarColors = ['var(--c-blue)', 'var(--c-orange)', 'var(--c-purple)', 'var(--c-teal)', 'var(--c-pink)', 'var(--c-indigo)', 'var(--c-green)']
const mixColors = { UPI: 'var(--c-blue)', Cash: 'var(--c-green)', Card: 'var(--c-purple)', Credit: 'var(--c-orange)' } as const

function greeting() {
  const h = new Date().getHours()
  return h < 12 ? 'Good morning' : h < 17 ? 'Good afternoon' : 'Good evening'
}

const dayLabel = (iso: string, i: number, n: number) =>
  i === n - 1 ? 'Today' : new Date(iso + 'T00:00:00').toLocaleDateString('en-IN', { weekday: 'short' })

const timeOf = (iso: string) => new Date(iso).toLocaleTimeString('en-IN', { hour: 'numeric', minute: '2-digit' }).toUpperCase()

type Props = { stats: Stats | null; bills: BillSummary[]; settings: Settings; horeca: boolean; onNewBill: () => void; onOpenTable: (tableId: number) => void; onTables: () => void; go: Go }

const since = (iso: string | null) => {
  if (!iso) return ''
  const m = Math.max(0, Math.round((Date.now() - new Date(iso).getTime()) / 60000))
  return m < 60 ? `${m}m` : `${Math.floor(m / 60)}h ${m % 60}m`
}

export function Dashboard({ stats, bills, settings, horeca, onNewBill, onOpenTable, onTables, go }: Props) {
  const [running, setRunning] = useState<TableView[]>([])
  useEffect(() => {
    if (!horeca || !isDesktop) return
    const load = () => v2.listTables().then((t) => setRunning(t.filter((x) => x.order_id !== null))).catch(() => {})
    load()
    const t = setInterval(load, 5000)
    return () => clearInterval(t)
  }, [horeca])
  if (!stats) return null
  const goal = Number(settings.daily_goal) || 5000000
  const avg = stats.today_bills ? Math.round(stats.today_sales / stats.today_bills) : 0
  const change = stats.yesterday_sales ? Math.round(((stats.today_sales - stats.yesterday_sales) / stats.yesterday_sales) * 100) : null
  const week = stats.week.map((w, i) => ({ day: dayLabel(w.day, i, stats.week.length), amount: w.amount }))
  const weekTotal = stats.week.reduce((s, w) => s + w.amount, 0)
  const mixTotal = Object.values(stats.mix).reduce((s, v) => s + (v ?? 0), 0)
  const parts = (['UPI', 'Cash', 'Card', 'Credit'] as const).map((m) => ({
    label: m,
    value: mixTotal ? Math.round(((stats.mix[m] ?? 0) / mixTotal) * 100) : 0,
    color: mixColors[m],
  }))
  const paidShare = mixTotal ? 1 - (stats.mix.Credit ?? 0) / mixTotal : 0

  const R = { today: PRESETS[0].get(), week: PRESETS[2].get(), month: PRESETS[4].get() }
  const kpis = [
    { label: 'Bills today', value: String(stats.today_bills), sub: `Avg ${inr(avg)}`, color: 'var(--c-blue)', icon: ReceiptText, open: () => go('reports', { tab: 'Bill register', range: R.today }) },
    { label: 'To receive', value: inr(stats.credit_total), sub: `${stats.credit_customers} customers`, color: 'var(--c-orange)', icon: Wallet, open: () => go('customers', { tab: 'Dues' }) },
    { label: 'Low stock', value: String(stats.low_stock.length), sub: stats.low_stock.length ? stats.low_stock.map((n) => n.split(' ')[0]).join(', ') : 'All items in stock', color: 'var(--c-pink)', icon: AlertTriangle, open: () => go('menu') },
    { label: 'This week', value: inr(weekTotal), sub: 'Last 7 days', color: 'var(--c-green)', icon: ShoppingBag, open: () => go('reports', { range: R.week }) },
  ]

  return (
    <div className="flex flex-col gap-6">
      <header className="animate-pop flex flex-wrap items-end gap-4">
        <div>
          <p className="text-sm font-semibold text-muted-foreground">
            {new Date().toLocaleDateString('en-IN', { weekday: 'long', day: 'numeric', month: 'long' })}
          </p>
          <h1 className="mt-1 text-[40px] leading-tight font-extrabold tracking-[-0.035em]">{greeting()}, {settings.owner_name || 'Sir'}</h1>
        </div>
        <Button onClick={onNewBill} size="md" className="ml-auto">
          <Plus className="size-4" aria-hidden /> New Bill
        </Button>
      </header>

      {horeca && (
        <Card className="animate-pop flex flex-wrap items-center gap-3 p-4">
          <span className="flex items-center gap-2 pl-1 text-[15px] font-extrabold"><UtensilsCrossed className="size-5 text-primary" aria-hidden /> Running tables</span>
          <span className="rounded-full bg-muted px-2.5 py-0.5 text-xs font-bold">{running.length}</span>
          {running.map((t) => (
            <button key={t.id} onClick={() => onOpenTable(t.id)} title="Open to add items or settle" className="flex cursor-pointer items-center gap-3 rounded-2xl bg-muted px-4 py-2.5 text-left transition-transform hover:-translate-y-0.5">
              <span className="text-lg font-extrabold">{t.name}</span>
              <span className="flex flex-col leading-tight">
                <span className="num text-sm font-bold">{inr(t.amount)}</span>
                <span className="flex items-center gap-1 text-[11px] font-semibold text-muted-foreground"><Clock className="size-3" aria-hidden />{since(t.opened_at)}{t.unsent > 0 && <span className="text-warning"> · {t.unsent} new</span>}</span>
              </span>
            </button>
          ))}
          {!running.length && <span className="text-sm text-muted-foreground">No table is running right now.</span>}
          <Button variant="secondary" size="sm" className="ml-auto" onClick={onTables}><Plus className="size-4" aria-hidden /> Table order</Button>
        </Card>
      )}

      <section className="flex flex-wrap gap-6">
        <Clickable title="Open today's Day Book" onClick={() => go('reports', { range: R.today })} className="animate-pop min-w-0 flex-[2_1_520px] p-7">
          <div className="flex flex-wrap items-start gap-4">
            <div>
              <p className="text-sm font-semibold text-muted-foreground">Today's sales</p>
              <p className="num mt-1 text-[52px] leading-none font-extrabold tracking-[-0.04em]">{inr(stats.today_sales)}</p>
              {change !== null && (
                <Badge tone={change >= 0 ? 'success' : 'danger'} className="mt-3">
                  {change >= 0 ? <ArrowUpRight className="size-3.5" aria-hidden /> : <ArrowDownRight className="size-3.5" aria-hidden />}
                  {Math.abs(change)}% vs yesterday
                </Badge>
              )}
            </div>
            <div className="ml-auto text-right">
              <p className="text-sm font-semibold text-muted-foreground">This week</p>
              <p className="num mt-1 text-xl font-bold">{inr(weekTotal)}</p>
            </div>
          </div>
          <AreaChart data={week} />
        </Clickable>

        <Clickable title="Open today's Day Book" onClick={() => go('reports', { range: R.today })} className="animate-pop flex min-w-0 flex-[1_1_320px] flex-col p-7 [animation-delay:60ms]">
          <p className="text-sm font-semibold text-muted-foreground">Daily goals</p>
          <div className="flex flex-1 flex-wrap items-center gap-6 pt-4">
            <Rings
              rings={[
                { value: Math.min(stats.today_sales / goal, 1), color: 'var(--c-pink)' },
                { value: Math.min(stats.today_bills / 150, 1), color: 'var(--c-green)' },
                { value: paidShare, color: 'var(--c-teal)' },
              ]}
            />
            <div className="flex flex-col gap-4">
              <Goal color="var(--c-pink)" label="Sales" value={`${inr(stats.today_sales)} / ${inr(goal)}`} />
              <Goal color="var(--c-green)" label="Bills" value={`${stats.today_bills} / 150`} />
              <Goal color="var(--c-teal)" label="Paid (not credit)" value={`${Math.round(paidShare * 100)}%`} />
            </div>
          </div>
        </Clickable>
      </section>

      <section aria-label="Key numbers" className="grid grid-cols-[repeat(auto-fit,minmax(240px,1fr))] gap-6">
        {kpis.map((k, i) => (
          <Clickable key={k.label} onClick={k.open} className="animate-pop flex items-start gap-4 p-6" style={{ animationDelay: `${100 + i * 40}ms` }}>
            <IconTile color={k.color}>
              <k.icon className="size-5" aria-hidden />
            </IconTile>
            <div className="min-w-0">
              <p className="text-[13px] font-semibold text-muted-foreground">{k.label}</p>
              <p className="num mt-0.5 text-2xl font-extrabold tracking-tight">{k.value}</p>
              <p className="mt-0.5 truncate text-xs text-muted-foreground">{k.sub}</p>
            </div>
            <ChevronRight className="ml-auto size-4 shrink-0 self-center text-muted-foreground opacity-50" aria-hidden />
          </Clickable>
        ))}
      </section>

      <section className="flex flex-wrap gap-6">
        <Card className="min-w-0 flex-[2_1_520px] p-3">
          <div className="flex items-center px-4 pt-4 pb-2">
            <h2 className="text-lg font-bold tracking-tight">Recent bills</h2>
            <button onClick={() => go('reports', { tab: 'Bill register', range: R.today })} className="ml-auto cursor-pointer text-[13px] font-semibold text-primary hover:underline">{stats.today_bills} today · see all</button>
          </div>
          {bills.length === 0 && (
            <div className="px-4 py-10 text-center">
              <p className="text-[15px] font-semibold">No bills yet</p>
              <p className="mt-1 text-sm text-muted-foreground">Press F2 to create your first bill</p>
            </div>
          )}
          <ul>
            {bills.map((b, i) => (
              <li key={b.no} onClick={() => go(b.mode === 'Credit' ? 'customers' : 'reports', b.mode === 'Credit' ? { tab: 'Dues' } : { tab: 'Bill register', range: R.month, search: b.no })} title={b.mode === 'Credit' ? 'Open dues' : 'Open in bill register (reprint)'} className="flex cursor-pointer items-center gap-4 rounded-2xl px-4 py-3 transition-colors hover:bg-muted">
                <span className="flex size-10 shrink-0 items-center justify-center rounded-full text-sm font-bold text-white" style={{ background: avatarColors[(bills.length - i) % avatarColors.length] }}>
                  {b.customer.split(' ').map((w) => w[0]).slice(0, 2).join('')}
                </span>
                <div className="min-w-0 flex-1">
                  <p className="truncate text-[15px] font-semibold">{b.customer}</p>
                  <p className="text-[13px] text-muted-foreground">{b.no} · {timeOf(b.created_at)} · {b.mode}</p>
                </div>
                {!b.synced && <Badge tone="neutral" className="hidden sm:inline-flex">Not synced</Badge>}
                <div className="text-right">
                  <p className="num text-[15px] font-bold">{inr(b.total)}</p>
                  <p className={cn('text-xs font-semibold', b.mode === 'Credit' ? 'text-warning' : 'text-success')}>{b.mode === 'Credit' ? 'Credit' : 'Paid'}</p>
                </div>
              </li>
            ))}
          </ul>
        </Card>

        <Clickable title="Open the last 30 days" onClick={() => go('reports', { range: R.month })} className="flex min-w-0 flex-[1_1_320px] flex-col gap-5 p-7">
          <h2 className="text-lg font-bold tracking-tight">Payment mix <span className="text-sm font-semibold text-muted-foreground">· 30 days</span></h2>
          {mixTotal ? <Donut parts={parts} /> : <p className="text-sm text-muted-foreground">Appears after your first bills</p>}
        </Clickable>
      </section>
    </div>
  )
}

/* ---------- Charts (no library: small and fast) ---------- */

function AreaChart({ data }: { data: { day: string; amount: number }[] }) {
  const W = 600
  const H = 180
  const max = Math.max(1, ...data.map((d) => d.amount)) * 1.12
  const pts = data.map((d, i) => [(i / (data.length - 1)) * W, H - (d.amount / max) * H] as const)
  // smooth curve
  let line = `M ${pts[0][0]} ${pts[0][1]}`
  for (let i = 1; i < pts.length; i++) {
    const [x0, y0] = pts[i - 1]
    const [x1, y1] = pts[i]
    const cx = (x0 + x1) / 2
    line += ` C ${cx} ${y0}, ${cx} ${y1}, ${x1} ${y1}`
  }
  const area = `${line} L ${W} ${H} L 0 ${H} Z`
  const last = pts[pts.length - 1]

  return (
    <div className="mt-6">
      <div className="relative h-[180px]">
        <svg viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" className="absolute inset-0 h-full w-full overflow-visible" role="img" aria-label="Last 7 days sales trend">
          <defs>
            <linearGradient id="fill" x1="0" x2="0" y1="0" y2="1">
              <stop offset="0%" stopColor="var(--c-blue)" stopOpacity="0.28" />
              <stop offset="100%" stopColor="var(--c-blue)" stopOpacity="0" />
            </linearGradient>
          </defs>
          {[0.25, 0.5, 0.75].map((g) => (
            <line key={g} x1="0" x2={W} y1={H * g} y2={H * g} stroke="var(--border)" strokeDasharray="4 6" vectorEffect="non-scaling-stroke" />
          ))}
          <path d={area} fill="url(#fill)" />
          <path d={line} fill="none" stroke="var(--c-blue)" strokeWidth="3" strokeLinecap="round" vectorEffect="non-scaling-stroke" />
        </svg>
        <span
          className="absolute size-4 -translate-x-1/2 -translate-y-1/2 rounded-full border-[3px] border-card bg-[var(--c-blue)] shadow-[0_0_0_6px_color-mix(in_srgb,var(--c-blue)_20%,transparent)]"
          style={{ left: '100%', top: `${(last[1] / H) * 100}%` }}
        />
      </div>
      <div className="mt-3 flex justify-between">
        {data.map((d) => (
          <span key={d.day} className={cn('text-xs font-semibold', d.day === 'Today' ? 'text-foreground' : 'text-muted-foreground')}>{d.day}</span>
        ))}
      </div>
    </div>
  )
}

function Rings({ rings }: { rings: { value: number; color: string }[] }) {
  const size = 150
  const stroke = 15
  return (
    <svg width={size} height={size} viewBox={`0 0 ${size} ${size}`} className="shrink-0 -rotate-90" role="img" aria-label="Goal progress rings">
      {rings.map((r, i) => {
        const rad = size / 2 - stroke / 2 - i * (stroke + 4)
        const c = 2 * Math.PI * rad
        return (
          <g key={i}>
            <circle cx={size / 2} cy={size / 2} r={rad} fill="none" stroke={r.color} strokeOpacity="0.18" strokeWidth={stroke} />
            <circle cx={size / 2} cy={size / 2} r={rad} fill="none" stroke={r.color} strokeWidth={stroke} strokeLinecap="round" strokeDasharray={`${c * r.value} ${c}`} className="transition-all duration-700" />
          </g>
        )
      })}
    </svg>
  )
}

function Goal({ color, label, value }: { color: string; label: string; value: string }) {
  return (
    <div className="flex items-start gap-2.5">
      <span className="mt-1.5 size-2.5 shrink-0 rounded-full" style={{ background: color }} />
      <div>
        <p className="text-[13px] font-semibold text-muted-foreground">{label}</p>
        <p className="num text-[15px] font-bold">{value}</p>
      </div>
    </div>
  )
}

function Donut({ parts }: { parts: { label: string; value: number; color: string }[] }) {
  const top = [...parts].sort((a, b) => b.value - a.value)[0]
  let acc = 0
  const stops = parts.map((p) => {
    const s = `${p.color} ${acc}% ${acc + p.value}%`
    acc += p.value
    return s
  })
  return (
    <div className="flex flex-wrap items-center gap-6">
      <div className="relative size-[140px] shrink-0 rounded-full" style={{ background: `conic-gradient(${stops.join(',')})` }} role="img" aria-label="Payment mode share">
        <div className="absolute inset-[18px] flex flex-col items-center justify-center rounded-full bg-card">
          <span className="text-2xl font-extrabold">{top.value}%</span>
          <span className="text-xs font-semibold text-muted-foreground">via {top.label}</span>
        </div>
      </div>
      <ul className="flex flex-1 flex-col gap-3">
        {parts.map((p) => (
          <li key={p.label} className="flex items-center gap-2.5 text-sm">
            <span className="size-2.5 rounded-full" style={{ background: p.color }} />
            <span className="font-semibold">{p.label}</span>
            <span className="num ml-auto font-semibold text-muted-foreground">{p.value}%</span>
          </li>
        ))}
      </ul>
    </div>
  )
}
