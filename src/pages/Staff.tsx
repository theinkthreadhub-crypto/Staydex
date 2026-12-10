import QRCode from 'qrcode'
import { Download, HandCoins, KeyRound, Pencil, Plus, UserRound } from 'lucide-react'
import { useCallback, useEffect, useState } from 'react'
import { today } from '../components/DateRange'
import { Badge, Button, Card, Input, Segmented } from '../components/ui'
import { v2, v3, type CashMode, type Employee, type PunchRow, type SalaryRow } from '../lib/api'
import { cn, inr } from '../lib/utils'
import { Field } from './Setup'

const TABS = ['Attendance', 'QR attendance', 'Salary', 'Staff'] as const
const MARKS = [
  { k: 'P', label: 'Present', cls: 'bg-success text-white' },
  { k: 'H', label: 'Half day', cls: 'bg-warning text-white' },
  { k: 'A', label: 'Absent', cls: 'bg-danger text-white' },
  { k: 'L', label: 'Paid leave', cls: 'bg-primary text-white' },
] as const
const thisMonth = () => today().slice(0, 7)

/** HR: staff list, daily attendance, advances and monthly salary. */
export function Staff({ notify, initial }: { notify: (m: string) => void; initial?: string }) {
  const [tab, setTab] = useState<(typeof TABS)[number]>(TABS.find((t) => t === initial) ?? 'Attendance')
  const [staff, setStaff] = useState<Employee[]>([])
  const load = useCallback(() => v3.listEmployees().then(setStaff).catch((e) => notify(String(e))), [notify])
  useEffect(() => { load() }, [load])
  const active = staff.filter((s) => s.active)
  return (
    <div className="flex flex-col gap-5">
      <header className="animate-pop flex flex-wrap items-end gap-4">
        <div>
          <p className="text-sm font-semibold text-muted-foreground">{active.length} active staff</p>
          <h1 className="mt-1 text-[34px] leading-tight font-extrabold tracking-[-0.035em]">Staff & salary</h1>
        </div>
        <Segmented options={TABS} value={tab} onChange={setTab} className="ml-auto min-w-[460px]" />
      </header>
      {tab === 'Staff' && <StaffList staff={staff} notify={notify} onChanged={load} />}
      {tab === 'Attendance' && (active.length ? <Attendance staff={active} notify={notify} /> : <Empty onAdd={() => setTab('Staff')} />)}
      {tab === 'Salary' && <Salary notify={notify} />}
      {tab === 'QR attendance' && (active.length ? <QrAttendance staff={active} notify={notify} /> : <Empty onAdd={() => setTab('Staff')} />)}
    </div>
  )
}

function Empty({ onAdd }: { onAdd: () => void }) {
  return (
    <Card className="flex flex-col items-center gap-3 p-10 text-center">
      <UserRound className="size-8 text-muted-foreground" aria-hidden />
      <p className="font-semibold">No staff added yet</p>
      <Button onClick={onAdd}><Plus className="size-4" aria-hidden /> Add staff</Button>
    </Card>
  )
}

