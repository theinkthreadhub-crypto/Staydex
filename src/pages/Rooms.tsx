import { ArrowRightLeft, BedDouble, CalendarPlus, LogIn, LogOut, Pencil, Plus, Settings2, Sparkles, Trash2, UtensilsCrossed, Wrench } from 'lucide-react'
import { useCallback, useEffect, useMemo, useState } from 'react'
import { OrderPanel } from '../components/OrderPanel'
import { DiscountInput, discountPaise, newPay, noDiscount, PayBox, payPayload, type Discount, type PayState } from '../components/PayBox'
import { Badge, Button, Card, Input } from '../components/ui'
import type { Item } from '../data/sample'
import { computeTotals, v2, v3, type OrderView, type RoomInput, type RoomView, type Settings } from '../lib/api'
import { printBill } from '../lib/print'
import { cn, inr } from '../lib/utils'
import { Toggle } from './SettingsMore'
import { Field } from './Setup'

/** What the front desk sees: a free room with a booking today is Reserved; `blocked` is shown as Maintenance. */
type Board = 'ready' | 'occupied' | 'reserved' | 'cleaning' | 'blocked'
const boardOf = (r: RoomView): Board => (r.status === 'ready' && r.arrival ? 'reserved' : r.status)
const tone = { ready: 'success', occupied: 'primary', reserved: 'warning', cleaning: 'neutral', blocked: 'danger' } as const
const label: Record<Board, string> = { ready: 'Available', occupied: 'Occupied', reserved: 'Reserved', cleaning: 'Cleaning', blocked: 'Maintenance' }
const ID_TYPES = ['Aadhaar', 'Passport', 'Driving licence', 'Voter ID', 'PAN', 'Other'] as const
export type CheckInPrefill = { room_id: number; guest: string; phone: string; nights: number; advance: number; resv_id: number }

const nightsSince = (iso: string | null) => (iso ? Math.max(1, Math.ceil((Date.now() - new Date(iso).getTime()) / 864e5)) : 1)
const rateOf = (r: RoomView) => (r.stay_rate > 0 ? r.stay_rate : r.rate)
const chip = (on: boolean, text: string, f: () => void) => (
  <button key={text} onClick={f} className={cn('h-9 cursor-pointer rounded-full px-4 text-[13px] font-semibold whitespace-nowrap', on ? 'bg-card shadow-[0_1px_3px_rgba(0,0,0,.12)]' : 'text-muted-foreground')}>{text}</button>
)

/** Hotel front desk: live room board by floor, check-in (walk-in or booking), room service,
 *  stay extension, room transfer / upgrade, check-out, and room setup. */
