import { Building2, IdCard, LogOut, Plus, ReceiptText, Undo2, UtensilsCrossed, X } from 'lucide-react'
import { useCallback, useEffect, useState } from 'react'
import { computeTotals, pickFile, v2, v5, type Agent, type Folio, type RoomView, type Settings } from '../lib/api'
import { printBill } from '../lib/print'
import { cn, inr } from '../lib/utils'
import { Field } from '../pages/Setup'
import { DiscountInput, discountPaise, newPay, noDiscount, PayBox, payPayload, type Discount, type PayState } from './PayBox'
import { Button, Card, Input, Segmented } from './ui'

const KIND: Record<string, string> = { room: 'Room', restaurant: 'Restaurant', room_service: 'Room service', laundry: 'Laundry', minibar: 'Minibar', extra_bed: 'Extra bed', late_checkout: 'Late check-out', other: 'Other' }
const CHARGE_KINDS = ['laundry', 'minibar', 'extra_bed', 'late_checkout', 'other'] as const
const GST_OF: Record<string, string> = { laundry: '18', minibar: '18', extra_bed: '5', late_checkout: '5', other: '18' }
const nightsSince = (iso: string | null) => (iso ? Math.max(1, Math.ceil((Date.now() - new Date(iso).getTime()) / 864e5)) : 1)
const withGst = (p: number, g: number) => Math.round((p * (100 + g)) / 100)

