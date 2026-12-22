import { Download, FileText, Pencil, Printer, ShieldCheck } from 'lucide-react'
import { useCallback, useEffect, useState } from 'react'
import { DateRange, PRESETS } from '../components/DateRange'
import { Badge, Button, Card, Input } from '../components/ui'
import { isDesktop, v2, v3, type ForeignDoc, type GuestReg, type RegRow, type Settings } from '../lib/api'
import { Field } from './Setup'

const ID_TYPES = ['Aadhaar', 'Passport', 'Driving licence', 'Voter ID', 'PAN', 'Other']
const PURPOSES = ['Business', 'Tourism', 'Personal', 'Wedding / event', 'Medical', 'Other']
const select = 'h-11 cursor-pointer rounded-xl bg-muted px-3 text-sm'

export const emptyForeign = (): ForeignDoc => ({ dob: '', passport_no: '', passport_place: '', passport_issued: '', passport_expiry: '', visa_no: '', visa_type: '', visa_place: '', visa_issued: '', visa_expiry: '', arrived_india: '', arrived_from: '', contact_abroad: '' })
export const emptyReg = (): GuestReg => ({ gender: '', age: 0, nationality: 'Indian', coming_from: '', going_to: '', purpose: '', foreign: emptyForeign() })
export const isForeign = (n: string) => !!n.trim() && !/^india(n)?$/i.test(n.trim())

/** Police register details (gender, age, nationality, trip) and, for a foreign guest, the Form C passport and visa. */
export function RegFields({ reg, onChange }: { reg: GuestReg; onChange: (r: GuestReg) => void }) {
  const set = (k: keyof GuestReg, v: string | number) => onChange({ ...reg, [k]: v })
  const setF = (k: keyof ForeignDoc) => (e: { target: { value: string } }) => onChange({ ...reg, foreign: { ...reg.foreign, [k]: e.target.value } })
  const foreign = isForeign(reg.nationality)
  return (
    <>
      <p className="mt-1 text-[13px] font-semibold text-muted-foreground">Police register</p>
      <div className="grid grid-cols-3 gap-3">
        <Field label="Gender">
          <select value={reg.gender} onChange={(e) => set('gender', e.target.value)} className={select}><option value="">Choose</option><option>Male</option><option>Female</option><option>Other</option></select>
        </Field>
        <Field label="Age"><Input value={reg.age ? String(reg.age) : ''} inputMode="numeric" onChange={(e) => set('age', Number(e.target.value.replace(/\D/g, '').slice(0, 3)) || 0)} /></Field>
        <Field label="Nationality">
          <select value={foreign || reg.nationality === '' ? 'Other' : 'Indian'} onChange={(e) => set('nationality', e.target.value === 'Indian' ? 'Indian' : '')} className={select}><option>Indian</option><option value="Other">Other</option></select>
        </Field>
      </div>
      {foreign || reg.nationality === '' ? <Field label="Country *"><Input value={reg.nationality} onChange={(e) => set('nationality', e.target.value)} placeholder="Nepal, Germany…" /></Field> : null}
      <div className="grid grid-cols-3 gap-3">
        <Field label="Coming from"><Input value={reg.coming_from} onChange={(e) => set('coming_from', e.target.value)} placeholder="City" /></Field>
        <Field label="Going next to"><Input value={reg.going_to} onChange={(e) => set('going_to', e.target.value)} placeholder="City" /></Field>
        <Field label="Purpose">
          <select value={reg.purpose} onChange={(e) => set('purpose', e.target.value)} className={select}><option value="">Choose</option>{PURPOSES.map((p) => <option key={p}>{p}</option>)}</select>
        </Field>
      </div>
      {(foreign || reg.nationality === '') && (
        <>
          <p className="mt-1 text-[13px] font-semibold text-muted-foreground">Passport and visa (Form C, report within 24 hours)</p>
          <div className="grid grid-cols-2 gap-3">
            <Field label="Passport no. *"><Input value={reg.foreign.passport_no} onChange={setF('passport_no')} /></Field>
            <Field label="Issued on"><Input type="date" value={reg.foreign.passport_issued} onChange={setF('passport_issued')} /></Field>
            <Field label="Valid till"><Input type="date" value={reg.foreign.passport_expiry} onChange={setF('passport_expiry')} /></Field>
            <Field label="Issued at"><Input value={reg.foreign.passport_place} onChange={setF('passport_place')} /></Field>
            <Field label="Date of birth"><Input type="date" value={reg.foreign.dob} onChange={setF('dob')} /></Field>
            <Field label="Visa no."><Input value={reg.foreign.visa_no} onChange={setF('visa_no')} /></Field>
            <Field label="Visa type"><Input value={reg.foreign.visa_type} onChange={setF('visa_type')} placeholder="Tourist, e-Visa" /></Field>
            <Field label="Visa issued on"><Input type="date" value={reg.foreign.visa_issued} onChange={setF('visa_issued')} /></Field>
            <Field label="Visa valid till"><Input type="date" value={reg.foreign.visa_expiry} onChange={setF('visa_expiry')} /></Field>
            <Field label="Visa issued at"><Input value={reg.foreign.visa_place} onChange={setF('visa_place')} /></Field>
            <Field label="Arrived in India on"><Input type="date" value={reg.foreign.arrived_india} onChange={setF('arrived_india')} /></Field>
            <Field label="Arrived from"><Input value={reg.foreign.arrived_from} onChange={setF('arrived_from')} placeholder="Country" /></Field>
          </div>
          <Field label="Contact address abroad"><Input value={reg.foreign.contact_abroad} onChange={setF('contact_abroad')} /></Field>
        </>
      )}
    </>
  )
}

