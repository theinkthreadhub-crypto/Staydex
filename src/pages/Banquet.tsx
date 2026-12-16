import { Building2, CalendarDays, Handshake, Plus, Receipt, Users, Wallet, X } from 'lucide-react'
import { useCallback, useEffect, useState } from 'react'
import { shift, today } from '../components/DateRange'
import { Badge, Button, Card, Input, Segmented } from '../components/ui'
import { v5, type Agent, type Commission, type EventExtra, type EventInput, type EventStatus, type EventView, type Hall } from '../lib/api'
import type { PaymentMode } from '../data/sample'
import { cn, inr } from '../lib/utils'
import { Field } from './Setup'

const tone = { enquiry: 'neutral', tentative: 'warning', confirmed: 'primary', done: 'success', cancelled: 'danger' } as const
const label = { enquiry: 'Enquiry', tentative: 'Tentative', confirmed: 'Confirmed', done: 'Billed', cancelled: 'Cancelled' }
const KINDS = ['Wedding', 'Reception', 'Birthday', 'Engagement', 'Meeting', 'Conference', 'Other']
const rs = (v: string) => Math.round((parseFloat(v) || 0) * 100)
const toRs = (p: number) => (p ? String(p / 100) : '')
const select = 'h-11 cursor-pointer rounded-xl bg-muted px-3 text-sm'

type Form = Omit<EventInput, 'hall_rate' | 'plate_rate' | 'extras'> & { hallRs: string; plateRs: string; extras: (Omit<EventExtra, 'amount'> & { rs: string })[] }

const blank = (hall: number): Form => ({
  id: 0, hall_id: hall, title: '', kind: 'Wedding', client: '', phone: '', company: '', gstin: '', day: shift(7), start_time: '18:00', end_time: '23:00', guests: 100,
  status: 'enquiry', hallRs: '', plateRs: '', plate_gst: 5, plates: 100, extras: [], menu: '', notes: '',
})

