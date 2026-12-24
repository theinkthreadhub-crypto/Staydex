import { BedDouble, CalendarPlus, Check, ChevronLeft, ChevronRight, Copy, Globe, Link2, Phone, UtensilsCrossed, X } from 'lucide-react'
import { useCallback, useEffect, useState } from 'react'
import { shift, today } from '../components/DateRange'
import { Badge, Button, Card, Input, Segmented } from '../components/ui'
import { Banquet } from './Banquet'
import { useFeatures } from '../lib/perms'
import { v2, v3, v5, type Agent, type Bar, type Edition, type Reservation, type ResvInput, type RoomCalendar, type TableBooking, type RoomView, type TableView } from '../lib/api'
import { cn, inr } from '../lib/utils'
import type { CheckInPrefill } from './Rooms'
import { Field } from './Setup'
import { Toggle } from './SettingsMore'

const tone = { booked: 'primary', arrived: 'success', cancelled: 'neutral', no_show: 'danger' } as const
const label = { booked: 'Booked', arrived: 'Arrived', cancelled: 'Cancelled', no_show: 'No-show' }

const dayTitle = (d: string) => {
  if (d === today()) return 'Today'
  if (d === shift(1)) return 'Tomorrow'
  return new Date(`${d}T00:00`).toLocaleDateString('en-IN', { weekday: 'long', day: 'numeric', month: 'short' })
}

