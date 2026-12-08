import { BedDouble, LogIn, LogOut, Sparkles, UtensilsCrossed } from 'lucide-react'
import { useCallback, useEffect, useState } from 'react'
import { OrderPanel } from '../components/OrderPanel'
import { Badge, Button, Card, Input, Segmented } from '../components/ui'
import type { Item, PaymentMode } from '../data/sample'
import { computeTotals, v2, type OrderView, type RoomView } from '../lib/api'
import { cn, inr } from '../lib/utils'
import { Field } from './Setup'

const tone = { ready: 'success', occupied: 'primary', cleaning: 'warning', blocked: 'neutral' } as const
const label = { ready: 'Available', occupied: 'Occupied', cleaning: 'Cleaning', blocked: 'Blocked' }
const MODES = ['Cash', 'UPI', 'Card', 'Credit'] as const

const nightsSince = (iso: string | null) => (iso ? Math.max(1, Math.ceil((Date.now() - new Date(iso).getTime()) / 864e5)) : 1)

/** Hotel front desk: room grid, check-in, room service and check-out. */
export function Rooms({ items, notify, onChanged }: { items: Item[]; notify: (m: string) => void; onChanged: () => void }) {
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

  if (service && sel) {
    return (
      <OrderPanel
        order={service}
        items={items}
        title={`Room ${sel.no} · room service`}
        canBill={false}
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
          {sel?.status === 'ready' && <CheckInForm room={sel} notify={notify} onDone={() => { refresh(); onChanged() }} />}
          {sel?.status === 'occupied' && (
            <CheckOutForm
              room={sel}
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

function CheckInForm({ room, notify, onDone }: { room: RoomView; notify: (m: string) => void; onDone: () => void }) {
  const [f, setF] = useState({ guest: '', phone: '', id_proof: '', guests: '2', nights: '1', advance: '' })
  const set = (k: keyof typeof f) => (e: { target: { value: string } }) => setF((s) => ({ ...s, [k]: e.target.value }))
  const est = computeTotals([{ price: room.rate, qty: Number(f.nights) || 1, gst: room.gst }], 0)
  const submit = async () => {
    try {
      await v2.checkIn({ room_id: room.id, guest: f.guest, phone: f.phone, id_proof: f.id_proof, guests: Number(f.guests) || 1, nights: Number(f.nights) || 1, advance: Math.round((parseFloat(f.advance) || 0) * 100) })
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

function CheckOutForm({ room, notify, onService, onDone }: { room: RoomView; notify: (m: string) => void; onService: () => void; onDone: () => void }) {
  const [nights, setNights] = useState(String(Math.max(room.nights ?? 1, nightsSince(room.check_in))))
  const [mode, setMode] = useState<PaymentMode>('UPI')
  const n = Number(nights) || 1
  const roomPart = computeTotals([{ price: room.rate, qty: n, gst: room.gst }], 0).total
  const servicePart = Math.round(room.service_total * 1.05)
  const submit = async () => {
    try {
      const b = await v2.checkOut({ stay_id: room.stay_id!, nights: n, mode, discount: 0 })
      notify(`${b.no} saved · ${inr(b.total)}${room.phone ? ' · WhatsApp queued' : ''}. Room ${room.no} set to cleaning.`)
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
        <div className="flex"><span>Room ({n} × {inr(room.rate)} + GST)</span><b className="num ml-auto">{inr(roomPart)}</b></div>
        <div className="flex"><span>Room service (approx.)</span><b className="num ml-auto">{inr(servicePart)}</b></div>
        {!!room.advance && <div className="flex"><span>Less advance</span><b className="num ml-auto">−{inr(room.advance)}</b></div>}
      </div>
      <div className="flex items-baseline"><span className="font-semibold text-muted-foreground">To collect</span><b className="num ml-auto text-[34px] tracking-tight">{inr(Math.max(0, roomPart + servicePart - (room.advance ?? 0)))}</b></div>
      <Segmented options={MODES} value={mode} onChange={setMode} />
      <Button size="lg" onClick={submit}><LogOut className="size-4" aria-hidden /> Check out and bill</Button>
    </Card>
  )
}
