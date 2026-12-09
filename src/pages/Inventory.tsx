import { ChefHat, PackagePlus, Plus, Trash2, Truck, X } from 'lucide-react'
import { useCallback, useEffect, useMemo, useState } from 'react'
import { DateRange, PRESETS, today, type Range } from '../components/DateRange'
import { Badge, Button, Card, Input, Segmented } from '../components/ui'
import { v3, type Material, type PurchaseRow, type RecipeRow, type StockMove, type Supplier } from '../lib/api'
import type { Item } from '../data/sample'
import { cn, inr } from '../lib/utils'
import { Field } from './Setup'

const TABS = ['Stock', 'Purchase', 'Suppliers', 'Recipes', 'Stock log'] as const
const UNITS = ['kg', 'g', 'l', 'ml', 'pcs', 'packet', 'dozen'] as const
const MODES = ['Cash', 'UPI', 'Card', 'Bank'] as const
const qtyText = (q: number) => (Math.round(q * 1000) / 1000).toLocaleString('en-IN')
const paise = (s: string) => Math.round((parseFloat(s) || 0) * 100)

/** Stock and purchase: raw materials, purchase entries from suppliers, supplier dues, recipes that use up stock on every bill. */
export function Inventory({ items, notify }: { items: Item[]; notify: (m: string) => void }) {
  const [tab, setTab] = useState<(typeof TABS)[number]>('Stock')
  const [materials, setMaterials] = useState<Material[]>([])
  const [suppliers, setSuppliers] = useState<Supplier[]>([])
  const reload = useCallback(() => {
    v3.listMaterials().then(setMaterials).catch((e) => notify(String(e)))
    v3.listSuppliers().then(setSuppliers).catch((e) => notify(String(e)))
  }, [notify])
  useEffect(() => { reload() }, [reload])
  const low = materials.filter((m) => m.min_stock > 0 && m.stock <= m.min_stock)
  const due = suppliers.reduce((s, x) => s + Math.max(0, x.due), 0)

  return (
    <div className="flex flex-col gap-5">
      <div className="flex flex-wrap items-end gap-4">
        <div>
          <p className="text-sm font-semibold text-muted-foreground">{materials.length} materials · {low.length} low · {inr(due)} to pay suppliers</p>
          <h1 className="mt-1 text-[34px] leading-tight font-extrabold tracking-[-0.035em]">Stock & purchase</h1>
        </div>
        <Segmented options={TABS} value={tab} onChange={setTab} className="ml-auto" />
      </div>
      {tab === 'Stock' && <Stock materials={materials} notify={notify} onChange={reload} />}
      {tab === 'Purchase' && <Purchase materials={materials} suppliers={suppliers} items={items} notify={notify} onChange={reload} onSuppliers={() => setTab('Suppliers')} />}
      {tab === 'Suppliers' && <Suppliers suppliers={suppliers} notify={notify} onChange={reload} />}
      {tab === 'Recipes' && <Recipes materials={materials} items={items} notify={notify} />}
      {tab === 'Stock log' && <StockLog notify={notify} />}
    </div>
  )
}

// ---------------------------------------------------------------- stock

