import { ChevronRight, Download, FileDown, FileText, MessageCircle, Printer, Search, Send } from 'lucide-react'
import { useEffect, useMemo, useState } from 'react'
import { Badge, Button, Card, Input, Segmented } from '../components/ui'
import { Clickable } from '../components/Clickable'
import { BillView } from '../components/BillView'
import { v2, v3, type BillRow, type DayBook3, type Edition, type ReportRow, type Settings } from '../lib/api'
import { downloadPdf, printA4, printBill } from '../lib/print'
import { hourName, REPORTS, weekdayName, type ReportDef } from '../lib/reportCatalog'
import { cn, inr } from '../lib/utils'

import { DateRange, PRESETS, type Range } from '../components/DateRange'
import type { Go, NavOpts } from '../lib/nav'

const TABS = ['Day Book', 'Reports', 'Bill register', 'KOT register'] as const

export function Reports({ edition, role, settings, notify, initial = {}, go }: { edition: Edition; role: string; settings: Settings; notify: (m: string) => void; initial?: NavOpts; go: Go }) {
  const [tab, setTab] = useState<(typeof TABS)[number]>(TABS.find((t) => t === initial.tab) ?? 'Day Book')
  const [range, setRange] = useState<Range>(initial.range ?? PRESETS[0].get())
  const [filter, setFilter] = useState<NavOpts>(initial)
  /** Jump inside Reports (another tab, same dates) or to another page. */
  const open = (t: (typeof TABS)[number], f: NavOpts = {}) => { setFilter(f); setTab(t) }
  const catalog = useMemo(() => REPORTS.filter((r) => (edition === 'hotel' ? true : edition === 'restaurant' ? !r.hotelOnly : !r.hotelOnly && !r.horecaOnly)), [edition])

  return (
    <div className="flex flex-col gap-5">
      <header className="animate-pop flex flex-wrap items-end gap-4">
        <div>
          <p className="text-sm font-semibold text-muted-foreground">{catalog.length} reports + Day Book + Bill register · any date range</p>
          <h1 className="mt-1 text-[34px] leading-tight font-extrabold tracking-[-0.035em]">Reports</h1>
        </div>
        <Segmented options={TABS} value={tab} onChange={setTab} className="ml-auto min-w-[480px]" />
      </header>
      <DateRange value={range} onChange={setRange} />
      {tab === 'Day Book' && <DayBookView range={range} role={role} notify={notify} open={open} go={(p, o) => go(p, { range, ...o })} />}
      {tab === 'Reports' && <ReportView key={filter.report} range={range} catalog={catalog} role={role} notify={notify} initial={filter.report} settings={settings} go={go} />}
      {tab === 'Bill register' && <BillRegister key={`${filter.search}|${filter.mode}|${filter.source}`} range={range} settings={settings} notify={notify} initial={filter} go={go} />}
      {tab === 'KOT register' && <KotRegister range={range} notify={notify} />}
    </div>
  )
}

type Open = (t: (typeof TABS)[number], f?: NavOpts) => void

