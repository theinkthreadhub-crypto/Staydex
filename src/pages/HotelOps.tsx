import { CheckCircle2, ClipboardCheck, Copy, Globe, MoonStar, PackageSearch, Plus, Sparkles, TrendingUp, Wrench, X } from 'lucide-react'
import { useCallback, useEffect, useState } from 'react'
import { PRESETS } from '../components/DateRange'
import { Badge, Button, Card, Input, Segmented } from '../components/ui'
import { v2, type AuditDay, type Found, type HkRoom, type HotelReport, type RateRules, type RoomView, type Ticket, type WebBooking } from '../lib/api'
import { cn, inr } from '../lib/utils'
import { Toggle } from './SettingsMore'
import { Field } from './Setup'

const hkTone = { dirty: 'warning', stayover: 'primary', clean: 'success', maintenance: 'danger' } as const
const hkLabel = { dirty: 'To clean', stayover: 'Guest inside', clean: 'Clean', maintenance: 'Maintenance' }
const when = (iso: string) => new Date(iso).toLocaleString('en-IN', { day: 'numeric', month: 'short', hour: 'numeric', minute: '2-digit' })

/** Housekeeping: rooms to clean first (arrivals today), who is on them, mark clean. */
export function Housekeeping({ notify }: { notify: (m: string) => void }) {
  const [rooms, setRooms] = useState<HkRoom[]>([])
  const [show, setShow] = useState<'To clean' | 'All'>('To clean')
  const load = useCallback(() => v2.housekeeping().then(setRooms).catch((e) => notify(String(e))), [notify])
  useEffect(() => { load(); const t = setInterval(load, 15000); return () => clearInterval(t) }, [load])
  const list = rooms
    .filter((r) => show === 'All' || r.state === 'dirty' || r.state === 'stayover')
    .sort((a, b) => Number(b.arrival && b.state === 'dirty') - Number(a.arrival && a.state === 'dirty') || a.no.localeCompare(b.no, 'en', { numeric: true }))
  const dirty = rooms.filter((r) => r.state === 'dirty').length
  const run = (f: () => Promise<void>, m: string) => f().then(() => { notify(m); load() }).catch((e) => notify(String(e)))
  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center gap-3">
        <p className="text-sm font-semibold text-muted-foreground">{dirty} to clean · {rooms.filter((r) => r.state === 'stayover').length} with guests · {rooms.filter((r) => r.arrival && r.state === 'dirty').length} needed today</p>
        <Segmented options={['To clean', 'All'] as const} value={show} onChange={setShow} className="ml-auto min-w-[220px]" />
      </div>
      <div className="grid grid-cols-[repeat(auto-fill,minmax(230px,1fr))] gap-4">
        {list.map((r) => (
          <Card key={r.id} className="flex flex-col gap-2 p-5">
            <div className="flex items-center">
              <b className="text-[22px] tracking-tight">{r.no}</b>
              <Badge tone={hkTone[r.state]} className="ml-auto">{hkLabel[r.state]}</Badge>
            </div>
            <span className="text-sm text-muted-foreground">{r.type}{r.guest ? ` · ${r.guest}` : ''}</span>
            {r.arrival && r.state === 'dirty' && <span className="text-xs font-bold text-danger">Guest arrives today: clean first</span>}
            {r.tickets > 0 && <span className="text-xs font-semibold text-warning">{r.tickets} open maintenance ticket{r.tickets === 1 ? '' : 's'}</span>}
            {(r.state === 'dirty' || r.state === 'stayover') && (
              <Input aria-label={`Who cleans room ${r.no}`} placeholder="Who is cleaning" defaultValue={r.by} onBlur={(e) => e.target.value !== r.by && run(() => v2.hkAssign(r.id, e.target.value), `Room ${r.no}: ${e.target.value || 'nobody'} assigned`)} />
            )}
            {r.state === 'dirty' && <Button onClick={() => run(() => v2.hkClean(r.id), `Room ${r.no} is clean and ready`)}><Sparkles className="size-4" aria-hidden /> Mark clean</Button>}
          </Card>
        ))}
        {!list.length && <Card className="col-span-full flex flex-col items-center gap-2 p-10 text-center"><CheckCircle2 className="size-8 text-success" aria-hidden /><p className="font-bold">All rooms are clean</p></Card>}
      </div>
    </div>
  )
}

