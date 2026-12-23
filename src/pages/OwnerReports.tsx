import { Download } from 'lucide-react'
import { useEffect, useState, type ReactNode } from 'react'
import type { Range } from '../components/DateRange'
import { Badge, Button, Card, Segmented } from '../components/ui'
import { v2, type Cancellations, type Consumption, type DuesAgeing, type ItemProfits, type OwnerReportKind, type ProfitLoss, type PurchaseSummary } from '../lib/api'
import { cn, inr } from '../lib/utils'

const KINDS = ['Cancellations', 'Purchases', 'Stock use & waste', 'Item profit', 'Dues by age', 'Profit & loss'] as const
type Kind = (typeof KINDS)[number]
const KEY: Record<Kind, OwnerReportKind> = { Cancellations: 'cancellations', Purchases: 'purchases', 'Stock use & waste': 'consumption', 'Item profit': 'item_profit', 'Dues by age': 'dues', 'Profit & loss': 'pnl' }
const NOTE: Record<Kind, string> = {
  Cancellations: 'Bills cancelled or deleted, bills changed after printing, items removed after the KOT, and cancelled orders — with who did it.',
  Purchases: 'What you bought, from whom, at what rate. A rising rate shows in the last rate column.',
  'Stock use & waste': 'Raw materials: bought, used by the dishes sold (recipes), thrown away, and found short or extra in stock counts.',
  'Item profit': 'Each dish: sales before GST against its cost from the recipe (or last purchase rate). Food cost % = cost ÷ sales.',
  'Dues by age': 'Money customers owe you and you owe suppliers, by how old it is. Today, not the date range.',
  'Profit & loss': 'Sales and other income minus purchases and expenses (cash book). GST is shown apart: it is not income.',
}

type Col = { h: string; right?: boolean }
const dt = (iso: string) => (iso ? new Date(iso).toLocaleString('en-IN', { day: '2-digit', month: 'short', hour: 'numeric', minute: '2-digit' }) : '')
const dmy = (d: string) => (d ? new Date(`${d}T00:00`).toLocaleDateString('en-IN', { day: '2-digit', month: 'short', year: 'numeric' }) : '')
const q = (n: number, unit = '') => `${Number(n.toFixed(3))}${unit ? ` ${unit}` : ''}`
const who = (s: string) => s || 'Not recorded'

/** A table card with a title and an Excel (CSV) button. Every value is plain text, so the CSV is what you see. */
function Table({ title, cols, rows, total, file, notify, empty = 'Nothing in this period' }: { title: string; cols: Col[]; rows: string[][]; total?: string[]; file: string; notify: (m: string) => void; empty?: string }) {
  const csv = async () => {
    const esc = (s: string) => `"${s.replace(/"/g, '""')}"`
    const lines = [cols.map((c) => esc(c.h)).join(','), ...rows.map((r) => r.map(esc).join(',')), ...(total ? [total.map(esc).join(',')] : [])]
    try { notify(`Saved: ${await v2.exportCsv(file, lines.join('\n'))}`) } catch (e) { notify(String(e)) }
  }
  return (
    <Card className="overflow-hidden p-0">
      <div className="flex items-center gap-3 px-5 pt-4 pb-3">
        <h3 className="text-[15px] font-bold">{title}</h3>
        <Badge tone="neutral">{rows.length}</Badge>
        <Button variant="ghost" size="sm" className="ml-auto" disabled={!rows.length} onClick={csv}><Download className="size-4" aria-hidden /> Excel (CSV)</Button>
      </div>
      <div className="overflow-x-auto">
        <table className="num w-full min-w-[640px] text-sm">
          <thead><tr className="bg-muted text-left text-xs text-muted-foreground">{cols.map((c) => <th key={c.h} className={cn('px-3 py-2.5 first:pl-5', c.right && 'text-right')}>{c.h}</th>)}</tr></thead>
          <tbody>
            {rows.map((r, i) => <tr key={i} className="border-t">{r.map((v, j) => <td key={j} className={cn('px-3 py-2 first:pl-5', cols[j]?.right && 'text-right')}>{v}</td>)}</tr>)}
            {!rows.length && <tr><td colSpan={cols.length} className="p-8 text-center text-muted-foreground">{empty}</td></tr>}
          </tbody>
          {total && rows.length > 0 && <tfoot><tr className="border-t font-bold">{total.map((v, j) => <td key={j} className={cn('px-3 py-2.5 first:pl-5', cols[j]?.right && 'text-right')}>{v}</td>)}</tr></tfoot>}
        </table>
      </div>
    </Card>
  )
}