export function Rooms({ items, settings, prefill, notify, onChanged }: { items: Item[]; settings: Settings; prefill: CheckInPrefill | null; notify: (m: string) => void; onChanged: () => void }) {
  const [rooms, setRooms] = useState<RoomView[]>([])
  const [sel, setSel] = useState<RoomView | null>(null)
  const [service, setService] = useState<OrderView | null>(null)
  const [floor, setFloor] = useState('All')
  const [show, setShow] = useState<'All' | Board | 'due'>('All')
  const [admin, setAdmin] = useState(false)

  const refresh = useCallback(async () => {
    try {
      const r = await v2.listRooms()
      setRooms(r)
      setSel((s) => (s ? r.find((x) => x.id === s.id) ?? null : null))
    } catch (err) {
      notify(String(err))
    }
  }, [notify])

  useEffect(() => { refresh(); const t = setInterval(refresh, 15000); return () => clearInterval(t) }, [refresh])
  // arriving from Bookings: select the booked room
  useEffect(() => {
    if (prefill) setSel((s) => rooms.find((r) => r.id === prefill.room_id) ?? s)
  }, [prefill, rooms])

  const floors = useMemo(() => Array.from(new Set(rooms.map((r) => r.floor || '—'))).sort((a, b) => a.localeCompare(b, 'en', { numeric: true })), [rooms])
  const count = (b: Board) => rooms.filter((r) => boardOf(r) === b).length
  const occ = count('occupied')
  const due = rooms.filter((r) => r.due_out).length
  const shown = rooms.filter((r) => (floor === 'All' || (r.floor || '—') === floor) && (show === 'All' || (show === 'due' ? r.due_out : boardOf(r) === show)))
  const done = () => { refresh(); onChanged() }

  if (service && sel) {
    return (
      <OrderPanel
        order={service}
        items={items}
        title={`Room ${sel.no} · room service`}
        canBill={false}
        settings={settings}
        onChange={setService}
        onClose={() => { setService(null); refresh() }}
        onBilled={() => setService(null)}
        notify={notify}
      />
    )
  }

  const kpis: [string, string | number][] = [
    ['Total rooms', rooms.length],
    ['Occupied', occ],
    ['Available', count('ready')],
    ['Reserved today', count('reserved')],
    ['Due out', due],
    ['Occupancy', `${rooms.length ? Math.round((occ / rooms.length) * 100) : 0}%`],
  ]

  return (
    <div className="flex flex-col gap-5">
      <header className="animate-pop flex flex-wrap items-end gap-4">
        <div>
          <p className="text-sm font-semibold text-muted-foreground">{occ} of {rooms.length} rooms occupied · {count('cleaning')} cleaning · {count('blocked')} maintenance</p>
          <h1 className="mt-1 text-[34px] leading-tight font-extrabold tracking-[-0.035em]">Front desk</h1>
        </div>
        <Button variant="secondary" className="ml-auto" onClick={() => { setAdmin(true); setSel(null) }}><Settings2 className="size-4" aria-hidden /> Manage rooms</Button>
      </header>
      <div className="grid grid-cols-[repeat(auto-fill,minmax(150px,1fr))] gap-3">
        {kpis.map(([k, v]) => (
          <Card key={k} className="p-4">
            <p className="text-xs font-semibold text-muted-foreground">{k}</p>
            <p className="num mt-1 text-[28px] leading-none font-extrabold tracking-tight">{v}</p>
          </Card>
        ))}
      </div>
      <div className="flex flex-wrap items-center gap-2">
        {floors.length > 1 && <div className="flex flex-wrap rounded-full bg-muted p-1">{['All', ...floors].map((f) => chip(floor === f, f === 'All' ? 'All floors' : /^\d+$/.test(f) ? `Floor ${f}` : f, () => setFloor(f)))}</div>}
        <div className="flex flex-wrap rounded-full bg-muted p-1">
          {(['All', 'ready', 'occupied', 'reserved', 'due', 'cleaning', 'blocked'] as const).map((s) => chip(show === s, s === 'All' ? 'All' : s === 'due' ? `Due out · ${due}` : `${label[s]} · ${count(s)}`, () => setShow(s)))}
        </div>
      </div>
      <div className="flex flex-wrap items-start gap-6">
        <div className="grid min-w-0 flex-[999_1_520px] grid-cols-[repeat(auto-fill,minmax(190px,1fr))] gap-4">
          {shown.map((r) => {
            const b = boardOf(r)
            return (
              <button
                key={r.id}
                onClick={() => { setSel(r); setAdmin(false) }}
                className={cn('flex cursor-pointer flex-col gap-2 rounded-3xl bg-card p-5 text-left shadow-soft transition-transform hover:-translate-y-0.5', sel?.id === r.id && 'ring-4 ring-primary/40')}
              >
                <div className="flex items-center">
                  <b className="text-[24px] tracking-tight">{r.no}</b>
                  <Badge tone={tone[b]} className="ml-auto">{label[b]}</Badge>
                </div>
                <span className="text-sm text-muted-foreground">{r.type} · {inr(r.rate)}/night</span>
                {r.guest && <span className="truncate text-sm font-semibold">{r.guest}</span>}
                {b === 'reserved' && r.arrival && <span className="truncate text-sm font-semibold">Arriving: {r.arrival.guest}</span>}
                {(r.overdue || r.due_out) && <span className={cn('text-xs font-bold', r.overdue ? 'text-danger' : 'text-warning')}>{r.overdue ? 'Past check-out day' : 'Check-out today'}</span>}
                {r.service_total > 0 && <span className="text-xs font-semibold text-primary">Room service {inr(r.service_total)}</span>}
              </button>
            )
          })}
          {!shown.length && <Card className="col-span-full p-10 text-center text-sm text-muted-foreground">{rooms.length ? 'No room in this view.' : 'No rooms yet. Press Manage rooms to add your rooms.'}</Card>}
        </div>
        <aside className="flex min-w-0 flex-[1_1_360px] max-w-[440px] flex-col gap-4">
          {admin && <RoomAdmin rooms={rooms} notify={notify} onDone={done} onClose={() => setAdmin(false)} />}
          {!admin && !sel && <Card className="w-full p-6 text-sm text-muted-foreground">Select a room to check in, add room service, extend, move or check out a guest.</Card>}
          {!admin && sel && boardOf(sel) === 'ready' && (
            <>
              <CheckInForm key={sel.id} room={sel} prefill={prefill?.room_id === sel.id ? prefill : null} notify={notify} onDone={done} />
              <Button variant="ghost" onClick={async () => { await v2.setRoomStatus(sel.id, 'blocked'); notify(`Room ${sel.no} is under maintenance`); refresh() }}><Wrench className="size-4" aria-hidden /> Set under maintenance</Button>
            </>
          )}
          {!admin && sel && boardOf(sel) === 'reserved' && sel.arrival && (
            <CheckInForm
              key={`${sel.id}-${sel.arrival.id}`}
              room={sel}
              prefill={{ room_id: sel.id, guest: sel.arrival.guest, phone: sel.arrival.phone, nights: sel.arrival.nights, advance: sel.arrival.advance, resv_id: sel.arrival.id }}
              notify={notify}
              onDone={done}
            />
          )}
          {!admin && sel?.status === 'occupied' && (
            <>
              <CheckOutForm
                key={sel.id}
                room={sel}
                settings={settings}
                notify={notify}
                onService={async () => { if (sel.stay_id) setService(await v2.roomServiceOrder(sel.stay_id)) }}
                onDone={done}
              />
              <StayTools key={`t${sel.id}`} room={sel} rooms={rooms} notify={notify} onDone={done} />
            </>
          )}
          {!admin && (sel?.status === 'cleaning' || sel?.status === 'blocked') && (
            <Card className="flex w-full flex-col gap-4 p-6">
              <h2 className="text-xl font-extrabold">Room {sel.no}</h2>
              <p className="text-sm text-muted-foreground">This room is {label[sel.status].toLowerCase()}.{sel.arrival ? ` ${sel.arrival.guest} arrives today.` : ''}</p>
              <Button onClick={async () => { await v2.setRoomStatus(sel.id, 'ready'); notify(`Room ${sel.no} is ready`); refresh() }}>
                <Sparkles className="size-4" aria-hidden /> Mark as ready
              </Button>
            </Card>
          )}
        </aside>
      </div>
    </div>
  )
}