function Stock({ materials, notify, onChange }: { materials: Material[]; notify: (m: string) => void; onChange: () => void }) {
  const blank = { id: 0, name: '', unit: 'kg' as string, stock: '', min_stock: '' }
  const [f, setF] = useState(blank)
  const [adj, setAdj] = useState<{ m: Material; kind: 'wastage' | 'adjust'; qty: string; note: string } | null>(null)
  const [q, setQ] = useState('')
  const save = async () => {
    try {
      const m = await v3.saveMaterial({ id: f.id, name: f.name, unit: f.unit, stock: parseFloat(f.stock) || 0, min_stock: parseFloat(f.min_stock) || 0, cost: 0 })
      notify(`${m.name} saved`)
      setF(blank)
      onChange()
    } catch (err) {
      notify(String(err))
    }
  }
  const doAdjust = async () => {
    if (!adj) return
    try {
      await v3.adjustStock(adj.m.id, parseFloat(adj.qty) || 0, adj.kind, adj.note)
      notify(adj.kind === 'wastage' ? `Wastage of ${adj.qty} ${adj.m.unit} ${adj.m.name} saved` : `${adj.m.name} stock corrected`)
      setAdj(null)
      onChange()
    } catch (err) {
      notify(String(err))
    }
  }
  const shown = materials.filter((m) => !q || m.name.toLowerCase().includes(q.toLowerCase()))
  return (
    <div className="flex flex-wrap items-start gap-5">
      <Card className="min-w-0 flex-[999_1_560px] p-4">
        <Input aria-label="Search materials" placeholder="Search materials" value={q} onChange={(e) => setQ(e.target.value)} className="mb-3 max-w-[360px]" />
        <div className="overflow-x-auto">
          <table className="num w-full min-w-[600px] text-sm">
            <thead><tr className="bg-muted text-left text-xs text-muted-foreground"><th className="px-3 py-2.5">Material</th><th className="px-3 text-right">In stock</th><th className="px-3 text-right">Alert below</th><th className="px-3 text-right">Last rate</th><th className="px-3 text-right">Stock value</th><th className="px-3" /></tr></thead>
            <tbody>
              {shown.map((m) => {
                const low = m.min_stock > 0 && m.stock <= m.min_stock
                return (
                  <tr key={m.id} className="border-t">
                    <td className="px-3 py-2.5 font-semibold">{m.name} {low && <Badge tone="danger">Low</Badge>}</td>
                    <td className={cn('px-3 text-right font-bold', low && 'text-danger')}>{qtyText(m.stock)} {m.unit}</td>
                    <td className="px-3 text-right text-muted-foreground">{m.min_stock ? `${qtyText(m.min_stock)} ${m.unit}` : '—'}</td>
                    <td className="px-3 text-right">{m.cost ? `${inr(m.cost, 2)}/${m.unit}` : '—'}</td>
                    <td className="px-3 text-right">{inr(Math.round(Math.max(0, m.stock) * m.cost))}</td>
                    <td className="px-2 py-1 text-right whitespace-nowrap">
                      <Button variant="ghost" size="sm" onClick={() => setAdj({ m, kind: 'wastage', qty: '', note: '' })}>Wastage</Button>
                      <Button variant="ghost" size="sm" onClick={() => setAdj({ m, kind: 'adjust', qty: '', note: '' })}>Correct</Button>
                      <Button variant="ghost" size="sm" onClick={() => setF({ id: m.id, name: m.name, unit: m.unit, stock: '', min_stock: String(m.min_stock || '') })}>Edit</Button>
                    </td>
                  </tr>
                )
              })}
            </tbody>
          </table>
          {!shown.length && <p className="py-12 text-center text-sm text-muted-foreground">No materials yet. Add milk, paneer, oil, flour … on the right, then buy them in Purchase.</p>}
        </div>
      </Card>
      <aside className="flex w-full max-w-[400px] flex-[1_1_340px] flex-col gap-4">
        {adj && (
          <Card className="flex flex-col gap-3 border-2 border-warning/40 p-5">
            <div className="flex items-center"><h2 className="text-lg font-extrabold">{adj.kind === 'wastage' ? 'Wastage' : 'Correct stock'} · {adj.m.name}</h2><Button variant="ghost" size="icon" className="ml-auto" aria-label="Close" onClick={() => setAdj(null)}><X className="size-4" /></Button></div>
            <p className="text-xs text-muted-foreground">{adj.kind === 'wastage' ? 'Spoiled, burnt or thrown away. Stock goes down.' : 'Counted stock differs: enter the change (+5 or −2).'} Now {qtyText(adj.m.stock)} {adj.m.unit}.</p>
            <Field label={`Quantity (${adj.m.unit})`}><Input autoFocus inputMode="decimal" value={adj.qty} onChange={(e) => setAdj({ ...adj, qty: e.target.value.replace(/[^\d.-]/g, '') })} /></Field>
            <Field label="Note"><Input value={adj.note} onChange={(e) => setAdj({ ...adj, note: e.target.value })} placeholder="e.g. milk spoiled" /></Field>
            <Button onClick={doAdjust}>Save</Button>
          </Card>
        )}
        <Card className="flex flex-col gap-3 p-5">
          <h2 className="text-lg font-extrabold">{f.id ? 'Edit material' : 'Add material'}</h2>
          <Field label="Name *"><Input value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} placeholder="e.g. Milk, Paneer, Refined oil" /></Field>
          <span className="text-[13px] font-semibold text-muted-foreground">Unit</span>
          <div className="flex flex-wrap gap-1.5">{UNITS.map((u) => <button key={u} onClick={() => setF({ ...f, unit: u })} className={cn('h-8 cursor-pointer rounded-full px-3 text-xs font-semibold', f.unit === u ? 'bg-foreground text-background' : 'bg-muted text-muted-foreground')}>{u}</button>)}</div>
          {!f.id && <Field label={`Opening stock (${f.unit})`}><Input inputMode="decimal" value={f.stock} onChange={(e) => setF({ ...f, stock: e.target.value.replace(/[^\d.]/g, '') })} /></Field>}
          <Field label={`Alert when below (${f.unit})`}><Input inputMode="decimal" value={f.min_stock} onChange={(e) => setF({ ...f, min_stock: e.target.value.replace(/[^\d.]/g, '') })} /></Field>
          <Button size="lg" onClick={save}><Plus className="size-4" aria-hidden /> {f.id ? 'Save changes' : 'Add material'}</Button>
          {f.id > 0 && <Button variant="ghost" onClick={() => setF(blank)}>Cancel</Button>}
        </Card>
      </aside>
    </div>
  )
}

