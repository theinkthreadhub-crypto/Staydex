import { Cake, Copy, FileDown, IndianRupee, Megaphone, Plus, Save, Search, Send, UserRound } from 'lucide-react'
import { useCallback, useEffect, useState } from 'react'
import { Badge, Button, Card, Input, Segmented } from '../components/ui'
import { api, v3, type CashMode, type Customer, type CustomerInput, type Settings } from '../lib/api'
import { cn, inr } from '../lib/utils'
import { Field } from './Setup'
import type { Go, NavOpts } from '../lib/nav'
import { BillView } from '../components/BillView'
import { downloadPdf } from '../lib/print'
import { FeedbackView } from './AutoMessages'

const TABS = ['Customers', 'Dues', 'Offers', 'Feedback'] as const
const empty: CustomerInput = { phone: '', name: '', address: '', gstin: '', birthday: '', anniversary: '', notes: '' }
const todayMD = () => { const d = new Date(); return `${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}` }

/** Customer records built automatically from bills (by mobile number), plus dues. */
export function Customers({ notify, initial, settings, go }: { notify: (m: string) => void; initial?: NavOpts; settings: Settings; go: Go }) {
  const [tab, setTab] = useState<(typeof TABS)[number]>(TABS.find((t) => t === initial?.tab) ?? 'Customers')
  return (
    <div className="flex flex-col gap-5">
      <header className="animate-pop flex flex-wrap items-end gap-4">
        <div>
          <p className="text-sm font-semibold text-muted-foreground">Saved automatically when a bill has a customer name or mobile number</p>
          <h1 className="mt-1 text-[34px] leading-tight font-extrabold tracking-[-0.035em]">Customers</h1>
        </div>
        <Segmented options={TABS} value={tab} onChange={setTab} className="ml-auto min-w-[440px]" />
      </header>
      {tab === 'Customers' && <CustomerList notify={notify} settings={settings} go={go} initialSearch={initial?.search} />}
      {tab === 'Dues' && <Dues notify={notify} />}
      {tab === 'Offers' && <Offers notify={notify} settings={settings} />}
      {tab === 'Feedback' && <FeedbackView notify={notify} />}
    </div>
  )
}