function CheckInForm({ room, prefill, notify, onDone }: { room: RoomView; prefill: CheckInPrefill | null; notify: (m: string) => void; onDone: () => void }) {
  const [f, setF] = useState({
    guest: prefill?.guest ?? '', phone: prefill?.phone ?? '', id_type: 'Aadhaar', id_proof: '', address: '', guests: String(Math.min(2, room.capacity || 2)),
    nights: String(prefill?.nights ?? 1), advance: prefill?.advance ? String(prefill.advance / 100) : '', rate: '',
  })
  const set = (k: keyof typeof f) => (e: { target: { value: string } }) => setF((s) => ({ ...s, [k]: e.target.value }))
  const rate = f.rate ? Math.round((parseFloat(f.rate) || 0) * 100) : room.rate
  const est = computeTotals([{ price: rate, qty: Number(f.nights) || 1, gst: room.gst }], 0)
  const submit = async () => {
    try {
      await v2.checkIn({
        room_id: room.id, guest: f.guest, phone: f.phone, id_type: f.id_type, id_proof: f.id_proof, address: f.address, guests: Number(f.guests) || 1, nights: Number(f.nights) || 1,
        advance: Math.round((parseFloat(f.advance) || 0) * 100), resv_id: prefill?.resv_id ?? null, rate: f.rate ? rate : 0,
      })
      notify(`${f.guest} checked in to room ${room.no}`)
      onDone()
    } catch (err) {
      notify(String(err))
    }
  }
  return (
    <Card className="flex w-full flex-col gap-3 p-6">
      <h2 className="flex items-center gap-2 text-xl font-extrabold"><BedDouble className="size-5 text-primary" aria-hidden /> {prefill ? 'Check in booking' : 'Walk-in check in'} · Room {room.no}</h2>
      <Field label="Guest name *"><Input autoFocus value={f.guest} onChange={set('guest')} /></Field>
      <div className="grid grid-cols-2 gap-3">
        <Field label="Mobile"><Input value={f.phone} onChange={(e) => setF({ ...f, phone: e.target.value.replace(/\D/g, '').slice(0, 10) })} inputMode="numeric" /></Field>
        <Field label="Guests"><Input value={f.guests} onChange={set('guests')} inputMode="numeric" /></Field>
        <Field label="ID type">
          <select value={f.id_type} onChange={set('id_type')} className="h-11 cursor-pointer rounded-xl bg-muted px-3 text-sm">{ID_TYPES.map((t) => <option key={t}>{t}</option>)}</select>
        </Field>
        <Field label="ID number"><Input value={f.id_proof} onChange={set('id_proof')} placeholder={f.id_type === 'Aadhaar' ? 'Last 4 digits' : ''} /></Field>
      </div>
      <Field label="Address"><Input value={f.address} onChange={set('address')} placeholder="City, state" /></Field>
      <div className="grid grid-cols-3 gap-3">
        <Field label="Nights"><Input value={f.nights} onChange={set('nights')} inputMode="numeric" /></Field>
        <Field label="Rate/night (₹)"><Input value={f.rate} onChange={(e) => setF({ ...f, rate: e.target.value.replace(/[^\d.]/g, '') })} inputMode="decimal" placeholder={String(room.rate / 100)} /></Field>
        <Field label="Advance (₹)"><Input value={f.advance} onChange={set('advance')} inputMode="decimal" /></Field>
      </div>
      <p className="text-sm text-muted-foreground">Estimated room bill: <b className="text-foreground">{inr(est.total)}</b> incl. {room.gst}% GST{room.capacity ? ` · room for ${room.capacity}` : ''}</p>
      <Button size="lg" onClick={submit} disabled={!f.guest.trim()}><LogIn className="size-4" aria-hidden /> Check in</Button>
    </Card>
  )
}