/** Advance bookings: tables (with time and party size) and rooms (with nights). */
export function Bookings({ edition, notify, onCheckIn, onOpenTable, initialSearch }: { initialSearch?: string; edition: Edition; notify: (m: string) => void; onCheckIn: (p: CheckInPrefill) => void; onOpenTable: (tableId: number) => void }) {
  const hotel = edition === 'hotel'
  const [list, setList] = useState<Reservation[]>([])
  const [search, setSearch] = useState(initialSearch ?? '')
  const [tables, setTables] = useState<TableView[]>([])
  const [rooms, setRooms] = useState<RoomView[]>([])
  const blank = (): ResvInput & { date: string; time: string; advanceRs: string; rooms: number[]; rateRs: string } => ({
    kind: hotel ? 'room' : 'table', guest: '', phone: '', party: 2, table_id: null, room_id: null, start_at: '', nights: 1, advance: 0, note: '', date: today(), time: hotel ? '12:00' : '20:00', advanceRs: '',
    rooms: [], rateRs: '', source: 'Phone', group: '', agent_id: null,
  })
  const [f, setF] = useState(blank)
  const [view, setView] = useState<'List' | 'Calendar' | 'Banquet'>(hotel ? 'Calendar' : 'List')
  const has = useFeatures()
  const [agents, setAgents] = useState<Agent[]>([])
  useEffect(() => { if (hotel && has('agents')) v5.agents().then(setAgents).catch(() => {}) }, [hotel, has])
  // suggested rate for the first room and these nights (rate rules)
  const [suggest, setSuggest] = useState(0)
  const firstRoom = f.rooms[0] ?? f.room_id
  useEffect(() => {
    if (!hotel || !firstRoom || !f.date) return setSuggest(0)
    v2.suggestRate(firstRoom, f.date, f.nights).then(([avg]) => setSuggest(avg)).catch(() => setSuggest(0))
  }, [hotel, firstRoom, f.date, f.nights])
  const [calKey, setCalKey] = useState(0)

  // every booking from yesterday on, of any date; while searching, also the past year
  const searching = search.trim() !== ''
  const load = useCallback(() => v3.listReservations(shift(searching ? -365 : -1), shift(3650)).then(setList).catch((e) => notify(String(e))), [searching, notify])
  useEffect(() => { load() }, [load])
  useEffect(() => {
    v2.listTables().then(setTables).catch(() => {})
    if (hotel) v2.listRooms().then(setRooms).catch(() => {})
  }, [hotel])

  const save = async () => {
    try {
      const advance = Math.round((parseFloat(f.advanceRs) || 0) * 100)
      const typed = Math.round((parseFloat(f.rateRs) || 0) * 100)
      const base = rooms.find((r) => r.id === firstRoom)?.rate ?? 0
      const rate = typed || (suggest && suggest !== base ? suggest : 0)
      const chosen = f.kind === 'room' ? (f.rooms.length ? f.rooms : f.room_id ? [f.room_id] : []) : []
      if (chosen.length > 1) {
        await v2.saveGroupBooking({ guest: f.guest, phone: f.phone, start_at: `${f.date}T${f.time}`, nights: f.nights, rooms: chosen, advance, note: f.note, group: f.group, source: f.source, rate: typed, agent_id: f.agent_id })
      } else {
        await v3.saveReservation({ ...f, room_id: f.kind === 'room' ? chosen[0] ?? null : null, start_at: `${f.date}T${f.time}`, advance, rate })
      }
      notify(`Booking saved for ${f.guest}${chosen.length > 1 ? ` · ${chosen.length} rooms` : ''}${f.phone.length === 10 ? ' · confirmation queued on WhatsApp' : ''}`)
      setF(blank())
      setCalKey((k) => k + 1)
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
  // online check-in: WhatsApp the link (with WhatsApp on), else copy it for the front desk to send
  const checkinLink = async (r: Reservation) => {
    try {
      const s = await v2.sendCheckinLink(r.id, true)
      if (s.queued) notify(`Check-in link sent to ${r.guest} on WhatsApp`)
      else {
        await navigator.clipboard.writeText(s.message).catch(() => {})
        notify('Check-in link copied. Paste it to the guest on WhatsApp or SMS.')
      }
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

  const words = search.toLowerCase().split(/\s+/).filter(Boolean)
  const shownList = list.filter((r) => words.every((w) => `${r.guest} ${r.phone} ${r.note}`.toLowerCase().includes(w)))
  const groups = shownList.reduce<Record<string, Reservation[]>>((g, r) => { (g[r.start_at.slice(0, 10)] ??= []).push(r); return g }, {})
  const upcoming = list.filter((r) => r.status === 'booked' && r.start_at.slice(0, 10) >= today()).length

  return (
    <div className="flex flex-col gap-5">
      <header className="animate-pop flex flex-wrap items-end gap-4">
        <div>
          <p className="text-sm font-semibold text-muted-foreground">{upcoming} upcoming booking{upcoming === 1 ? '' : 's'}</p>
          <h1 className="mt-1 text-[34px] leading-tight font-extrabold tracking-[-0.035em]">Bookings</h1>
        </div>
        {hotel && <Segmented options={(has('banquet') ? ['Calendar', 'List', 'Banquet'] : ['Calendar', 'List']) as ('Calendar' | 'List' | 'Banquet')[]} value={view} onChange={setView} className="ml-auto min-w-[300px]" />}
        {view === 'List' && <Input aria-label="Search bookings" placeholder="Search guest or mobile" value={search} onChange={(e) => setSearch(e.target.value)} className={cn('w-[280px]', !hotel && 'ml-auto')} />}
      </header>
      <div className="flex flex-wrap items-start gap-5">
        {view === 'Banquet' && <div className="w-full"><Banquet notify={notify} /></div>}
        {view === 'Calendar' && <RoomCal key={calKey} notify={notify} onPick={(room, d) => setF((x) => ({ ...x, kind: 'room', room_id: room, rooms: [room], date: d, time: '12:00' }))} onChanged={load} />}
        <div className={cn('flex min-w-0 flex-[999_1_520px] flex-col gap-4', view !== 'List' && 'hidden')}>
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
                      {r.start_at.slice(11)} · {r.place}{r.group && r.group !== r.guest ? ` · group ${r.group}` : r.group ? ' · group' : ''}{r.phone && <> · <Phone className="inline size-3" aria-hidden /> {r.phone}</>}{r.advance > 0 && ` · advance ${inr(r.advance)}`}{(r.rate ?? 0) > 0 && ` · ${inr(r.rate!)}/night`}{r.source && ` · ${r.source}`}{r.note && ` · ${r.note}`}{r.ci_at ? ' · online check-in received' : r.ci_sent ? ' · check-in link sent' : ''}
                    </p>
                  </div>
                  <Badge tone={tone[r.status]}>{label[r.status]}</Badge>
                  {r.status === 'booked' && (
                    <div className="flex gap-1">
                      {r.kind === 'room' && !r.ci_at && <Button size="sm" variant="secondary" title="Send the guest a link to fill check-in details and ID before arriving" onClick={() => checkinLink(r)}><Link2 className="size-4" aria-hidden /> Check-in link</Button>}
                      <Button size="sm" onClick={() => arrive(r)}><Check className="size-4" aria-hidden /> {r.kind === 'room' ? 'Check in' : 'Arrived'}</Button>
                      <Button size="sm" variant="ghost" onClick={() => status(r, 'no_show')}>No-show</Button>
                      <Button size="icon" variant="ghost" aria-label="Cancel booking" onClick={() => confirm(`Cancel ${r.guest}'s booking?`) && status(r, 'cancelled')}><X className="size-4" /></Button>
                    </div>
                  )}
                </div>
              ))}
            </Card>
          ))}
          {!shownList.length && <Card className="p-10 text-center text-sm text-muted-foreground">{searching ? 'No booking matches this search.' : 'No upcoming bookings. Add one with New booking.'}</Card>}
        </div>

        <Card className={cn('flex min-w-0 flex-[1_1_340px] max-w-[440px] flex-col gap-3 p-6', view === 'Banquet' && 'hidden')}>
          <h2 className="flex items-center gap-2 text-xl font-extrabold"><CalendarPlus className="size-5 text-primary" aria-hidden /> New booking</h2>
          {hotel && <Segmented options={['Room', 'Table'] as const} value={f.kind === 'room' ? 'Room' : 'Table'} onChange={(v) => { const k = v === 'Room' ? 'room' : 'table'; setF({ ...f, kind: k, time: k === 'room' ? '12:00' : '20:00' }) }} />}
          <Field label="Guest name *"><Input value={f.guest} onChange={(e) => setF({ ...f, guest: e.target.value })} /></Field>
          <Field label="Mobile (confirmation on WhatsApp)"><Input value={f.phone} inputMode="numeric" onChange={(e) => setF({ ...f, phone: e.target.value.replace(/\D/g, '').slice(0, 10) })} /></Field>
          <div className="grid grid-cols-2 gap-3">
            <Field label={f.kind === 'room' ? 'Check-in date' : 'Date'}><Input type="date" value={f.date} min={today()} onChange={(e) => setF({ ...f, date: e.target.value })} /></Field>
            <Field label="Time"><Input type="time" value={f.time} onChange={(e) => setF({ ...f, time: e.target.value })} /></Field>
          </div>
          {f.kind === 'room' ? (
            <>
              <div className="flex flex-col gap-1.5">
                <span className="text-[13px] font-semibold text-muted-foreground">Rooms * (choose more than one for a group)</span>
                <div className="flex flex-wrap gap-1.5">
                  {rooms.map((r) => {
                    const on = f.rooms.includes(r.id)
                    return <button key={r.id} onClick={() => { const rs = on ? f.rooms.filter((x) => x !== r.id) : [...f.rooms, r.id]; setF({ ...f, rooms: rs, room_id: rs[0] ?? null }) }} title={`${r.type} · ${inr(r.rate)}/night`} className={cn('h-9 cursor-pointer rounded-full px-3 text-xs font-semibold', on ? 'bg-foreground text-background' : 'bg-muted text-muted-foreground')}>{r.no} · {r.type}</button>
                  })}
                </div>
              </div>
              <div className="grid grid-cols-3 gap-3">
                <Field label="Nights"><Input value={String(f.nights)} inputMode="numeric" onChange={(e) => setF({ ...f, nights: Number(e.target.value.replace(/\D/g, '')) || 1 })} /></Field>
                <Field label="Rate/night (₹)"><Input value={f.rateRs} inputMode="decimal" placeholder={suggest ? String(Math.round(suggest / 100)) : 'Room'} onChange={(e) => setF({ ...f, rateRs: e.target.value.replace(/[^\d.]/g, '') })} /></Field>
                <Field label="Source">
                  <select value={f.source} onChange={(e) => setF({ ...f, source: e.target.value })} className="h-11 cursor-pointer rounded-xl bg-muted px-3 text-sm">
                    {['Phone', 'Walk-in', 'Website', 'OTA', 'Travel agent', 'Corporate'].map((s) => <option key={s}>{s}</option>)}
                  </select>
                </Field>
              </div>
              {f.source === 'Travel agent' && agents.length > 0 && (
                <Field label="Travel agent">
                  <select value={f.agent_id ?? ''} onChange={(e) => setF({ ...f, agent_id: e.target.value ? Number(e.target.value) : null })} className="h-11 cursor-pointer rounded-xl bg-muted px-3 text-sm">
                    <option value="">Choose agent</option>
                    {agents.map((a) => <option key={a.id} value={a.id}>{a.name} · {a.pct}%</option>)}
                  </select>
                </Field>
              )}
              {f.rooms.length > 1 && <Field label="Group name"><Input value={f.group} placeholder={f.guest || 'Sharma wedding'} onChange={(e) => setF({ ...f, group: e.target.value })} /></Field>}
            </>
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
        {view === 'List' && <TableBookingCard notify={notify} />}
      </div>
    </div>
  )
}