function Stat({ label, value, sub, tone }: { label: string; value: string; sub?: string; tone?: 'danger' | 'success' }) {
  return (
    <Card className="p-5">
      <p className="text-[13px] font-semibold text-muted-foreground">{label}</p>
      <p className={cn('num mt-1 text-[26px] font-extrabold tracking-tight', tone === 'danger' && 'text-danger', tone === 'success' && 'text-success')}>{value}</p>
      {sub && <p className="text-xs text-muted-foreground">{sub}</p>}
    </Card>
  )
}
const Stats = ({ children }: { children: ReactNode }) => <div className="grid grid-cols-2 gap-4 lg:grid-cols-4">{children}</div>

/** Reports → Owner reports: the six reports an owner reads to catch leaks and see real profit. */
export function OwnerReports({ range, role, notify }: { range: Range; role: string; notify: (m: string) => void }) {
  const [kind, setKind] = useState<Kind>('Cancellations')
  const [data, setData] = useState<{ kind: Kind; v: unknown } | null>(null)
  useEffect(() => {
    if (role === 'cashier') return
    let live = true
    v2.ownerReport<unknown>(KEY[kind], range.from, range.to).then((v) => live && setData({ kind, v })).catch((e) => notify(String(e)))
    return () => { live = false }
  }, [kind, range, role, notify])
  if (role === 'cashier') return <Card className="p-8 text-center text-muted-foreground">Owner reports are for the owner and managers.</Card>
  const period = range.from === range.to ? dmy(range.from) : `${dmy(range.from)} to ${dmy(range.to)}`
  const f = (name: string) => `${name} ${range.from} to ${range.to}`
  const v = data?.kind === kind ? data.v : null
  return (
    <div className="flex flex-col gap-5">
      <div className="flex flex-wrap items-center gap-3">
        <Segmented options={KINDS} value={kind} onChange={setKind} className="min-w-[760px]" />
      </div>
      <p className="-mt-2 text-sm text-muted-foreground">{NOTE[kind]}{kind !== 'Dues by age' && ` · ${period}`}</p>
      {v != null && kind === 'Cancellations' && <CancelView d={v as Cancellations} f={f} notify={notify} />}
      {v != null && kind === 'Purchases' && <PurchaseView d={v as PurchaseSummary} f={f} notify={notify} />}
      {v != null && kind === 'Stock use & waste' && <UseView d={v as Consumption} f={f} notify={notify} />}
      {v != null && kind === 'Item profit' && <ProfitView d={v as ItemProfits} f={f} notify={notify} />}
      {v != null && kind === 'Dues by age' && <DuesView d={v as DuesAgeing} notify={notify} />}
      {v != null && kind === 'Profit & loss' && <PnlView d={v as ProfitLoss} period={period} f={f} notify={notify} />}
    </div>
  )
}

type P<T> = { d: T; f: (n: string) => string; notify: (m: string) => void }