const dt = (iso: string | null) => (iso ? new Date(iso).toLocaleString('en-IN', { day: '2-digit', month: 'short', hour: 'numeric', minute: '2-digit' }) : '')
const dmy = (d: string) => (d ? new Date(`${d}T00:00`).toLocaleDateString('en-IN', { day: '2-digit', month: 'short', year: 'numeric' }) : '')
const ga = (r: RegRow) => [r.reg.gender ? r.reg.gender[0] : '', r.reg.age ? String(r.reg.age) : ''].filter(Boolean).join(' / ')
const idOf = (r: RegRow) => [r.id_type, r.id_proof].filter(Boolean).join(' ')
const fileDay = (d: string) => d.replace(/-/g, '')

/** The police guest register as an A4 landscape PDF. */
async function registerPdf(shop: string, from: string, to: string, rows: RegRow[]): Promise<Uint8Array> {
  const [{ jsPDF }, { default: autoTable }] = await Promise.all([import('jspdf'), import('jspdf-autotable')])
  const doc = new jsPDF({ unit: 'mm', format: 'a4', orientation: 'landscape' })
  const M = 10, W = 297
  doc.setFont('helvetica', 'bold').setFontSize(14).text(shop || 'Hotel', M, 14)
  doc.setFontSize(11).text('Guest register', W - M, 14, { align: 'right' })
  doc.setFont('helvetica', 'normal').setFontSize(9).setTextColor(90).text(`Check-ins ${dmy(from)} to ${dmy(to)} · ${rows.length} guests`, M, 20)
  doc.setTextColor(20)
  autoTable(doc, {
    startY: 24,
    margin: { left: M, right: M },
    head: [['#', 'Check-in', 'Room', 'Guest name', 'Gender / age', 'Nationality', 'Mobile', 'Address', 'ID', 'Guests', 'Coming from', 'Going to', 'Purpose', 'Check-out', 'Signature']],
    body: rows.map((r, i) => [String(i + 1), dt(r.check_in), r.room, r.guest, ga(r), r.reg.nationality || 'Indian', r.phone, r.address, idOf(r) + (isForeign(r.reg.nationality) && r.reg.foreign.visa_no ? ` · Visa ${r.reg.foreign.visa_no}` : ''), String(r.guests), r.reg.coming_from, r.reg.going_to, r.reg.purpose, dt(r.check_out), '']),
    styles: { fontSize: 7.5, cellPadding: 1.4, valign: 'top' },
    headStyles: { fillColor: [240, 240, 240], textColor: 20, fontStyle: 'bold' },
    columnStyles: { 0: { cellWidth: 7 }, 7: { cellWidth: 38 }, 14: { cellWidth: 20 } },
    theme: 'grid',
  })
  return new Uint8Array(doc.output('arraybuffer'))
}