/** Maintenance tickets: per room or common area; an urgent one can take a free room out of sale. */
export function Maintenance({ rooms, notify }: { rooms: RoomView[]; notify: (m: string) => void }) {
  const [list, setList] = useState<Ticket[]>([])
  const [open, setOpen] = useState(true)
  const [f, setF] = useState({ room: '', issue: '', priority: 'normal', block: false })
  const load = useCallback(() => v2.maintTickets(open).then(setList).catch((e) => notify(String(e))), [open, notify])
  useEffect(() => { load() }, [load])
  const save = async () => {
    try {
      await v2.addMaintTicket(f.room ? Number(f.room) : null, f.issue, f.priority, f.block)
      notify('Ticket saved')
      setF({ room: '', issue: '', priority: 'normal', block: false })
      load()
    } catch (err) { notify(String(err)) }
  }
  return (
    <div className="flex flex-wrap items-start gap-5">
      <div className="flex min-w-0 flex-[999_1_520px] flex-col gap-3">
        <Segmented options={['Open', 'All'] as const} value={open ? 'Open' : 'All'} onChange={(v) => setOpen(v === 'Open')} className="max-w-[220px]" />
        {list.map((t) => (
          <Card key={t.id} className={cn('flex flex-wrap items-center gap-3 p-4', t.status === 'done' && 'opacity-60')}>
            <Wrench className={cn('size-5', t.priority === 'urgent' ? 'text-danger' : 'text-muted-foreground')} aria-hidden />
            <div className="min-w-0 flex-1">
              <p className="font-semibold">{t.room === 'Common area' ? 'Common area' : `Room ${t.room}`} · {t.issue}</p>
              <p className="text-xs text-muted-foreground">#{t.id} · {when(t.created_at)}{t.user ? ` · ${t.user}` : ''}{t.block ? ' · room out of sale' : ''}{t.done_at ? ` · fixed ${when(t.done_at)}${t.note ? ` (${t.note})` : ''}` : ''}</p>
            </div>
            <Badge tone={t.priority === 'urgent' ? 'danger' : t.priority === 'normal' ? 'warning' : 'neutral'}>{t.priority}</Badge>
            {t.status === 'open' && <Button size="sm" onClick={() => { const n = prompt('What was done?') ?? ''; v2.closeMaintTicket(t.id, n).then(() => { notify(`Ticket #${t.id} closed`); load() }).catch((e) => notify(String(e))) }}><ClipboardCheck className="size-4" aria-hidden /> Fixed</Button>}
          </Card>
        ))}
        {!list.length && <Card className="p-10 text-center text-sm text-muted-foreground">No {open ? 'open ' : ''}tickets.</Card>}
      </div>
      <Card className="flex min-w-0 flex-[1_1_340px] max-w-[440px] flex-col gap-3 p-6">
        <h2 className="flex items-center gap-2 text-xl font-extrabold"><Wrench className="size-5 text-primary" aria-hidden /> New ticket</h2>
        <Field label="Room">
          <select value={f.room} onChange={(e) => setF({ ...f, room: e.target.value })} className="h-11 cursor-pointer rounded-xl bg-muted px-3 text-sm">
            <option value="">Common area</option>{rooms.map((r) => <option key={r.id} value={r.id}>{r.no} · {r.type}</option>)}
          </select>
        </Field>
        <Field label="Problem *"><Input value={f.issue} onChange={(e) => setF({ ...f, issue: e.target.value })} placeholder="AC not cooling, tap leaking…" /></Field>
        <Segmented options={['low', 'normal', 'urgent'] as const} value={f.priority as 'low'} onChange={(v) => setF({ ...f, priority: v })} />
        {f.room && <Toggle checked={f.block} onChange={(v) => setF({ ...f, block: v })} label="Take the room out of sale" hint="It shows as Maintenance until the ticket is fixed, then goes to cleaning" />}
        <Button onClick={save} disabled={!f.issue.trim()}><Plus className="size-4" aria-hidden /> Save ticket</Button>
      </Card>
    </div>
  )
}

