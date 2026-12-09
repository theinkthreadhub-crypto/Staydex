import { BedDouble, CalendarPlus, Check, Phone, UtensilsCrossed, X } from 'lucide-react'
import { useCallback, useEffect, useState } from 'react'
import { shift, today } from '../components/DateRange'
import { Badge, Button, Card, Input, Segmented } from '../components/ui'
import { v2, v3, type Edition, type Reservation, type ResvInput, type RoomView, type TableView } from '../lib/api'
import { cn, inr } from '../lib/utils'
import type { CheckInPrefill } from './Rooms'
import { Field } from './Setup'

const tone = { booked: 'primary', arrived: 'success', cancelled: 'neutral', no_show: 'danger' } as const
const label = { booked: 'Booked', arrived: 'Arrived', cancelled: 'Cancelled', no_show: 'No-show' }

const dayTitle = (d: string) => {
  if (d === today()) return 'Today'
  if (d === shift(1)) return 'Tomorrow'
  return new Date(`${d}T00:00`).toLocaleDateString('en-IN', { weekday: 'long', day: 'numeric', month: 'short' })
}

/** Advance bookings: tables (with time and party size) and rooms (with nights). */
export function Bookings({ edition, notify, onCheckIn, onOpenTable }: { edition: Edition; notify: (m: string) => void; onCheckIn: (p: CheckInPrefill) => void; onOpenTable: (tableId: number) => void }) {
  const hotel = edition === 'hotel'
  const [list, setList] = useState<Reservation[]>([])
  const [days, setDays] = useState(7)
  const [tables, setTables] = useState<TableView[]>([])
  const [rooms, setRooms] = useState<RoomView[]>([])
  const blank = (): ResvInput & { date: string; time: string; advanceRs: string } => ({
    kind: hotel ? 'room' : 'table', guest: '', phone: '', party: 2, table_id: null, room_id: null, start_at: '', nights: 1, advance: 0, note: '', date: today(), time: hotel ? '12:00' : '20:00', advanceRs: '',
  })
  const [f, setF] = useState(blank)

  const load = useCallback(() => v3.listReservations(shift(-1), shift(days)).then(setList).catch((e) => notify(String(e))), [days, notify])
  useEffect(() => { load() }, [load])
  useEffect(() => {
    v2.listTables().then(setTables).catch(() => {})
    if (hotel) v2.listRooms().then(setRooms).catch(() => {})
  }, [hotel])

  const save = async () => {
    try {
      await v3.saveReservation({ ...f, start_at: `${f.date}T${f.time}`, advance: Math.round((parseFloat(f.advanceRs) || 0) * 100) })
      notify(`Booking saved for ${f.guest}${f.phone.length === 10 ? ' · confirmation queued on WhatsApp' : ''}`)
      setF(blank())
      load()
    } catch (err) {
      notify(String(err))
    }
  }
  const status = async (r: Reservation, s: Reservation['status']) => {
    try {
      await v3.setReservationStatus(r.id, s)
      load()
    } catch (err) {
      notify(String(err))
    }
  }
  const arrive = (r: Reservation) => {
    if (r.kind === 'room' && r.room_id) return onCheckIn({ room_id: r.room_id, guest: r.guest, phone: r.phone, nights: r.nights, advance: r.advance, resv_id: r.id })
    status(r, 'arrived')
    if (r.table_id) onOpenTable(r.table_id)
  }

  const groups = list.reduce<Record<string, Reservation[]>>((g, r) => { (g[r.start_at.slice(0, 10)] ??= []).push(r); return g }, {})
  const upcoming = list.filter((r) => r.status === 'booked' && r.start_at.slice(0, 10) >= today()).length

  return (
    <div className="flex flex-col gap-5">
      <header className="animate-pop flex flex-wrap items-end gap-4">
        <div>
          <p className="text-sm font-semibold text-muted-foreground">{upcoming} upcoming booking{upcoming === 1 ? '' : 's'}</p>
          <h1 className="mt-1 text-[34px] leading-tight font-extrabold tracking-[-0.035em]">Bookings</h1>
        </div>
        <Segmented options={['Next 7 days', 'Next 30 days'] as const} value={days === 7 ? 'Next 7 days' : 'Next 30 days'} onChange={(v) => setDays(v === 'Next 7 days' ? 7 : 30)} className="ml-auto min-w-[280px]" />
      </header>
      <div className="flex flex-wrap items-start gap-5">
        <div className="flex min-w-0 flex-[999_1_520px] flex-col gap-4">
          {Object.keys(groups).sort().map((d) => (
            <Card key={d} className="p-4">
              <p className="mb-2 px-2 text-sm font-extrabold">{dayTitle(d)}</p>
              {groups[d].map((r) => (
                <div key={r.id} className={cn('flex flex-wrap items-center gap-3 border-t px-2 py-3', (r.status === 'cancelled' || r.status === 'no_show') && 'opacity-55')}>
                  <span className={cn('flex size-10 shrink-0 items-center justify-center rounded-xl text-white', r.kind === 'room' ? 'bg-[var(--c-indigo)]' : 'bg-[var(--c-orange)]')}>
                    {r.kind === 'room' ? <BedDouble className="size-5" aria-hidden /> : <UtensilsCrossed className="size-5" aria-hidden />}
                  </span>
                  <div className="min-w-0 flex-1">
                    <p className="font-semibold">{r.guest} <span className="font-normal text-muted-foreground">· {r.kind === 'room' ? `${r.nights} night${r.nights === 1 ? '' : 's'}` : `${r.party} people`}</span></p>
                    <p className="text-xs text-muted-foreground">
                      {r.start_at.slice(11)} · {r.place}{r.phone && <> · <Phone className="inline size-3" aria-hidden /> {r.phone}</>}{r.advance > 0 && ` · advance ${inr(r.advance)}`}{r.note && ` · ${r.note}`}
                    </p>
                  </div>
                  <Badge tone={tone[r.status]}>{label[r.status]}</Badge>
                  {r.status === 'booked' && (
                    <div className="flex gap-1">
                      <Button size="sm" onClick={() => arrive(r)}><Check className="size-4" aria-hidden /> {r.kind === 'room' ? 'Check in' : 'Arrived'}</Button>
                      <Button size="sm" variant="ghost" onClick={() => status(r, 'no_show')}>No-show</Button>
                      <Button size="icon" variant="ghost" aria-label="Cancel booking" onClick={() => confirm(`Cancel ${r.guest}'s booking?`) && status(r, 'cancelled')}><X className="size-4" /></Button>
                    </div>
                  )}
                </div>
              ))}
            </Card>
          ))}
          {!list.length && <Card className="p-10 text-center text-sm text-muted-foreground">No bookings in this period.</Card>}
        </div>

        <Card className="flex min-w-0 flex-[1_1_340px] max-w-[440px] flex-col gap-3 p-6">
          <h2 className="flex items-center gap-2 text-xl font-extrabold"><CalendarPlus className="size-5 text-primary" aria-hidden /> New booking</h2>
          {hotel && <Segmented options={['Room', 'Table'] as const} value={f.kind === 'room' ? 'Room' : 'Table'} onChange={(v) => { const k = v === 'Room' ? 'room' : 'table'; setF({ ...f, kind: k, time: k === 'room' ? '12:00' : '20:00' }) }} />}
          <Field label="Guest name *"><Input value={f.guest} onChange={(e) => setF({ ...f, guest: e.target.value })} /></Field>
          <Field label="Mobile (confirmation on WhatsApp)"><Input value={f.phone} inputMode="numeric" onChange={(e) => setF({ ...f, phone: e.target.value.replace(/\D/g, '').slice(0, 10) })} /></Field>
          <div className="grid grid-cols-2 gap-3">
            <Field label={f.kind === 'room' ? 'Check-in date' : 'Date'}><Input type="date" value={f.date} min={today()} onChange={(e) => setF({ ...f, date: e.target.value })} /></Field>
            <Field label="Time"><Input type="time" value={f.time} onChange={(e) => setF({ ...f, time: e.target.value })} /></Field>
          </div>
          {f.kind === 'room' ? (
            <div className="grid grid-cols-2 gap-3">
              <Field label="Room *">
                <select value={f.room_id ?? ''} onChange={(e) => setF({ ...f, room_id: e.target.value ? Number(e.target.value) : null })} className="h-11 cursor-pointer rounded-xl bg-muted px-3 text-sm">
                  <option value="">Choose…</option>
                  {rooms.map((r) => <option key={r.id} value={r.id}>{r.no} · {r.type}</option>)}
                </select>
              </Field>
              <Field label="Nights"><Input value={String(f.nights)} inputMode="numeric" onChange={(e) => setF({ ...f, nights: Number(e.target.value.replace(/\D/g, '')) || 1 })} /></Field>
            </div>
          ) : (
            <div className="grid grid-cols-2 gap-3">
              <Field label="People"><Input value={String(f.party)} inputMode="numeric" onChange={(e) => setF({ ...f, party: Number(e.target.value.replace(/\D/g, '')) || 1 })} /></Field>
              <Field label="Table">
                <select value={f.table_id ?? ''} onChange={(e) => setF({ ...f, table_id: e.target.value ? Number(e.target.value) : null })} className="h-11 cursor-pointer rounded-xl bg-muted px-3 text-sm">
                  <option value="">Any table</option>
                  {tables.map((t) => <option key={t.id} value={t.id}>{t.name} · {t.seats} seats</option>)}
                </select>
              </Field>
            </div>
          )}
          <Field label="Advance received (₹)"><Input value={f.advanceRs} inputMode="decimal" onChange={(e) => setF({ ...f, advanceRs: e.target.value.replace(/[^\d.]/g, '') })} /></Field>
          <Field label="Note"><Input value={f.note} placeholder="Birthday cake, window seat…" onChange={(e) => setF({ ...f, note: e.target.value })} /></Field>
          <Button size="lg" onClick={save} disabled={!f.guest.trim()}>Save booking</Button>
        </Card>
      </div>
    </div>
  )
}