/** Banquet & events: halls, the enquiry → confirmed → billed pipeline, advances and the final bill. */
export function Banquet({ notify }: { notify: (m: string) => void }) {
  const [halls, setHalls] = useState<Hall[]>([])
  const [list, setList] = useState<EventView[]>([])
  const [range, setRange] = useState<'Next 30 days' | 'Next 90 days' | 'Past 30 days'>('Next 30 days')
  const [f, setF] = useState<Form>(blank(0))
  const [pay, setPay] = useState<Record<number, string>>({})
  const [mode, setMode] = useState<PaymentMode>('Cash')
  const [hallForm, setHallForm] = useState<{ name: string; capacity: string; rate: string } | null>(null)

  const load = useCallback(() => {
    const [from, to] = range === 'Past 30 days' ? [shift(-30), today()] : [today(), shift(range === 'Next 30 days' ? 30 : 90)]
    v5.events(from, to).then(setList).catch((e) => notify(String(e)))
    v5.halls().then((h) => { setHalls(h); setF((x) => (x.hall_id ? x : { ...x, hall_id: h[0]?.id ?? 0 })) }).catch(() => {})
  }, [range, notify])
  useEffect(() => load(), [load])

  const run = async (fn: () => Promise<unknown>, ok: string) => { try { await fn(); notify(ok); load() } catch (err) { notify(String(err)) } }

  const save = () => run(async () => {
    const { hallRs, plateRs, extras, ...rest } = f
    await v5.saveEvent({ ...rest, hall_rate: rs(hallRs), plate_rate: rs(plateRs), extras: extras.filter((x) => x.name.trim()).map((x) => ({ name: x.name, gst: x.gst, amount: rs(x.rs) })) })
    setF(blank(f.hall_id))
  }, `${f.title || 'Event'} saved`)

  const edit = (v: EventView) => setF({ ...v, hallRs: toRs(v.hall_rate), plateRs: toRs(v.plate_rate), extras: v.extras.map((x) => ({ name: x.name, gst: x.gst, rs: toRs(x.amount) })) })

  const addHall = () => run(async () => {
    if (!hallForm) return
    await v5.saveHall({ id: 0, name: hallForm.name, capacity: Number(hallForm.capacity) || 0, rate: rs(hallForm.rate), gst: 18 })
    setHallForm(null)
  }, 'Hall added')

  return (
    <div className="flex flex-wrap items-start gap-4">
      <div className="flex min-w-0 flex-[999_1_520px] flex-col gap-3">
        <div className="flex flex-wrap items-center gap-2">
          <h2 className="flex items-center gap-2 text-lg font-extrabold"><Building2 className="size-5 text-primary" aria-hidden /> Banquet & events</h2>
          <Segmented options={['Next 30 days', 'Next 90 days', 'Past 30 days'] as const} value={range} onChange={setRange} className="ml-auto min-w-[320px]" />
        </div>
        {halls.length === 0 && <Card className="p-6 text-sm text-muted-foreground">Add your first hall (right side) to start taking event enquiries.</Card>}
        {list.length === 0 && halls.length > 0 && <Card className="p-6 text-sm text-muted-foreground">No events in this period.</Card>}
        {list.map((v) => {
          const open = v.status !== 'done' && v.status !== 'cancelled'
          return (
            <Card key={v.id} className="flex flex-col gap-2 p-4">
              <div className="flex flex-wrap items-center gap-2">
                <span className="font-extrabold">{v.title}</span>
                <Badge tone={tone[v.status]}>{label[v.status]}</Badge>
                <span className="ml-auto text-sm font-semibold"><CalendarDays className="mr-1 inline size-4" aria-hidden />{new Date(`${v.day}T00:00`).toLocaleDateString('en-IN', { weekday: 'short', day: 'numeric', month: 'short' })} · {v.start_time}–{v.end_time}</span>
              </div>
              <p className="text-xs text-muted-foreground">
                {v.hall} · {v.kind} · <Users className="inline size-3" aria-hidden /> {v.guests} · {v.client}{v.phone && ` · ${v.phone}`}{v.company && ` · ${v.company}`}{v.menu && ` · ${v.menu}`}
              </p>
              <p className="text-sm">Total <b>{inr(v.total)}</b> · Advance <b>{inr(v.paid)}</b>{v.total > v.paid && <> · Balance <b className="text-warning">{inr(v.total - v.paid)}</b></>}{v.bill_no && <> · Bill <b>{v.bill_no}</b></>}</p>
              {open && (
                <div className="flex flex-wrap items-center gap-2">
                  {(['enquiry', 'tentative', 'confirmed'] as EventStatus[]).filter((s) => s !== v.status).map((s) => (
                    <Button key={s} variant="secondary" size="sm" onClick={() => run(() => v5.setEventStatus(v.id, s), `${v.title}: ${label[s]}${s === 'confirmed' && v.phone ? ' · confirmation queued on WhatsApp' : ''}`)}>{label[s]}</Button>
                  ))}
                  <Button variant="ghost" size="sm" onClick={() => edit(v)}>Edit</Button>
                  <Button variant="ghost" size="sm" onClick={() => run(() => v5.setEventStatus(v.id, 'cancelled'), `${v.title} cancelled`)}>Cancel</Button>
                </div>
              )}
              {open && (
                <div className="flex flex-wrap items-center gap-2">
                  <Input className="w-28" value={pay[v.id] ?? ''} placeholder="₹" inputMode="decimal" onChange={(e) => setPay({ ...pay, [v.id]: e.target.value.replace(/[^\d.]/g, '') })} />
                  <select value={mode} onChange={(e) => setMode(e.target.value as PaymentMode)} className={select}>{['Cash', 'UPI', 'Card'].map((m) => <option key={m}>{m}</option>)}</select>
                  <Button variant="secondary" size="sm" disabled={!rs(pay[v.id] ?? '')} onClick={() => run(async () => { await v5.eventPayment(v.id, 'advance', mode, rs(pay[v.id] ?? '')); setPay({ ...pay, [v.id]: '' }) }, 'Advance saved')}><Wallet className="size-4" aria-hidden /> Advance</Button>
                  <Button variant="ghost" size="sm" disabled={!rs(pay[v.id] ?? '')} onClick={() => run(async () => { await v5.eventPayment(v.id, 'refund', mode, rs(pay[v.id] ?? '')); setPay({ ...pay, [v.id]: '' }) }, 'Refund saved')}>Refund</Button>
                  <Button size="sm" className="ml-auto" onClick={() => run(() => v5.billEvent(v.id, mode, 0, []).then((b) => notify(`Bill ${b.no} · ${inr(b.total)}`)), 'Event billed')}><Receipt className="size-4" aria-hidden /> Make bill</Button>
                </div>
              )}
            </Card>
          )
        })}
      </div>

      <div className="flex min-w-[300px] flex-[1_1_360px] flex-col gap-4">
        <Card className="flex flex-col gap-3 p-6">
          <h2 className="text-lg font-extrabold">{f.id ? 'Edit event' : 'New event / enquiry'}</h2>
          <div className="grid grid-cols-2 gap-3">
            <Field label="Event name"><Input value={f.title} placeholder="Sharma wedding" onChange={(e) => setF({ ...f, title: e.target.value })} /></Field>
            <Field label="Type"><select value={f.kind} onChange={(e) => setF({ ...f, kind: e.target.value })} className={select}>{KINDS.map((k) => <option key={k}>{k}</option>)}</select></Field>
            <Field label="Client"><Input value={f.client} onChange={(e) => setF({ ...f, client: e.target.value })} /></Field>
            <Field label="Mobile"><Input value={f.phone} inputMode="tel" onChange={(e) => setF({ ...f, phone: e.target.value.replace(/\D/g, '').slice(0, 10) })} /></Field>
            <Field label="Hall"><select value={f.hall_id} onChange={(e) => setF({ ...f, hall_id: Number(e.target.value) })} className={select}>{halls.map((h) => <option key={h.id} value={h.id}>{h.name} · {h.capacity}</option>)}</select></Field>
            <Field label="Date"><Input type="date" value={f.day} onChange={(e) => setF({ ...f, day: e.target.value })} /></Field>
            <Field label="From"><Input type="time" value={f.start_time} onChange={(e) => setF({ ...f, start_time: e.target.value })} /></Field>
            <Field label="To"><Input type="time" value={f.end_time} onChange={(e) => setF({ ...f, end_time: e.target.value })} /></Field>
            <Field label="Guests"><Input value={String(f.guests)} inputMode="numeric" onChange={(e) => setF({ ...f, guests: Number(e.target.value.replace(/\D/g, '')) || 0 })} /></Field>
            <Field label="Hall rent (₹)"><Input value={f.hallRs} inputMode="decimal" placeholder={toRs(halls.find((h) => h.id === f.hall_id)?.rate ?? 0) || 'Hall rate'} onChange={(e) => setF({ ...f, hallRs: e.target.value.replace(/[^\d.]/g, '') })} /></Field>
            <Field label="Per plate (₹)"><Input value={f.plateRs} inputMode="decimal" onChange={(e) => setF({ ...f, plateRs: e.target.value.replace(/[^\d.]/g, '') })} /></Field>
            <Field label="Plates"><Input value={String(f.plates)} inputMode="numeric" onChange={(e) => setF({ ...f, plates: Number(e.target.value.replace(/\D/g, '')) || 0 })} /></Field>
          </div>
          {f.extras.map((x, i) => (
            <div key={i} className="grid grid-cols-[1fr_96px_72px_auto] items-end gap-2">
              <Field label="Extra"><Input value={x.name} placeholder="Decoration, DJ" onChange={(e) => setF({ ...f, extras: f.extras.map((y, j) => (j === i ? { ...y, name: e.target.value } : y)) })} /></Field>
              <Field label="₹"><Input value={x.rs} inputMode="decimal" onChange={(e) => setF({ ...f, extras: f.extras.map((y, j) => (j === i ? { ...y, rs: e.target.value.replace(/[^\d.]/g, '') } : y)) })} /></Field>
              <Field label="GST %"><select value={x.gst} onChange={(e) => setF({ ...f, extras: f.extras.map((y, j) => (j === i ? { ...y, gst: Number(e.target.value) } : y)) })} className={select}>{[0, 5, 12, 18, 28].map((g) => <option key={g} value={g}>{g}</option>)}</select></Field>
              <Button variant="ghost" size="icon" aria-label="Remove extra" onClick={() => setF({ ...f, extras: f.extras.filter((_, j) => j !== i) })}><X className="size-4" /></Button>
            </div>
          ))}
          <Button variant="secondary" size="sm" className="self-start" onClick={() => setF({ ...f, extras: [...f.extras, { name: '', rs: '', gst: 18 }] })}><Plus className="size-4" aria-hidden /> Add extra</Button>
          <div className="grid grid-cols-2 gap-3">
            <Field label="Company (GST bill)"><Input value={f.company} onChange={(e) => setF({ ...f, company: e.target.value })} /></Field>
            <Field label="GSTIN"><Input value={f.gstin} onChange={(e) => setF({ ...f, gstin: e.target.value.toUpperCase().slice(0, 15) })} /></Field>
          </div>
          <Field label="Menu"><Input value={f.menu} placeholder="Veg thali, 2 sweets" onChange={(e) => setF({ ...f, menu: e.target.value })} /></Field>
          <Field label="Stage"><Segmented options={['Enquiry', 'Tentative', 'Confirmed'] as const} value={label[f.status === 'tentative' || f.status === 'confirmed' ? f.status : 'enquiry'] as 'Enquiry'} onChange={(v) => setF({ ...f, status: v.toLowerCase() as EventStatus })} /></Field>
          <div className="flex gap-2">
            <Button size="lg" className="flex-1" onClick={save} disabled={!f.title.trim() || !f.client.trim() || !f.hall_id}>Save event</Button>
            {f.id > 0 && <Button size="lg" variant="ghost" onClick={() => setF(blank(f.hall_id))}>New</Button>}
          </div>
        </Card>

        <Card className="flex flex-col gap-3 p-6">
          <h2 className="text-lg font-extrabold">Halls</h2>
          {halls.map((h) => (
            <div key={h.id} className="flex items-center gap-2 text-sm">
              <span className="flex-1 font-semibold">{h.name}</span>
              <span className="text-muted-foreground">{h.capacity} guests · {inr(h.rate)}</span>
              <Button variant="ghost" size="icon" aria-label={`Remove ${h.name}`} onClick={() => run(() => v5.deleteHall(h.id), `${h.name} removed`)}><X className="size-4" /></Button>
            </div>
          ))}
          {hallForm ? (
            <div className="grid grid-cols-[1fr_80px_100px] gap-2">
              <Field label="Name"><Input value={hallForm.name} onChange={(e) => setHallForm({ ...hallForm, name: e.target.value })} /></Field>
              <Field label="Guests"><Input value={hallForm.capacity} inputMode="numeric" onChange={(e) => setHallForm({ ...hallForm, capacity: e.target.value.replace(/\D/g, '') })} /></Field>
              <Field label="Rent ₹"><Input value={hallForm.rate} inputMode="decimal" onChange={(e) => setHallForm({ ...hallForm, rate: e.target.value.replace(/[^\d.]/g, '') })} /></Field>
              <Button className="col-span-3" onClick={addHall} disabled={!hallForm.name.trim()}>Save hall</Button>
            </div>
          ) : (
            <Button variant="secondary" size="sm" className="self-start" onClick={() => setHallForm({ name: '', capacity: '200', rate: '' })}><Plus className="size-4" aria-hidden /> Add hall</Button>
          )}
        </Card>
      </div>
    </div>
  )
}