/** Form C details of one foreign guest, ready to type into indianfrro.gov.in. */
async function formCPdf(shop: string, address: string, r: RegRow): Promise<Uint8Array> {
  const [{ jsPDF }, { default: autoTable }] = await Promise.all([import('jspdf'), import('jspdf-autotable')])
  const doc = new jsPDF({ unit: 'mm', format: 'a4' })
  const f = r.reg.foreign, M = 14
  doc.setFont('helvetica', 'bold').setFontSize(15).text('Form C details (foreign guest)', M, 18)
  doc.setFont('helvetica', 'normal').setFontSize(9).setTextColor(90)
  doc.text('Submit on https://indianfrro.gov.in (Form C) within 24 hours of arrival. HoReCa One does not submit it.', M, 24)
  doc.setTextColor(20)
  const [first, ...rest] = r.guest.trim().split(/\s+/)
  autoTable(doc, {
    startY: 30,
    margin: { left: M, right: M },
    body: [
      ['Hotel', `${shop}${address ? `, ${address}` : ''}`],
      ['Given name', first ?? ''], ['Surname', rest.join(' ')], ['Gender', r.reg.gender], ['Date of birth', dmy(f.dob)], ['Nationality', r.reg.nationality],
      ['Passport number', f.passport_no], ['Passport issued at', f.passport_place], ['Passport issued on', dmy(f.passport_issued)], ['Passport valid till', dmy(f.passport_expiry)],
      ['Visa number', f.visa_no], ['Visa type', f.visa_type], ['Visa issued at', f.visa_place], ['Visa issued on', dmy(f.visa_issued)], ['Visa valid till', dmy(f.visa_expiry)],
      ['Arrived in India on', dmy(f.arrived_india)], ['Arrived from', f.arrived_from], ['Arrived in hotel', dt(r.check_in)], ['Room', r.room],
      ['Coming from (in India)', r.reg.coming_from], ['Next destination', r.reg.going_to], ['Purpose of visit', r.reg.purpose],
      ['Mobile in India', r.phone], ['Address abroad', f.contact_abroad || r.address],
    ],
    styles: { fontSize: 10, cellPadding: 2.2 },
    columnStyles: { 0: { fontStyle: 'bold', cellWidth: 55 } },
    theme: 'grid',
  })
  return new Uint8Array(doc.output('arraybuffer'))
}

/** Rooms → Guest register: every check-in with the police register details, missing details, PDF / Excel and Form C. */
export function GuestRegister({ settings, notify }: { settings: Settings; notify: (m: string) => void }) {
  const [range, setRange] = useState(PRESETS[0].get())
  const [rows, setRows] = useState<RegRow[]>([])
  const [edit, setEdit] = useState<RegRow | null>(null)
  const load = useCallback(() => v2.guestRegister(range.from, range.to).then(setRows).catch((e) => notify(String(e))), [range, notify])
  useEffect(() => { load() }, [load])
  const shop = settings.shop_name ?? ''
  const foreign = rows.filter((r) => isForeign(r.reg.nationality))
  const incomplete = rows.filter((r) => r.missing.length).length
  const pdf = async () => {
    try { notify(`Register saved: ${await v3.saveDownload(`Guest register ${fileDay(range.from)}-${fileDay(range.to)}.pdf`, await registerPdf(shop, range.from, range.to, rows))}`) } catch (e) { notify(String(e)) }
  }
  const csv = async () => {
    const q = (s: string | number) => `"${String(s ?? '').replace(/"/g, '""')}"`
    const head = ['Check-in', 'Room', 'Guest', 'Gender', 'Age', 'Nationality', 'Mobile', 'Address', 'ID type', 'ID number', 'Guests', 'Coming from', 'Going to', 'Purpose', 'Check-out', 'Passport', 'Visa', 'Arrived in India']
    const lines = rows.map((r) => [dt(r.check_in), r.room, r.guest, r.reg.gender, r.reg.age || '', r.reg.nationality, r.phone, r.address, r.id_type, r.id_proof, r.guests, r.reg.coming_from, r.reg.going_to, r.reg.purpose, dt(r.check_out), r.reg.foreign.passport_no, r.reg.foreign.visa_no, r.reg.foreign.arrived_india].map(q).join(','))
    try { notify(`Saved: ${await v2.exportCsv(`Guest register ${range.from} to ${range.to}`, [head.join(','), ...lines].join('\n'))}`) } catch (e) { notify(String(e)) }
  }
  const formC = async (r: RegRow) => {
    try { notify(`Form C saved: ${await v3.saveDownload(`Form C ${r.guest.replace(/[^A-Za-z0-9 ]+/g, '')} ${fileDay(r.check_in.slice(0, 10))}.pdf`, await formCPdf(shop, settings.address ?? '', r))}`) } catch (e) { notify(String(e)) }
  }
  return (
    <div className="flex flex-col gap-5">
      <Card className="flex flex-wrap items-center gap-4 p-6">
        <ShieldCheck className="size-8 text-primary" aria-hidden />
        <div className="min-w-0 flex-1">
          <h2 className="text-xl font-extrabold">Guest register</h2>
          <p className="text-sm text-muted-foreground">Every check-in with the details the police register needs. Foreign guests: report Form C on indianfrro.gov.in within 24 hours.</p>
        </div>
        <div className="flex gap-2">
          <Button variant="secondary" onClick={csv} disabled={!rows.length}><Download className="size-4" aria-hidden /> Excel (CSV)</Button>
          <Button onClick={pdf} disabled={!rows.length || !isDesktop}><Printer className="size-4" aria-hidden /> Print register</Button>
        </div>
      </Card>
      <DateRange value={range} onChange={setRange} />
      <div className="flex flex-wrap gap-2">
        <Badge tone="neutral">{rows.length} guests</Badge>
        {incomplete > 0 && <Badge tone="warning">{incomplete} with missing details</Badge>}
        {foreign.length > 0 && <Badge tone="primary">{foreign.length} foreign · Form C</Badge>}
      </div>
      {edit && <GuestEditCard row={edit} notify={notify} onClose={() => setEdit(null)} onSaved={() => { setEdit(null); load() }} />}
      <Card className="overflow-x-auto p-0">
        <table className="w-full min-w-[980px] text-sm">
          <thead>
            <tr className="bg-muted text-left text-xs text-muted-foreground">
              <th className="px-3 py-2.5">Check-in</th><th className="px-3">Room</th><th className="px-3">Guest</th><th className="px-3">Gender / age</th><th className="px-3">Nationality</th>
              <th className="px-3">ID</th><th className="px-3">From → to</th><th className="px-3">Details</th><th className="px-3" />
            </tr>
          </thead>
          <tbody>
            {rows.map((r) => (
              <tr key={r.stay_id} className="border-t align-top">
                <td className="num px-3 py-2.5 whitespace-nowrap">{dt(r.check_in)}</td>
                <td className="px-3 py-2.5 font-semibold">{r.room}</td>
                <td className="px-3 py-2.5"><p className="font-semibold">{r.guest}</p><p className="text-xs text-muted-foreground">{[r.phone, r.address].filter(Boolean).join(' · ')}</p></td>
                <td className="px-3 py-2.5">{ga(r) || '—'}</td>
                <td className="px-3 py-2.5">{r.reg.nationality}</td>
                <td className="px-3 py-2.5">{idOf(r) || (r.has_photo ? 'Photo' : '—')}</td>
                <td className="px-3 py-2.5">{[r.reg.coming_from, r.reg.going_to].filter(Boolean).join(' → ') || '—'}</td>
                <td className="px-3 py-2.5">{r.missing.length ? <Badge tone="warning">Missing: {r.missing.join(', ')}</Badge> : <Badge tone="success">Complete</Badge>}</td>
                <td className="px-3 py-1.5 text-right whitespace-nowrap">
                  {isForeign(r.reg.nationality) && <Button variant="ghost" size="sm" disabled={!isDesktop} onClick={() => formC(r)}><FileText className="size-4" aria-hidden /> Form C</Button>}
                  <Button variant="ghost" size="icon" aria-label={`Edit ${r.guest}`} title="Edit details" onClick={() => setEdit(r)}><Pencil className="size-4" /></Button>
                </td>
              </tr>
            ))}
            {!rows.length && <tr><td colSpan={9} className="p-10 text-center text-muted-foreground">No check-ins in this period.</td></tr>}
          </tbody>
        </table>
      </Card>
    </div>
  )
}