function CancelView({ d, f, notify }: P<Cancellations>) {
  const billAmt = d.bills.reduce((s, b) => s + b.total, 0)
  const itemAmt = d.items.reduce((s, i) => s + i.amount, 0)
  return (
    <>
      <Stats>
        <Stat label="Bills cancelled / deleted" value={String(d.bills.length)} sub={inr(billAmt)} tone={d.bills.length ? 'danger' : undefined} />
        <Stat label="Items removed after KOT" value={String(d.items.reduce((s, i) => s + i.qty, 0))} sub={inr(itemAmt)} tone={d.items.length ? 'danger' : undefined} />
        <Stat label="Bills changed after printing" value={String(d.edits.length)} />
        <Stat label="Orders cancelled" value={String(d.orders.length)} />
      </Stats>
      <Table title="By person" file={f('Cancellations by person')} notify={notify}
        cols={[{ h: 'Person' }, { h: 'Bills cancelled', right: true }, { h: 'Bill amount', right: true }, { h: 'Items removed', right: true }, { h: 'Item amount', right: true }, { h: 'Bills changed', right: true }]}
        rows={d.by_user.map((p) => [p.user, String(p.bills), inr(p.bill_amount), String(p.items), inr(p.item_amount), String(p.edits)])} />
      <Table title="Bills cancelled or deleted" file={f('Bills cancelled')} notify={notify}
        cols={[{ h: 'When' }, { h: 'Bill' }, { h: 'Bill date' }, { h: 'Amount', right: true }, { h: 'Billed by' }, { h: 'Cancelled by' }, { h: 'Reason' }]}
        rows={d.bills.map((b) => [dt(b.at), `${b.no}${b.deleted ? ' (deleted)' : ''}`, dmy(b.day), inr(b.total), b.cashier, who(b.by), b.reason])}
        total={['Total', '', '', inr(billAmt), '', '', '']} />
      <Table title="Items removed after the KOT" file={f('Items removed after KOT')} notify={notify}
        cols={[{ h: 'When' }, { h: 'Where' }, { h: 'Item' }, { h: 'Qty', right: true }, { h: 'Amount', right: true }, { h: 'Removed by' }]}
        rows={d.items.map((i) => [dt(i.at), i.place, i.item, String(i.qty), inr(i.amount), who(i.by)])}
        total={['Total', '', '', String(d.items.reduce((s, i) => s + i.qty, 0)), inr(itemAmt), '']} />
      <Table title="Bills changed after printing" file={f('Bills changed')} notify={notify}
        cols={[{ h: 'When' }, { h: 'Bill' }, { h: 'Amount now', right: true }, { h: 'Changed by' }, { h: 'Reason' }]}
        rows={d.edits.map((x) => [dt(x.at), x.no, inr(x.total), who(x.by), x.reason])} />
      <Table title="Orders cancelled" file={f('Orders cancelled')} notify={notify}
        cols={[{ h: 'When' }, { h: 'By' }, { h: 'Order and reason' }]}
        rows={d.orders.map((o) => [dt(o.at), who(o.by), o.detail])} />
    </>
  )
}

function PurchaseView({ d, f, notify }: P<PurchaseSummary>) {
  const t = d.suppliers.reduce((a, s) => ({ taxable: a.taxable + s.taxable, gst: a.gst + s.gst, total: a.total + s.total, paid: a.paid + s.paid, due: a.due + s.due, invoices: a.invoices + s.invoices }), { taxable: 0, gst: 0, total: 0, paid: 0, due: 0, invoices: 0 })
  return (
    <>
      <Stats>
        <Stat label="Purchases" value={inr(t.total)} sub={`${t.invoices} invoices`} />
        <Stat label="Before GST" value={inr(t.taxable)} sub={`GST ${inr(t.gst)}`} />
        <Stat label="Paid" value={inr(t.paid)} />
        <Stat label="Still to pay (these invoices)" value={inr(t.due)} tone={t.due ? 'danger' : undefined} />
      </Stats>
      <Table title="By supplier" file={f('Purchases by supplier')} notify={notify}
        cols={[{ h: 'Supplier' }, { h: 'Invoices', right: true }, { h: 'Before GST', right: true }, { h: 'GST', right: true }, { h: 'Total', right: true }, { h: 'Paid', right: true }, { h: 'Due', right: true }]}
        rows={d.suppliers.map((s) => [s.supplier, String(s.invoices), inr(s.taxable), inr(s.gst), inr(s.total), inr(s.paid), inr(s.due)])}
        total={['Total', String(t.invoices), inr(t.taxable), inr(t.gst), inr(t.total), inr(t.paid), inr(t.due)]} />
      <Table title="By item" file={f('Purchases by item')} notify={notify}
        cols={[{ h: 'Item' }, { h: 'Qty', right: true }, { h: 'Amount', right: true }, { h: 'Average rate', right: true }, { h: 'Lowest', right: true }, { h: 'Highest', right: true }, { h: 'Last rate', right: true }]}
        rows={d.items.map((i) => [i.name, q(i.qty, i.unit), inr(i.amount), inr(i.avg_rate, 2), inr(i.min_rate, 2), inr(i.max_rate, 2), inr(i.last_rate, 2)])} />
    </>
  )
}