/** Room calendar: rooms down, days across. A booking can be dragged to another room or day; an empty
 *  day opens a new booking for that room. Green = guest in house, blue = booked. */
function RoomCal({ notify, onPick, onChanged }: { notify: (m: string) => void; onPick: (room: number, day: string) => void; onChanged: () => void }) {
  const [from, setFrom] = useState(today())
  const [cal, setCal] = useState<RoomCalendar | null>(null)
  const [drag, setDrag] = useState<Bar | null>(null)
  const N = 14
  const load = useCallback(() => v2.roomCalendar(from, N).then(setCal).catch((e) => notify(String(e))), [from, notify])
  useEffect(() => { load() }, [load])
  const move = (d: number) => setFrom((f) => { const x = new Date(`${f}T00:00`); x.setDate(x.getDate() + d); return x.toLocaleDateString('en-CA') })
  const drop = async (room: number, day: string) => {
    const b = drag
    setDrag(null)
    if (!b || (b.room_id === room && b.start === day)) return
    try {
      await v2.moveBooking(b.id, room, day)
      notify(`${b.guest} moved`)
      load()
      onChanged()
    } catch (err) {
      notify(String(err))
    }
  }
  if (!cal) return null
  const idx = (d: string) => Math.round((new Date(`${d}T00:00`).getTime() - new Date(`${cal.days[0]}T00:00`).getTime()) / 864e5)
  const cols = `92px repeat(${N}, minmax(52px, 1fr))`
  return (
    <Card className="min-w-0 flex-[999_1_620px] overflow-x-auto p-4">
      <div className="mb-3 flex items-center gap-2">
        <Button variant="secondary" size="icon" aria-label="Earlier" onClick={() => move(-7)}><ChevronLeft className="size-4" /></Button>
        <Button variant="secondary" size="sm" onClick={() => setFrom(today())}>Today</Button>
        <Button variant="secondary" size="icon" aria-label="Later" onClick={() => move(7)}><ChevronRight className="size-4" /></Button>
        <span className="ml-2 text-sm font-semibold text-muted-foreground">Drag a blue booking to move it · click an empty day to book</span>
      </div>
      <div className="min-w-[820px]">
        <div className="grid border-b pb-2 text-center text-[11px] font-semibold text-muted-foreground" style={{ gridTemplateColumns: cols }}>
          <span />
          {cal.days.map((d) => {
            const x = new Date(`${d}T00:00`)
            return <span key={d} className={cn(d === today() && 'text-primary')}>{x.toLocaleDateString('en-IN', { weekday: 'short' })}<b className="block text-sm text-foreground">{x.getDate()}</b></span>
          })}
        </div>
        {cal.rooms.map((r) => (
          <div key={r.id} className="grid border-b" style={{ gridTemplateColumns: cols }}>
            <span className="row-start-1 flex flex-col justify-center py-2 pr-2" style={{ gridColumn: 1 }}>
              <b className="text-sm">{r.no}</b>
              <span className="truncate text-[11px] text-muted-foreground">{r.type}</span>
            </span>
            {cal.days.map((d, i) => (
              <button
                key={d}
                aria-label={`Book room ${r.no} on ${d}`}
                onClick={() => d >= today() && onPick(r.id, d)}
                onDragOver={(e) => { if (drag && d >= today()) e.preventDefault() }}
                onDrop={() => drop(r.id, d)}
                className={cn('row-start-1 h-12 cursor-pointer border-l', d < today() ? 'bg-muted/40' : 'hover:bg-primary-soft/50', d === today() && 'bg-primary-soft/30')}
                style={{ gridColumn: i + 2 }}
              />
            ))}
            {cal.bars.filter((b) => b.room_id === r.id).map((b) => {
              const s = Math.max(0, idx(b.start))
              const e = Math.min(N, idx(b.start) + b.nights)
              if (e <= s) return null
              return (
                <span
                  key={`${b.kind}${b.id}`}
                  draggable={b.kind === 'resv'}
                  onDragStart={() => setDrag(b)}
                  onDragEnd={() => setDrag(null)}
                  title={`${b.guest}${b.group && b.group !== b.guest ? ` · ${b.group}` : ''} · ${b.nights} night${b.nights === 1 ? '' : 's'} from ${b.start}${b.phone ? ` · ${b.phone}` : ''}${b.advance ? ` · advance ${inr(b.advance)}` : ''}`}
                  className={cn('row-start-1 z-10 mx-0.5 my-1.5 flex items-center truncate rounded-lg px-2 text-xs font-bold', b.kind === 'stay' ? 'bg-success-soft text-success' : 'cursor-grab bg-primary-soft text-primary-soft-foreground', b.overdue && 'bg-danger/10 text-danger')}
                  style={{ gridColumn: `${s + 2} / ${e + 2}` }}
                >{b.guest}</span>
              )
            })}
          </div>
        ))}
        {!cal.rooms.length && <p className="p-8 text-center text-sm text-muted-foreground">No rooms yet. Add them in Rooms → Manage rooms.</p>}
      </div>
    </Card>
  )
}