/** Lost & found register. */
export function LostFound({ rooms, notify }: { rooms: RoomView[]; notify: (m: string) => void }) {
  const [list, setList] = useState<Found[]>([])
  const [f, setF] = useState({ room: '', item: '', by: '' })
  const load = useCallback(() => v2.lostFound().then(setList).catch((e) => notify(String(e))), [notify])
  useEffect(() => { load() }, [load])
  const save = async () => {
    try { await v2.addLostFound(f.room ? Number(f.room) : null, f.item, f.by); notify('Saved in lost & found'); setF({ room: '', item: '', by: '' }); load() } catch (err) { notify(String(err)) }
  }
  const close = (x: Found, status: 'returned' | 'disposed') => {
    const to = status === 'returned' ? prompt('Given to (name, mobile)?') ?? '' : ''
    if (status === 'returned' && !to) return
    v2.closeLostFound(x.id, status, to).then(() => { notify(status === 'returned' ? 'Marked returned' : 'Marked disposed'); load() }).catch((e) => notify(String(e)))
  }
  return (
    <div className="flex flex-wrap items-start gap-5">
      <div className="flex min-w-0 flex-[999_1_520px] flex-col gap-3">
        {list.map((x) => (
          <Card key={x.id} className={cn('flex flex-wrap items-center gap-3 p-4', x.status !== 'kept' && 'opacity-60')}>
            <PackageSearch className="size-5 text-muted-foreground" aria-hidden />
            <div className="min-w-0 flex-1">
              <p className="font-semibold">{x.item}{x.room ? ` · Room ${x.room}` : ''}</p>
              <p className="text-xs text-muted-foreground">Found {when(x.found_at)}{x.found_by ? ` by ${x.found_by}` : ''}{x.status === 'returned' ? ` · returned to ${x.returned_to}` : x.status === 'disposed' ? ' · disposed' : ''}</p>
            </div>
            {x.status === 'kept' && <><Button size="sm" onClick={() => close(x, 'returned')}>Returned</Button><Button size="sm" variant="ghost" onClick={() => close(x, 'disposed')}>Disposed</Button></>}
          </Card>
        ))}
        {!list.length && <Card className="p-10 text-center text-sm text-muted-foreground">Nothing in lost & found.</Card>}
      </div>
      <Card className="flex min-w-0 flex-[1_1_340px] max-w-[440px] flex-col gap-3 p-6">
        <h2 className="flex items-center gap-2 text-xl font-extrabold"><PackageSearch className="size-5 text-primary" aria-hidden /> Item found</h2>
        <Field label="Where">
          <select value={f.room} onChange={(e) => setF({ ...f, room: e.target.value })} className="h-11 cursor-pointer rounded-xl bg-muted px-3 text-sm">
            <option value="">Common area</option>{rooms.map((r) => <option key={r.id} value={r.id}>Room {r.no}</option>)}
          </select>
        </Field>
        <Field label="What *"><Input value={f.item} onChange={(e) => setF({ ...f, item: e.target.value })} placeholder="Black wallet, phone charger…" /></Field>
        <Field label="Found by"><Input value={f.by} onChange={(e) => setF({ ...f, by: e.target.value })} /></Field>
        <Button onClick={save} disabled={!f.item.trim()}><Plus className="size-4" aria-hidden /> Save</Button>
      </Card>
    </div>
  )
}