function Attendance({ staff, notify }: { staff: Employee[]; notify: (m: string) => void }) {
  const [day, setDay] = useState(today())
  const [marks, setMarks] = useState<Record<number, string>>({})
  const [dirty, setDirty] = useState(false)
  useEffect(() => {
    v3.getAttendance(day).then((r) => { setMarks(Object.fromEntries(r)); setDirty(false) }).catch((e) => notify(String(e)))
  }, [day, notify])
  const set = (id: number, k: string) => { setMarks((m) => ({ ...m, [id]: m[id] === k ? '' : k })); setDirty(true) }
  const save = async () => {
    try {
      await v3.markAttendance(day, staff.map((s) => [s.id!, marks[s.id!] ?? ''] as [number, string]))
      setDirty(false)
      notify(`Attendance saved for ${day}`)
    } catch (err) {
      notify(String(err))
    }
  }
  const count = (k: string) => staff.filter((s) => marks[s.id!] === k).length
  return (
    <Card className="p-5">
      <div className="mb-3 flex flex-wrap items-center gap-3">
        <label className="flex items-center gap-2 rounded-full bg-muted px-3 py-1.5 text-sm font-semibold">Date <input type="date" value={day} max={today()} onChange={(e) => e.target.value && setDay(e.target.value)} className="bg-transparent focus:outline-none" /></label>
        <span className="text-sm text-muted-foreground">{count('P')} present · {count('H')} half · {count('A')} absent · {count('L')} leave</span>
        <Button variant="secondary" size="sm" className="ml-auto" onClick={() => { setMarks(Object.fromEntries(staff.map((s) => [s.id!, 'P']))); setDirty(true) }}>Mark all present</Button>
        <Button size="sm" disabled={!dirty} onClick={save}>Save attendance</Button>
      </div>
      {staff.map((s) => (
        <div key={s.id} className="flex flex-wrap items-center gap-3 border-t py-3">
          <div className="min-w-[180px] flex-1"><p className="font-semibold">{s.name}</p><p className="text-xs text-muted-foreground">{s.job || 'Staff'}</p></div>
          <div className="flex gap-1.5">
            {MARKS.map((m) => (
              <button key={m.k} onClick={() => set(s.id!, m.k)} className={cn('h-9 min-w-[88px] cursor-pointer rounded-full px-3 text-[13px] font-semibold transition-colors', marks[s.id!] === m.k ? m.cls : 'bg-muted text-muted-foreground hover:text-foreground')}>{m.label}</button>
            ))}
          </div>
        </div>
      ))}
      <p className="mt-3 text-xs text-muted-foreground">Monthly-paid staff: days not marked count as present; absent days are cut from salary. Daily-paid staff: only present days, paid leave and half days are paid.</p>
    </Card>
  )
}