/** Guest folio of an in-house room: every charge, money taken, company billing, and check-out. */
export function FolioPanel({ room, settings, notify, onService, onDone }: { room: RoomView; settings: Settings; notify: (m: string) => void; onService: () => void; onDone: () => void }) {
  const [nights, setNights] = useState(String(Math.max(room.nights ?? 1, nightsSince(room.check_in))))
  const [f, setF] = useState<Folio | null>(null)
  const [tab, setTab] = useState<'Folio' | 'Charge' | 'Pay' | 'Company'>('Folio')
  const [pay, setPay] = useState<PayState>(newPay('UPI'))
  const [discount, setDiscount] = useState<Discount>(noDiscount)
  const [companyMode, setCompanyMode] = useState('Credit')
  const n = Number(nights) || 1
  const load = useCallback(() => { if (room.stay_id) v2.getFolio(room.stay_id, n).then(setF).catch((e) => notify(String(e))) }, [room.stay_id, n, notify])
  useEffect(() => { load() }, [load])
  if (!f) return null

  const live = f.lines.filter((l) => !l.void)
  const guestLines = live.filter((l) => l.folio === 'guest')
  const sub = guestLines.reduce((s, l) => s + l.price * l.qty, 0)
  const disc = discountPaise(discount, sub)
  const guestTotal = guestLines.length ? computeTotals(guestLines.map((l) => ({ price: l.price, qty: l.qty, gst: l.gst })), disc).total : 0
  const due = guestTotal - f.paid
  const run = async (fn: () => Promise<unknown>, msg: string) => { try { await fn(); notify(msg); load() } catch (err) { notify(String(err)) } }

  const checkOut = async () => {
    let parts = { mode: 'Cash' as typeof pay.mode, split: [] as { mode: string; amount: number }[] }
    if (due > 0) {
      const p = payPayload(pay, due)
      if (p.error) return notify(p.error)
      parts = { mode: p.mode, split: p.split }
    }
    try {
      const bills = await v2.checkOutFolio({ stay_id: f.stay_id, nights: n, mode: parts.mode, split: parts.split as never, discount: disc, company_mode: companyMode })
      notify(`${bills.map((b) => `${b.no} ${b.customer} ${inr(b.total)}`).join(' · ')} saved. Room ${room.no} set to cleaning.`)
      if (settings.print_auto_bill === '1') for (const b of bills) await printBill(b.no, settings).catch((err) => notify(`Saved, but printing failed: ${String(err).replace(/^Error: /, '')}`))
      onDone()
    } catch (err) {
      notify(String(err))
    }
  }

  return (
    <Card className="flex w-full flex-col gap-3 p-6">
      <h2 className="text-xl font-extrabold">Room {room.no} · {f.guest}</h2>
      <p className="text-sm text-muted-foreground">
        Checked in {new Date(f.check_in).toLocaleString('en-IN', { day: 'numeric', month: 'short', hour: 'numeric', minute: '2-digit' })} · {inr(f.rate)}/night{f.company ? ` · ${f.company} pays ${f.company_pays === 'all' ? 'everything' : 'the room'}` : ''}
      </p>
      <Button variant="secondary" onClick={onService}><UtensilsCrossed className="size-4" aria-hidden /> Room service order</Button>
      <Segmented options={['Folio', 'Charge', 'Pay', 'Company'] as const} value={tab} onChange={setTab} />

      {tab === 'Folio' && (
        <ul className="flex max-h-[300px] flex-col overflow-y-auto rounded-2xl bg-muted p-2 text-sm">
          {f.lines.map((l, i) => (
            <li key={`${l.id}-${i}`} className={cn('flex items-center gap-2 rounded-xl px-2 py-1.5', l.void && 'line-through opacity-50')}>
              <span className="min-w-0 flex-1">
                <span className="block truncate font-semibold" title={l.name}>{l.name}</span>
                <span className="text-xs text-muted-foreground">{KIND[l.kind] ?? l.kind}{l.qty > 1 ? ` · ${l.qty} × ${inr(l.price)}` : ''} · GST {l.gst}%{l.folio === 'company' ? ' · company' : ''}{l.id === 0 ? ' · not posted yet' : ''}</span>
              </span>
              <b className="num">{inr(withGst(l.price * l.qty, l.gst))}</b>
              {l.id > 0 && !l.void && l.kind !== 'room' && (
                <Button variant="ghost" size="icon" aria-label={`Remove ${l.name}`} onClick={() => { const r = prompt(`Why remove "${l.name}"?`); if (r) run(() => v2.voidCharge(l.id, r), 'Charge removed') }}><X className="size-4" /></Button>
              )}
            </li>
          ))}
          {f.payments.map((p, i) => (
            <li key={`p${p.id}-${i}`} className="flex items-center gap-2 rounded-xl px-2 py-1.5 text-success">
              <span className="min-w-0 flex-1 truncate font-semibold">{p.kind === 'refund' ? 'Refund' : p.kind === 'advance' ? 'Advance' : 'Payment'} · {p.mode}{p.note ? ` · ${p.note}` : ''}</span>
              <b className="num">{p.kind === 'refund' ? '+' : '−'} {inr(p.amount)}</b>
            </li>
          ))}
        </ul>
      )}

      {tab === 'Charge' && <ChargeForm stayId={f.stay_id} company={!!f.company} onDone={(m) => { notify(m); load(); setTab('Folio') }} notify={notify} />}
      {tab === 'Pay' && <PaymentForm stayId={f.stay_id} paid={f.paid} onDone={(m) => { notify(m); load(); setTab('Folio') }} notify={notify} />}
      {tab === 'Company' && <CompanyForm folio={f} onDone={(m) => { notify(m); load(); setTab('Folio') }} notify={notify} />}
      {tab === 'Company' && <GuestExtras stayId={f.stay_id} notify={notify} />}

      <div className="flex flex-col gap-2 rounded-2xl bg-muted p-4 text-sm">
        <div className="flex items-center"><label htmlFor="nights">Nights</label><input id="nights" value={nights} onChange={(e) => setNights(e.target.value.replace(/\D/g, '').slice(0, 3))} className="num ml-auto h-8 w-20 rounded-lg bg-card px-2.5 text-right font-semibold" /></div>
        <div className="flex items-center"><label htmlFor="rdisc">Discount</label><DiscountInput id="rdisc" value={discount} onChange={setDiscount} /></div>
        <div className="flex"><span>Guest bill</span><b className="num ml-auto">{inr(guestTotal)}</b></div>
        {f.company_total > 0 && <div className="flex"><span><Building2 className="mr-1 inline size-4" aria-hidden />{f.company} bill</span><b className="num ml-auto">{inr(f.company_total)}</b></div>}
        <div className="flex text-success"><span>Paid so far</span><b className="num ml-auto">{inr(f.paid)}</b></div>
      </div>
      <div className="flex items-baseline"><span className="font-semibold text-muted-foreground">{due >= 0 ? 'To collect' : 'To give back'}</span><b className={cn('num ml-auto text-[34px] tracking-tight', due < 0 && 'text-danger')}>{inr(Math.abs(due))}</b></div>
      {due < 0 && <p className="-mt-2 text-sm text-danger">More was paid than the guest's bill. Give back {inr(-due)} (Pay → Give back) before check-out.</p>}
      {due > 0 && <PayBox value={pay} onChange={setPay} total={due} customer={f.guest} />}
      {f.company_total > 0 && (
        <Field label={`${f.company} pays by`}>
          <select value={companyMode} onChange={(e) => setCompanyMode(e.target.value)} className="h-11 cursor-pointer rounded-xl bg-muted px-3 text-sm">
            <option value="Credit">Due (company account)</option><option>Cash</option><option>UPI</option><option>Card</option>
          </select>
        </Field>
      )}
      <Button size="lg" disabled={due < 0} onClick={checkOut}><LogOut className="size-4" aria-hidden /> Check out and bill</Button>
    </Card>
  )
}

function ChargeForm({ stayId, company, notify, onDone }: { stayId: number; company: boolean; notify: (m: string) => void; onDone: (m: string) => void }) {
  const [c, setC] = useState({ kind: 'laundry', name: '', qty: '1', price: '', gst: '18', incl: true, folio: '' })
  const save = async () => {
    try {
      await v2.postCharge({ stay_id: stayId, kind: c.kind, name: c.name || KIND[c.kind], qty: Number(c.qty) || 1, price: Math.round((parseFloat(c.price) || 0) * 100), gst: Number(c.gst), gst_incl: c.incl, folio: c.folio })
      onDone(`${c.name || KIND[c.kind]} added to the room`)
    } catch (err) {
      notify(String(err))
    }
  }
  return (
    <div className="flex flex-col gap-3">
      <div className="flex flex-wrap gap-1.5">
        {CHARGE_KINDS.map((k) => <button key={k} onClick={() => setC({ ...c, kind: k, gst: GST_OF[k] })} className={cn('h-9 cursor-pointer rounded-full px-3 text-xs font-semibold', c.kind === k ? 'bg-foreground text-background' : 'bg-muted text-muted-foreground')}>{KIND[k]}</button>)}
      </div>
      <Field label="What"><Input value={c.name} placeholder={c.kind === 'laundry' ? 'Laundry · 4 shirts' : KIND[c.kind]} onChange={(e) => setC({ ...c, name: e.target.value })} /></Field>
      <div className="grid grid-cols-3 gap-2">
        <Field label="Qty"><Input value={c.qty} inputMode="numeric" onChange={(e) => setC({ ...c, qty: e.target.value.replace(/\D/g, '').slice(0, 3) })} /></Field>
        <Field label={`Rate (₹) ${c.incl ? 'with' : 'before'} GST`}><Input value={c.price} inputMode="decimal" onChange={(e) => setC({ ...c, price: e.target.value.replace(/[^\d.]/g, '') })} /></Field>
        <Field label="GST">
          <select value={c.gst} onChange={(e) => setC({ ...c, gst: e.target.value })} className="h-11 cursor-pointer rounded-xl bg-muted px-3 text-sm">{['0', '5', '12', '18', '28'].map((g) => <option key={g} value={g}>{g}%</option>)}</select>
        </Field>
      </div>
      <label className="flex items-center gap-2 text-sm"><input type="checkbox" checked={c.incl} onChange={(e) => setC({ ...c, incl: e.target.checked })} /> Rate includes GST</label>
      {company && (
        <Field label="Charge to">
          <select value={c.folio} onChange={(e) => setC({ ...c, folio: e.target.value })} className="h-11 cursor-pointer rounded-xl bg-muted px-3 text-sm">
            <option value="">As the company rule says</option><option value="guest">Guest</option><option value="company">Company</option>
          </select>
        </Field>
      )}
      <Button onClick={save} disabled={!c.price}><Plus className="size-4" aria-hidden /> Add to room</Button>
    </div>
  )
}

function PaymentForm({ stayId, paid, notify, onDone }: { stayId: number; paid: number; notify: (m: string) => void; onDone: (m: string) => void }) {
  const [p, setP] = useState({ kind: 'payment' as 'payment' | 'refund', mode: 'UPI', amount: '', note: '' })
  const save = async () => {
    try {
      const amt = Math.round((parseFloat(p.amount) || 0) * 100)
      await v2.folioPayment(stayId, p.kind, p.mode, amt, p.note)
      onDone(`${p.kind === 'refund' ? 'Refund' : 'Payment'} of ${inr(amt)} saved`)
    } catch (err) {
      notify(String(err))
    }
  }
  return (
    <div className="flex flex-col gap-3">
      <Segmented options={['Take money', 'Give back'] as const} value={p.kind === 'payment' ? 'Take money' : 'Give back'} onChange={(v) => setP({ ...p, kind: v === 'Take money' ? 'payment' : 'refund' })} />
      <div className="grid grid-cols-2 gap-2">
        <Field label="Amount (₹)"><Input value={p.amount} inputMode="decimal" onChange={(e) => setP({ ...p, amount: e.target.value.replace(/[^\d.]/g, '') })} /></Field>
        <Field label="Mode">
          <select value={p.mode} onChange={(e) => setP({ ...p, mode: e.target.value })} className="h-11 cursor-pointer rounded-xl bg-muted px-3 text-sm"><option>Cash</option><option>UPI</option><option>Card</option></select>
        </Field>
      </div>
      <Field label="Note"><Input value={p.note} onChange={(e) => setP({ ...p, note: e.target.value })} placeholder={p.kind === 'refund' ? 'Balance of advance' : 'Second advance'} /></Field>
      {p.kind === 'refund' && <p className="text-xs text-muted-foreground">Paid so far {inr(paid)}.</p>}
      <Button onClick={save} disabled={!p.amount}>{p.kind === 'refund' ? <Undo2 className="size-4" aria-hidden /> : <ReceiptText className="size-4" aria-hidden />} {p.kind === 'refund' ? 'Give back' : 'Save payment'}</Button>
    </div>
  )
}

function CompanyForm({ folio, notify, onDone }: { folio: Folio; notify: (m: string) => void; onDone: (m: string) => void }) {
  const [c, setC] = useState({ name: folio.company, gstin: folio.company_gstin, pays: folio.company_pays })
  const save = async () => {
    try {
      await v2.setFolioCompany(folio.stay_id, c.name, c.gstin, c.pays)
      onDone(c.pays ? `${c.name} pays ${c.pays === 'all' ? 'everything' : 'the room'}: check-out makes two bills` : 'The guest pays everything')
    } catch (err) {
      notify(String(err))
    }
  }
  return (
    <div className="flex flex-col gap-3">
      <p className="text-xs text-muted-foreground">When a company pays, check-out makes a GST invoice in the company's name (with its GSTIN) and a separate bill for the guest's own charges.</p>
      <Field label="Company name"><Input value={c.name} onChange={(e) => setC({ ...c, name: e.target.value })} /></Field>
      <Field label="Company GSTIN"><Input value={c.gstin} onChange={(e) => setC({ ...c, gstin: e.target.value.toUpperCase().replace(/[^A-Z0-9]/g, '').slice(0, 15) })} /></Field>
      <Segmented options={['Guest pays all', 'Company pays room', 'Company pays all'] as const} value={c.pays === 'room' ? 'Company pays room' : c.pays === 'all' ? 'Company pays all' : 'Guest pays all'} onChange={(v) => setC({ ...c, pays: v === 'Company pays room' ? 'room' : v === 'Company pays all' ? 'all' : '' })} />
      <Button onClick={save}><Building2 className="size-4" aria-hidden /> Save company billing</Button>
    </div>
  )
}

/** Guest ID photo / scan kept with the stay, and the travel agent the guest came through. */
function GuestExtras({ stayId, notify }: { stayId: number; notify: (m: string) => void }) {
  const [agents, setAgents] = useState<Agent[]>([])
  useEffect(() => { v5.agents().then(setAgents).catch(() => {}) }, [])
  const upload = async () => {
    const path = await pickFile({ title: 'Guest ID photo or scan', filters: [{ name: 'Photo or PDF', extensions: ['jpg', 'jpeg', 'png', 'webp', 'pdf'] }] })
    if (!path) return
    try { await v5.saveIdPhoto(stayId, path); notify('ID photo saved with this stay') } catch (err) { notify(String(err)) }
  }
  return (
    <div className="flex flex-col gap-3 border-t border-border pt-3">
      <div className="flex gap-2">
        <Button variant="secondary" className="flex-1" onClick={upload}><IdCard className="size-4" aria-hidden /> Add ID photo</Button>
        <Button variant="ghost" onClick={() => v5.openIdPhoto(stayId).catch((e) => notify(String(e)))}>View ID</Button>
      </div>
      {agents.length > 0 && (
        <Field label="Travel agent">
          <select defaultValue="" onChange={(e) => v5.setAgent('stay', stayId, e.target.value ? Number(e.target.value) : null).then(() => notify(e.target.value ? 'Agent set: commission is worked out at check-out' : 'No agent')).catch((err) => notify(String(err)))} className="h-11 cursor-pointer rounded-xl bg-muted px-3 text-sm">
            <option value="">Direct (no agent)</option>
            {agents.map((a) => <option key={a.id} value={a.id}>{a.name} · {a.pct}%</option>)}
          </select>
        </Field>
      )}
    </div>
  )
}