/** Guest in house: stay longer (or shorter), or move to another room (transfer / upgrade). */
function StayTools({ room, rooms, notify, onDone }: { room: RoomView; rooms: RoomView[]; notify: (m: string) => void; onDone: () => void }) {
  const [nights, setNights] = useState(String(room.nights ?? 1))
  const [to, setTo] = useState('')
  const [reason, setReason] = useState('')
  const [keep, setKeep] = useState(true)
  const free = rooms.filter((r) => r.id !== room.id && r.status === 'ready')
  const target = free.find((r) => String(r.id) === to)
  const run = (f: () => Promise<void>, msg: string) => f().then(() => { notify(msg); onDone() }).catch((e) => notify(String(e)))
  return (
    <Card className="flex w-full flex-col gap-3 p-6">
      <h2 className="flex items-center gap-2 text-lg font-extrabold"><CalendarPlus className="size-5 text-primary" aria-hidden /> Stay</h2>
      <div className="flex items-end gap-2">
        <Field label={`Nights (checked in ${room.check_in ? new Date(room.check_in).toLocaleDateString('en-IN', { day: 'numeric', month: 'short' }) : ''})`}><Input value={nights} inputMode="numeric" onChange={(e) => setNights(e.target.value.replace(/\D/g, '').slice(0, 3))} /></Field>
        <Button variant="secondary" disabled={!room.stay_id || Number(nights) === room.nights || !Number(nights)} onClick={() => run(() => v2.extendStay(room.stay_id!, Number(nights)), `Room ${room.no}: stay set to ${nights} nights`)}>Save</Button>
      </div>
      <div className="mt-1 flex flex-col gap-2 border-t pt-3">
        <p className="flex items-center gap-2 text-sm font-extrabold"><ArrowRightLeft className="size-4" aria-hidden /> Move to another room</p>
        <select value={to} onChange={(e) => setTo(e.target.value)} className="h-11 cursor-pointer rounded-xl bg-muted px-3 text-sm" aria-label="New room">
          <option value="">Choose an available room…</option>
          {free.map((r) => <option key={r.id} value={r.id}>{r.no} · {r.type} · {inr(r.rate)}/night{r.arrival ? ` · booked today for ${r.arrival.guest}` : ''}</option>)}
        </select>
        <Input value={reason} onChange={(e) => setReason(e.target.value)} placeholder="Reason (upgrade, AC not working…)" aria-label="Reason" />
        <Toggle checked={keep} onChange={setKeep} label={`Keep the current rate (${inr(rateOf(room))}/night)`} hint={target ? `Off: ${inr(target.rate)}/night of room ${target.no} for the whole stay` : 'Off: the new room\'s rate for the whole stay'} />
        <Button variant="secondary" disabled={!target || !room.stay_id} onClick={() => target && run(() => v2.transferRoom(room.stay_id!, target.id, reason, keep), `${room.guest} moved to room ${target.no}. Room ${room.no} set to cleaning.`)}>Move guest</Button>
      </div>
    </Card>
  )
}