function Salary({ notify }: { notify: (m: string) => void }) {
  const [month, setMonth] = useState(thisMonth())
  const [rows, setRows] = useState<SalaryRow[]>([])
  const [extra, setExtra] = useState<Record<number, { bonus: string; ded: string; mode: CashMode; days?: string }>>({})
  const load = useCallback(() => v3.salarySheet(month).then(setRows).catch((e) => notify(String(e))), [month, notify])
  useEffect(() => { load() }, [load])
  const ex = (id: number) => extra[id] ?? { bonus: '', ded: '', mode: 'Cash' as CashMode }
  const rs = (v: string) => Math.round((parseFloat(v) || 0) * 100)
  /** present days typed by hand, if any */
  const manual = (r: SalaryRow) => { const d = ex(r.employee_id).days; return d === undefined || d === '' ? null : Math.min(r.days_in_month, Math.max(0, Math.round(parseFloat(d) * 2) / 2 || 0)) }
  const gross = (r: SalaryRow) => { const d = manual(r); return d === null ? r.gross : Math.round(r.pay_type === 'monthly' ? (r.rate * d) / r.days_in_month : r.rate * d) }
  const net = (r: SalaryRow) => Math.max(0, gross(r) + rs(ex(r.employee_id).bonus) - rs(ex(r.employee_id).ded) - r.advance)
  const pay = async (r: SalaryRow) => {
    const e = ex(r.employee_id)
    if (!confirm(`Pay ${r.name} ${inr(net(r))} for ${month} by ${e.mode}?`)) return
    try {
      const n = await v3.paySalary(r.employee_id, month, rs(e.bonus), rs(e.ded), e.mode, manual(r) ?? undefined)
      notify(`${r.name}: ${inr(n)} paid${r.phone ? ' · salary slip queued on WhatsApp' : ''}`)
      load()
    } catch (err) {
      notify(String(err))
    }
  }
  const exportCsv = async () => {
    const lines = rows.map((r) => [`"${r.name}"`, r.pay_type, (r.rate / 100).toFixed(2), r.present, r.half, r.absent, r.leave, r.paid_days, (r.gross / 100).toFixed(2), (r.advance / 100).toFixed(2), r.paid ? (r.paid[0] / 100).toFixed(2) : '', r.paid ? r.paid[1].slice(0, 10) : ''].join(','))
    try {
      notify(`Saved: ${await v2.exportCsv(`Salary ${month}`, ['Name,Pay type,Rate,Present,Half days,Absent,Paid leave,Paid days,Earned,Advance,Net paid,Paid on', ...lines].join('\n'))}`)
    } catch (err) {
      notify(String(err))
    }
  }
  const total = rows.reduce((s, r) => s + (r.paid ? r.paid[0] : net(r)), 0)
  return (
    <Card className="p-5">
      <div className="mb-3 flex flex-wrap items-center gap-3">
        <label className="flex items-center gap-2 rounded-full bg-muted px-3 py-1.5 text-sm font-semibold">Month <input type="month" value={month} max={thisMonth()} onChange={(e) => e.target.value && setMonth(e.target.value)} className="bg-transparent focus:outline-none" /></label>
        <span className="text-sm text-muted-foreground">Total salary <b className="num text-foreground">{inr(total)}</b></span>
        <Button variant="ghost" size="sm" className="ml-auto" disabled={!rows.length} onClick={exportCsv}><Download className="size-4" aria-hidden /> Excel (CSV)</Button>
      </div>
      <div className="overflow-x-auto">
        <table className="w-full text-sm">
          <thead>
            <tr className="bg-muted text-left text-xs text-muted-foreground">
              <th className="rounded-l-lg px-3 py-2.5">Name</th><th className="px-3">Days</th><th className="px-3 text-right">Earned</th><th className="px-3 text-right">Advance</th><th className="px-3">Bonus ₹</th><th className="px-3">Deduct ₹</th><th className="px-3 text-right">Net</th><th className="rounded-r-lg px-3" />
            </tr>
          </thead>
          <tbody>
            {rows.map((r) => {
              const e = ex(r.employee_id)
              const setE = (p: Partial<typeof e>) => setExtra({ ...extra, [r.employee_id]: { ...e, ...p } })
              return (
                <tr key={r.employee_id} className="border-t align-middle">
                  <td className="px-3 py-3"><p className="font-semibold">{r.name}</p><p className="text-xs text-muted-foreground">{r.pay_type === 'monthly' ? `${inr(r.rate)}/month` : `${inr(r.rate)}/day`}</p></td>
                  <td className="px-3">
                    {r.paid
                      ? <p className="num font-semibold">{r.paid_days} / {r.days_in_month}</p>
                      : <p className="flex items-center gap-1 font-semibold"><input aria-label={`Present days for ${r.name}`} title="Type the present days by hand, or leave as counted from attendance" value={e.days ?? String(r.paid_days)} inputMode="decimal" onChange={(x) => setE({ days: x.target.value.replace(/[^\d.]/g, '').slice(0, 4) })} className={cn('num h-8 w-14 rounded-lg px-2 text-right', manual(r) !== null && manual(r) !== r.paid_days ? 'bg-warning-soft text-warning' : 'bg-muted')} /><span className="num">/ {r.days_in_month}</span></p>}
                    <p className="text-xs text-muted-foreground">{r.present}P · {r.half}H · {r.absent}A · {r.leave}L{r.unmarked ? ` · ${r.unmarked} not marked` : ''}</p>
                  </td>
                  <td className="num px-3 text-right">{inr(gross(r))}</td>
                  <td className="num px-3 text-right">{r.advance ? `−${inr(r.advance)}` : '—'}</td>
                  {r.paid ? (
                    <>
                      <td colSpan={2} className="px-3 text-xs text-muted-foreground">Paid on {r.paid[1].slice(0, 10)}</td>
                      <td className="num px-3 text-right font-bold">{inr(r.paid[0])}</td>
                      <td className="px-3"><Badge tone="success">Paid</Badge></td>
                    </>
                  ) : (
                    <>
                      <td className="px-3"><input aria-label={`Bonus for ${r.name}`} value={e.bonus} inputMode="decimal" onChange={(x) => setE({ bonus: x.target.value.replace(/[^\d.]/g, '') })} className="num h-8 w-20 rounded-lg bg-muted px-2 text-right" /></td>
                      <td className="px-3"><input aria-label={`Deduction for ${r.name}`} value={e.ded} inputMode="decimal" onChange={(x) => setE({ ded: x.target.value.replace(/[^\d.]/g, '') })} className="num h-8 w-20 rounded-lg bg-muted px-2 text-right" /></td>
                      <td className="num px-3 text-right font-bold">{inr(net(r))}</td>
                      <td className="px-3">
                        <div className="flex gap-1">
                          <select aria-label="Payment mode" value={e.mode} onChange={(x) => setE({ mode: x.target.value as CashMode })} className="h-8 rounded-lg bg-muted px-1.5 text-xs font-semibold">{(['Cash', 'UPI', 'Bank'] as const).map((m) => <option key={m}>{m}</option>)}</select>
                          <Button size="sm" onClick={() => pay(r)}>Pay</Button>
                        </div>
                      </td>
                    </>
                  )}
                </tr>
              )
            })}
            {!rows.length && <tr><td colSpan={8} className="py-10 text-center text-muted-foreground">Add staff first.</td></tr>}
          </tbody>
        </table>
      </div>
      <p className="mt-3 text-xs text-muted-foreground">Paid salary goes to Accounts as an expense, and the slip goes to the staff member's WhatsApp.</p>
    </Card>
  )
}