/** Travel agents and their commission %. */
export function Agents({ notify }: { notify: (m: string) => void }) {
  const [list, setList] = useState<Agent[]>([])
  const [f, setF] = useState({ name: '', phone: '', pct: '10' })
  const load = useCallback(() => v5.agents().then(setList).catch((e) => notify(String(e))), [notify])
  useEffect(() => { load() }, [load])
  const run = async (fn: () => Promise<unknown>, ok: string) => { try { await fn(); notify(ok); load() } catch (err) { notify(String(err)) } }
  return (
    <Card className="flex w-full flex-col gap-3 p-6">
      <h2 className="flex items-center gap-2 text-lg font-extrabold"><Handshake className="size-5 text-primary" aria-hidden /> Travel agents</h2>
      <p className="text-xs text-muted-foreground">Choose the agent on a booking (source Travel agent). At check-out the agent's commission is worked out on the room rent before GST; pay it from Night audit → Agent commission.</p>
      {list.map((a) => (
        <div key={a.id} className="flex items-center gap-2 text-sm">
          <span className="flex-1 font-semibold">{a.name}</span>
          <span className="text-muted-foreground">{a.pct}%{a.phone && ` · ${a.phone}`}{a.due > 0 && ` · due ${inr(a.due)}`}</span>
          <Button variant="ghost" size="icon" aria-label={`Remove ${a.name}`} onClick={() => run(() => v5.deleteAgent(a.id), `${a.name} removed`)}><X className="size-4" /></Button>
        </div>
      ))}
      <div className="grid grid-cols-[1fr_120px_72px] gap-2">
        <Field label="Agent"><Input value={f.name} placeholder="Yatra Travels" onChange={(e) => setF({ ...f, name: e.target.value })} /></Field>
        <Field label="Mobile"><Input value={f.phone} inputMode="tel" onChange={(e) => setF({ ...f, phone: e.target.value.replace(/\D/g, '').slice(0, 10) })} /></Field>
        <Field label="%"><Input value={f.pct} inputMode="numeric" onChange={(e) => setF({ ...f, pct: e.target.value.replace(/\D/g, '').slice(0, 2) })} /></Field>
      </div>
      <Button variant="secondary" onClick={() => run(async () => { await v5.saveAgent({ id: 0, name: f.name, phone: f.phone, gstin: '', pct: Number(f.pct) || 0, due: 0 }); setF({ name: '', phone: '', pct: '10' }) }, 'Agent saved')} disabled={!f.name.trim()}>Add agent</Button>
    </Card>
  )
}