function DayBookView({ range, role, notify, open, go }: { range: Range; role: string; notify: (m: string) => void; open: Open; go: Go }) {
  const [d, setD] = useState<DayBook3 | null>(null)
  useEffect(() => { v3.dayBook(range.from, range.to).then(setD).catch((e) => notify(String(e))) }, [range, notify])
  if (!d) return null
  const send = async () => {
    try {
      const to = await v2.sendDayBook(range.from, range.to)
      notify(`Day Book queued for WhatsApp to ${to}`)
    } catch (err) {
      notify(String(err))
    }
  }
  const stat = (label: string, value: string, sub: string, onClick: () => void) => (
    <Clickable onClick={onClick} className="p-5">
      <p className="flex items-center text-[13px] font-semibold text-muted-foreground">{label}<ChevronRight className="ml-auto size-4 opacity-40" aria-hidden /></p>
      <p className="num mt-1 text-[26px] font-extrabold tracking-tight">{value}</p>
      <p className="text-xs text-muted-foreground">{sub}</p>
    </Clickable>
  )
  const list = (title: string, rows: [string, number, number][], fmt: (r: [string, number, number]) => [string, string], onTitle: () => void, onRow?: (key: string) => void) => (
    <Card className="p-5">
      <button onClick={onTitle} className="mb-3 flex w-full cursor-pointer items-center text-left text-[15px] font-bold hover:text-primary">{title}<ChevronRight className="ml-auto size-4 opacity-40" aria-hidden /></button>
      {rows.length === 0 && <p className="text-sm text-muted-foreground">Nothing in this period</p>}
      {rows.map((r) => {
        const [a, b] = fmt(r)
        return onRow
          ? <button key={r[0]} onClick={() => onRow(r[0])} className="flex w-full cursor-pointer border-t py-2 text-left text-sm first:border-0 hover:text-primary"><span>{a}</span><b className="num ml-auto">{b}</b></button>
          : <div key={r[0]} className="flex border-t py-2 text-sm first:border-0"><span>{a}</span><b className="num ml-auto">{b}</b></div>
      })}
    </Card>
  )
  return (
    <div className="flex flex-col gap-5">
      <div className="flex flex-wrap items-center gap-3">
        <h2 className="text-xl font-extrabold">Day Book · {d.from === d.to ? new Date(d.from).toLocaleDateString('en-IN', { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' }) : `${d.from} to ${d.to}`}</h2>
        {role !== 'cashier' && <Button className="ml-auto" onClick={send}><Send className="size-4" aria-hidden /> Send to owner on WhatsApp</Button>}
      </div>
      <div className="grid grid-cols-[repeat(auto-fit,minmax(200px,1fr))] gap-4">
        {stat('Sales', inr(d.sales), `${d.bills} bill${d.bills === 1 ? "" : "s"} · see all`, () => open('Bill register'))}
        {stat('Cancelled & deleted', inr(d.cancelled_bills[1] + d.deleted_bills[1]), `Billed ${inr(d.sales + d.cancelled_bills[1] + d.deleted_bills[1])} · ${d.cancelled_bills[0]} cancelled · ${d.deleted_bills[0]} deleted`, () => open('Bill register', { mode: 'Cancelled' }))}
        {stat('Taxable value', inr(d.taxable), `Discount ${inr(d.discount)}`, () => open('Reports', { report: 'Discounts by day' }))}
        {stat('GST', inr(d.gst), 'CGST + SGST', () => open('Reports', { report: 'GST on items by GST rate' }))}
        {stat('Due outstanding', inr(d.credit_outstanding), 'All customers · receive dues', () => go('customers', { tab: 'Dues' }))}
        {stat('Other income', inr(d.income), 'Party booking, dues received…', () => go('accounts', { tab: 'income' }))}
        {stat('Expenses', inr(d.expense), 'Incl. salary and advances', () => go('accounts', { tab: 'expense' }))}
        {stat('Cash in hand', inr(d.cash_in_hand), 'Cash sales + cash income − cash expenses', () => open('Bill register', { mode: 'Cash' }))}
        {stat('Net received', inr(d.net), 'Sales − due given + income − expenses', () => go('accounts'))}
      </div>
      <div className="grid grid-cols-[repeat(auto-fit,minmax(260px,1fr))] gap-4">
        {list('Payments', d.by_mode, ([m, n, a]) => [`${m === 'Credit' ? 'Due (credit)' : m} · ${n} bill${n === 1 ? "" : "s"}`, inr(a)], () => open('Reports', { report: 'Sales by payment mode' }), (m) => open('Bill register', { mode: m }))}
        {list('Other income', d.income_by, ([c, n, a]) => [`${c} · ${n}`, inr(a)], () => go('accounts', { tab: 'income' }), () => go('accounts', { tab: 'income' }))}
        {list('Expenses', d.expense_by, ([c, n, a]) => [`${c} · ${n}`, inr(a)], () => go('accounts', { tab: 'expense' }), () => go('accounts', { tab: 'expense' }))}
        {list('Where sold', d.by_source, ([s, n, a]) => [`${where(s)} · ${n} bill${n === 1 ? "" : "s"}`, inr(a)], () => open('Reports', { report: 'Sales by counter / table / room' }), (s) => open('Bill register', { source: s }))}
        {list('Top items', d.top_items, ([name, q, a]) => [`${q} × ${name}`, inr(a)], () => open('Reports', { report: 'Item sales by item' }))}
        <Card className="p-5">
          <h3 className="mb-3 text-[15px] font-bold">Operations</h3>
          {[
            ['First / last bill', `${d.first_bill ?? '—'} / ${d.last_bill ?? '—'}`],
            ['KOTs sent', String(d.kots)],
            ['QR orders accepted / rejected', `${d.qr_accepted} / ${d.qr_rejected}`],
            ['Cancelled items / orders', `${d.cancelled_items} / ${d.cancelled_orders}`],
            ['Check-ins / check-outs', `${d.check_ins} / ${d.check_outs}`],
            ['Tables open now', String(d.open_tables), () => go('tables')],
            ['Bookings (tables & rooms)', String(d.reservations), () => go('bookings')],
          ].map(([a, b, f]) => f
            ? <button key={a as string} onClick={f as () => void} className="flex w-full cursor-pointer border-t py-2 text-left text-sm hover:text-primary"><span>{a as string}</span><b className="num ml-auto">{b as string}</b></button>
            : <div key={a as string} className="flex border-t py-2 text-sm first:border-0"><span>{a as string}</span><b className="num ml-auto">{b as string}</b></div>)}
          {(d.cancelled_items > 0 || d.cancelled_orders > 0) && <Badge tone="warning" className="mt-2">Check cancellations</Badge>}
        </Card>
      </div>
    </div>
  )
}

const measureLabel: Record<string, string> = { sales: 'Sales', bills: 'Bills', avg: 'Average bill', discount: 'Discount', gst: 'GST', qty: 'Quantity' }
const money = new Set(['sales', 'avg', 'discount', 'gst'])

function ReportView({ range, catalog, role, notify, initial, settings, go }: { range: Range; catalog: ReportDef[]; role: string; notify: (m: string) => void; initial?: string; settings: Settings; go: Go }) {
  const [drill, setDrill] = useState<{ key: string; bills: BillRow[] } | null>(null)
  const [view, setView] = useState<string | null>(null)
  const [sort, setSort] = useState<'default' | keyof ReportRow>('default')
  const [sel, setSel] = useState<ReportDef>(catalog.find((r) => r.name.toLowerCase() === initial?.toLowerCase()) ?? catalog[0])
  const [q, setQ] = useState('')
  const [rows, setRows] = useState<ReportRow[]>([])
  useEffect(() => {
    v2.runReport({ level: sel.level, dim: sel.dim, from: range.from, to: range.to, mode: sel.mode, source: sel.source }).then(setRows).catch((e) => notify(String(e)))
  }, [sel, range, notify])
  useEffect(() => { setDrill(null) }, [sel, range])
  const openRow = (key: string) => v3.reportBills({ level: sel.level, dim: sel.dim, from: range.from, to: range.to, mode: sel.mode, source: sel.source }, key).then((bills) => setDrill({ key, bills })).catch((e) => notify(String(e)))
  const shown = catalog.filter((r) => !q || r.name.toLowerCase().includes(q.toLowerCase()) || r.group.toLowerCase().includes(q.toLowerCase()))
  const groups = Array.from(new Set(shown.map((r) => r.group)))
  const keyLabel = (k: string) => (sel.dim === 'weekday' ? weekdayName(k) : sel.dim === 'hour' ? hourName(k) : sel.dim === 'source' ? ({ table: 'Dine-in', room: 'Rooms', counter: 'Counter' }[k] ?? k) : k)
  const val = (r: ReportRow) => r[sel.measure]
  const fmt = (n: number) => (money.has(sel.measure) ? inr(n) : n.toLocaleString('en-IN'))
  const total = rows.reduce((s, r) => s + val(r), 0)
  const exportCsv = async () => {
    const head = [sel.dim, 'bills', 'quantity', 'sales_rs', 'average_rs', 'discount_rs', 'gst_rs']
    const lines = rows.map((r) => [`"${keyLabel(r.key).replace(/"/g, '""')}"`, r.bills, r.qty, (r.sales / 100).toFixed(2), (r.avg / 100).toFixed(2), (r.discount / 100).toFixed(2), (r.gst / 100).toFixed(2)].join(','))
    try {
      const path = await v2.exportCsv(`${sel.name} ${range.from} to ${range.to}`, [head.join(','), ...lines].join('\n'))
      notify(`Saved to ${path}`)
    } catch (err) {
      notify(String(err))
    }
  }
  const sendWa = async () => {
    const period = range.from === range.to ? range.from : `${range.from} to ${range.to}`
    const top = rows.slice(0, 30).map((r) => `${keyLabel(r.key) || '—'}: ${fmt(val(r))}`)
    const text = [`*${sel.name}*`, period, '', ...top, rows.length > 30 ? `…and ${rows.length - 30} more` : '', '', sel.measure === 'avg' ? '' : `*Total: ${fmt(total)}*`].filter((l, i, a) => l || a[i - 1]).join('\n')
    try {
      notify(`Report queued for WhatsApp to ${await v3.waSendText('', text)}`)
    } catch (err) {
      notify(String(err))
    }
  }
  return (
    <div className="flex flex-wrap items-start gap-5">
      <Card className="flex min-w-0 flex-[1_1_300px] max-w-[340px] flex-col p-3">
        <div className="relative p-2">
          <Search className="pointer-events-none absolute top-1/2 left-5 size-4 -translate-y-1/2 text-muted-foreground" aria-hidden />
          <Input aria-label="Search reports" placeholder={`Search ${catalog.length} reports`} value={q} onChange={(e) => setQ(e.target.value)} className="pl-9" />
        </div>
        <div className="max-h-[560px] overflow-y-auto px-1">
          {groups.map((g) => (
            <div key={g} className="mb-2">
              <p className="px-3 pt-2 pb-1 text-[11px] font-bold tracking-wide text-muted-foreground uppercase">{g}</p>
              {shown.filter((r) => r.group === g).map((r) => (
                <button key={r.id} onClick={() => setSel(r)} className={cn('block w-full cursor-pointer rounded-xl px-3 py-2 text-left text-[13px] font-medium', r.id === sel.id ? 'bg-primary-soft font-semibold text-primary-soft-foreground' : 'hover:bg-muted')}>
                  {r.name}
                </button>
              ))}
            </div>
          ))}
        </div>
      </Card>
      <Card className="min-w-0 flex-[999_1_520px] p-6">
        <div className="flex flex-wrap items-center gap-3">
          <div>
            <h2 className="text-xl font-extrabold tracking-tight">{sel.name}</h2>
            <p className="text-sm text-muted-foreground">Total {measureLabel[sel.measure].toLowerCase()}: <b className="text-foreground">{sel.measure === 'avg' ? '—' : fmt(total)}</b> · {rows.length} {rows.length === 1 ? "row" : "rows"}</p>
          </div>
          <div className="ml-auto flex gap-2">
            {role !== 'cashier' && <Button variant="secondary" onClick={sendWa} disabled={!rows.length}><MessageCircle className="size-4" aria-hidden /> WhatsApp to owner</Button>}
            <Button variant="secondary" onClick={exportCsv} disabled={!rows.length}><Download className="size-4" aria-hidden /> Excel (CSV)</Button>
          </div>
        </div>
        {rows.length === 0 && <p className="py-12 text-center text-sm text-muted-foreground">No sales in this period.</p>}
        {rows.length > 0 && (() => {
          const line = sel.level === 'line'
          const cols: { k: keyof ReportRow; label: string; money?: boolean }[] = [
            { k: 'bills', label: 'Bills' },
            ...(line ? [{ k: 'qty' as const, label: 'Qty' }] : []),
            { k: 'sales', label: line ? 'Sales (after discount)' : 'Sales', money: true },
            ...(!line ? [{ k: 'avg' as const, label: 'Avg bill', money: true }, { k: 'discount' as const, label: 'Discount', money: true }] : []),
            { k: 'gst', label: 'GST', money: true },
          ]
          const sorted = sort === 'default' ? rows : [...rows].sort((a, b) => (b[sort] as number) - (a[sort] as number))
          const sum = (k: keyof ReportRow) => rows.reduce((s, r) => s + (r[k] as number), 0)
          const salesTotal = Math.max(1, sum('sales'))
          return (
            <div className="mt-4 overflow-x-auto">
              <table className="num w-full min-w-[640px] text-sm">
                <thead>
                  <tr className="bg-muted text-left text-xs text-muted-foreground">
                    <th className="px-3 py-2.5"><button className="cursor-pointer" onClick={() => setSort('default')}>{sel.name.split(' by ')[1] ? sel.name.split(' by ')[1].replace(/^\w/, (c) => c.toUpperCase()) : 'Name'}</button></th>
                    {cols.map((c) => <th key={c.k} className="px-3 text-right"><button className={cn('cursor-pointer', sort === c.k && 'text-foreground')} onClick={() => setSort(c.k)}>{c.label}{sort === c.k ? ' ↓' : ''}</button></th>)}
                    <th className="w-40 px-3">Share of sales</th>
                  </tr>
                </thead>
                <tbody>
                  {sorted.slice(0, 500).map((r) => (
                    <tr key={r.key} onClick={() => openRow(r.key)} title="Show the bills" className={cn('cursor-pointer border-t hover:bg-muted/60', drill?.key === r.key && 'bg-primary-soft')}>
                      <td className="px-3 py-2.5 font-semibold">{keyLabel(r.key) || '—'}</td>
                      {cols.map((c) => <td key={c.k} className={cn('px-3 text-right', c.k === sel.measure && 'font-bold')}>{c.money ? inr(r[c.k] as number) : (r[c.k] as number).toLocaleString('en-IN')}</td>)}
                      <td className="px-3"><div className="flex items-center gap-2"><div className="h-2 flex-1 rounded-full bg-muted"><div className="h-2 rounded-full bg-[var(--c-blue)]" style={{ width: `${(r.sales / salesTotal) * 100}%` }} /></div><span className="w-10 text-right text-xs text-muted-foreground">{Math.round((r.sales / salesTotal) * 100)}%</span></div></td>
                    </tr>
                  ))}
                </tbody>
                <tfoot>
                  <tr className="border-t-2 font-extrabold">
                    <td className="px-3 py-2.5">Total</td>
                    {cols.map((c) => <td key={c.k} className="px-3 text-right">{c.k === 'avg' ? inr(Math.round(sum('sales') / Math.max(1, sum('bills')))) : c.money ? inr(sum(c.k)) : sum(c.k).toLocaleString('en-IN')}</td>)}
                    <td />
                  </tr>
                </tfoot>
              </table>
              <p className="mt-2 text-xs text-muted-foreground">Click a row to see its bills. Click a column name to sort.</p>
            </div>
          )
        })()}
        {drill && (
          <div className="mt-5 rounded-2xl bg-muted p-4">
            <div className="mb-2 flex items-center gap-2">
              <h3 className="text-[15px] font-extrabold">{keyLabel(drill.key) || '—'} · {drill.bills.length} bills · {inr(drill.bills.reduce((s, b) => s + b.total, 0))}</h3>
              <Button variant="ghost" size="sm" className="ml-auto" onClick={() => setDrill(null)}>Close</Button>
            </div>
            <div className="max-h-[420px] overflow-y-auto rounded-xl bg-card">
              <table className="num w-full text-sm">
                <thead><tr className="text-left text-xs text-muted-foreground"><th className="px-3 py-2">Bill</th><th className="px-3">Date & time</th><th className="px-3">Customer</th><th className="px-3">Where</th><th className="px-3">Mode</th><th className="px-3 text-right">GST</th><th className="px-3 text-right">Total</th></tr></thead>
                <tbody>
                  {drill.bills.map((b) => (
                    <tr key={b.no} onClick={() => setView(b.no)} className="cursor-pointer border-t hover:bg-muted/60">
                      <td className="px-3 py-2 font-semibold text-primary">{b.no}</td>
                      <td className="px-3 whitespace-nowrap text-muted-foreground">{new Date(b.created_at).toLocaleString('en-IN', { day: '2-digit', month: 'short', hour: 'numeric', minute: '2-digit' })}</td>
                      <td className="px-3">{b.customer}</td>
                      <td className="px-3 text-muted-foreground">{where(b.source)}</td>
                      <td className="px-3">{b.mode}</td>
                      <td className="px-3 text-right">{inr(b.gst, 2)}</td>
                      <td className="px-3 text-right font-bold">{inr(b.total)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </div>
        )}
        {view && <BillView no={view} settings={settings} notify={notify} onClose={() => setView(null)} onEdit={(no) => go('billing', { edit: no })} />}
      </Card>
    </div>
  )
}

const where = (s: string) => ({ table: 'Dine-in', room: 'Room', counter: 'Counter', import: 'Imported' })[s] ?? s

const MODE_F = ['', 'Cash', 'UPI', 'Card', 'Credit', 'Cancelled'] as const
const SRC_F = ['', 'counter', 'table', 'room'] as const

function BillRegister({ range, settings, notify, initial = {}, go }: { range: Range; settings: Settings; notify: (m: string) => void; initial?: NavOpts; go: Go }) {
  const [view, setView] = useState<string | null>(initial.open ?? null)
  const [reload, setReload] = useState(0)
  const print = (no: string, a4: boolean) => (a4 ? printA4(no) : printBill(no, settings)).then(() => notify(`Printing ${no}`)).catch((e) => notify(String(e)))
  const [search, setSearch] = useState(initial.search ?? '')
  const [mode, setMode] = useState(initial.mode ?? '')
  const [source, setSource] = useState(initial.source ?? '')
  const [rows, setRows] = useState<BillRow[]>([])
  const [page, setPage] = useState(0)
  useEffect(() => { setPage(0) }, [range, search, mode, source])
  useEffect(() => {
    const t = setTimeout(() => v2.billRegister(range.from, range.to, search, 100, page * 100, mode, source).then(setRows).catch((e) => notify(String(e))), 200)
    return () => clearTimeout(t)
  }, [range, search, mode, source, page, notify, reload])
  const chip = (on: boolean, label: string, f: () => void) => <button key={label} onClick={f} className={cn('h-8 cursor-pointer rounded-full px-3 text-xs font-semibold', on ? 'bg-foreground text-background' : 'bg-muted text-muted-foreground')}>{label}</button>
  return (
    <Card className="p-4">
      <div className="mb-3 flex flex-wrap gap-3">
        <Input aria-label="Search bills" placeholder="Search bill no., customer or mobile" value={search} onChange={(e) => setSearch(e.target.value)} className="max-w-[380px]" />
        <div className="flex flex-wrap items-center gap-1.5">
          {MODE_F.map((m) => chip(mode === m, m === '' ? 'All modes' : m === 'Credit' ? 'Due' : m === 'Cancelled' ? 'Cancelled & deleted' : m, () => setMode(m)))}
          <span className="mx-1 h-5 w-px bg-border" />
          {SRC_F.map((s) => chip(source === s, s === '' ? 'All places' : where(s), () => setSource(s)))}
        </div>
        <div className="ml-auto flex gap-2">
          <Button variant="secondary" disabled={page === 0} onClick={() => setPage((p) => p - 1)}>Previous</Button>
          <Button variant="secondary" disabled={rows.length < 100} onClick={() => setPage((p) => p + 1)}>Next</Button>
        </div>
      </div>
      <div className="overflow-x-auto">
        <table className="num w-full min-w-[820px] text-sm">
          <thead><tr className="bg-muted text-left text-xs text-muted-foreground"><th className="px-3 py-2.5">Bill</th><th className="px-3">Date & time</th><th className="px-3">Customer</th><th className="px-3">Where</th><th className="px-3">Mode</th><th className="px-3">Cashier</th><th className="px-3 text-right">GST</th><th className="px-3 text-right">Total</th><th className="px-3" /></tr></thead>
          <tbody>
            {rows.map((b) => (
              <tr key={b.no} className={cn('cursor-pointer border-t hover:bg-muted/60', (b.mode === 'Cancelled' || b.mode === 'Deleted') && 'text-muted-foreground line-through decoration-1')} onClick={(e) => { if (!(e.target as HTMLElement).closest('button')) setView(b.no) }} title="Open bill detail">
                <td className="px-3 py-2.5 font-semibold text-primary">{b.no}</td>
                <td className="px-3 text-muted-foreground">{new Date(b.created_at).toLocaleString('en-IN', { day: '2-digit', month: 'short', hour: 'numeric', minute: '2-digit' })}</td>
                <td className="px-3">{b.customer}{b.phone && <span className="text-muted-foreground"> · {b.phone.replace(/^91/, '')}</span>}</td>
                <td className="px-3">{where(b.source)}</td>
                <td className="px-3"><Badge tone={b.mode === 'Cancelled' || b.mode === 'Deleted' ? 'danger' : b.mode.includes('Credit') ? 'warning' : 'success'}>{b.mode.replace(/Credit/g, 'Due')}</Badge></td>
                <td className="px-3 text-muted-foreground">{b.user || '—'}</td>
                <td className="px-3 text-right">{inr(b.gst, 2)}</td>
                <td className="px-3 text-right font-bold">{inr(b.total)}</td>
                <td className="px-2 whitespace-nowrap">
                  <Button variant="ghost" size="icon" aria-label={`Print ${b.no}`} title="Print bill" onClick={() => print(b.no, false)}><Printer className="size-4" /></Button>
                  <Button variant="ghost" size="icon" aria-label={`A4 invoice ${b.no}`} title="Print A4 invoice" onClick={() => print(b.no, true)}><FileText className="size-4" /></Button>
                  <Button variant="ghost" size="icon" aria-label={`Download PDF ${b.no}`} title="Download PDF" onClick={() => downloadPdf(b.no).then((p) => notify(`PDF saved: ${p}`)).catch((e) => notify(String(e)))}><FileDown className="size-4" /></Button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
        {!rows.length && <p className="py-12 text-center text-sm text-muted-foreground">No bills match.</p>}
      </div>
      {view && <BillView no={view} settings={settings} notify={notify} onClose={() => setView(null)} onEdit={(no) => go('billing', { edit: no })} onChanged={() => setReload((n) => n + 1)} />}
    </Card>
  )
}

function KotRegister({ range, notify }: { range: Range; notify: (m: string) => void }) {
  const [rows, setRows] = useState<[number, string, string, string, number, string][]>([])
  const [q, setQ] = useState('')
  useEffect(() => { v3.listKots(range.from, range.to).then(setRows).catch((e) => notify(String(e))) }, [range, notify])
  const shown = rows.filter((r) => !q || `${r[0]} ${r[1]} ${r[3]}`.toLowerCase().includes(q.toLowerCase()))
  const reprint = (no: number) => v3.printKot(no).then(() => notify(`Printing KOT #${no}`)).catch((e) => notify(String(e)))
  return (
    <Card className="p-4">
      <div className="mb-3 flex flex-wrap items-center gap-3">
        <Input aria-label="Search KOTs" placeholder="Search KOT no., table or item" value={q} onChange={(e) => setQ(e.target.value)} className="max-w-[380px]" />
        <p className="ml-auto text-sm text-muted-foreground"><b className="text-foreground">{shown.length}</b> KOTs · <b className="text-foreground">{shown.reduce((s, r) => s + r[4], 0)}</b> items</p>
      </div>
      <div className="overflow-x-auto">
        <table className="num w-full min-w-[720px] text-sm">
          <thead><tr className="bg-muted text-left text-xs text-muted-foreground"><th className="px-3 py-2.5">KOT</th><th className="px-3">Time</th><th className="px-3">Table / place</th><th className="px-3">Items</th><th className="px-3">By</th><th className="px-3" /></tr></thead>
          <tbody>
            {shown.map(([no, place, at, items, , user], i) => (
              <tr key={`${no}-${i}`} className="border-t align-top">
                <td className="px-3 py-2.5 font-extrabold">#{no}</td>
                <td className="px-3 py-2.5 whitespace-nowrap text-muted-foreground">{new Date(at).toLocaleString('en-IN', { day: '2-digit', month: 'short', hour: 'numeric', minute: '2-digit' })}</td>
                <td className="px-3 py-2.5 font-semibold">{place}</td>
                <td className="px-3 py-2.5">{items}</td>
                <td className="px-3 py-2.5 text-muted-foreground">{user || '—'}</td>
                <td className="px-2 py-1"><Button variant="ghost" size="icon" aria-label={`Reprint KOT ${no}`} title="Reprint KOT" onClick={() => reprint(no)}><Printer className="size-4" /></Button></td>
              </tr>
            ))}
          </tbody>
        </table>
        {!shown.length && <p className="py-12 text-center text-sm text-muted-foreground">No KOTs in this period.</p>}
      </div>
    </Card>
  )
}