function GuestEditCard({ row, notify, onClose, onSaved }: { row: RegRow; notify: (m: string) => void; onClose: () => void; onSaved: () => void }) {
  const [f, setF] = useState({ guest: row.guest, phone: row.phone, id_type: row.id_type || 'Aadhaar', id_proof: row.id_proof, address: row.address })
  const [reg, setReg] = useState<GuestReg>({ ...emptyReg(), ...row.reg, foreign: { ...emptyForeign(), ...row.reg.foreign } })
  const set = (k: keyof typeof f) => (e: { target: { value: string } }) => setF((s) => ({ ...s, [k]: e.target.value }))
  const save = async () => {
    if (reg.nationality === '') return notify('Enter the guest\'s country')
    try {
      await v2.editGuest({ stay_id: row.stay_id, ...f, reg })
      notify(`${f.guest}: details saved`)
      onSaved()
    } catch (e) {
      notify(String(e))
    }
  }
  return (
    <Card className="flex max-w-[760px] flex-col gap-3 p-6">
      <h2 className="text-xl font-extrabold">Edit guest · Room {row.room}</h2>
      <div className="grid grid-cols-2 gap-3">
        <Field label="Guest name *"><Input value={f.guest} onChange={set('guest')} /></Field>
        <Field label="Mobile"><Input value={f.phone} inputMode="numeric" onChange={(e) => setF({ ...f, phone: e.target.value.replace(/\D/g, '').slice(0, 10) })} /></Field>
        <Field label="ID type"><select value={f.id_type} onChange={set('id_type')} className={select}>{ID_TYPES.map((t) => <option key={t}>{t}</option>)}</select></Field>
        <Field label="ID number"><Input value={f.id_proof} onChange={set('id_proof')} /></Field>
      </div>
      <Field label="Address"><Input value={f.address} onChange={set('address')} /></Field>
      <RegFields reg={reg} onChange={setReg} />
      <div className="flex gap-2">
        <Button onClick={save} disabled={!f.guest.trim()}>Save details</Button>
        <Button variant="ghost" onClick={onClose}>Cancel</Button>
      </div>
    </Card>
  )
}
