import { ArrowDownLeft, ArrowUpRight, Download, Trash2, Wallet } from 'lucide-react'
import { useCallback, useEffect, useState } from 'react'
import { DateRange, PRESETS, today, type Range } from '../components/DateRange'
import { Badge, Button, Card, Input, Segmented } from '../components/ui'
import { v2, v3, type CashEntry, type CashMode } from '../lib/api'
import { cn, inr } from '../lib/utils'
import { Field } from './Setup'
import type { NavOpts } from '../lib/nav'

export const INCOME_CATS = ['Hall / party booking', 'Catering order', 'Rent received', 'Scrap sale', 'Commission', 'Due received', 'Other income']
export const EXPENSE_CATS = ['Vegetables', 'Milk & dairy', 'Grocery / raw material', 'Meat & fish', 'Gas cylinder', 'Electricity', 'Water', 'Rent', 'Salary', 'Staff advance', 'Staff food', 'Maintenance', 'Cleaning', 'Transport', 'Marketing', 'Other expense']

/** Accounts: income other than bills (party booking, rent …) and daily expenses. Feeds the Day Book. */
export function Accounts({ role, notify, initial }: { role: string; notify: (m: string) => void; initial?: NavOpts }) {
  const [range, setRange] = useState<Range>(initial?.range ?? PRESETS[0].get())
  const [rows, setRows] = useState<CashEntry[]>([])
  const [sales, setSales] = useState(0)
  const [net, setNet] = useState(0)
  const [f, setF] = useState({ kind: (initial?.tab === 'income' ? 'income' : 'expense') as 'income' | 'expense', category: initial?.tab === 'income' ? INCOME_CATS[0] : 'Vegetables', amount: '', mode: 'Cash' as CashMode, note: '', day: today() })

  const load = useCallback(async () => {
    try {
      const [r, d] = await Promise.all([v3.listCash(range.from, range.to), v3.dayBook(range.from, range.to)])
      setRows(r)
      setSales(d.sales)
      setNet(d.net)
    } catch (err) {
      notify(String(err))
    }
  }, [range, notify])
  useEffect(() => { load() }, [load])

  const income = rows.filter((r) => r.kind === 'income').reduce((s, r) => s + r.amount, 0)
  const expense = rows.filter((r) => r.kind === 'expense').reduce((s, r) => s + r.amount, 0)
  const cats = f.kind === 'income' ? INCOME_CATS : EXPENSE_CATS

  const add = async () => {
    try {
      await v3.addCash({ ...f, amount: Math.round((parseFloat(f.amount) || 0) * 100) })
      notify(`${f.kind === 'income' ? 'Income' : 'Expense'} ${inr(Math.round((parseFloat(f.amount) || 0) * 100))} saved`)
      setF({ ...f, amount: '', note: '' })
      load()
    } catch (err) {
      notify(String(err))
    }
  }
  const del = async (r: CashEntry) => {
    if (!confirm(`Delete ${r.category} ${inr(r.amount)}?`)) return
    try {
      await v3.deleteCash(r.id)
      load()
    } catch (err) {
      notify(String(err))
    }
  }
  const exportCsv = async () => {
    const q = (s: string) => `"${s.replace(/"/g, '""')}"`
    const lines = rows.map((r) => [r.day, r.kind, q(r.category), (r.amount / 100).toFixed(2), r.mode, q(r.note), q(r.user)].join(','))
    try {
      const p = await v2.exportCsv(`Accounts ${range.from} to ${range.to}`, ['Date,Type,Category,Amount,Mode,Note,By', ...lines].join('\n'))
      notify(`Saved: ${p}`)
    } catch (err) {
      notify(String(err))
    }
  }

  return (
    <div className="flex flex-col gap-5">
      <header className="animate-pop flex flex-wrap items-end gap-4">
        <h1 className="text-[34px] leading-tight font-extrabold tracking-[-0.035em]">Income & expenses</h1>
        <div className="ml-auto"><DateRange value={range} onChange={setRange} /></div>
      </header>

      <div className="grid grid-cols-[repeat(auto-fit,minmax(200px,1fr))] gap-4">
        <Stat label="Sales (bills)" value={sales} tone="text-foreground" />
        <Stat label="Other income" value={income} tone="text-success" />
        <Stat label="Expenses" value={expense} tone="text-danger" />
        <Stat label="Net money received" value={net} tone="text-primary" hint="Sales − due given + income − expenses" />
      </div>

      <div className="flex flex-wrap items-start gap-5">
        <Card className="min-w-0 flex-[999_1_520px] p-4">
          <div className="mb-2 flex items-center px-2"><h2 className="text-lg font-extrabold">Entries</h2><Button variant="ghost" size="sm" className="ml-auto" disabled={!rows.length} onClick={exportCsv}><Download className="size-4" aria-hidden /> Excel (CSV)</Button></div>
          {rows.map((r) => (
            <div key={r.id} className="flex items-center gap-3 border-t px-2 py-3 text-sm">
              <span className={cn('flex size-8 shrink-0 items-center justify-center rounded-full', r.kind === 'income' ? 'bg-success-soft text-success' : 'bg-danger-soft text-danger')}>
                {r.kind === 'income' ? <ArrowDownLeft className="size-4" aria-hidden /> : <ArrowUpRight className="size-4" aria-hidden />}
              </span>
              <div className="min-w-0 flex-1">
                <p className="font-semibold">{r.category}{r.note && <span className="font-normal text-muted-foreground"> · {r.note}</span>}</p>
                <p className="text-xs text-muted-foreground">{r.day} · {r.mode}{r.user && ` · ${r.user}`}</p>
              </div>
              {r.auto && <Badge tone="neutral">Auto</Badge>}
              <b className={cn('num', r.kind === 'income' ? 'text-success' : 'text-danger')}>{r.kind === 'income' ? '+' : '−'}{inr(r.amount, 2)}</b>
              {role !== 'cashier' && !r.auto && <Button variant="ghost" size="icon" aria-label={`Delete ${r.category}`} onClick={() => del(r)}><Trash2 className="size-4" /></Button>}
            </div>
          ))}
          {!rows.length && <p className="py-10 text-center text-sm text-muted-foreground">No income or expense in this period.</p>}
        </Card>

        <Card className="flex min-w-0 flex-[1_1_320px] max-w-[420px] flex-col gap-3 p-6">
          <h2 className="flex items-center gap-2 text-xl font-extrabold"><Wallet className="size-5 text-primary" aria-hidden /> Add entry</h2>
          <Segmented options={['Expense', 'Income'] as const} value={f.kind === 'income' ? 'Income' : 'Expense'} onChange={(v) => { const k = v === 'Income' ? 'income' : 'expense'; setF({ ...f, kind: k, category: k === 'income' ? INCOME_CATS[0] : EXPENSE_CATS[0] }) }} />
          <Field label="Category">
            <select value={cats.includes(f.category) ? f.category : '__custom'} onChange={(e) => setF({ ...f, category: e.target.value === '__custom' ? '' : e.target.value })} className="h-11 cursor-pointer rounded-xl bg-muted px-3 text-sm">
              {cats.map((c) => <option key={c}>{c}</option>)}
              <option value="__custom">Other (type below)…</option>
            </select>
          </Field>
          {!cats.includes(f.category) && <Input aria-label="Custom category" placeholder="Category name" value={f.category} onChange={(e) => setF({ ...f, category: e.target.value })} />}
          <div className="grid grid-cols-2 gap-3">
            <Field label="Amount (₹) *"><Input autoFocus value={f.amount} inputMode="decimal" onChange={(e) => setF({ ...f, amount: e.target.value.replace(/[^\d.]/g, '') })} /></Field>
            <Field label="Date"><Input type="date" value={f.day} max={today()} onChange={(e) => setF({ ...f, day: e.target.value })} /></Field>
          </div>
          <Segmented options={['Cash', 'UPI', 'Card', 'Bank'] as const} value={f.mode} onChange={(m) => setF({ ...f, mode: m })} />
          <Field label="Note"><Input value={f.note} placeholder="Shop name, bill no…" onChange={(e) => setF({ ...f, note: e.target.value })} /></Field>
          <Button size="lg" onClick={add} disabled={!f.amount || !f.category.trim()}>Save {f.kind}</Button>
          <p className="text-xs text-muted-foreground">Salary, staff advance and dues received are added here automatically.</p>
        </Card>
      </div>
    </div>
  )
}

function Stat({ label, value, tone, hint }: { label: string; value: number; tone: string; hint?: string }) {
  return (
    <Card className="p-5">
      <p className="text-sm font-semibold text-muted-foreground">{label}</p>
      <p className={cn('num mt-1 text-[28px] font-extrabold tracking-tight', tone)}>{inr(value)}</p>
      {hint && <p className="text-xs text-muted-foreground">{hint}</p>}
    </Card>
  )
}
