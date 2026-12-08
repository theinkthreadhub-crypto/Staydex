import { Minus, Plus, QrCode, Search, ShoppingBag, X } from 'lucide-react'
import { useEffect, useMemo, useRef, useState, type KeyboardEvent as ReactKeyboardEvent } from 'react'
import { Button, Card, Input, Kbd, Segmented } from '../components/ui'
import { catColor, type Category, type Item, type PaymentMode } from '../data/sample'
import { api, computeTotals } from '../lib/api'
import { cn, inr } from '../lib/utils'

const colorOf = (cat: string) => catColor[cat as Category] ?? 'var(--c-indigo)'

type Line = { item: Item; qty: number }

type Props = {
  items: Item[]
  nextNo: string
  online: boolean
  focusSignal: number
  onSaved: () => Promise<void>
  notify: (msg: string) => void
}

const MODES = ['Cash', 'UPI', 'Card', 'Credit'] as const satisfies readonly PaymentMode[]

export function Billing({ items, nextNo, online, focusSignal, onSaved, notify }: Props) {
  const [lines, setLines] = useState<Line[]>([])
  const [saving, setSaving] = useState(false)
  const [query, setQuery] = useState('')
  const [cat, setCat] = useState('All')
  const [phone, setPhone] = useState('')
  const categories = useMemo(() => ['All', ...Array.from(new Set(items.map((i) => i.cat)))], [items])
  const [hi, setHi] = useState(0)
  const [customer, setCustomer] = useState('Walk-in Customer')
  const [discountRs, setDiscountRs] = useState('')
  const [mode, setMode] = useState<PaymentMode>('UPI')
  const searchRef = useRef<HTMLInputElement>(null)
  const discountRef = useRef<HTMLInputElement>(null)
  const customerRef = useRef<HTMLInputElement>(null)

  useEffect(() => {
    searchRef.current?.focus()
  }, [focusSignal])

  const visible = useMemo(() => {
    const q = query.trim().toLowerCase()
    return items.filter(
      (i) => (cat === 'All' || i.cat === cat) && (!q || i.name.toLowerCase().includes(q) || i.code.toLowerCase().includes(q)),
    )
  }, [items, query, cat])

  // Totals — all in integer paise to avoid rounding errors
  const totals = useMemo(
    () => computeTotals(lines.map((l) => ({ price: l.item.price, qty: l.qty, gst: l.item.gst })), Math.round((parseFloat(discountRs) || 0) * 100)),
    [lines, discountRs],
  )

  const qtyOf = (id: number) => lines.find((l) => l.item.id === id)?.qty ?? 0

  const add = (item: Item) => {
    setLines((ls) => {
      const found = ls.find((l) => l.item.id === item.id)
      return found ? ls.map((l) => (l.item.id === item.id ? { ...l, qty: l.qty + 1 } : l)) : [...ls, { item, qty: 1 }]
    })
    setQuery('')
    setHi(0)
    searchRef.current?.focus()
  }

  const changeQty = (id: number, d: number) =>
    setLines((ls) => ls.flatMap((l) => (l.item.id !== id ? [l] : l.qty + d <= 0 ? [] : [{ ...l, qty: l.qty + d }])))

  const save = async () => {
    if (!lines.length) return notify('Add an item first')
    if (saving) return
    setSaving(true)
    try {
      const bill = await api.saveBill({
        customer,
        phone,
        mode,
        discount: totals.discount,
        lines: lines.map((l) => ({ item_id: l.item.id, qty: l.qty })),
      })
      notify(`${bill.no} saved · ${inr(bill.total)}${phone.length === 10 ? ' · WhatsApp queued' : ''}`)
      setLines([])
      setDiscountRs('')
      setCustomer('Walk-in Customer')
      setPhone('')
      await onSaved()
    } catch (err) {
      notify(`Couldn't save: ${String(err)}`)
    } finally {
      setSaving(false)
      searchRef.current?.focus()
    }
  }

  // Billing shortcuts
  const saveRef = useRef(save)
  useEffect(() => {
    saveRef.current = save
  })
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'F10') { e.preventDefault(); saveRef.current() }
      else if (e.key === 'F3') { e.preventDefault(); customerRef.current?.select() }
      else if (e.key === 'F6') { e.preventDefault(); discountRef.current?.select() }
      else if (e.key === 'F8') { e.preventDefault(); notify('Bill put on hold (demo)') }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [notify])

  const onSearchKey = (e: ReactKeyboardEvent<HTMLInputElement>) => {
    if (e.key === 'ArrowRight' || e.key === 'ArrowDown') { e.preventDefault(); setHi((h) => Math.min(h + 1, visible.length - 1)) }
    else if (e.key === 'ArrowLeft' || e.key === 'ArrowUp') { e.preventDefault(); setHi((h) => Math.max(h - 1, 0)) }
    else if (e.key === 'Enter' && query.trim() && visible[hi]) { e.preventDefault(); add(visible[hi]) }
    else if (e.key === 'Escape') setQuery('')
  }

  return (
    <div className="flex flex-wrap items-start gap-6">
      {/* -------- Left: items -------- */}
      <section className="animate-pop flex min-w-0 flex-[999_1_560px] flex-col gap-5">
        <div className="flex flex-wrap items-end gap-4">
          <div>
            <p className="text-sm font-semibold text-muted-foreground">{nextNo} · {new Date().toLocaleDateString('en-IN', { day: '2-digit', month: 'short', year: 'numeric' })}</p>
            <h1 className="mt-1 text-[34px] leading-tight font-extrabold tracking-[-0.035em]">New Bill</h1>
          </div>
          <p className="ml-auto text-[13px] font-semibold text-muted-foreground">
            {online ? 'Online — syncing instantly' : 'Offline — will sync automatically'}
          </p>
        </div>

        <div className="relative">
          <Search className="pointer-events-none absolute top-1/2 left-5 size-5 -translate-y-1/2 text-muted-foreground" aria-hidden />
          <input
            ref={searchRef}
            value={query}
            onChange={(e) => { setQuery(e.target.value); setHi(0) }}
            onKeyDown={onSearchKey}
            aria-label="Item search"
            placeholder="Item name, code or barcode…"
            className="h-14 w-full rounded-2xl bg-card pr-28 pl-14 text-base font-medium shadow-soft placeholder:text-muted-foreground focus:ring-4 focus:ring-primary/25 focus:outline-none"
            autoComplete="off"
          />
          <span className="absolute top-1/2 right-4 flex -translate-y-1/2 gap-1.5">
            <Kbd>F2</Kbd><Kbd>Enter to add</Kbd>
          </span>
        </div>

        <div className="flex flex-wrap gap-2">
          {categories.map((c) => (
            <button
              key={c}
              onClick={() => { setCat(c); setHi(0) }}
              className={cn(
                'flex h-9 cursor-pointer items-center gap-2 rounded-full px-4 text-[13px] font-semibold transition-all',
                c === cat ? 'bg-foreground text-background' : 'bg-card text-muted-foreground shadow-soft hover:text-foreground',
              )}
            >
              {c !== 'All' && <span className="size-2 rounded-full" style={{ background: colorOf(c) }} />}
              {c}
            </button>
          ))}
        </div>

        <div className="grid grid-cols-[repeat(auto-fill,minmax(180px,1fr))] gap-4">
          {visible.map((it, i) => {
            const inCart = qtyOf(it.id)
            return (
              <button
                key={it.id}
                onClick={() => add(it)}
                onMouseEnter={() => setHi(i)}
                className={cn(
                  'group relative flex cursor-pointer flex-col items-start gap-3 rounded-3xl bg-card p-4 text-left shadow-soft transition-all duration-200 hover:-translate-y-0.5',
                  i === hi && query && 'ring-4 ring-primary/40',
                )}
              >
                <span className="flex size-12 items-center justify-center rounded-2xl text-base font-extrabold text-white" style={{ background: colorOf(it.cat) }}>
                  {it.name.split(' ').map((w) => w[0]).slice(0, 2).join('')}
                </span>
                <div className="w-full">
                  <p className="line-clamp-2 min-h-[40px] text-[15px] leading-5 font-semibold">{it.name}</p>
                  <div className="mt-2 flex items-center">
                    <span className="num text-[15px] font-bold">{inr(it.price)}</span>
                    <span className={cn('ml-auto text-xs font-semibold', it.stock <= 6 ? 'text-danger' : 'text-muted-foreground')}>
                      {it.stock <= 6 ? `Only ${it.stock} left` : `${it.stock} in stock`}
                    </span>
                  </div>
                </div>
                {inCart > 0 && (
                  <span className="absolute top-3 right-3 flex size-7 items-center justify-center rounded-full bg-primary text-[13px] font-bold text-white">{inCart}</span>
                )}
              </button>
            )
          })}
          {visible.length === 0 && (
            <div className="col-span-full rounded-3xl bg-card p-10 text-center shadow-soft">
              <p className="text-base font-semibold">No item matches “{query}”</p>
              <p className="mt-1 text-sm text-muted-foreground">Check the spelling or add a new item</p>
            </div>
          )}
        </div>
      </section>

      {/* -------- Right: bill -------- */}
      <aside aria-label="Current bill" className="animate-pop sticky top-24 flex max-w-[430px] min-w-0 flex-[1_1_360px] [animation-delay:80ms]">
        <Card className="flex w-full flex-col p-6">
          <div className="flex items-center gap-2">
            <h2 className="text-xl font-extrabold tracking-tight">Current bill</h2>
            <span className="ml-auto rounded-full bg-muted px-3 py-1 text-xs font-semibold text-muted-foreground">{totals.count} items</span>
          </div>

          <label className="mt-4 flex flex-col gap-1.5">
            <span className="text-xs font-semibold text-muted-foreground">Customer · F3</span>
            <Input ref={customerRef} value={customer} onChange={(e) => setCustomer(e.target.value)} className="font-semibold" />
          </label>
          <label className="mt-2 flex flex-col gap-1.5">
            <span className="text-xs font-semibold text-muted-foreground">WhatsApp number for the bill (optional)</span>
            <Input value={phone} inputMode="numeric" placeholder="10-digit mobile" onChange={(e) => setPhone(e.target.value.replace(/\D/g, '').slice(0, 10))} />
          </label>

          <ul className="mt-4 flex max-h-[300px] flex-col overflow-y-auto">
            {lines.map((l) => (
              <li key={l.item.id} className="flex items-center gap-3 border-b py-3 last:border-0">
                <div className="min-w-0 flex-1">
                  <p className="truncate text-sm font-semibold">{l.item.name}</p>
                  <p className="num text-xs text-muted-foreground">{inr(l.item.price, 2)} · GST {l.item.gst}%</p>
                </div>
                <div className="flex items-center gap-1 rounded-full bg-muted p-0.5">
                  <button aria-label={`Decrease ${l.item.name}`} onClick={() => changeQty(l.item.id, -1)} className="flex size-7 cursor-pointer items-center justify-center rounded-full hover:bg-card">
                    {l.qty === 1 ? <X className="size-3.5" /> : <Minus className="size-3.5" />}
                  </button>
                  <span className="num w-6 text-center text-sm font-bold">{l.qty}</span>
                  <button aria-label={`Increase ${l.item.name}`} onClick={() => changeQty(l.item.id, 1)} className="flex size-7 cursor-pointer items-center justify-center rounded-full hover:bg-card">
                    <Plus className="size-3.5" />
                  </button>
                </div>
                <span className="num w-[84px] text-right text-sm font-bold">{inr(l.item.price * l.qty)}</span>
              </li>
            ))}
            {lines.length === 0 && (
              <li className="flex flex-col items-center gap-2 py-10 text-center">
                <span className="flex size-14 items-center justify-center rounded-full bg-muted"><ShoppingBag className="size-6 text-muted-foreground" aria-hidden /></span>
                <p className="text-sm font-semibold">Bill is empty</p>
                <p className="text-xs text-muted-foreground">Click an item or press F2</p>
              </li>
            )}
          </ul>

          <div className="mt-4 flex flex-col gap-2.5 rounded-2xl bg-muted p-4 text-sm">
            <Row label="Subtotal" value={inr(totals.sub, 2)} />
            <div className="flex items-center">
              <label htmlFor="disc">Discount · F6</label>
              <div className="relative ml-auto w-24">
                <span className="absolute top-1/2 left-2.5 -translate-y-1/2 text-muted-foreground">₹</span>
                <input id="disc" ref={discountRef} inputMode="decimal" value={discountRs} onChange={(e) => setDiscountRs(e.target.value.replace(/[^\d.]/g, ''))} placeholder="0" className="num h-8 w-full rounded-lg bg-card pr-2.5 pl-6 text-right font-semibold focus:ring-4 focus:ring-primary/25 focus:outline-none" />
              </div>
            </div>
            <Row label="GST (CGST + SGST)" value={inr(totals.gst, 2)} />
            <Row label="Round off" value={`${totals.roundOff < 0 ? '− ' : ''}${inr(Math.abs(totals.roundOff), 2)}`} />
          </div>

          <div className="mt-5 flex items-baseline">
            <span className="text-[15px] font-semibold text-muted-foreground">Total</span>
            <span className="num ml-auto text-[44px] leading-none font-extrabold tracking-[-0.04em]">{inr(totals.total)}</span>
          </div>

          <Segmented options={MODES} value={mode} onChange={setMode} className="mt-5" />
          {mode === 'UPI' && lines.length > 0 && (
            <div className="mt-3 flex items-center gap-3 rounded-2xl bg-primary-soft p-3 text-[13px] font-medium text-primary-soft-foreground">
              <QrCode className="size-8 shrink-0" aria-hidden /> Customer scans the QR — {inr(totals.total)} is filled in automatically.
            </div>
          )}
          {mode === 'Credit' && lines.length > 0 && (
            <div className="mt-3 rounded-2xl bg-warning-soft p-3 text-[13px] font-medium text-warning">This amount will be added to {customer || 'the customer'}'s credit account.</div>
          )}

          <Button size="lg" onClick={save} disabled={saving} className="mt-5 w-full">
            Charge {inr(totals.total)} <Kbd className="bg-white/20 text-white">F10</Kbd>
          </Button>
          <div className="mt-2 grid grid-cols-2 gap-2">
            <Button variant="secondary" onClick={() => notify('Bill put on hold (demo)')}>Hold · F8</Button>
            <Button variant="secondary" onClick={() => notify('WhatsApp bill link ready (demo)')}>WhatsApp</Button>
          </div>
        </Card>
      </aside>
    </div>
  )
}

function Row({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex">
      <span>{label}</span>
      <span className="num ml-auto font-semibold">{value}</span>
    </div>
  )
}