function CustomerList({ notify, settings, go, initialSearch }: { notify: (m: string) => void; settings: Settings; go: Go; initialSearch?: string }) {
  const [view, setView] = useState<string | null>(null)
  const [q, setQ] = useState(initialSearch ?? '')
  const [rows, setRows] = useState<Customer[]>([])
  const [sel, setSel] = useState<CustomerInput | null>(null)
  const [selInfo, setSelInfo] = useState<Customer | null>(null)
  const [bills, setBills] = useState<{ no: string; day: string; total: number; mode: string }[]>([])

  const load = useCallback(() => v3.listCustomers(q, 200).then(setRows).catch((e) => notify(String(e))), [q, notify])
  useEffect(() => {
    const t = setTimeout(load, 200)
    return () => clearTimeout(t)
  }, [load])

  const open = (c: Customer | null) => {
    setSelInfo(c)
    setSel(c ? { phone: c.phone, name: c.name, address: c.address, gstin: c.gstin, birthday: c.birthday, anniversary: c.anniversary, notes: c.notes } : { ...empty })
    setBills([])
    if (c) v3.customerBills(c.phone, c.name).then(setBills).catch(() => {})
  }
  const save = async () => {
    if (!sel) return
    try {
      await v3.saveCustomer(sel)
      notify(`${sel.name || sel.phone} saved`)
      load()
    } catch (err) {
      notify(String(err))
    }
  }
  const set = (k: keyof CustomerInput) => (e: { target: { value: string } }) => sel && setSel({ ...sel, [k]: e.target.value })
  const md = todayMD()

  return (
    <div className="flex flex-wrap items-start gap-5">
      <Card className="min-w-0 flex-[999_1_520px] p-4">
        <div className="mb-3 flex gap-2">
          <div className="relative flex-1">
            <Search className="pointer-events-none absolute top-1/2 left-3.5 size-4 -translate-y-1/2 text-muted-foreground" aria-hidden />
            <Input aria-label="Search customers" placeholder="Search name or mobile…" value={q} onChange={(e) => setQ(e.target.value)} className="pl-10" />
          </div>
          <Button onClick={() => open(null)}><Plus className="size-4" aria-hidden /> Add</Button>
        </div>
        <div className="overflow-x-auto">
          <table className="w-full text-sm">
            <thead><tr className="bg-muted text-left text-xs text-muted-foreground"><th className="rounded-l-lg px-3 py-2.5">Name</th><th className="px-3">Mobile</th><th className="px-3 text-right">Visits</th><th className="px-3 text-right">Spent</th><th className="px-3">Last visit</th><th className="rounded-r-lg px-3 text-right">Due</th></tr></thead>
            <tbody>
              {rows.map((c) => (
                <tr key={c.id} onClick={() => open(c)} className={cn('cursor-pointer border-t hover:bg-muted/60', selInfo?.id === c.id && 'bg-primary-soft')}>
                  <td className="px-3 py-2.5 font-semibold">
                    {c.name || <span className="text-muted-foreground">(no name)</span>}
                    {(c.birthday === md || c.anniversary === md) && <Cake className="ml-1.5 inline size-4 text-[var(--c-pink)]" aria-label="Celebration today" />}
                  </td>
                  <td className="num px-3">{c.phone || <span className="text-muted-foreground">—</span>}</td>
                  <td className="num px-3 text-right">{c.visits}</td>
                  <td className="num px-3 text-right font-semibold">{inr(c.spent)}</td>
                  <td className="px-3 text-muted-foreground">{c.last_visit ?? '—'}</td>
                  <td className="num px-3 text-right">{c.due > 0 ? <Badge tone="warning">{inr(c.due)}</Badge> : '—'}</td>
                </tr>
              ))}
              {!rows.length && <tr><td colSpan={6} className="py-10 text-center text-muted-foreground">No customers yet. Add a mobile number on bills and they appear here.</td></tr>}
            </tbody>
          </table>
        </div>
      </Card>

      <aside className="flex min-w-0 flex-[1_1_340px] max-w-[440px]">
        {!sel && <Card className="flex w-full items-center gap-3 p-6 text-sm text-muted-foreground"><UserRound className="size-5" aria-hidden /> Select a customer to see details and bill history.</Card>}
        {sel && (
          <Card className="flex w-full flex-col gap-3 p-6">
            <h2 className="text-xl font-extrabold">{selInfo ? selInfo.name || selInfo.phone : 'New customer'}</h2>
            {selInfo && <p className="text-sm text-muted-foreground">{selInfo.visits} visits · {inr(selInfo.spent)} spent{selInfo.due > 0 ? ` · due ${inr(selInfo.due)}` : ''}{selInfo.points ? ` · ${selInfo.points} loyalty points` : ''}</p>}
            <div className="grid grid-cols-2 gap-3">
              <Field label="Mobile"><Input value={sel.phone} disabled={!!selInfo} placeholder={selInfo ? 'Not given' : '10-digit'} inputMode="numeric" onChange={(e) => setSel({ ...sel, phone: e.target.value.replace(/\D/g, '').slice(0, 10) })} /></Field>
              <Field label="Name"><Input value={sel.name} onChange={set('name')} /></Field>
            </div>
            <Field label="Address"><Input value={sel.address} onChange={set('address')} /></Field>
            <Field label="GSTIN (for B2B bills)"><Input value={sel.gstin} onChange={(e) => setSel({ ...sel, gstin: e.target.value.toUpperCase() })} /></Field>
            <div className="grid grid-cols-2 gap-3">
              <Field label="Birthday (MM-DD)"><Input value={sel.birthday} placeholder="08-15" onChange={set('birthday')} /></Field>
              <Field label="Anniversary (MM-DD)"><Input value={sel.anniversary} placeholder="02-14" onChange={set('anniversary')} /></Field>
            </div>
            <Field label="Notes"><Input value={sel.notes} placeholder="Likes less spicy, regular on Sundays…" onChange={set('notes')} /></Field>
            <Button onClick={save} disabled={sel.phone.length !== 10 && !sel.name.trim()}>Save</Button>
            {bills.length > 0 && (
              <div className="mt-2 border-t pt-3">
                <p className="mb-2 text-xs font-bold text-muted-foreground uppercase">Recent bills</p>
                {bills.map((b) => (
                  <div key={b.no} className="flex items-center gap-2 py-1.5 text-sm">
                    <button className="cursor-pointer font-semibold text-primary hover:underline" onClick={() => setView(b.no)}>{b.no}</button><span className="text-muted-foreground">{b.day}</span>
                    <Badge tone="neutral" className="ml-auto">{b.mode === 'Credit' ? 'Due' : b.mode}</Badge>
                    <span className="num w-20 text-right font-semibold">{inr(b.total)}</span>
                    <Button variant="ghost" size="icon" aria-label={`Download PDF ${b.no}`} title="Download PDF" onClick={() => downloadPdf(b.no).then((p) => notify(`PDF saved: ${p}`)).catch((e) => notify(String(e)))}><FileDown className="size-4" /></Button>
                  </div>
                ))}
              </div>
            )}
          </Card>
        )}
      </aside>
      {view && <BillView no={view} settings={settings} notify={notify} onClose={() => setView(null)} onEdit={(no) => go('billing', { edit: no })} />}
    </div>
  )
}

