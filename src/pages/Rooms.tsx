import { BedDouble, LogIn, LogOut, Sparkles, UtensilsCrossed } from 'lucide-react'
import { useCallback, useEffect, useState } from 'react'
import { OrderPanel } from '../components/OrderPanel'
import { DiscountInput, discountPaise, newPay, noDiscount, payPayload, PayBox, type Discount, type PayState } from '../components/PayBox'
import { Badge, Button, Card, Input } from '../components/ui'
import type { Item } from '../data/sample'
import { computeTotals, v2, v3, type OrderView, type RoomView, type Settings } from '../lib/api'
import { printBill } from '../lib/print'
import { cn, inr } from '../lib/utils'
import { Field } from './Setup'

const tone = { ready: 'success', occupied: 'primary', cleaning: 'warning', blocked: 'neutral' } as const
const label = { ready: 'Available', occupied: 'Occupied', cleaning: 'Cleaning', blocked: 'Blocked' }
export type CheckInPrefill = { room_id: number; guest: string; phone: string; nights: number; advance: number; resv_id: number }

const nightsSince = (iso: string | null) => (iso ? Math.max(1, Math.ceil((Date.now() - new Date(iso).getTime()) / 864e5)) : 1)

/** Hotel front desk: room grid, check-in, room service and check-out. */
export function Rooms({ items, settings, prefill, notify, onChanged }: { items: Item[]; settings: Settings; prefill: CheckInPrefill | null; notify: (m: string) => void; onChanged: () => void }) {
  const [rooms, setRooms] = useState<RoomView[]>([])
  const [sel, setSel] = useState<RoomView | null>(null)
  const [service, setService] = useState<OrderView | null>(null)

  const refresh = useCallback(async () => {
    try {
      const r = await v2.listRooms()
      setRooms(r)
      setSel((s) => (s ? r.find((x) => x.id === s.id) ?? null : null))
    } catch (err) {
      notify(String(err))
    }
  }, [notify])

  useEffect(() => { refresh() }, [refresh])
  // arriving from Bookings: select the booked room
  useEffect(() => {
    if (prefill) setSel((s) => rooms.find((r) => r.id === prefill.room_id) ?? s)
  }, [prefill, rooms])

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

  const occ = rooms.filter((r) => r.status === 'occupied').length

  return (
    <div className="flex flex-col gap-6">
      <header className="animate-pop flex flex-wrap items-end gap-4">
        <div>
          <p className="text-sm font-semibold text-muted-foreground">{occ} of {rooms.length} rooms occupied · {rooms.length ? Math.round((occ / rooms.length) * 100) : 0}% occupancy</p>
          <h1 className="mt-1 text-[34px] leading-tight font-extrabold tracking-[-0.035em]">Front desk</h1>
        </div>
      </header>
      <div className="flex flex-wrap items-start gap-6">
        <div className="grid min-w-0 flex-[999_1_520px] grid-cols-[repeat(auto-fill,minmax(190px,1fr))] gap-4">
          {rooms.map((r) => (
            <button
              key={r.id}
              onClick={() => setSel(r)}
              className={cn('flex cursor-pointer flex-col gap-2 rounded-3xl bg-card p-5 text-left shadow-soft transition-transform hover:-translate-y-0.5', sel?.id === r.id && 'ring-4 ring-primary/40')}
            >
              <div className="flex items-center">
                <b className="text-[24px] tracking-tight">{r.no}</b>
                <Badge tone={tone[r.status]} className="ml-auto">{label[r.status]}</Badge>
              </div>
              <span className="text-sm text-muted-foreground">{r.type} · {inr(r.rate)}/night</span>
              {r.guest && <span className="truncate text-sm font-semibold">{r.guest}</span>}
              {r.service_total > 0 && <span className="text-xs font-semibold text-primary">Room service {inr(r.service_total)}</span>}
            </button>
          ))}
        </div>
        <aside className="flex min-w-0 flex-[1_1_360px] max-w-[440px]">
          {!sel && <Card className="w-full p-6 text-sm text-muted-foreground">Select a room to check in, add room service or check out.</Card>}
          {sel?.status === 'ready' && <CheckInForm key={sel.id} room={sel} prefill={prefill?.room_id === sel.id ? prefill : null} notify={notify} onDone={() => { refresh(); onChanged() }} />}
          {sel?.status === 'occupied' && (
            <CheckOutForm
              key={sel.id}
              room={sel}
              settings={settings}
              notify={notify}
              onService={async () => { if (sel.stay_id) setService(await v2.roomServiceOrder(sel.stay_id)) }}
              onDone={() => { refresh(); onChanged() }}
            />
          )}
          {(sel?.status === 'cleaning' || sel?.status === 'blocked') && (
            <Card className="flex w-full flex-col gap-4 p-6">
              <h2 className="text-xl font-extrabold">Room {sel.no}</h2>
              <p className="text-sm text-muted-foreground">This room is {label[sel.status].toLowerCase()}.</p>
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
  const [f, setF] = useState({ guest: prefill?.guest ?? '', phone: prefill?.phone ?? '', id_proof: '', guests: '2', nights: String(prefill?.nights ?? 1), advance: prefill?.advance ? String(prefill.advance / 100) : '' })
  const set = (k: keyof typeof f) => (e: { target: { value: string } }) => setF((s) => ({ ...s, [k]: e.target.value }))
  const est = computeTotals([{ price: room.rate, qty: Number(f.nights) || 1, gst: room.gst }], 0)
  const submit = async () => {
    try {
      await v2.checkIn({ room_id: room.id, guest: f.guest, phone: f.phone, id_proof: f.id_proof, guests: Number(f.guests) || 1, nights: Number(f.nights) || 1, advance: Math.round((parseFloat(f.advance) || 0) * 100) })
      if (prefill) await v3.setReservationStatus(prefill.resv_id, 'arrived').catch(() => {})
      notify(`${f.guest} checked in to room ${room.no}`)
      onDone()
    } catch (err) {
      notify(String(err))
    }
  }
  return (
    <Card className="flex w-full flex-col gap-3 p-6">
      <h2 className="flex items-center gap-2 text-xl font-extrabold"><BedDouble className="size-5 text-primary" aria-hidden /> Check in · Room {room.no}</h2>
      <Field label="Guest name *"><Input autoFocus value={f.guest} onChange={set('guest')} /></Field>
      <div className="grid grid-cols-2 gap-3">
        <Field label="Mobile (bill on WhatsApp)"><Input value={f.phone} onChange={set('phone')} inputMode="numeric" /></Field>
        <Field label="ID proof"><Input value={f.id_proof} onChange={set('id_proof')} placeholder="Aadhaar, last 4" /></Field>
        <Field label="Guests"><Input value={f.guests} onChange={set('guests')} inputMode="numeric" /></Field>
        <Field label="Nights"><Input value={f.nights} onChange={set('nights')} inputMode="numeric" /></Field>
      </div>
      <Field label="Advance received (₹)"><Input value={f.advance} onChange={set('advance')} inputMode="decimal" /></Field>
      <p className="text-sm text-muted-foreground">Estimated room bill: <b className="text-foreground">{inr(est.total)}</b> incl. {room.gst}% GST</p>
      <Button size="lg" onClick={submit} disabled={!f.guest.trim()}><LogIn className="size-4" aria-hidden /> Check in</Button>
    </Card>
  )
}

function CheckOutForm({ room, settings, notify, onService, onDone }: { room: RoomView; settings: Settings; notify: (m: string) => void; onService: () => void; onDone: () => void }) {
  const [nights, setNights] = useState(String(Math.max(room.nights ?? 1, nightsSince(room.check_in))))
  const [pay, setPay] = useState<PayState>(newPay('UPI'))
  const [discount, setDiscount] = useState<Discount>(noDiscount)
  const n = Number(nights) || 1
  const roomSub = room.rate * n
  const sub = roomSub + room.service_total
  const disc = discountPaise(discount, sub)
  // estimate: room at its GST rate, room service at 5%
  const est = computeTotals([{ price: room.rate, qty: n, gst: room.gst }, { price: room.service_total, qty: 1, gst: 5 }].filter((l) => l.price > 0), disc)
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
      <p className="text-sm text-muted-foreground">Checked in {room.check_in ? new Date(room.check_in).toLocaleString('en-IN', { day: 'numeric', month: 'short', hour: 'numeric', minute: '2-digit' }) : ''}{room.advance ? ` · advance ${inr(room.advance)}` : ''}</p>
      <Button variant="secondary" onClick={onService}><UtensilsCrossed className="size-4" aria-hidden /> Room service order</Button>
      <div className="mt-2 flex flex-col gap-2 rounded-2xl bg-muted p-4 text-sm">
        <div className="flex items-center"><label htmlFor="nights">Nights</label><input id="nights" value={nights} onChange={(e) => setNights(e.target.value.replace(/\D/g, ''))} className="num ml-auto h-8 w-20 rounded-lg bg-card px-2.5 text-right font-semibold" /></div>
        <div className="flex"><span>Room ({n} × {inr(room.rate)})</span><b className="num ml-auto">{inr(roomSub)}</b></div>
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