function UseView({ d, f, notify }: P<Consumption>) {
  return (
    <>
      <Stats>
        <Stat label="Used by dishes sold" value={inr(d.used_value)} sub="at recipe and last purchase rate" />
        <Stat label="Wasted" value={inr(d.wasted_value)} sub={`${d.waste.length} entries`} tone={d.wasted_value ? 'danger' : undefined} />
        <Stat label="Missing in stock counts" value={inr(d.missing_value)} sub="stock gone without a bill or wrong recipe" tone={d.missing_value ? 'danger' : undefined} />
        <Stat label="Waste + missing" value={d.used_value ? `${((d.wasted_value + d.missing_value) * 100 / d.used_value).toFixed(1)}%` : '—'} sub="of what dishes used" />
      </Stats>
      <Table title="Raw materials" file={f('Stock use and waste')} notify={notify} empty="No raw material movement. Add materials and recipes in Inventory."
        cols={[{ h: 'Material' }, { h: 'Opening', right: true }, { h: 'Bought', right: true }, { h: 'Used (sales)', right: true }, { h: 'Wasted', right: true }, { h: 'Count difference', right: true }, { h: 'Closing', right: true }, { h: 'Used value', right: true }, { h: 'Waste + short value', right: true }]}
        rows={d.materials.map((m) => [m.name, q(m.opening, m.unit), q(m.purchased, m.unit), q(m.used, m.unit), q(m.wasted, m.unit), q(m.adjusted, m.unit), q(m.closing, m.unit), inr(m.used_value), inr(m.wasted_value - Math.min(0, m.adjusted_value))])}
        total={['Total', '', '', '', '', '', '', inr(d.used_value), inr(d.wasted_value + d.missing_value)]} />
      <Table title="Wastage entries" file={f('Wastage entries')} notify={notify}
        cols={[{ h: 'When' }, { h: 'Material' }, { h: 'Qty', right: true }, { h: 'Value', right: true }, { h: 'Reason' }, { h: 'By' }]}
        rows={d.waste.map((w) => [dt(w.at), w.material, q(w.qty, w.unit), inr(w.value), w.note, who(w.by)])} />
    </>
  )
}

function ProfitView({ d, f, notify }: P<ItemProfits>) {
  const pct = d.sales ? (d.cost * 100) / d.sales : 0
  return (
    <>
      <Stats>
        <Stat label="Sales (cost known)" value={inr(d.sales)} sub="before GST, after discounts" />
        <Stat label="Cost" value={inr(d.cost)} sub={`Food cost ${pct.toFixed(1)}%`} tone={pct > 40 ? 'danger' : undefined} />
        <Stat label="Gross profit" value={inr(d.profit)} tone="success" />
        <Stat label="Sales with no cost" value={inr(d.unknown_sales)} sub="add recipes to see their profit" tone={d.unknown_sales ? 'danger' : undefined} />
      </Stats>
      <Table title="By item (highest profit first)" file={f('Item profit')} notify={notify}
        cols={[{ h: 'Item' }, { h: 'Category' }, { h: 'Qty', right: true }, { h: 'Sales', right: true }, { h: 'Cost of one', right: true }, { h: 'Cost', right: true }, { h: 'Profit', right: true }, { h: 'Food cost', right: true }]}
        rows={d.items.map((i) => [i.name, i.category, String(i.qty), inr(i.sales), i.cost_from ? inr(i.unit_cost, 2) : 'No recipe', i.cost_from ? inr(i.cost) : '—', i.cost_from ? inr(i.profit) : '—', i.cost_from ? `${i.cost_pct}%` : '—'])}
        total={['Total', '', String(d.items.reduce((s, i) => s + i.qty, 0)), inr(d.sales + d.unknown_sales), '', inr(d.cost), inr(d.profit), `${pct.toFixed(1)}%`]} />
    </>
  )
}