/** Night audit (close the business day) and hotel figures: occupancy, ADR, RevPAR, sources. */
export function NightAudit({ notify }: { notify: (m: string) => void }) {
  const [next, setNext] = useState('')
  const [list, setList] = useState<AuditDay[]>([])
  const [noShows, setNoShows] = useState(true)
  const [busy, setBusy] = useState(false)
  const [range, setRange] = useState<'This month' | 'Last 7 days' | 'Last 30 days'>('This month')
  const [rep, setRep] = useState<HotelReport | null>(null)
  const load = useCallback(() => v2.nightAudits().then(([n, l]) => { setNext(n); setList(l) }).catch((e) => notify(String(e))), [notify])
  useEffect(() => { load() }, [load])
  useEffect(() => {
    const p = PRESETS.find((x) => x.label === range) ?? PRESETS[0]
    const r = p.get()
    v2.hotelReport(r.from, r.to).then(setRep).catch((e) => notify(String(e)))
  }, [range, notify, list.length])
  const today = new Date().toLocaleDateString('en-CA')
  const close = async () => {
    if (!confirm(`Close ${new Date(`${next}T00:00`).toLocaleDateString('en-IN', { day: 'numeric', month: 'long' })}? Room charges for that night are posted to every guest in house${noShows ? ' and bookings that never arrived become no-show' : ''}. This cannot be undone.`)) return
    setBusy(true)
    try {
      const a = await v2.nightAudit(next, noShows)
      notify(`Day closed: ${a.occupied} of ${a.rooms} rooms, ${a.posted} nights posted, ${a.no_shows} no-shows`)
      load()
    } catch (err) {
      notify(String(err))
    } finally {
      setBusy(false)
    }
  }
  const kpi = (k: string, v: string) => (
    <Card key={k} className="p-4"><p className="text-xs font-semibold text-muted-foreground">{k}</p><p className="num mt-1 text-[26px] leading-none font-extrabold tracking-tight">{v}</p></Card>
  )
  return (
    <div className="flex flex-col gap-5">
      <Card className="flex flex-wrap items-center gap-4 p-6">
        <MoonStar className="size-8 text-primary" aria-hidden />
        <div className="min-w-0 flex-1">
          <h2 className="text-xl font-extrabold">Night audit</h2>
          <p className="text-sm text-muted-foreground">Closes a business day: posts that night's room charge to every guest in house, checks bookings that never came, and saves the day's figures. Do it once a day, after midnight or before the morning shift.</p>
        </div>
        {next && next <= today ? (
          <div className="flex flex-col items-end gap-2">
            <Toggle checked={noShows} onChange={setNoShows} label="Mark bookings that never arrived as no-show" />
            <Button size="lg" disabled={busy} onClick={close}>Close {new Date(`${next}T00:00`).toLocaleDateString('en-IN', { day: 'numeric', month: 'short' })}</Button>
          </div>
        ) : <Badge tone="success">Up to date</Badge>}
      </Card>
      <div className="flex flex-wrap items-center gap-3">
        <h2 className="text-lg font-extrabold">Hotel figures</h2>
        <Segmented options={['Last 7 days', 'This month', 'Last 30 days'] as const} value={range} onChange={setRange} className="ml-auto min-w-[320px]" />
      </div>
      {rep && (
        <>
          <div className="grid grid-cols-[repeat(auto-fill,minmax(160px,1fr))] gap-3">
            {kpi('Occupancy', `${(rep.occupancy_bp / 100).toFixed(1)}%`)}
            {kpi('ADR (avg. rate)', inr(rep.adr))}
            {kpi('RevPAR', inr(rep.revpar))}
            {kpi('Room revenue', inr(rep.room_revenue))}
            {kpi('Room nights', String(rep.room_nights))}
            {kpi('Arrivals / departures', `${rep.arrivals} / ${rep.departures}`)}
            {kpi('No-shows / cancelled', `${rep.no_shows} / ${rep.cancellations}`)}
          </div>
          <div className="flex flex-wrap items-start gap-5">
            <Card className="min-w-0 flex-[999_1_520px] overflow-x-auto p-4">
              <p className="mb-2 px-2 text-sm font-extrabold">By day</p>
              <table className="w-full text-sm">
                <thead><tr className="text-left text-xs text-muted-foreground"><th className="px-2 py-1">Day</th><th className="px-2 text-right">Occupied</th><th className="px-2 text-right">Occupancy</th><th className="px-2 text-right">Room revenue</th><th className="px-2 text-right">Closed</th></tr></thead>
                <tbody>
                  {rep.days.slice().reverse().map((d) => {
                    const a = list.find((x) => x.day === d.day)
                    return (
                      <tr key={d.day} className="border-t">
                        <td className="px-2 py-1.5">{new Date(`${d.day}T00:00`).toLocaleDateString('en-IN', { weekday: 'short', day: 'numeric', month: 'short' })}</td>
                        <td className="num px-2 text-right">{d.occupied} / {d.rooms}</td>
                        <td className="num px-2 text-right">{d.rooms ? Math.round((d.occupied / d.rooms) * 100) : 0}%</td>
                        <td className="num px-2 text-right">{inr(d.room_revenue)}</td>
                        <td className="px-2 text-right">{a ? <Badge tone="success">Closed</Badge> : '—'}</td>
                      </tr>
                    )
                  })}
                </tbody>
              </table>
            </Card>
            <Card className="flex min-w-0 flex-[1_1_300px] max-w-[440px] flex-col gap-2 p-5">
              <p className="text-sm font-extrabold">Bookings by source</p>
              {rep.sources.map(([s, n, nights]) => (
                <div key={s} className="flex items-center gap-2 text-sm"><span className="flex-1">{s}</span><b className="num">{n}</b><span className="w-24 text-right text-xs text-muted-foreground">{nights} nights</span></div>
              ))}
              {!rep.sources.length && <p className="text-sm text-muted-foreground">No bookings in this period.</p>}
            </Card>
          </div>
        </>
      )}
      {list.length > 0 && (
        <Card className="p-4">
          <p className="mb-2 px-2 text-sm font-extrabold">Closed days</p>
          {list.slice(0, 14).map((a) => (
            <div key={a.day} className="flex flex-wrap items-center gap-3 border-t px-2 py-2 text-sm">
              <b className="w-28">{new Date(`${a.day}T00:00`).toLocaleDateString('en-IN', { day: 'numeric', month: 'short', year: 'numeric' })}</b>
              <span className="text-muted-foreground">{a.occupied}/{a.rooms} rooms · room {inr(a.room_revenue)} · sales {inr(a.sales)} (cash {inr(a.cash)}, online {inr(a.online)}) · {a.no_shows} no-shows · {a.user || 'owner'}</span>
            </div>
          ))}
        </Card>
      )}
    </div>
  )
}