function Dues({ notify }: { notify: (m: string) => void }) {
  const [rows, setRows] = useState<[string, number][]>([])
  const [form, setForm] = useState<{ name: string; amount: string; mode: CashMode } | null>(null)
  const load = useCallback(() => v3.listDues().then(setRows).catch((e) => notify(String(e))), [notify])
  useEffect(() => { load() }, [load])
  const total = rows.reduce((s, r) => s + r[1], 0)
  const receive = async () => {
    if (!form) return
    try {
      const left = await v3.receiveDue(form.name, Math.round((parseFloat(form.amount) || 0) * 100), form.mode)
      notify(`${inr(Math.round((parseFloat(form.amount) || 0) * 100))} received from ${form.name}${left > 0 ? ` · ${inr(left)} still due` : ' · fully paid'}`)
      setForm(null)
      load()
    } catch (err) {
      notify(String(err))
    }
  }
  return (
    <div className="flex flex-wrap items-start gap-5">
      <Card className="min-w-0 flex-[999_1_480px] p-4">
        <div className="mb-3 flex items-baseline px-2"><h2 className="text-lg font-extrabold">Money to collect</h2><b className="num ml-auto text-2xl">{inr(total)}</b></div>
        {rows.map(([name, amt]) => (
          <div key={name} className="flex items-center gap-3 border-t px-2 py-3">
            <span className="font-semibold">{name}</span>
            <span className="num ml-auto font-bold text-warning">{inr(amt)}</span>
            <Button size="sm" variant="secondary" onClick={() => setForm({ name, amount: String(amt / 100), mode: 'Cash' })}><IndianRupee className="size-4" aria-hidden /> Receive</Button>
          </div>
        ))}
        {!rows.length && <p className="py-10 text-center text-sm text-muted-foreground">Nobody owes you money. 🎉</p>}
      </Card>
      {form && (
        <Card className="flex min-w-0 flex-[1_1_320px] max-w-[400px] flex-col gap-3 p-6">
          <h2 className="text-lg font-extrabold">Receive from {form.name}</h2>
          <Field label="Amount (₹)"><Input autoFocus value={form.amount} inputMode="decimal" onChange={(e) => setForm({ ...form, amount: e.target.value.replace(/[^\d.]/g, '') })} /></Field>
          <Segmented options={['Cash', 'UPI', 'Card', 'Bank'] as const} value={form.mode} onChange={(m) => setForm({ ...form, mode: m })} />
          <p className="text-xs text-muted-foreground">Recorded in Accounts as income “Due received”.</p>
          <div className="flex gap-2"><Button className="flex-1" onClick={receive}>Save</Button><Button variant="secondary" onClick={() => setForm(null)}>Cancel</Button></div>
        </Card>
      )}
    </div>
  )
}

const TEMPLATES = [
  { name: 'Birthday', text: 'Happy birthday {name}! Celebrate with us at {shop}: 15% off on your bill this week. Show this message at the counter.' },
  { name: 'We miss you', text: 'Hi {name}, we miss you at {shop}! Come back this week and get a free dessert with your meal.' },
  { name: 'Weekend offer', text: 'Hi {name}, this weekend at {shop}: 10% off on bills above Rs 500. See you soon!' },
  { name: 'Festival', text: 'Warm festival wishes from {shop}, {name}! Special thali and 10% off for our regular guests till Sunday.' },
  { name: 'Thank you', text: 'Thank you for being a regular at {shop}, {name}. Your next visit gets a free drink on us.' },
]
const AUDIENCE = [
  { k: 'all', label: 'All with mobile' },
  { k: 'birthday', label: 'Birthday this month' },
  { k: 'anniversary', label: 'Anniversary this month' },
  { k: 'inactive', label: 'Not seen 30+ days' },
  { k: 'regular', label: '5+ visits' },
  { k: 'top', label: 'Top 20 spenders' },
] as const