function DuesView({ d, notify }: { d: DuesAgeing; notify: (m: string) => void }) {
  const cols: Col[] = [{ h: 'Name' }, { h: 'Mobile' }, { h: 'Due', right: true }, { h: '0–30 days', right: true }, { h: '31–60 days', right: true }, { h: '61–90 days', right: true }, { h: 'Over 90 days', right: true }, { h: 'Oldest unpaid' }]
  const row = (a: DuesAgeing['customers'][number]) => [a.name, a.phone, inr(a.due), inr(a.d0_30), inr(a.d31_60), inr(a.d61_90), inr(a.d90), a.oldest ? dmy(a.oldest) : 'Before records']
  const tot = (a: DuesAgeing['customer_total']) => ['Total', '', inr(a.due), inr(a.d0_30), inr(a.d31_60), inr(a.d61_90), inr(a.d90), '']
  const today = new Date().toISOString().slice(0, 10)
  return (
    <>
      <Stats>
        <Stat label="Customers owe you" value={inr(d.customer_total.due)} sub={`${d.customers.length} customers`} />
        <Stat label="Over 60 days (customers)" value={inr(d.customer_total.d61_90 + d.customer_total.d90)} sub="call these first" tone={d.customer_total.d61_90 + d.customer_total.d90 ? 'danger' : undefined} />
        <Stat label="You owe suppliers" value={inr(d.supplier_total.due)} sub={`${d.suppliers.length} suppliers`} />
        <Stat label="Over 60 days (suppliers)" value={inr(d.supplier_total.d61_90 + d.supplier_total.d90)} />
      </Stats>
      <Table title="Customers (most overdue first)" file={`Customer dues by age ${today}`} notify={notify} empty="No customer owes you" cols={cols} rows={d.customers.map(row)} total={tot(d.customer_total)} />
      <Table title="Suppliers (most overdue first)" file={`Supplier dues by age ${today}`} notify={notify} empty="You owe no supplier" cols={cols} rows={d.suppliers.map(row)} total={tot(d.supplier_total)} />
    </>
  )
}

function PnlView({ d, period, f, notify }: P<ProfitLoss> & { period: string }) {
  const lines: string[][] = [
    ['Sales (before GST)', inr(d.sales)],
    ...d.other_income.map((l) => [`Other income · ${l.name}`, inr(l.amount)]),
    ['Total income', inr(d.total_income)],
    ['Purchases (before GST)', `− ${inr(d.purchases)}`],
    ...d.expenses.map((l) => [`Expense · ${l.name}`, `− ${inr(l.amount)}`]),
    ['Total cost', `− ${inr(d.total_cost)}`],
    [d.profit >= 0 ? 'Profit' : 'Loss', inr(Math.abs(d.profit))],
  ]
  return (
    <>
      <Stats>
        <Stat label="Income" value={inr(d.total_income)} sub={`GST collected ${inr(d.gst_collected)} (not income)`} />
        <Stat label="Purchases + expenses" value={inr(d.total_cost)} sub={`GST paid on purchases ${inr(d.purchase_gst)}`} />
        <Stat label={d.profit >= 0 ? 'Profit' : 'Loss'} value={inr(Math.abs(d.profit))} sub={d.total_income ? `${((d.profit * 100) / d.total_income).toFixed(1)}% of income` : undefined} tone={d.profit >= 0 ? 'success' : 'danger'} />
        <Stat label="Dishes used (recipe cost)" value={inr(d.recipe_cost)} sub="compare with purchases" />
      </Stats>
      <Table title={`Profit & loss · ${period}`} file={f('Profit and loss')} notify={notify} cols={[{ h: 'Head' }, { h: 'Amount', right: true }]} rows={lines} />
      <p className="text-xs text-muted-foreground">A simple view from bills, purchases and the cash book. Stock left over is not counted, so a month with big purchases looks worse and the next looks better. For the final accounts use Tally export with your CA.</p>
    </>
  )
}