/** Online booking page and rate rules (dynamic pricing): in Rooms → Manage rooms. */
export function OnlineAndRates({ notify }: { notify: (m: string) => void }) {
  const [w, setW] = useState<WebBooking | null>(null)
  const [r, setR] = useState<RateRules | null>(null)
  useEffect(() => {
    v2.webBookingInfo().then(setW).catch((e) => notify(String(e)))
    v2.rateRules().then((x) => setR({ weekend_pct: x.weekend_pct ?? 0, busy_at: x.busy_at ?? 0, busy_pct: x.busy_pct ?? 0, seasons: x.seasons ?? [] })).catch(() => {})
  }, [notify])
  const num = (v: string) => Number(v.replace(/[^\d-]/g, '')) || 0
  const saveW = async (on: boolean) => {
    if (!w) return
    try { await v2.saveWebBooking(on, w.note, w.checkin); setW({ ...w, on }); notify(on ? 'Online booking is open' : 'Online booking is closed') } catch (err) { notify(String(err)) }
  }
  const saveR = async () => { if (!r) return; try { await v2.saveRateRules(r); notify('Rate rules saved') } catch (err) { notify(String(err)) } }
  return (
    <>
      {w && (
        <Card className="flex w-full flex-col gap-3 p-6">
          <h2 className="flex items-center gap-2 text-lg font-extrabold"><Globe className="size-5 text-primary" aria-hidden /> Online booking</h2>
          <p className="text-xs text-muted-foreground">Guests book on your own page: free rooms and rates come from this PC, the booking lands in the calendar (source Website) and the guest gets the WhatsApp confirmation. Pay at the hotel.</p>
          {!w.cloud && <p className="rounded-xl bg-warning-soft px-3 py-2 text-sm font-semibold text-warning">Connect the cloud first (Settings → Cloud sync).</p>}
          <div className="grid grid-cols-[1fr_120px] gap-2">
            <Field label="Note for guests"><Input value={w.note} placeholder="Couples need a valid ID" onChange={(e) => setW({ ...w, note: e.target.value })} /></Field>
            <Field label="Check-in time"><Input value={w.checkin} onChange={(e) => setW({ ...w, checkin: e.target.value.replace(/[^\d:]/g, '').slice(0, 5) })} /></Field>
          </div>
          <Toggle checked={w.on} onChange={saveW} label="Online booking open" hint={w.on ? 'Change the note? Turn off and on again to save it.' : undefined} />
          {w.on && w.link && (
            <div className="flex items-center gap-2 rounded-xl bg-muted px-3 py-2 text-sm">
              <span className="min-w-0 flex-1 truncate font-semibold">{w.link}</span>
              <Button variant="ghost" size="icon" aria-label="Copy link" onClick={() => navigator.clipboard?.writeText(w.link).then(() => notify('Link copied: put it on WhatsApp, Instagram or your website'))}><Copy className="size-4" /></Button>
            </div>
          )}
        </Card>
      )}
      {r && (
        <Card className="flex w-full flex-col gap-3 p-6">
          <h2 className="flex items-center gap-2 text-lg font-extrabold"><TrendingUp className="size-5 text-primary" aria-hidden /> Rate rules</h2>
          <p className="text-xs text-muted-foreground">Rates go up (or down, with a minus) on weekends, busy nights and seasons. Used as the suggested rate in bookings and check-in, and on the online booking page.</p>
          <div className="grid grid-cols-3 gap-2">
            <Field label="Fri & Sat nights %"><Input value={String(r.weekend_pct)} inputMode="numeric" onChange={(e) => setR({ ...r, weekend_pct: num(e.target.value) })} /></Field>
            <Field label="Busy when sold %"><Input value={String(r.busy_at)} inputMode="numeric" onChange={(e) => setR({ ...r, busy_at: num(e.target.value) })} /></Field>
            <Field label="Busy night %"><Input value={String(r.busy_pct)} inputMode="numeric" onChange={(e) => setR({ ...r, busy_pct: num(e.target.value) })} /></Field>
          </div>
          {r.seasons.map((x, i) => (
            <div key={i} className="grid grid-cols-[1fr_84px_84px_64px_auto] items-end gap-2">
              <Field label="Season"><Input value={x.name} placeholder="Wedding season" onChange={(e) => setR({ ...r, seasons: r.seasons.map((y, j) => (j === i ? { ...y, name: e.target.value } : y)) })} /></Field>
              <Field label="From MM-DD"><Input value={x.from} placeholder="11-15" onChange={(e) => setR({ ...r, seasons: r.seasons.map((y, j) => (j === i ? { ...y, from: e.target.value.slice(0, 5) } : y)) })} /></Field>
              <Field label="To MM-DD"><Input value={x.to} placeholder="12-15" onChange={(e) => setR({ ...r, seasons: r.seasons.map((y, j) => (j === i ? { ...y, to: e.target.value.slice(0, 5) } : y)) })} /></Field>
              <Field label="%"><Input value={String(x.pct)} onChange={(e) => setR({ ...r, seasons: r.seasons.map((y, j) => (j === i ? { ...y, pct: num(e.target.value) } : y)) })} /></Field>
              <Button variant="ghost" size="icon" aria-label="Remove season" onClick={() => setR({ ...r, seasons: r.seasons.filter((_, j) => j !== i) })}><X className="size-4" /></Button>
            </div>
          ))}
          <Button variant="secondary" size="sm" className="self-start" onClick={() => setR({ ...r, seasons: [...r.seasons, { name: '', from: '', to: '', pct: 20 }] })}><Plus className="size-4" aria-hidden /> Add season</Button>
          <Button onClick={saveR}>Save rate rules</Button>
        </Card>
      )}
    </>
  )
}