/** Rooms: number, type, floor, rate before GST, GST and how many guests. */
function RoomAdmin({ rooms, notify, onDone, onClose }: { rooms: RoomView[]; notify: (m: string) => void; onDone: () => void; onClose: () => void }) {
  const blank = { id: 0, no: '', type: 'Deluxe', floor: '', rate: '', gst: '5', capacity: '2' }
  const [f, setF] = useState(blank)
  const save = async () => {
    const input: RoomInput = { id: f.id || undefined, no: f.no, type: f.type, floor: f.floor, rate: Math.round((parseFloat(f.rate) || 0) * 100), gst: Number(f.gst), capacity: Number(f.capacity) || 2 }
    try {
      await v2.saveRoom(input)
      notify(`Room ${f.no.toUpperCase()} saved`)
      setF(blank)
      onDone()
    } catch (err) {
      notify(String(err))
    }
  }
  const remove = async (r: RoomView) => {
    if (!confirm(`Remove room ${r.no}? Old bills keep it.`)) return
    try { await v2.deleteRoom(r.id); notify(`Room ${r.no} removed`); onDone() } catch (err) { notify(String(err)) }
  }
  return (
    <Card className="flex w-full flex-col gap-3 p-6">
      <div className="flex items-center">
        <h2 className="text-xl font-extrabold">{f.id ? `Edit room ${f.no}` : 'Add a room'}</h2>
        <Button variant="ghost" size="sm" className="ml-auto" onClick={onClose}>Close</Button>
      </div>
      <div className="grid grid-cols-2 gap-3">
        <Field label="Room no. *"><Input value={f.no} onChange={(e) => setF({ ...f, no: e.target.value.toUpperCase().slice(0, 10) })} placeholder="101" /></Field>
        <Field label="Floor"><Input value={f.floor} onChange={(e) => setF({ ...f, floor: e.target.value })} placeholder="From the number" /></Field>
        <Field label="Type *"><Input value={f.type} onChange={(e) => setF({ ...f, type: e.target.value })} list="room-types" /></Field>
        <Field label="Guests (max)"><Input value={f.capacity} inputMode="numeric" onChange={(e) => setF({ ...f, capacity: e.target.value.replace(/\D/g, '').slice(0, 2) })} /></Field>
        <Field label="Rate/night before GST (₹) *"><Input value={f.rate} inputMode="decimal" onChange={(e) => setF({ ...f, rate: e.target.value.replace(/[^\d.]/g, '') })} /></Field>
        <Field label="GST">
          <select value={f.gst} onChange={(e) => setF({ ...f, gst: e.target.value })} className="h-11 cursor-pointer rounded-xl bg-muted px-3 text-sm">{['0', '5', '12', '18', '28'].map((g) => <option key={g} value={g}>{g}%</option>)}</select>
        </Field>
      </div>
      <datalist id="room-types">{Array.from(new Set(['Standard', 'Deluxe', 'Super Deluxe', 'Suite', 'Dormitory', ...rooms.map((r) => r.type)])).map((t) => <option key={t} value={t} />)}</datalist>
      <Button onClick={save} disabled={!f.no.trim() || !f.type.trim() || !f.rate}><Plus className="size-4" aria-hidden /> {f.id ? 'Save room' : 'Add room'}</Button>
      {f.id > 0 && <Button variant="ghost" onClick={() => setF(blank)}>Cancel edit</Button>}
      <ul className="mt-2 flex max-h-[420px] flex-col overflow-y-auto border-t">
        {rooms.map((r) => (
          <li key={r.id} className="flex items-center gap-2 border-b py-2 text-sm">
            <b className="w-14">{r.no}</b>
            <span className="min-w-0 flex-1 truncate text-muted-foreground">{r.type} · {inr(r.rate)} · {r.gst}% · {r.capacity} guests{r.floor ? ` · floor ${r.floor}` : ''}</span>
            <Button variant="ghost" size="icon" aria-label={`Edit room ${r.no}`} onClick={() => setF({ id: r.id, no: r.no, type: r.type, floor: r.floor, rate: String(r.rate / 100), gst: String(r.gst), capacity: String(r.capacity) })}><Pencil className="size-4" /></Button>
            <Button variant="ghost" size="icon" aria-label={`Remove room ${r.no}`} onClick={() => remove(r)}><Trash2 className="size-4" /></Button>
          </li>
        ))}
      </ul>
    </Card>
  )
}