function StaffList({ staff, notify, onChanged }: { staff: Employee[]; notify: (m: string) => void; onChanged: () => void }) {
  const blank: Employee & { salaryRs: string } = { name: '', phone: '', job: '', pay_type: 'monthly', salary: 0, joined: today(), active: true, salaryRs: '' }
  const [f, setF] = useState(blank)
  const [adv, setAdv] = useState<{ e: Employee; amount: string; mode: CashMode; note: string } | null>(null)
  const save = async () => {
    try {
      await v3.saveEmployee({ ...f, salary: Math.round((parseFloat(f.salaryRs) || 0) * 100) })
      notify(`${f.name} saved`)
      setF(blank)
      onChanged()
    } catch (err) {
      notify(String(err))
    }
  }
  const giveAdvance = async () => {
    if (!adv) return
    try {
      await v3.addAdvance(adv.e.id!, Math.round((parseFloat(adv.amount) || 0) * 100), adv.mode, adv.note)
      notify(`Advance ${inr(Math.round((parseFloat(adv.amount) || 0) * 100))} given to ${adv.e.name}. It will be cut from this month's salary.`)
      setAdv(null)
    } catch (err) {
      notify(String(err))
    }
  }
  return (
    <div className="flex flex-wrap items-start gap-5">
      <Card className="min-w-0 flex-[999_1_480px] p-4">
        {staff.map((s) => (
          <div key={s.id} className={cn('flex flex-wrap items-center gap-3 border-t px-2 py-3 first:border-0', !s.active && 'opacity-55')}>
            <div className="min-w-0 flex-1">
              <p className="font-semibold">{s.name} {!s.active && <Badge tone="neutral">Left</Badge>}</p>
              <p className="text-xs text-muted-foreground">{s.job || 'Staff'}{s.phone && ` · ${s.phone}`} · {s.pay_type === 'monthly' ? `${inr(s.salary)}/month` : `${inr(s.salary)}/day`}</p>
            </div>
            {s.active && <Button size="sm" variant="secondary" onClick={() => setAdv({ e: s, amount: '', mode: 'Cash', note: '' })}><HandCoins className="size-4" aria-hidden /> Advance</Button>}
            <Button size="icon" variant="ghost" aria-label={`Edit ${s.name}`} onClick={() => setF({ ...s, salaryRs: String(s.salary / 100) })}><Pencil className="size-4" /></Button>
          </div>
        ))}
        {!staff.length && <p className="py-10 text-center text-sm text-muted-foreground">No staff yet. Add your first staff member.</p>}
        {adv && (
          <div className="mt-3 flex flex-wrap items-end gap-2 rounded-2xl bg-muted p-4">
            <p className="w-full text-sm font-bold">Advance to {adv.e.name}</p>
            <Input aria-label="Advance amount" autoFocus placeholder="₹ amount" className="w-32 bg-card" value={adv.amount} inputMode="decimal" onChange={(e) => setAdv({ ...adv, amount: e.target.value.replace(/[^\d.]/g, '') })} />
            <select aria-label="Mode" value={adv.mode} onChange={(e) => setAdv({ ...adv, mode: e.target.value as CashMode })} className="h-11 rounded-xl bg-card px-3 text-sm">{(['Cash', 'UPI', 'Bank'] as const).map((m) => <option key={m}>{m}</option>)}</select>
            <Input aria-label="Note" placeholder="Note" className="min-w-[140px] flex-1 bg-card" value={adv.note} onChange={(e) => setAdv({ ...adv, note: e.target.value })} />
            <Button onClick={giveAdvance} disabled={!adv.amount}>Give</Button>
            <Button variant="ghost" onClick={() => setAdv(null)}>Cancel</Button>
          </div>
        )}
      </Card>
      <Card className="flex min-w-0 flex-[1_1_320px] max-w-[420px] flex-col gap-3 p-6">
        <h2 className="text-xl font-extrabold">{f.id ? `Edit ${f.name}` : 'Add staff'}</h2>
        <Field label="Name *"><Input value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} /></Field>
        <div className="grid grid-cols-2 gap-3">
          <Field label="Mobile (salary slip)"><Input value={f.phone} inputMode="numeric" onChange={(e) => setF({ ...f, phone: e.target.value.replace(/\D/g, '').slice(0, 10) })} /></Field>
          <Field label="Job"><Input value={f.job} placeholder="Cook, waiter…" onChange={(e) => setF({ ...f, job: e.target.value })} /></Field>
        </div>
        <Segmented options={['Monthly salary', 'Daily wage'] as const} value={f.pay_type === 'daily' ? 'Daily wage' : 'Monthly salary'} onChange={(v) => setF({ ...f, pay_type: v === 'Daily wage' ? 'daily' : 'monthly' })} />
        <div className="grid grid-cols-2 gap-3">
          <Field label={f.pay_type === 'monthly' ? 'Salary per month (₹)' : 'Wage per day (₹)'}><Input value={f.salaryRs} inputMode="decimal" onChange={(e) => setF({ ...f, salaryRs: e.target.value.replace(/[^\d.]/g, '') })} /></Field>
          <Field label="Joined on"><Input type="date" value={f.joined} onChange={(e) => setF({ ...f, joined: e.target.value })} /></Field>
        </div>
        {f.id && (
          <label className="flex items-center gap-2 text-sm font-semibold"><input type="checkbox" checked={f.active} onChange={(e) => setF({ ...f, active: e.target.checked })} className="size-4" /> Still working here</label>
        )}
        <div className="flex gap-2">
          <Button className="flex-1" onClick={save} disabled={!f.name.trim()}>{f.id ? 'Save changes' : 'Add staff'}</Button>
          {f.id && <Button variant="secondary" onClick={() => setF(blank)}>Cancel</Button>}
        </div>
      </Card>
    </div>
  )
}