/** Table bookings: online booking page, opening hours, how long a booking holds the table, and reminders. */
function TableBookingCard({ notify }: { notify: (m: string) => void }) {
  const [t, setT] = useState<TableBooking | null>(null)
  useEffect(() => { v2.tableBookingInfo().then(setT).catch(() => {}) }, [])
  if (!t) return null
  const save = async (n: TableBooking) => {
    try { await v2.saveTableBooking(n); setT(n); notify(n.on !== t.on ? (n.on ? 'Online table booking is open' : 'Online table booking is closed') : 'Table booking settings saved') } catch (err) { notify(String(err)) }
  }
  const hhmm = (v: string) => v.replace(/[^\d:]/g, '').slice(0, 5)
  return (
    <Card className="flex w-full flex-col gap-3 p-6">
      <h2 className="flex items-center gap-2 text-lg font-extrabold"><Globe className="size-5 text-primary" aria-hidden /> Table booking</h2>
      <p className="text-xs text-muted-foreground">A table booking holds the table for one sitting, so the same table cannot be booked twice in that time. Guests can book on your own page: it shows only free times, picks the smallest free table that fits and sends the WhatsApp confirmation.</p>
      {!t.cloud && <p className="rounded-xl bg-warning-soft px-3 py-2 text-sm font-semibold text-warning">For the online page, connect the cloud first (Settings → Cloud sync).</p>}
      <div className="grid grid-cols-3 gap-2">
        <Field label="Opens"><Input value={t.open} onChange={(e) => setT({ ...t, open: hhmm(e.target.value) })} placeholder="12:00" /></Field>
        <Field label="Closes"><Input value={t.close} onChange={(e) => setT({ ...t, close: hhmm(e.target.value) })} placeholder="23:00" /></Field>
        <Field label="One sitting (min)"><Input value={String(t.slot)} inputMode="numeric" onChange={(e) => setT({ ...t, slot: Number(e.target.value.replace(/\D/g, '').slice(0, 3)) || 0 })} /></Field>
      </div>
      <Field label="Note for guests"><Input value={t.note} placeholder="Tables are held for 15 minutes" onChange={(e) => setT({ ...t, note: e.target.value })} /></Field>
      <Toggle checked={t.reminders} onChange={(v) => save({ ...t, reminders: v })} label="WhatsApp reminder" hint="Table: about 2 hours before. Room: on the morning of arrival." />
      <Toggle checked={t.on} onChange={(v) => save({ ...t, on: v })} label="Online table booking open" />
      {t.on && t.link && (
        <div className="flex items-center gap-2 rounded-xl bg-muted px-3 py-2 text-sm">
          <span className="min-w-0 flex-1 truncate font-semibold">{t.link}</span>
          <Button variant="ghost" size="icon" aria-label="Copy link" onClick={() => navigator.clipboard?.writeText(t.link).then(() => notify('Link copied: put it on WhatsApp, Instagram or Google'))}><Copy className="size-4" /></Button>
        </div>
      )}
      <Button variant="secondary" onClick={() => save(t)}>Save</Button>
    </Card>
  )
}