function CheckOutForm({ room, settings, notify, onService, onDone }: { room: RoomView; settings: Settings; notify: (m: string) => void; onService: () => void; onDone: () => void }) {
  const [nights, setNights] = useState(String(Math.max(room.nights ?? 1, nightsSince(room.check_in))))
  const [pay, setPay] = useState<PayState>(newPay('UPI'))
  const [discount, setDiscount] = useState<Discount>(noDiscount)
  const n = Number(nights) || 1
  const rate = rateOf(room)
  const roomSub = rate * n
  const sub = roomSub + room.service_total
  const disc = discountPaise(discount, sub)
  // estimate: room at its GST rate, room service at 5%
  const est = computeTotals([{ price: rate, qty: n, gst: room.gst }, { price: room.service_total, qty: 1, gst: 5 }].filter((l) => l.price > 0), disc)
  const submit = async () => {
    const p = payPayload(pay, est.total)
    if (p.error) return notify(p.error)
    try {
      const b = await v3.checkOut({ stay_id: room.stay_id!, nights: n, mode: p.mode, split: p.split, discount: est.discount })
      notify(`${b.no} saved · ${inr(b.total)}${room.phone ? ' · WhatsApp queued' : ''}. Room ${room.no} set to cleaning.`)
      if (settings.print_auto_bill === '1') printBill(b.no, settings).catch((err) => notify(`Saved, but printing failed: ${String(err).replace(/^Error: /, '')}`))
      onDone()
    } catch (err) {
      notify(String(err))
    }
  }
  return (
    <Card className="flex w-full flex-col gap-3 p-6">
      <h2 className="text-xl font-extrabold">Room {room.no} · {room.guest}</h2>
      <p className="text-sm text-muted-foreground">Checked in {room.check_in ? new Date(room.check_in).toLocaleString('en-IN', { day: 'numeric', month: 'short', hour: 'numeric', minute: '2-digit' }) : ''}{room.advance ? ` · advance ${inr(room.advance)}` : ''}{room.group ? ` · group ${room.group}` : ''}</p>
      <Button variant="secondary" onClick={onService}><UtensilsCrossed className="size-4" aria-hidden /> Room service order</Button>
      <div className="mt-2 flex flex-col gap-2 rounded-2xl bg-muted p-4 text-sm">
        <div className="flex items-center"><label htmlFor="nights">Nights</label><input id="nights" value={nights} onChange={(e) => setNights(e.target.value.replace(/\D/g, ''))} className="num ml-auto h-8 w-20 rounded-lg bg-card px-2.5 text-right font-semibold" /></div>
        <div className="flex"><span>Room ({n} × {inr(rate)})</span><b className="num ml-auto">{inr(roomSub)}</b></div>
        <div className="flex"><span>Room service</span><b className="num ml-auto">{inr(room.service_total)}</b></div>
        <div className="flex items-center"><label htmlFor="rdisc">Discount</label><DiscountInput id="rdisc" value={discount} onChange={setDiscount} /></div>
        <div className="flex"><span>GST</span><b className="num ml-auto">{inr(est.gst, 2)}</b></div>
      </div>
      <div className="flex items-baseline"><span className="font-semibold text-muted-foreground">Bill total</span><b className="num ml-auto text-[34px] tracking-tight">{inr(est.total)}</b></div>
      {!!room.advance && <p className="-mt-2 text-right text-sm text-muted-foreground">Advance {inr(room.advance)} received · collect <b className="text-foreground">{inr(Math.max(0, est.total - room.advance))}</b></p>}
      <PayBox value={pay} onChange={setPay} total={est.total} customer={room.guest ?? ''} />
      <Button size="lg" onClick={submit}><LogOut className="size-4" aria-hidden /> Check out and bill</Button>
    </Card>
  )
}