// ---------------------------------------------------------------- purchase

type PLine = { kind: 'material' | 'item'; id: number; name: string; unit: string; qty: string; rate: string; gst: number }

function Purchase({ materials, suppliers, items, notify, onChange, onSuppliers }: { materials: Material[]; suppliers: Supplier[]; items: Item[]; notify: (m: string) => void; onChange: () => void; onSuppliers: () => void }) {
  const [range, setRange] = useState<Range>(PRESETS[3].get())
  const [rows, setRows] = useState<PurchaseRow[]>([])
  const [sup, setSup] = useState(0)
  const [inv, setInv] = useState('')
  const [day, setDay] = useState(today())
  const [lines, setLines] = useState<PLine[]>([])
  const [paid, setPaid] = useState('')
  const [mode, setMode] = useState<(typeof MODES)[number]>('Cash')
  const [pick, setPick] = useState('')
  const load = useCallback(() => { v3.listPurchases(range.from, range.to).then(setRows).catch((e) => notify(String(e))) }, [range, notify])
  useEffect(() => { load() }, [load])
  const goods = items.filter((i) => i.kind === 'goods')
  const options = useMemo(() => [
    ...materials.map((m) => ({ key: `m${m.id}`, kind: 'material' as const, id: m.id, name: m.name, unit: m.unit, rate: m.cost })),
    ...goods.map((g) => ({ key: `i${g.id}`, kind: 'item' as const, id: g.id, name: g.name, unit: 'pcs', rate: 0 })),
  ], [materials, goods])
  const add = (key: string) => {
    const o = options.find((x) => x.key === key)
    if (!o || lines.some((l) => l.kind === o.kind && l.id === o.id)) return
    setLines([...lines, { kind: o.kind, id: o.id, name: o.name, unit: o.unit, qty: '', rate: o.rate ? String(o.rate / 100) : '', gst: 0 }])
    setPick('')
  }
  const amt = (l: PLine) => Math.round((parseFloat(l.qty) || 0) * paise(l.rate))
  const sub = lines.reduce((s, l) => s + amt(l), 0)
  const gst = lines.reduce((s, l) => s + Math.round((amt(l) * l.gst) / 100), 0)
  const total = sub + gst
  const save = async () => {
    try {
      await v3.savePurchase({ supplier_id: sup, invoice_no: inv, day, lines: lines.map((l) => ({ kind: l.kind, id: l.id, qty: parseFloat(l.qty) || 0, rate: paise(l.rate), gst: l.gst })), paid: paid === '' ? 0 : paise(paid), mode, note: '' })
      notify(`Purchase ${inr(total)} saved · stock added`)
      setLines([]); setInv(''); setPaid('')
      load(); onChange()
    } catch (err) {
      notify(String(err))
    }
  }
  const cancel = async (id: number) => {
    try { await v3.cancelPurchase(id); notify('Purchase cancelled · stock and supplier due reversed'); load(); onChange() } catch (err) { notify(String(err)) }
  }
  return (
    <div className="flex flex-col gap-5">
      <Card className="flex flex-col gap-4 p-5">
        <h2 className="flex items-center gap-2 text-lg font-extrabold"><PackagePlus className="size-5" aria-hidden /> New purchase</h2>
        {!suppliers.length && <p className="rounded-xl bg-warning-soft px-3 py-2 text-sm text-warning">Add a supplier first. <button className="cursor-pointer font-bold underline" onClick={onSuppliers}>Open Suppliers</button></p>}
        <div className="grid grid-cols-[repeat(auto-fit,minmax(200px,1fr))] gap-3">
          <Field label="Supplier *">
            <select value={sup} onChange={(e) => setSup(Number(e.target.value))} className="h-11 rounded-xl bg-muted px-3 text-sm">
              <option value={0}>Choose supplier</option>
              {suppliers.map((s) => <option key={s.id} value={s.id}>{s.name}</option>)}
            </select>
          </Field>
          <Field label="Supplier bill no."><Input value={inv} onChange={(e) => setInv(e.target.value)} /></Field>
          <Field label="Date"><Input type="date" value={day} onChange={(e) => setDay(e.target.value)} /></Field>
          <Field label="Add item">
            <select value={pick} onChange={(e) => add(e.target.value)} className="h-11 rounded-xl bg-muted px-3 text-sm">
              <option value="">Choose material / goods</option>
              {options.map((o) => <option key={o.key} value={o.key}>{o.name} ({o.kind === 'material' ? o.unit : 'shop item'})</option>)}
            </select>
          </Field>
        </div>
        {lines.length > 0 && (
          <table className="num w-full text-sm">
            <thead><tr className="text-left text-xs text-muted-foreground"><th className="py-1.5">Item</th><th className="w-28">Qty</th><th className="w-32">Rate (₹/unit)</th><th className="w-40">GST %</th><th className="text-right">Amount</th><th /></tr></thead>
            <tbody>
              {lines.map((l, i) => (
                <tr key={`${l.kind}${l.id}`} className="border-t">
                  <td className="py-2 font-semibold">{l.name}</td>
                  <td className="pr-2"><div className="flex items-center gap-1"><Input inputMode="decimal" value={l.qty} onChange={(e) => setLines(lines.map((x, j) => (j === i ? { ...x, qty: e.target.value.replace(/[^\d.]/g, '') } : x)))} className="h-9" /><span className="text-xs text-muted-foreground">{l.unit}</span></div></td>
                  <td className="pr-2"><Input inputMode="decimal" value={l.rate} onChange={(e) => setLines(lines.map((x, j) => (j === i ? { ...x, rate: e.target.value.replace(/[^\d.]/g, '') } : x)))} className="h-9" /></td>
                  <td className="pr-2"><select value={l.gst} onChange={(e) => setLines(lines.map((x, j) => (j === i ? { ...x, gst: Number(e.target.value) } : x)))} className="h-9 rounded-xl bg-muted px-2 text-sm">{[0, 5, 12, 18, 28].map((g) => <option key={g} value={g}>{g}%</option>)}</select></td>
                  <td className="text-right font-bold">{inr(amt(l), 2)}</td>
                  <td className="w-10 text-right"><Button variant="ghost" size="icon" aria-label={`Remove ${l.name}`} onClick={() => setLines(lines.filter((_, j) => j !== i))}><X className="size-4" /></Button></td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
        <div className="flex flex-wrap items-end gap-3 border-t pt-4">
          <div className="num text-sm"><p className="text-muted-foreground">Subtotal {inr(sub, 2)} · GST {inr(gst, 2)}</p><p className="text-2xl font-extrabold">{inr(total)}</p></div>
          <div className="ml-auto flex flex-wrap items-end gap-3">
            <Field label="Paid now (₹)"><Input inputMode="decimal" placeholder="0 = all on credit" value={paid} onChange={(e) => setPaid(e.target.value.replace(/[^\d.]/g, ''))} className="w-40" /></Field>
            <Segmented options={MODES} value={mode} onChange={setMode} />
            <Button size="lg" disabled={!sup || !lines.length} onClick={save}>Save purchase</Button>
          </div>
        </div>
        <p className="text-xs text-muted-foreground">Stock goes up. Unpaid amount is added to the supplier's due. Paid amount goes to Income & expenses as “Purchase”.</p>
      </Card>
      <Card className="p-4">
        <div className="mb-3"><DateRange value={range} onChange={setRange} /></div>
        <div className="overflow-x-auto">
          <table className="num w-full min-w-[720px] text-sm">
            <thead><tr className="bg-muted text-left text-xs text-muted-foreground"><th className="px-3 py-2.5">Date</th><th className="px-3">Supplier</th><th className="px-3">Bill no.</th><th className="px-3">Items</th><th className="px-3 text-right">GST</th><th className="px-3 text-right">Total</th><th className="px-3 text-right">Paid</th><th /></tr></thead>
            <tbody>
              {rows.map((r) => (
                <tr key={r.id} className={cn('border-t', r.cancelled && 'text-muted-foreground line-through')}>
                  <td className="px-3 py-2.5 whitespace-nowrap">{r.day}</td><td className="px-3 font-semibold">{r.supplier}</td><td className="px-3">{r.invoice_no || '—'}</td><td className="px-3">{r.items}</td>
                  <td className="px-3 text-right">{inr(r.gst, 2)}</td><td className="px-3 text-right font-bold">{inr(r.total)}</td><td className="px-3 text-right">{inr(r.paid)}</td>
                  <td className="px-2 text-right">{!r.cancelled && <Button variant="ghost" size="sm" className="text-danger" onClick={() => cancel(r.id)}>Cancel</Button>}</td>
                </tr>
              ))}
            </tbody>
          </table>
          {!rows.length && <p className="py-10 text-center text-sm text-muted-foreground">No purchases in this period.</p>}
        </div>
      </Card>
    </div>
  )
}

// ---------------------------------------------------------------- suppliers

function Suppliers({ suppliers, notify, onChange }: { suppliers: Supplier[]; notify: (m: string) => void; onChange: () => void }) {
  const blank = { id: 0, name: '', phone: '', gstin: '', address: '', due: 0, purchases: 0 }
  const [f, setF] = useState<Supplier>(blank)
  const [pay, setPay] = useState<{ s: Supplier; amount: string; mode: (typeof MODES)[number] } | null>(null)
  const save = async () => {
    try { await v3.saveSupplier(f); notify(`${f.name} saved`); setF(blank); onChange() } catch (err) { notify(String(err)) }
  }
  const doPay = async () => {
    if (!pay) return
    try { await v3.paySupplier(pay.s.id, paise(pay.amount), pay.mode, ''); notify(`Paid ${inr(paise(pay.amount))} to ${pay.s.name}`); setPay(null); onChange() } catch (err) { notify(String(err)) }
  }
  return (
    <div className="flex flex-wrap items-start gap-5">
      <Card className="min-w-0 flex-[999_1_560px] p-4">
        <table className="num w-full text-sm">
          <thead><tr className="bg-muted text-left text-xs text-muted-foreground"><th className="px-3 py-2.5">Supplier</th><th className="px-3">Mobile</th><th className="px-3 text-right">Total bought</th><th className="px-3 text-right">To pay</th><th /></tr></thead>
          <tbody>
            {suppliers.map((s) => (
              <tr key={s.id} className="border-t">
                <td className="px-3 py-2.5 font-semibold">{s.name}{s.gstin && <span className="block text-xs font-normal text-muted-foreground">{s.gstin}</span>}</td>
                <td className="px-3">{s.phone || '—'}</td>
                <td className="px-3 text-right">{inr(s.purchases)}</td>
                <td className={cn('px-3 text-right font-bold', s.due > 0 && 'text-warning')}>{inr(s.due)}</td>
                <td className="px-2 text-right whitespace-nowrap">
                  {s.due > 0 && <Button size="sm" onClick={() => setPay({ s, amount: String(s.due / 100), mode: 'Cash' })}>Pay</Button>}
                  <Button variant="ghost" size="sm" onClick={() => setF(s)}>Edit</Button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
        {!suppliers.length && <p className="py-12 text-center text-sm text-muted-foreground">No suppliers yet. Add your milk, vegetable and grocery suppliers on the right.</p>}
      </Card>
      <aside className="flex w-full max-w-[400px] flex-[1_1_340px] flex-col gap-4">
        {pay && (
          <Card className="flex flex-col gap-3 border-2 border-primary/30 p-5">
            <div className="flex items-center"><h2 className="text-lg font-extrabold">Pay {pay.s.name}</h2><Button variant="ghost" size="icon" className="ml-auto" aria-label="Close" onClick={() => setPay(null)}><X className="size-4" /></Button></div>
            <p className="text-xs text-muted-foreground">Due {inr(pay.s.due)}. Saved as an expense “Supplier payment”.</p>
            <Field label="Amount (₹)"><Input autoFocus inputMode="decimal" value={pay.amount} onChange={(e) => setPay({ ...pay, amount: e.target.value.replace(/[^\d.]/g, '') })} /></Field>
            <Segmented options={MODES} value={pay.mode} onChange={(m) => setPay({ ...pay, mode: m })} />
            <Button onClick={doPay}>Save payment</Button>
          </Card>
        )}
        <Card className="flex flex-col gap-3 p-5">
          <h2 className="flex items-center gap-2 text-lg font-extrabold"><Truck className="size-5" aria-hidden /> {f.id ? 'Edit supplier' : 'Add supplier'}</h2>
          <Field label="Name *"><Input value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} /></Field>
          <Field label="Mobile"><Input inputMode="numeric" value={f.phone} onChange={(e) => setF({ ...f, phone: e.target.value.replace(/\D/g, '').slice(0, 10) })} /></Field>
          <Field label="GSTIN"><Input value={f.gstin} onChange={(e) => setF({ ...f, gstin: e.target.value.toUpperCase() })} /></Field>
          <Field label="Address"><Input value={f.address} onChange={(e) => setF({ ...f, address: e.target.value })} /></Field>
          <Button size="lg" onClick={save}>{f.id ? 'Save changes' : 'Add supplier'}</Button>
          {f.id > 0 && <Button variant="ghost" onClick={() => setF(blank)}>Cancel</Button>}
        </Card>
      </aside>
    </div>
  )
}

// ---------------------------------------------------------------- recipes

function Recipes({ materials, items, notify }: { materials: Material[]; items: Item[]; notify: (m: string) => void }) {
  const menu = items.filter((i) => i.kind === 'menu')
  const [sel, setSel] = useState<Item | null>(null)
  const [rows, setRows] = useState<RecipeRow[]>([])
  const [withRecipe, setWithRecipe] = useState<number[]>([])
  const [q, setQ] = useState('')
  useEffect(() => { v3.recipeItems().then(setWithRecipe).catch(() => {}) }, [])
  useEffect(() => { if (sel) v3.getRecipe(sel.id).then(setRows).catch((e) => notify(String(e))) }, [sel, notify])
  const save = async () => {
    if (!sel) return
    try {
      await v3.saveRecipe(sel.id, rows.filter((r) => r.qty > 0))
      notify(`Recipe for ${sel.name} saved. Every bill now uses up this stock.`)
      v3.recipeItems().then(setWithRecipe)
    } catch (err) {
      notify(String(err))
    }
  }
  const unit = (id: number) => materials.find((m) => m.id === id)?.unit ?? ''
  return (
    <div className="flex flex-wrap items-start gap-5">
      <Card className="min-w-0 flex-[1_1_320px] p-4">
        <Input aria-label="Search menu" placeholder="Search menu item" value={q} onChange={(e) => setQ(e.target.value)} className="mb-3" />
        <div className="flex max-h-[560px] flex-col overflow-y-auto">
          {menu.filter((m) => !q || m.name.toLowerCase().includes(q.toLowerCase())).map((m) => (
            <button key={m.id} onClick={() => setSel(m)} className={cn('flex cursor-pointer items-center rounded-xl px-3 py-2.5 text-left text-sm', sel?.id === m.id ? 'bg-primary-soft font-bold text-primary-soft-foreground' : 'hover:bg-muted')}>
              {m.name}{withRecipe.includes(m.id) && <ChefHat className="ml-auto size-4 text-success" aria-label="Has recipe" />}
            </button>
          ))}
        </div>
      </Card>
      <Card className="min-w-0 flex-[2_1_480px] p-5">
        {!sel ? (
          <div className="flex flex-col items-center gap-2 py-16 text-center text-sm text-muted-foreground"><ChefHat className="size-10" aria-hidden /><p>Pick a menu item to set what one plate uses.</p><p>Example: Cold Coffee = 0.25 l Milk + 20 g Sugar + 1 pcs Ice cream scoop.</p></div>
        ) : (
          <div className="flex flex-col gap-3">
            <h2 className="text-lg font-extrabold">{sel.name} · 1 plate uses</h2>
            {rows.map((r, i) => (
              <div key={r.material_id} className="flex items-center gap-2">
                <span className="flex-1 font-semibold">{materials.find((m) => m.id === r.material_id)?.name}</span>
                <Input inputMode="decimal" className="h-9 w-28" value={String(r.qty)} onChange={(e) => setRows(rows.map((x, j) => (j === i ? { ...x, qty: parseFloat(e.target.value.replace(/[^\d.]/g, '')) || 0 } : x)))} />
                <span className="w-12 text-sm text-muted-foreground">{unit(r.material_id)}</span>
                <Button variant="ghost" size="icon" aria-label="Remove" onClick={() => setRows(rows.filter((_, j) => j !== i))}><Trash2 className="size-4" /></Button>
              </div>
            ))}
            <select value="" onChange={(e) => { const id = Number(e.target.value); if (id && !rows.some((r) => r.material_id === id)) setRows([...rows, { material_id: id, qty: 0 }]) }} className="h-11 rounded-xl bg-muted px-3 text-sm">
              <option value="">+ Add material</option>
              {materials.map((m) => <option key={m.id} value={m.id}>{m.name} ({m.unit})</option>)}
            </select>
            <Button size="lg" onClick={save}>Save recipe</Button>
            {!materials.length && <p className="text-xs text-muted-foreground">Add materials in the Stock tab first.</p>}
          </div>
        )}
      </Card>
    </div>
  )
}

// ---------------------------------------------------------------- stock log

const KIND: Record<string, string> = { purchase: 'Purchase', sale: 'Used in bill', return: 'Bill cancelled', wastage: 'Wastage', adjust: 'Correction', opening: 'Opening', purchase_cancel: 'Purchase cancelled' }

function StockLog({ notify }: { notify: (m: string) => void }) {
  const [range, setRange] = useState<Range>(PRESETS[0].get())
  const [rows, setRows] = useState<StockMove[]>([])
  useEffect(() => { v3.listMoves(range.from, range.to).then(setRows).catch((e) => notify(String(e))) }, [range, notify])
  return (
    <Card className="p-4">
      <div className="mb-3"><DateRange value={range} onChange={setRange} /></div>
      <table className="num w-full text-sm">
        <thead><tr className="bg-muted text-left text-xs text-muted-foreground"><th className="px-3 py-2.5">Time</th><th className="px-3">Material</th><th className="px-3">What</th><th className="px-3 text-right">Change</th><th className="px-3">Ref / note</th><th className="px-3">By</th></tr></thead>
        <tbody>
          {rows.map((r, i) => (
            <tr key={i} className="border-t">
              <td className="px-3 py-2 whitespace-nowrap text-muted-foreground">{new Date(r.at).toLocaleString('en-IN', { day: '2-digit', month: 'short', hour: 'numeric', minute: '2-digit' })}</td>
              <td className="px-3 font-semibold">{r.name}</td>
              <td className="px-3">{KIND[r.kind] ?? r.kind}</td>
              <td className={cn('px-3 text-right font-bold', r.qty < 0 ? 'text-danger' : 'text-success')}>{r.qty > 0 ? '+' : ''}{qtyText(r.qty)} {r.unit}</td>
              <td className="px-3 text-muted-foreground">{[r.reference, r.note].filter(Boolean).join(' · ') || '—'}</td>
              <td className="px-3 text-muted-foreground">{r.user || '—'}</td>
            </tr>
          ))}
        </tbody>
      </table>
      {!rows.length && <p className="py-10 text-center text-sm text-muted-foreground">No stock changes in this period.</p>}
    </Card>
  )
}

