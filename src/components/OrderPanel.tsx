import { ChefHat, ChevronLeft, Minus, Plus, Search, X } from 'lucide-react'
import { useEffect, useMemo, useRef, useState, type KeyboardEvent as ReactKeyboardEvent } from 'react'
import { catColor, type Category, type Item, type PaymentMode } from '../data/sample'
import { computeTotals, v2, type OrderView } from '../lib/api'
import { cn, inr } from '../lib/utils'
import { Badge, Button, Card, Input, Kbd, Segmented } from './ui'

const MODES = ['Cash', 'UPI', 'Card', 'Credit'] as const satisfies readonly PaymentMode[]
const colorOf = (cat: string) => catColor[cat as Category] ?? 'var(--c-indigo)'

type Props = {
  order: OrderView
  items: Item[]
  title: string
  canBill: boolean // room-service orders are billed at check-out
  onChange: (o: OrderView) => void
  onClose: () => void
  onBilled: () => void
  notify: (m: string) => void
}

/** Order screen for a table or room service: pick menu items, send KOT, take payment. */
export function OrderPanel({ order, items, title, canBill, onChange, onClose, onBilled, notify }: Props) {
  const [query, setQuery] = useState('')
  const [cat, setCat] = useState('All')
  const [hi, setHi] = useState(0)
  const [mode, setMode] = useState<PaymentMode>('UPI')
  const [discountRs, setDiscountRs] = useState('')
  const [customer, setCustomer] = useState(order.customer)
  const [phone, setPhone] = useState(order.phone.replace(/^91/, ''))
  const [busy, setBusy] = useState(false)
  const searchRef = useRef<HTMLInputElement>(null)

  useEffect(() => searchRef.current?.focus(), [])

  const menu = useMemo(() => items.filter((i) => i.kind === 'menu'), [items])
  const cats = useMemo(() => ['All', ...Array.from(new Set(menu.map((i) => i.cat)))], [menu])
  const visible = useMemo(() => {
    const q = query.trim().toLowerCase()
    return menu.filter((i) => (cat === 'All' || i.cat === cat) && (!q || i.name.toLowerCase().includes(q) || i.code.toLowerCase().includes(q)))
  }, [menu, query, cat])

  const totals = computeTotals(order.lines.map((l) => ({ price: l.price, qty: l.qty, gst: l.gst })), Math.round((parseFloat(discountRs) || 0) * 100))
  const unsent = order.lines.filter((l) => l.kot_no === null).length

  const run = async <T,>(fn: () => Promise<T>): Promise<T | undefined> => {
    setBusy(true)
    try {
      return await fn()
    } catch (err) {
      notify(String(err))
    } finally {
      setBusy(false)
    }
  }

  const add = (it: Item) =>
    run(async () => {
      onChange(await v2.addOrderItem(order.id, it.id, 1))
      setQuery('')
      setHi(0)
      searchRef.current?.focus()
    })

  const kot = () =>
    run(async () => {
      const k = await v2.sendKot(order.id)
      onChange(await v2.getOrder(order.id))
      notify(k ? `KOT #${k.no} sent to kitchen · ${k.lines.length} items` : 'Nothing new to send')
    })

  const bill = () =>
    run(async () => {
      if (!order.lines.length) return notify('Add an item first')
      const b = await v2.billOrder({ order_id: order.id, mode, discount: totals.discount, customer, phone })
      notify(`${b.no} saved · ${inr(b.total)}${phone.length === 10 ? ' · WhatsApp queued' : ''}`)
      onBilled()
    })

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'F4') { e.preventDefault(); kot() }
      else if (e.key === 'F10' && canBill) { e.preventDefault(); bill() }
      else if (e.key === 'Escape' && !query) onClose()
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  })

  const onSearchKey = (e: ReactKeyboardEvent<HTMLInputElement>) => {
    if (e.key === 'ArrowRight' || e.key === 'ArrowDown') { e.preventDefault(); setHi((h) => Math.min(h + 1, visible.length - 1)) }
    else if (e.key === 'ArrowLeft' || e.key === 'ArrowUp') { e.preventDefault(); setHi((h) => Math.max(h - 1, 0)) }
    else if (e.key === 'Enter' && query.trim() && visible[hi]) { e.preventDefault(); add(visible[hi]) }
    else if (e.key === 'Escape') setQuery('')
  }

  return (
    <div className="flex flex-wrap items-start gap-6">
      <section className="animate-pop flex min-w-0 flex-[999_1_560px] flex-col gap-4">
        <div className="flex flex-wrap items-center gap-3">
          <Button variant="ghost" size="sm" onClick={onClose} className="-ml-2">
            <ChevronLeft className="size-4" aria-hidden /> Back
          </Button>
          <h1 className="text-[30px] leading-tight font-extrabold tracking-[-0.035em]">{title}</h1>
          <span className="text-sm font-semibold text-muted-foreground">Opened {new Date(order.opened_at).toLocaleTimeString('en-IN', { hour: 'numeric', minute: '2-digit' })}</span>
        </div>
        <div className="relative">
          <Search className="pointer-events-none absolute top-1/2 left-5 size-5 -translate-y-1/2 text-muted-foreground" aria-hidden />
          <input
            ref={searchRef}
            value={query}
            onChange={(e) => { setQuery(e.target.value); setHi(0) }}
            onKeyDown={onSearchKey}
            aria-label="Search menu"
            placeholder="Search menu by name or code…"
            className="h-14 w-full rounded-2xl bg-card pr-28 pl-14 text-base font-medium shadow-soft placeholder:text-muted-foreground focus:ring-4 focus:ring-primary/25 focus:outline-none"
            autoComplete="off"
          />
          <span className="absolute top-1/2 right-4 flex -translate-y-1/2 gap-1.5"><Kbd>Enter to add</Kbd></span>
        </div>
        <div className="flex flex-wrap gap-2">
          {cats.map((c) => (
            <button
              key={c}
              onClick={() => { setCat(c); setHi(0) }}
              className={cn('flex h-9 cursor-pointer items-center gap-2 rounded-full px-4 text-[13px] font-semibold', c === cat ? 'bg-foreground text-background' : 'bg-card text-muted-foreground shadow-soft hover:text-foreground')}
            >
              {c !== 'All' && <span className="size-2 rounded-full" style={{ background: colorOf(c) }} />}
              {c}
            </button>
          ))}
        </div>
        <div className="grid grid-cols-[repeat(auto-fill,minmax(160px,1fr))] gap-3">
          {visible.map((it, i) => (
            <button
              key={it.id}
              disabled={busy}
              onClick={() => add(it)}
              onMouseEnter={() => setHi(i)}
              className={cn('flex cursor-pointer flex-col items-start gap-2 rounded-2xl bg-card p-3.5 text-left shadow-soft transition-transform hover:-translate-y-0.5', i === hi && query && 'ring-4 ring-primary/40')}
            >
              <div className="flex w-full items-center gap-2">
                <span className="size-2.5 shrink-0 rounded-full" style={{ background: colorOf(it.cat) }} />
                <span className={cn('ml-auto flex size-4 items-center justify-center rounded-[4px] border-2', it.veg === false ? 'border-danger' : 'border-success')} aria-label={it.veg === false ? 'Non-veg' : 'Veg'}>
                  <span className={cn('size-1.5 rounded-full', it.veg === false ? 'bg-danger' : 'bg-success')} />
                </span>
              </div>
              <span className="line-clamp-2 min-h-[40px] text-[15px] leading-5 font-semibold">{it.name}</span>
              <span className="num text-[15px] font-bold">{inr(it.price)}</span>
            </button>
          ))}
          {!visible.length && <p className="col-span-full py-10 text-center text-sm text-muted-foreground">No menu item matches “{query}”.</p>}
        </div>
      </section>

      <aside aria-label="Order" className="animate-pop sticky top-24 flex max-w-[430px] min-w-0 flex-[1_1_360px]">
        <Card className="flex w-full flex-col p-6">
          <div className="flex items-center gap-2">
            <h2 className="text-xl font-extrabold tracking-tight">Order</h2>
            {unsent > 0 && <Badge tone="warning">{unsent} not sent</Badge>}
            <span className="ml-auto rounded-full bg-muted px-3 py-1 text-xs font-semibold text-muted-foreground">{totals.count} items</span>
          </div>
          <ul className="mt-3 flex max-h-[320px] flex-col overflow-y-auto">
            {order.lines.map((l) => (
              <li key={l.id} className="flex items-center gap-3 border-b py-3 last:border-0">
                <div className="min-w-0 flex-1">
                  <p className="truncate text-sm font-semibold">{l.name}</p>
                  <p className="flex items-center gap-1.5 text-xs text-muted-foreground">
                    {inr(l.price)}
                    {l.kot_no !== null ? <Badge tone="success" className="px-1.5 py-0 text-[10px]">KOT {l.kot_no}</Badge> : <Badge tone="warning" className="px-1.5 py-0 text-[10px]">New</Badge>}
                    {l.source === 'qr' && <Badge tone="primary" className="px-1.5 py-0 text-[10px]">QR</Badge>}
                    {l.note && <span className="truncate">· {l.note}</span>}
                  </p>
                </div>
                <div className="flex items-center gap-1 rounded-full bg-muted p-0.5">
                  <button aria-label={`Decrease ${l.name}`} disabled={busy} onClick={() => run(async () => onChange(await v2.setLineQty(l.id, l.kot_no !== null ? 0 : l.qty - 1)))} className="flex size-7 cursor-pointer items-center justify-center rounded-full hover:bg-card" title={l.kot_no !== null ? 'Cancel this sent item' : undefined}>
                    {l.qty === 1 || l.kot_no !== null ? <X className="size-3.5" /> : <Minus className="size-3.5" />}
                  </button>
                  <span className="num w-6 text-center text-sm font-bold">{l.qty}</span>
                  <button aria-label={`Increase ${l.name}`} disabled={busy} onClick={() => run(async () => onChange(l.kot_no !== null ? await v2.addOrderItem(order.id, l.item_id, 1, l.note) : await v2.setLineQty(l.id, l.qty + 1)))} className="flex size-7 cursor-pointer items-center justify-center rounded-full hover:bg-card">
                    <Plus className="size-3.5" />
                  </button>
                </div>
                <span className="num w-[72px] text-right text-sm font-bold">{inr(l.price * l.qty)}</span>
              </li>
            ))}
            {!order.lines.length && <li className="py-10 text-center text-sm text-muted-foreground">No items yet. Pick from the menu.</li>}
          </ul>

          <Button size="lg" variant="secondary" disabled={busy || !unsent} onClick={kot} className="mt-4 w-full">
            <ChefHat className="size-5" aria-hidden /> Send KOT to kitchen <Kbd className="bg-card">F4</Kbd>
          </Button>

          {canBill && (
            <>
              <div className="mt-4 grid grid-cols-2 gap-2">
                <Input aria-label="Customer name" placeholder="Customer name" value={customer} onChange={(e) => setCustomer(e.target.value)} />
                <Input aria-label="WhatsApp number" placeholder="WhatsApp no." inputMode="numeric" value={phone} onChange={(e) => setPhone(e.target.value.replace(/\D/g, '').slice(0, 10))} />
              </div>
              <div className="mt-3 flex flex-col gap-2 rounded-2xl bg-muted p-4 text-sm">
                <Row label="Subtotal" value={inr(totals.sub, 2)} />
                <div className="flex items-center">
                  <label htmlFor="odisc">Discount</label>
                  <input id="odisc" inputMode="decimal" value={discountRs} onChange={(e) => setDiscountRs(e.target.value.replace(/[^\d.]/g, ''))} placeholder="₹ 0" className="num ml-auto h-8 w-24 rounded-lg bg-card px-2.5 text-right font-semibold focus:ring-4 focus:ring-primary/25 focus:outline-none" />
                </div>
                <Row label="GST" value={inr(totals.gst, 2)} />
              </div>
              <div className="mt-4 flex items-baseline">
                <span className="text-[15px] font-semibold text-muted-foreground">Total</span>
                <span className="num ml-auto text-[40px] leading-none font-extrabold tracking-[-0.04em]">{inr(totals.total)}</span>
              </div>
              <Segmented options={MODES} value={mode} onChange={setMode} className="mt-4" />
              <Button size="lg" disabled={busy || !order.lines.length} onClick={bill} className="mt-4 w-full">
                Settle {inr(totals.total)} <Kbd className="bg-white/20 text-white">F10</Kbd>
              </Button>
              <p className="mt-2 text-center text-xs text-muted-foreground">{phone.length === 10 ? 'Final bill will be sent on WhatsApp.' : 'Add a WhatsApp number to send the bill.'}</p>
            </>
          )}
          {!canBill && <p className="mt-3 text-center text-xs text-muted-foreground">Room service is added to the room bill at check-out.</p>}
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