/** Offers and greetings to customers on WhatsApp. The owner decides the offer; templates are a start. */
function Offers({ notify, settings }: { notify: (m: string) => void; settings: Settings }) {
  const saved: { name: string; text: string }[] = (() => { try { return JSON.parse(settings.crm_templates || '[]') } catch { return [] } })()
  const [mine, setMine] = useState(saved)
  const [aud, setAud] = useState<string>('all')
  const [rows, setRows] = useState<Customer[]>([])
  const [off, setOff] = useState<Set<string>>(new Set())
  const [msg, setMsg] = useState(TEMPLATES[0].text)
  const [busy, setBusy] = useState(false)
  useEffect(() => { v3.crmAudience(aud).then((r) => { setRows(r); setOff(new Set()) }).catch((e) => notify(String(e))) }, [aud, notify])
  const picked = rows.filter((r) => !off.has(r.phone)).slice(0, 200)
  const shop = settings.shop_name || 'our place'
  const preview = msg.replace('{name}', picked[0]?.name.split(' ')[0] || 'Asha').replace('{shop}', shop)
  const send = async () => {
    setBusy(true)
    try {
      const n = await v3.sendOffer(picked.map((r) => r.phone), msg)
      notify(`Offer queued for ${n} customers. WhatsApp sends them a few seconds apart.`)
    } catch (err) {
      notify(String(err).replace(/^Error: /, ''))
    } finally {
      setBusy(false)
    }
  }
  const saveTpl = async () => {
    const name = msg.split(/[.!,]/)[0].slice(0, 24) || 'My offer'
    const next = [{ name, text: msg }, ...mine.filter((t) => t.text !== msg)].slice(0, 12)
    await api.saveSettings({ crm_templates: JSON.stringify(next) }).catch(() => {})
    setMine(next)
    notify('Template saved')
  }
  return (
    <div className="flex flex-wrap items-start gap-5">
      <Card className="flex min-w-0 flex-[1_1_420px] flex-col gap-3 p-6">
        <h2 className="flex items-center gap-2 text-lg font-extrabold"><Megaphone className="size-5 text-primary" aria-hidden /> Offer message</h2>
        <div className="flex flex-wrap gap-2">
          {[...mine, ...TEMPLATES].map((t, i) => (
            <button key={`${t.name}${i}`} onClick={() => setMsg(t.text)} className={cn('h-8 cursor-pointer rounded-full px-3 text-[13px] font-semibold', msg === t.text ? 'bg-foreground text-background' : 'bg-muted text-muted-foreground hover:text-foreground')}>{t.name}</button>
          ))}
        </div>
        <textarea value={msg} onChange={(e) => setMsg(e.target.value)} rows={5} className="w-full resize-y rounded-2xl bg-muted p-4 text-sm leading-relaxed focus:ring-4 focus:ring-primary/25 focus:outline-none" aria-label="Offer message" />
        <p className="text-xs text-muted-foreground">{'{name}'} becomes the customer's first name and {'{shop}'} your business name. You decide the discount; the counter gives it on the bill.</p>
        <div className="rounded-2xl bg-success-soft p-4 text-sm text-foreground"><p className="mb-1 text-xs font-bold text-success">Preview</p>{preview}</div>
        <div className="flex gap-2">
          <Button variant="secondary" onClick={saveTpl}><Save className="size-4" aria-hidden /> Save as template</Button>
          <Button className="flex-1" disabled={busy || !picked.length || msg.trim().length < 5} onClick={send}><Send className="size-4" aria-hidden /> Send to {picked.length} on WhatsApp</Button>
        </div>
      </Card>
      <Card className="flex min-w-0 flex-[1_1_380px] flex-col gap-3 p-6">
        <h2 className="text-lg font-extrabold">Who gets it</h2>
        <div className="flex flex-wrap gap-2">
          {AUDIENCE.map((a) => (
            <button key={a.k} onClick={() => setAud(a.k)} className={cn('h-8 cursor-pointer rounded-full px-3 text-[13px] font-semibold', aud === a.k ? 'bg-foreground text-background' : 'bg-muted text-muted-foreground hover:text-foreground')}>{a.label}</button>
          ))}
        </div>
        <div className="flex items-center text-sm">
          <span className="font-semibold">{picked.length} of {rows.length} chosen</span>
          <button className="ml-auto cursor-pointer text-[13px] font-bold text-primary" onClick={() => navigator.clipboard?.writeText(picked.map((r) => r.phone.replace(/^91/, '')).join('\n')).then(() => notify('Numbers copied'))}><Copy className="mr-1 inline size-3.5" aria-hidden />Copy numbers</button>
        </div>
        <ul className="flex max-h-[420px] flex-col overflow-y-auto">
          {rows.map((r) => (
            <li key={r.phone} className="flex items-center gap-3 border-b py-2 text-sm last:border-0">
              <input type="checkbox" className="size-4 accent-[var(--primary)]" checked={!off.has(r.phone)} onChange={(e) => setOff((o) => { const n = new Set(o); if (e.target.checked) n.delete(r.phone); else n.add(r.phone); return n })} aria-label={`Send to ${r.name}`} />
              <span className="min-w-0 flex-1 truncate font-semibold">{r.name || 'Customer'}</span>
              <span className="num text-xs text-muted-foreground">{r.phone.replace(/^91/, '')}</span>
              <span className="num w-20 text-right text-xs text-muted-foreground">{r.visits} visits</span>
            </li>
          ))}
          {!rows.length && <li className="py-3 text-sm text-muted-foreground">No customers in this group yet.</li>}
        </ul>
        {rows.length > 200 && <p className="text-xs text-warning">Up to 200 per send, so WhatsApp does not block the number. Send the rest tomorrow.</p>}
      </Card>
    </div>
  )
}