/** Commission owed to travel agents; paying goes in the cash book as an expense. */
export function Commissions({ notify }: { notify: (m: string) => void }) {
  const [list, setList] = useState<Commission[]>([])
  const [agents, setAgents] = useState<Agent[]>([])
  const [mode, setMode] = useState('Cash')
  const load = useCallback(() => {
    v5.commissions(false).then(setList).catch(() => {})
    v5.agents().then(setAgents).catch(() => {})
  }, [])
  useEffect(() => load(), [load])
  const due = agents.filter((a) => a.due > 0)
  if (!list.length && !due.length) return null
  return (
    <Card className="flex w-full flex-col gap-3 p-6">
      <h2 className="flex items-center gap-2 text-lg font-extrabold"><Handshake className="size-5 text-primary" aria-hidden /> Agent commission</h2>
      {due.map((a) => (
        <div key={a.id} className="flex items-center gap-2 text-sm">
          <span className="flex-1 font-semibold">{a.name}</span>
          <b>{inr(a.due)}</b>
          <select value={mode} onChange={(e) => setMode(e.target.value)} className={cn(select, 'h-9')}>{['Cash', 'UPI', 'Bank'].map((m) => <option key={m}>{m}</option>)}</select>
          <Button size="sm" onClick={async () => { try { const n = await v5.payAgent(a.id, mode); notify(`${a.name} paid ${inr(n)} · added to the cash book`); load() } catch (err) { notify(String(err)) } }}>Pay</Button>
        </div>
      ))}
      <div className="flex flex-col gap-1">
        {list.slice(0, 20).map((c) => (
          <p key={c.id} className="text-xs text-muted-foreground">{c.at.slice(0, 10)} · {c.agent} · {c.guest}{c.bill_no && ` · ${c.bill_no}`} · {c.pct}% of {inr(c.base)} = <b>{inr(c.amount)}</b> · {c.status === 'paid' ? `paid ${c.mode}` : 'due'}</p>
        ))}
      </div>
    </Card>
  )
}
