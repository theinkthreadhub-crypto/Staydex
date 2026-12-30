import { BedDouble, ChefHat, Clock, Minus, Plus, Printer, QrCode, Search, ShoppingBag, X } from 'lucide-react'
import { useEffect, useMemo, useRef, useState, type KeyboardEvent as ReactKeyboardEvent } from 'react'
import { FinishDialog } from '../components/FinishDialog'
import { OptionPicker } from '../components/OptionPicker'
import { RoomPicker } from '../components/RoomPicker'
import { fromPrice, needsPick, optsKey, parseOpts, splitName, useExtras } from '../lib/extras'
import { OrderPanel } from '../components/OrderPanel'
import { CustomerHint, DiscountInput, discountPaise, newPay, noDiscount, payPayload, PayBox, PointsToggle, usablePoints, useCustomerLookup, type Discount, type PayState } from '../components/PayBox'
import { Button, Card, Input, Kbd, Segmented } from '../components/ui'
import { catColor, type Category, type Item } from '../data/sample'
import { computeTotals, isDesktop, v2, v3, type Customer, type OrderView, type RunningView, type Settings } from '../lib/api'
import { RunningStrip, runningChanged, runningTitle } from '../components/RunningStrip'
import { QtyInput } from '../components/QtyInput'
import { printBill } from '../lib/print'
import { play } from '../lib/sound'
import { cn, inr } from '../lib/utils'
import type { Go } from '../lib/nav'
import { useFeatures, usePerms } from '../lib/perms'
import { PRESETS } from '../components/DateRange'

const colorOf = (cat: string) => catColor[cat as Category] ?? 'var(--c-indigo)'

/** `item` carries the name and price with the chosen size / add-ons; `opts` = their ids. */
type Line = { item: Item; qty: number; opts?: number[] }
const keyOf = (l: { item: Item; opts?: number[] }) => `${l.item.id}|${optsKey(l.opts)}`
const lineIn = (l: Line, qty = l.qty) => ({ item_id: l.item.id, qty, opts: l.opts ?? [] })

type Props = {
  items: Item[]
  nextNo: string
  online: boolean
  focusSignal: number
  horeca: boolean
  settings: Settings
  openOrder: RunningView | null
  onTableOpened: () => void
  onSaved: () => Promise<void>
  notify: (msg: string) => void
  /** load this saved bill for editing */
  editNo?: string | null
  go?: Go
}