const hm = (iso: string | null) => (iso ? new Date(iso).toLocaleTimeString('en-IN', { hour: 'numeric', minute: '2-digit' }).toUpperCase() : '—')

/**
 * Staff scan this QR with their phone camera (on the shop Wi-Fi), enter mobile + PIN and press IN / OUT.
 * The link changes every day, so a photo of yesterday's QR does not work. IN marks them present for salary.
 */
function QrAttendance({ staff, notify }: { staff: Employee[]; notify: (m: string) => void }) {
  const [img, setImg] = useState('')
  const [link, setLink] = useState('')
  const [rows, setRows] = useState<PunchRow[]>([])
  const [pin, setPin] = useState<{ id: number; name: string; value: string } | null>(null)
  const [day, setDay] = useState(today())
  const load = useCallback(async () => {
    try {
      const l = await v3.attendanceLink()
      setLink(l)
      setImg(await QRCode.toDataURL(l, { margin: 1, width: 320 }))
    } catch (err) {
      notify(String(err).replace(/^Error: /, ''))
    }
  }, [notify])
  useEffect(() => { load() }, [load, day])
  useEffect(() => {
    const poll = () => { v3.attPunches(today()).then(setRows).catch(() => {}); if (today() !== day) setDay(today()) }
    poll()
    const t = setInterval(poll, 10000)
    return () => clearInterval(t)
  }, [day])
  const savePin = async () => {
    if (!pin) return
    try {
      await v3.setAttPin(pin.id, pin.value)
      notify(pin.value ? `Attendance PIN set for ${pin.name}` : `PIN removed for ${pin.name}`)
      setPin(null)
    } catch (err) {
      notify(String(err).replace(/^Error: /, ''))
    }
  }
  const noPhone = staff.filter((s) => !s.phone.replace(/\D/g, ''))
  return (
    <div className="flex flex-wrap items-start gap-5">
      <Card className="flex w-full max-w-[400px] flex-col items-center gap-3 p-6 text-center">
        <h2 className="text-lg font-extrabold">Today's attendance QR</h2>
        <p className="text-xs text-muted-foreground">{new Date().toLocaleDateString('en-IN', { weekday: 'long', day: 'numeric', month: 'long' })} · changes every day</p>
        {img ? <img src={img} alt="Attendance QR code" className="size-[260px] rounded-2xl bg-white p-2" /> : <div className="flex size-[260px] items-center justify-center rounded-2xl bg-muted text-sm text-muted-foreground">Connect this PC to Wi-Fi</div>}
        <p className="text-sm">Staff scan with the phone camera on the shop Wi-Fi, enter their mobile and PIN, then press <b>IN</b> or <b>OUT</b>.</p>
        {link && <p className="num text-[11px] break-all text-muted-foreground select-all">{link}</p>}
      </Card>
      <Card className="flex min-w-0 flex-[1_1_420px] flex-col gap-2 p-6">
        <h2 className="text-lg font-extrabold">Today</h2>
        <div className="grid grid-cols-[1fr_90px_90px_110px] gap-2 border-b pb-2 text-xs font-semibold text-muted-foreground"><span>Staff</span><span>IN</span><span>OUT</span><span /></div>
        {rows.map((r) => (
          <div key={r.employee_id} className="grid grid-cols-[1fr_90px_90px_110px] items-center gap-2 border-b py-2 text-sm last:border-0">
            <span className="flex items-center gap-2 font-semibold">{r.name}{r.inside && <Badge tone="success">Inside</Badge>}</span>
            <span className="num">{hm(r.first_in)}</span>
            <span className="num">{hm(r.last_out)}</span>
            <Button variant="ghost" size="sm" onClick={() => setPin({ id: r.employee_id, name: r.name, value: '' })}><KeyRound className="size-4" aria-hidden /> PIN</Button>
          </div>
        ))}
        {noPhone.length > 0 && <p className="mt-2 rounded-xl bg-warning-soft px-3 py-2 text-xs text-warning">Add a mobile number for {noPhone.map((s) => s.name).join(', ')} in the Staff tab so they can use the QR.</p>}
        {pin && (
          <div className="mt-3 flex flex-col gap-2 rounded-2xl bg-muted p-4">
            <p className="text-sm font-bold">Attendance PIN for {pin.name}</p>
            <div className="flex gap-2">
              <Input autoFocus inputMode="numeric" maxLength={4} placeholder="4 digits" value={pin.value} onChange={(e) => setPin({ ...pin, value: e.target.value.replace(/\D/g, '').slice(0, 4) })} onKeyDown={(e) => e.key === 'Enter' && savePin()} />
              <Button disabled={pin.value.length !== 4} onClick={savePin}>Save PIN</Button>
              <Button variant="secondary" onClick={() => setPin(null)}>Cancel</Button>
            </div>
            <p className="text-xs text-muted-foreground">Tell the PIN only to this staff member. The first IN of the day marks them present for salary.</p>
          </div>
        )}
      </Card>
    </div>
  )
}