export function Billing({ items, nextNo, online, focusSignal, horeca, settings, openOrder, onTableOpened, onSaved, notify, editNo, go }: Props) {
  const [editing, setEditing] = useState<{ no: string; reason: string } | null>(null)
  const [lines, setLines] = useState<Line[]>([])
  const [saving, setSaving] = useState(false)
  const [query, setQuery] = useState('')
  const [cat, setCat] = useState('All')
  const [phone, setPhone] = useState('')
  const categories = useMemo(() => ['All', ...Array.from(new Set(items.map((i) => i.cat)))], [items])
  const [hi, setHi] = useState(0)
  const [customer, setCustomer] = useState('')
  const [discount, setDiscount] = useState<Discount>(noDiscount)
  const [pay, setPay] = useState<PayState>(newPay('UPI'))
  const [channel, setChannel] = useState<'Counter' | 'Zomato' | 'Swiggy'>('Counter')
  const todayIso = () => { const d = new Date(); return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}` }
  const [billDay, setBillDay] = useState(todayIso())
  const canPerm = usePerms()
  const has = useFeatures()
  const [lastNo, setLastNo] = useState<string | null>(null)
  const [open, setOpen] = useState<{ order: OrderView; title: string } | null>(null)
  const searchRef = useRef<HTMLInputElement>(null)
  const discountRef = useRef<HTMLInputElement>(null)
  const customerRef = useRef<HTMLInputElement>(null)
  const known = useCustomerLookup(phone, customer, setCustomer)
  // quantities already sent to the kitchen for this counter bill (line key → qty)
  const [sent, setSent] = useState<Record<string, number>>({})
  const extras = useExtras()
  const [picking, setPicking] = useState<Item | null>(null)
  // hotel: post this counter bill to a guest's room instead of taking money now
  const [toRoom, setToRoom] = useState(false)
  const hotel = settings.edition === 'hotel'
  const [finish, setFinish] = useState<{ wa: boolean; kot: boolean; print: boolean } | null>(null)
  const [suggest, setSuggest] = useState<Customer[]>([])
  useEffect(() => {
    const q = customer.trim()
    if (!isDesktop || q.length < 2 || q === 'Walk-in Customer') { setSuggest([]); return }
    const t = setTimeout(() => v3.listCustomers(q, 8).then(setSuggest).catch(() => {}), 200)
    return () => clearTimeout(t)
  }, [customer])
  const unsent = lines.map((l) => lineIn(l, l.qty - (sent[keyOf(l)] ?? 0))).filter((l) => l.qty > 0)
  const sendKot = async (quiet = false) => {
    if (!unsent.length) { if (!quiet) notify('Nothing new to send to the kitchen'); return true }
    try {
      const no = await v3.counterKot(unsent, customer, true)
      kotNoRef.current = no
      setSent(Object.fromEntries(lines.map((l) => [keyOf(l), l.qty])))
      // KOT / F4 on the counter: the order now runs (shows in Running) until it is billed, like a table
      if (!quiet && !editing) {
        const o = await v3.openCounterOrder(customer, phone, lines.map((l) => lineIn(l)), lines.map((l) => lineIn(l)), no)
        setLines([]); setSent({}); setDiscount(noDiscount); setCustomer(''); setPhone(''); kotNoRef.current = null
        setOpen({ order: o, title: /^Counter\b/.test(o.customer) ? o.customer : `Counter · ${o.customer}` })
        runningChanged()
        notify(`KOT #${no} sent · ${o.customer} is running until billed`)
        return true
      }
      notify(`KOT #${no} sent to kitchen`)
      return true
    } catch (err) {
      notify(String(err).replace(/^Error: /, ''))
      return !String(err).includes('Nothing new')
    }
  }
  const remember = (k: string, d: boolean) => { try { const v = localStorage.getItem(`setu.finish.${k}`); return v === null ? d : v === '1' } catch { return d } }
  const keep = (k: string, v: boolean) => { try { localStorage.setItem(`setu.finish.${k}`, v ? '1' : '0') } catch { /* private mode */ } }

  useEffect(() => {
    searchRef.current?.focus()
  }, [focusSignal])


  const visible = useMemo(() => {
    const q = query.trim().toLowerCase()
    return items.filter((i) => (cat === 'All' || i.cat === cat) && (!q || i.name.toLowerCase().includes(q) || i.code.toLowerCase().includes(q)))
  }, [items, query, cat])

  const priced = lines.map((l) => ({ price: l.item.price, qty: l.qty, gst: l.item.gst }))
  const sub = priced.reduce((s, l) => s + l.price * l.qty, 0)
  const manualOff = discountPaise(discount, sub)
  // loyalty points used on this bill (1 point = ₹1); the PC checks the balance again
  const [usePts, setUsePts] = useState(false)
  const points = editing || channel !== 'Counter' ? 0 : usablePoints(settings, known, sub - manualOff)
  const redeem = usePts ? points : 0
  useEffect(() => { setUsePts(false) }, [phone])
  const totals = computeTotals(priced, manualOff + redeem * 100)

  const qtyOf = (id: number) => lines.filter((l) => l.item.id === id).reduce((s, l) => s + l.qty, 0)

  // an item with sizes or add-ons opens the picker first
  const add = (item: Item) => (needsPick(extras, item.id) ? setPicking(item) : put(item, []))
  const put = (item: Item, opts: number[]) => {
    const k = keyOf({ item, opts })
    setLines((ls) => {
      const found = ls.find((l) => keyOf(l) === k)
      return found ? ls.map((l) => (keyOf(l) === k ? { ...l, qty: l.qty + 1 } : l)) : [...ls, { item, qty: 1, opts }]
    })
    setQuery('')
    setHi(0)
    searchRef.current?.focus()
  }

  const changeQty = (key: string, d: number) =>
    setLines((ls) => ls.flatMap((l) => (keyOf(l) !== key ? [l] : l.qty + d <= 0 ? [] : [{ ...l, qty: l.qty + d }])))
  /** Quantity typed in the box: any number; 0 removes the line */
  const setQty = (key: string, n: number) => setLines((ls) => ls.flatMap((l) => (keyOf(l) !== key ? [l] : n <= 0 ? [] : [{ ...l, qty: n }])))

  const print = (no: string) => printBill(no, settings).catch((err) => notify(`Saved, but printing failed: ${String(err).replace(/^Error: /, '')}`))

  // Charge: first ask what to do with this bill (WhatsApp, KOT, print)
  const save = async () => {
    if (editing) return saveEdit()
    if (!lines.length) return notify('Add an item first')
    if (saving) return
    const p = channel === 'Counter' ? payPayload(pay, totals.total) : { mode: 'Credit' as const, split: [], error: '' }
    if (p.error) return notify(p.error)
    if (!finish) {
      setFinish({ wa: phone.length === 10 && remember('wa', true), kot: horeca && unsent.length > 0 && remember('kot', true), print: remember('print', settings.print_auto_bill === '1') })
      return
    }
    const choice = finish
    keep('wa', choice.wa); keep('print', choice.print); if (horeca && unsent.length) keep('kot', choice.kot)
    setFinish(null)
    setSaving(true)
    try {
      if (choice.kot && unsent.length) await sendKot(true)
      const bill = await v3.saveBill({ customer, phone, whatsapp: choice.wa, mode: p.mode, split: p.split, discount: Math.max(0, totals.discount - redeem * 100), redeem, channel: channel === 'Counter' ? '' : channel.toLowerCase(), day: billDay === todayIso() ? undefined : billDay, lines: lines.map((l) => lineIn(l)) })
      notify(`${bill.no} saved · ${inr(bill.total)}${bill.token ? ` · Token ${bill.token}` : ''}${channel !== 'Counter' ? ` · ${channel} order` : ''}${choice.wa && phone.length === 10 ? ' · bill sent on WhatsApp' : ''}`)
      play('success')
      setChannel('Counter')
      setLastNo(bill.no)
      if (choice.print && isDesktop) print(bill.no)
      setSent({})
      setLines([])
      setDiscount(noDiscount)
      setUsePts(false)
      setCustomer('')
      setPhone('')
      setPay(newPay(pay.split ? 'UPI' : pay.mode))
      await onSaved()
    } catch (err) {
      notify(`Couldn't save: ${String(err)}`)
    } finally {
      setSaving(false)
      searchRef.current?.focus()
    }
  }

  // Edit a saved bill: load its items, customer, discount and payment into the cart
  useEffect(() => {
    if (!editNo) return
    v3.billDetail(editNo).then((d) => {
      if (d.cancelled) return notify(`${editNo} is cancelled and cannot be edited`)
      setLines(d.lines.map((l) => {
        const it = items.find((x) => x.id === l.item_id)
        const base: Item = it ?? { id: l.item_id, code: '', name: l.name, hsn: '', price: l.price, gst: l.gst, stock: 0, cat: 'Main Course', kind: 'service', track_stock: false }
        return { item: { ...base, name: l.name, price: l.price, gst: l.gst }, qty: l.qty, opts: parseOpts(l.opts) }
      }).reduce<Line[]>((acc, l) => { const f = acc.find((x) => keyOf(x) === keyOf(l)); if (f) f.qty += l.qty; else acc.push(l); return acc }, []))
      setCustomer(d.customer === 'Walk-in Customer' ? '' : d.customer)
      setPhone(d.phone.replace(/^91(?=\d{10}$)/, ''))
      setDiscount(d.discount ? { kind: '₹', value: String(d.discount / 100) } : noDiscount)
      const parts = d.payments
      if (parts.length > 1) setPay({ mode: parts[0][0] as PayState['mode'], split: true, parts: parts.map(([m, a]) => ({ mode: m as PayState['mode'], amount: String(a / 100) })) })
      else setPay(newPay((parts[0]?.[0] ?? 'Cash') as PayState['mode']))
      setSent(Object.fromEntries(d.lines.map((l) => [`${l.item_id}|${optsKey(parseOpts(l.opts))}`, 9999])))
      setEditing({ no: editNo, reason: '' })
    }).catch((e) => notify(String(e)))
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [editNo])

  const saveEdit = async () => {
    if (!editing) return
    if (!lines.length) return notify('Add an item, or cancel the bill from the bill register')
    const p = payPayload(pay, totals.total)
    if (p.error) return notify(p.error)
    if (editing.reason.trim().length < 3) return notify('Write why the bill is being changed')
    setSaving(true)
    try {
      const bill = await v3.editBill({ no: editing.no, customer, phone, mode: p.mode, split: p.split, discount: totals.discount, reason: editing.reason, lines: lines.map((l) => lineIn(l)) })
      notify(`${bill.no} updated · ${inr(bill.total)}`)
      setLastNo(bill.no)
      if (settings.print_auto_bill === '1' && isDesktop) print(bill.no)
      stopEdit()
      await onSaved()
    } catch (err) {
      notify(String(err).replace(/^Error: /, ''))
    } finally {
      setSaving(false)
    }
  }
  const stopEdit = () => {
    setEditing(null); setLines([]); setSent({}); setDiscount(noDiscount); setCustomer(''); setPhone(''); setPay(newPay('UPI'))
  }

  useEffect(() => {
    if (!openOrder) return
    openRunning(openOrder).finally(onTableOpened)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [openOrder])

  const openRunning = async (r: RunningView) => {
    try {
      setOpen({ order: await v2.getOrder(r.order_id), title: runningTitle(r) })
    } catch (err) {
      notify(String(err))
    }
  }

  // Counter customer who will order more: keep the bill running (like a table) and bill it later
  const [keeping, setKeeping] = useState(false)
  const kotNoRef = useRef<number | null>(null)
  const keepRunning = async () => {
    if (!lines.length) return notify('Add an item first')
    if (keeping) return
    setKeeping(true)
    try {
      const sentLines = lines.map((l) => lineIn(l, Math.min(l.qty, sent[keyOf(l)] ?? 0))).filter((l) => l.qty > 0)
      const o = await v3.openCounterOrder(customer, phone, lines.map((l) => lineIn(l)), sentLines, kotNoRef.current)
      notify(`${o.customer} is running · add more items any time, then bill`)
      runningChanged()
      setLines([]); setSent({}); setDiscount(noDiscount); setCustomer(''); setPhone(''); kotNoRef.current = null
    } catch (err) {
      notify(String(err).replace(/^Error: /, ''))
    } finally {
      setKeeping(false)
      searchRef.current?.focus()
    }
  }

  // Billing shortcuts
  const saveRef = useRef(save)
  const sendKotRef = useRef(() => sendKot())
  const keepRef = useRef(() => {})
  useEffect(() => {
    saveRef.current = save
    keepRef.current = () => { if (!editing) keepRunning() }
    sendKotRef.current = () => sendKot()
  })
  useEffect(() => {
    if (open) return
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'F10') { e.preventDefault(); saveRef.current() }
      else if (e.key === 'F4' && horeca) { e.preventDefault(); sendKotRef.current() }
      else if (e.key === 'F3') { e.preventDefault(); customerRef.current?.select() }
      else if (e.key === 'F6') { e.preventDefault(); discountRef.current?.select() }
      else if (e.key === 'F8' && horeca) { e.preventDefault(); keepRef.current() }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [open, horeca])

  const onSearchKey = (e: ReactKeyboardEvent<HTMLInputElement>) => {
    if (e.key === 'ArrowRight' || e.key === 'ArrowDown') { e.preventDefault(); setHi((h) => Math.min(h + 1, visible.length - 1)) }
    else if (e.key === 'ArrowLeft' || e.key === 'ArrowUp') { e.preventDefault(); setHi((h) => Math.max(h - 1, 0)) }
    else if (e.key === 'Enter' && query.trim() && visible[hi] && !visible[hi].off) { e.preventDefault(); add(visible[hi]) }
    else if (e.key === 'Escape') setQuery('')
  }

  if (open) {
    return (
      <OrderPanel
        order={open.order}
        items={items}
        title={open.title}
        canBill
        settings={settings}
        onChange={(o) => setOpen({ ...open, order: o })}
        onClose={() => { setOpen(null); runningChanged() }}
        onBilled={() => { setOpen(null); runningChanged(); onSaved() }}
        notify={notify}
      />
    )
  }

  return (
    <div className="flex flex-col gap-5">
      {horeca && <RunningStrip size="sm" onOpen={openRunning} />}

      <div className="flex flex-wrap items-start gap-6">
        {/* -------- Left: items -------- */}
        <section className="animate-pop flex min-w-0 flex-[999_1_560px] flex-col gap-5">
          <div className="flex flex-wrap items-end gap-4">
            <div>
              {editing
                ? <p className="text-sm font-semibold text-muted-foreground">Change items, customer, discount or payment, then press Update bill</p>
                : <p className="flex flex-wrap items-center gap-2 text-sm font-semibold text-muted-foreground">{nextNo} ·
                    {canPerm('bill_date')
                      ? <label className={cn('flex cursor-pointer items-center gap-1 rounded-full px-2.5 py-0.5', billDay !== todayIso() ? 'bg-warning-soft text-warning' : 'bg-muted')} title="Bill date: change it to make a bill for an earlier or later day">
                          <input type="date" value={billDay} max={(() => { const d = new Date(); d.setDate(d.getDate() + 30); return d.toISOString().slice(0, 10) })()} onChange={(e) => setBillDay(e.target.value || todayIso())} className="cursor-pointer bg-transparent text-sm font-semibold outline-none" aria-label="Bill date" />
                        </label>
                      : <span>{new Date().toLocaleDateString('en-IN', { day: '2-digit', month: 'short', year: 'numeric' })}</span>}
                    {billDay !== todayIso() && <button className="cursor-pointer text-xs font-bold text-primary" onClick={() => setBillDay(todayIso())}>Back to today</button>}
                  </p>}
              <h1 className="mt-1 text-[34px] leading-tight font-extrabold tracking-[-0.035em]">{editing ? `Edit ${editing.no}` : horeca ? 'Counter bill' : 'New Bill'}</h1>
            </div>
            <p className="ml-auto text-[13px] font-semibold text-muted-foreground">{online ? 'Online — syncing instantly' : 'Offline — will sync automatically'}</p>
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
            <span className="absolute top-1/2 right-4 flex -translate-y-1/2 gap-1.5"><Kbd>F2</Kbd><Kbd>Enter to add</Kbd></span>
          </div>

          <div className="flex flex-wrap gap-2">
            {categories.map((c) => (
              <button
                key={c}
                onClick={() => { setCat(c); setHi(0) }}
                className={cn('flex h-9 cursor-pointer items-center gap-2 rounded-full px-4 text-[13px] font-semibold transition-all', c === cat ? 'bg-foreground text-background' : 'bg-card text-muted-foreground shadow-soft hover:text-foreground')}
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
                  onClick={() => (it.off ? undefined : add(it))}
                  disabled={it.off}
                  onMouseEnter={() => setHi(i)}
                  className={cn('group relative flex cursor-pointer flex-col items-start gap-3 rounded-3xl bg-card p-4 text-left shadow-soft transition-all duration-200 hover:-translate-y-0.5', i === hi && query && 'ring-4 ring-primary/40', it.off && 'cursor-not-allowed opacity-50 hover:translate-y-0')}
                >
                  <span className="flex size-12 items-center justify-center rounded-2xl text-base font-extrabold text-white" style={{ background: colorOf(it.cat) }}>
                    {it.name.split(' ').map((w) => w[0]).slice(0, 2).join('')}
                  </span>
                  <div className="w-full">
                    <p className="line-clamp-2 min-h-[40px] text-[15px] leading-5 font-semibold">{it.name}</p>
                    <div className="mt-2 flex items-center">
                      <span className="num text-[15px] font-bold">{fromPrice(extras, it, (p) => inr(p))}</span>
                      {it.off && <span className="ml-auto text-xs font-bold text-danger">Sold out</span>}
                      {!it.off && it.track_stock !== false && it.kind !== 'menu' && (
                        <span className={cn('ml-auto text-xs font-semibold', it.stock <= 6 ? 'text-danger' : 'text-muted-foreground')}>{it.stock <= 6 ? `Only ${it.stock} left` : `${it.stock} in stock`}</span>
                      )}
                    </div>
                  </div>
                  {inCart > 0 && <span className="absolute top-3 right-3 flex size-7 items-center justify-center rounded-full bg-primary text-[13px] font-bold text-white">{inCart}</span>}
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

            <div className="mt-4 grid grid-cols-2 gap-2">
              <label className="flex flex-col gap-1.5">
                <span className="text-xs font-semibold text-muted-foreground">Mobile (WhatsApp bill)</span>
                <Input value={phone} inputMode="numeric" placeholder="10-digit" onChange={(e) => setPhone(e.target.value.replace(/\D/g, '').slice(0, 10))} />
              </label>
              <label className="flex flex-col gap-1.5">
                <span className="text-xs font-semibold text-muted-foreground">Customer · F3</span>
                <Input ref={customerRef} value={customer} list="cust-suggest" placeholder="Walk-in Customer" onChange={(e) => {
                  const v = e.target.value
                  const hit = suggest.find((c) => `${c.name}${c.phone ? ` · ${c.phone}` : ''}` === v)
                  if (hit) { setCustomer(hit.name); if (hit.phone) setPhone(hit.phone) } else setCustomer(v)
                }} className="font-semibold" />
                <datalist id="cust-suggest">{suggest.map((c) => <option key={c.id} value={`${c.name}${c.phone ? ` · ${c.phone}` : ''}`} />)}</datalist>
              </label>
            </div>
            <div className="mt-1.5 min-h-4"><CustomerHint c={known} /></div>

            <ul className="mt-2 flex max-h-[260px] flex-col overflow-y-auto">
              {lines.map((l) => (
                <li key={keyOf(l)} className="flex items-center gap-3 border-b py-3 last:border-0">
                  <div className="min-w-0 flex-1">
                    {(() => {
                      const [name, extra] = splitName(l.item.name, l.opts?.length ? items.find((i) => i.id === l.item.id)?.name : undefined)
                      return <>
                        <p className="truncate text-sm font-semibold" title={l.item.name}>{name}</p>
                        <p className="num text-xs text-muted-foreground">{extra ? `${extra} · ` : ''}{inr(l.item.price, 2)} · GST {l.item.gst}%</p>
                      </>
                    })()}
                  </div>
                  <div className="flex items-center gap-1 rounded-full bg-muted p-0.5">
                    <button aria-label={`Decrease ${l.item.name}`} onClick={() => changeQty(keyOf(l), -1)} className="flex size-7 cursor-pointer items-center justify-center rounded-full hover:bg-card">
                      {l.qty === 1 ? <X className="size-3.5" /> : <Minus className="size-3.5" />}
                    </button>
                    <QtyInput live value={l.qty} label={l.item.name} onChange={(n) => setQty(keyOf(l), n)} />
                    <button aria-label={`Increase ${l.item.name}`} onClick={() => changeQty(keyOf(l), 1)} className="flex size-7 cursor-pointer items-center justify-center rounded-full hover:bg-card"><Plus className="size-3.5" /></button>
                  </div>
                  <span className="num w-[84px] text-right text-sm font-bold">{inr(l.item.price * l.qty)}</span>
                </li>
              ))}
              {lines.length === 0 && (
                <li className="flex flex-col items-center gap-2 py-8 text-center">
                  <span className="flex size-14 items-center justify-center rounded-full bg-muted"><ShoppingBag className="size-6 text-muted-foreground" aria-hidden /></span>
                  <p className="text-sm font-semibold">Bill is empty</p>
                  <p className="text-xs text-muted-foreground">Click an item or press F2</p>
                </li>
              )}
            </ul>

            <div className="mt-3 flex flex-col gap-2.5 rounded-2xl bg-muted p-4 text-sm">
              <Row label="Subtotal" value={inr(totals.sub, 2)} />
              <div className="flex items-center">
                <label htmlFor="disc">Discount · F6</label>
                <DiscountInput id="disc" value={discount} onChange={setDiscount} inputRef={discountRef} />
              </div>
              {points > 0 && <PointsToggle points={points} on={usePts} onChange={setUsePts} />}
              {totals.discount > 0 && <Row label={redeem && !manualOff ? `${redeem} points` : discount.kind === '%' ? `${discount.value}% off${redeem ? ` + ${redeem} points` : ''}` : `Discount${redeem ? ` + ${redeem} points` : ''}`} value={`− ${inr(totals.discount, 2)}`} />}
              <Row label="GST (CGST + SGST)" value={inr(totals.gst, 2)} />
              <Row label="Round off" value={`${totals.roundOff < 0 ? '− ' : ''}${inr(Math.abs(totals.roundOff), 2)}`} />
            </div>

            <div className="mt-4 flex items-baseline">
              <span className="text-[15px] font-semibold text-muted-foreground">Total</span>
              <span className="num ml-auto text-[44px] leading-none font-extrabold tracking-[-0.04em]">{inr(totals.total)}</span>
            </div>

            {has('online') && !editing && (
              <div className="mt-4 flex items-center gap-2">
                <span className="text-[13px] font-semibold text-muted-foreground">Order from</span>
                <Segmented options={['Counter', 'Zomato', 'Swiggy'] as const} value={channel} onChange={setChannel} className="ml-auto" />
              </div>
            )}
            {channel === 'Counter'
              ? <div className="mt-4"><PayBox value={pay} onChange={setPay} total={totals.total} customer={customer} /></div>
              : <p className="mt-3 rounded-xl bg-warning-soft px-3 py-2 text-sm text-warning">{channel} pays later. The bill goes to Dues under “{channel}”; press Receive there when the payout comes.</p>}
            {!pay.split && pay.mode === 'UPI' && lines.length > 0 && settings.upi_id && (
              <div className="mt-2 flex items-center gap-3 rounded-2xl bg-primary-soft p-3 text-[13px] font-medium text-primary-soft-foreground">
                <QrCode className="size-7 shrink-0" aria-hidden /> UPI QR with {inr(totals.total)} prints on the bill.
              </div>
            )}

            {editing && (
              <div className="mt-4 flex flex-col gap-2 rounded-2xl border-2 border-warning/50 bg-warning-soft p-3">
                <p className="text-sm font-bold">Editing {editing.no}</p>
                <Input placeholder="Reason for change (required)" value={editing.reason} onChange={(e) => setEditing({ ...editing, reason: e.target.value })} />
              </div>
            )}
            <Button size="lg" onClick={save} disabled={saving} className="mt-4 w-full">
              {editing ? <>Update bill {inr(totals.total)}</> : <>Charge {inr(totals.total)}</>} <Kbd className="bg-white/20 text-white">F10</Kbd>
            </Button>
            {horeca && !editing && channel === 'Counter' && (
              <Button variant="secondary" className="mt-2 w-full" disabled={!lines.length || keeping} onClick={keepRunning} title="The customer will order more: keep this bill open and bill it later">
                <Clock className="size-4" aria-hidden /> Keep running · add more later <Kbd>F8</Kbd>
              </Button>
            )}
            {hotel && !editing && channel === 'Counter' && (
              <Button variant="secondary" className="mt-2 w-full" disabled={!lines.length || saving} onClick={() => setToRoom(true)} title="Add to an in-house guest's room bill">
                <BedDouble className="size-4" aria-hidden /> Post to room
              </Button>
            )}
            {editing && <Button variant="ghost" className="mt-2 w-full" onClick={() => { const n = editing.no; stopEdit(); go?.('reports', { tab: 'Bill register', search: n, open: n, range: PRESETS[5].get() }) }}>Stop editing</Button>}
            <div className={cn('mt-2 grid gap-2', horeca ? 'grid-cols-3' : 'grid-cols-2')}>
              {horeca && <Button variant="secondary" disabled={!unsent.length} onClick={() => sendKot()} title="Send to kitchen (F4)"><ChefHat className="size-4" aria-hidden /> KOT{unsent.length ? ` (${unsent.reduce((s, l) => s + l.qty, 0)})` : ''}</Button>}
              <Button variant="secondary" disabled={!lastNo} onClick={() => lastNo && print(lastNo).then(() => notify(`Printing ${lastNo}`))}><Printer className="size-4" aria-hidden /> Print last</Button>
              <Button variant="secondary" disabled={!lines.length} onClick={() => { setLines([]); setSent({}); setDiscount(noDiscount) }}>Clear</Button>
            </div>
          </Card>
        </aside>
      </div>
      {toRoom && (
        <RoomPicker
          total={inr(totals.total)}
          onCancel={() => setToRoom(false)}
          onPick={async (r) => {
            setToRoom(false)
            try {
              if (unsent.length) await sendKot()
              await v2.postToRoom(r.stay_id!, lines.map((l) => lineIn(l)))
              notify(`Posted to room ${r.no} (${r.guest}) · paid at check-out`)
              setSent({}); setLines([]); setDiscount(noDiscount); setUsePts(false); setCustomer(''); setPhone('')
            } catch (err) {
              notify(String(err))
            }
          }}
        />
      )}
      {picking && <OptionPicker item={picking} onCancel={() => { setPicking(null); searchRef.current?.focus() }} onPick={(opts, shown) => { setPicking(null); put(shown, opts) }} />}
      {finish && (
        <FinishDialog
          total={totals.total}
          phone={phone}
          horeca={horeca}
          unsentQty={unsent.reduce((x, l) => x + l.qty, 0)}
          value={finish}
          onChange={setFinish}
          onConfirm={save}
          onCancel={() => setFinish(null)}
        />
      )}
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
