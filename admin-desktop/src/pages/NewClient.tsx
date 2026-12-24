import { Copy, MessageCircle, Printer } from 'lucide-react'
import { useMemo, useState } from 'react'
import { AdminError, api, copy, openUrl, saveText } from '../lib/api'
import { useAdmin } from '../lib/store'
import { Button, Card, Input } from '../components/ui'
import { Choice, Dialog, Field, PageHead, Select, Toggle } from '../components/kit'
import { d8, HELPLINE, PUBLIC, waHref } from '../lib/hotels'

type Card = { name: string; code: string; phone: string; username: string; password: string; mustChange: boolean; syncKey?: string }
type OfflineCard = { name: string; code: string; installId: string; label: string; until?: number; lifetime?: boolean; key: string }

const loginText = (c: Card) =>
  `HoReCa One — ${c.name}\n\nHotel ID: ${c.code}\n${c.phone ? `Or sign in with mobile: ${c.phone}\n` : ''}Username: ${c.username}\n${c.mustChange ? 'Temporary password' : 'Password'}: ${c.password}\n\n` +
  `Download HoReCa One for the counter PC from support, or sign in on the website: ${PUBLIC}\n\n${c.mustChange ? 'At the first sign-in you will choose your own password. ' : ''}Keep it private.\n\nHelpline (call / WhatsApp): ${HELPLINE}`
const offlineText = (c: OfflineCard) =>
  `HoReCa One — ${c.name} (Offline client)\n\nHotel ID: ${c.code}\nInstall ID: ${c.installId}\nLicence: ${c.label} · valid till ${c.lifetime ? 'Lifetime' : d8(c.until)}\n\nLicence key:\n${c.key}\n\nOn the counter PC: enter the licence key → Activate. No internet is needed.\n\nHelpline (call / WhatsApp): ${HELPLINE}`

export function NewClient() {
  const { meta, run, notify, reload, go } = useAdmin()
  const [mode, setMode] = useState<'online' | 'offline'>('online')
  const tpls = Object.entries(meta.templates || {})
  const [f, setF] = useState({ name: '', owner: '', phone: '', email: '', gstin: '', businessType: tpls[0]?.[0] || '', tier: tpls[0]?.[1].tier || '', days: String(meta.trialDays || 7), paid: false, password: '', mustChange: true, installId: '', licPlan: '1y' })
  const [card, setCard] = useState<Card | null>(null)
  const [offCard, setOffCard] = useState<OfflineCard | null>(null)
  const [dup, setDup] = useState<{ list: { name: string; code: string }[] } | null>(null)
  const idemKey = useMemo(() => 'c' + Date.now().toString(36) + Math.random().toString(36).slice(2, 10), [])
  const set = (k: keyof typeof f, v: string | boolean) => setF((x) => ({ ...x, [k]: v }))

  const create = (allowDuplicatePhone = false) =>
    run(async () => {
      if (!f.name.trim() || !f.owner.trim()) throw new Error('Type the business name and the owner name')
      if (!/^[6-9]\d{9}$/.test(f.phone)) throw new Error('Mobile: 10 digits, starting with 6–9')
      const body: Record<string, unknown> = { name: f.name.trim(), owner: f.owner.trim(), phone: f.phone, email: f.email.trim(), businessType: f.businessType, tier: f.tier, checkPhone: true, idemKey, ...(allowDuplicatePhone ? { allowDuplicatePhone: true } : {}) }
      if (mode === 'offline') {
        if (!f.installId.trim()) throw new Error('Type the Install ID shown on the counter PC')
        Object.assign(body, { offline: true, installId: f.installId.trim().toUpperCase(), licPlan: f.licPlan })
      } else Object.assign(body, { days: +f.days || meta.trialDays || 7, paid: f.paid, password: f.password, mustChange: f.mustChange })
      let j
      try {
        j = await api('/api/admin/create', body)
      } catch (e) {
        if (e instanceof AdminError && e.code === 'PHONE_IN_USE') {
          setDup({ list: ((e.data as { hotels?: { name: string; code: string }[] })?.hotels) || [] })
          return
        }
        throw e
      }
      if (f.gstin.trim()) await api('/api/admin/hotel', { code: j.code, update: { profile: { gstin: f.gstin.trim().toUpperCase() } } })
      await reload()
      if (mode === 'offline') setOffCard({ ...j, name: f.name.trim() })
      else if (j.duplicate && !j.ownerPassword && !f.password) {
        notify('This form already made the client. Open it and set a new owner password.')
        go('client', { code: j.code })
      } else setCard({ name: f.name.trim(), code: j.code, phone: f.phone, username: j.username || 'owner', password: j.ownerPassword || f.password, mustChange: j.mustChange !== false, syncKey: j.syncKey })
    })

  if (card || offCard) {
    const text = card ? loginText(card) : offlineText(offCard as OfflineCard)
    const code = (card || offCard)!.code
    const phone = card ? card.phone : f.phone
    return (
      <>
        <PageHead context="Client created" title={card ? 'Login card' : 'Offline card'} />
        <Card className="flex max-w-2xl flex-col gap-4 p-6">
          <p className="text-sm text-muted-foreground">{card ? 'The password shows only now. Send it to the owner.' : 'Send this card to the owner, or type the key on the counter PC yourself.'}</p>
          <pre className="rounded-2xl bg-muted p-5 font-sans text-sm leading-relaxed whitespace-pre-wrap select-all">{text}</pre>
          <div className="flex flex-wrap gap-2">
            <Button onClick={() => openUrl(waHref(phone, text))}><MessageCircle className="size-4" /> Send on WhatsApp</Button>
            <Button variant="secondary" onClick={() => copy(text).then(() => notify('Card copied'))}><Copy className="size-4" /> Copy</Button>
            <Button variant="secondary" onClick={() => saveText(`HoReCa-One-${code}.txt`, text).then((p) => notify(`Saved: ${p}`))}><Printer className="size-4" /> Save as file</Button>
          </div>
          <div className="flex gap-2 pt-2">
            <Button variant="secondary" onClick={() => go('client', { code })}>Open client</Button>
            <Button variant="ghost" onClick={() => go('new')}>Create another</Button>
          </div>
        </Card>
      </>
    )
  }

  return (
    <>
      <PageHead context="Clients" title="New client" />
      <Card className="flex max-w-4xl flex-col gap-5 p-6">
        <div className="grid grid-cols-2 gap-2">
          <Choice on={mode === 'online'} onClick={() => setMode('online')} title="Online client" sub="Counter PC with internet: cloud sync, phone app, plan key" />
          <Choice on={mode === 'offline'} onClick={() => setMode('offline')} title="Offline client" sub="No internet: a licence key for one counter PC" />
        </div>
        <div className="grid gap-4 md:grid-cols-2">
          <Field label="Business name *"><Input autoFocus value={f.name} onChange={(e) => set('name', e.target.value)} /></Field>
          <Field label="Owner name *"><Input value={f.owner} onChange={(e) => set('owner', e.target.value)} /></Field>
          <Field label="Mobile (10 digits) *" hint="The owner signs in with it; it is also the Business ID for the plan key."><Input inputMode="numeric" maxLength={10} value={f.phone} onChange={(e) => set('phone', e.target.value.replace(/\D/g, ''))} /></Field>
          <Field label="Email (optional)"><Input type="email" value={f.email} onChange={(e) => set('email', e.target.value)} /></Field>
          <Field label="GSTIN (optional)"><Input maxLength={15} value={f.gstin} onChange={(e) => set('gstin', e.target.value.toUpperCase())} /></Field>
          <Field label="Business type">
            <Select value={f.businessType} onChange={(e) => { set('businessType', e.target.value); set('tier', meta.templates[e.target.value]?.tier || f.tier) }}>
              {tpls.map(([k, v]) => <option key={k} value={k}>{v.label}</option>)}
            </Select>
          </Field>
          <Field label="Plan">
            <Select value={f.tier} onChange={(e) => set('tier', e.target.value)}>
              {Object.entries(meta.tiers || {}).map(([k, v]) => <option key={k} value={k}>{v.label}</option>)}
            </Select>
          </Field>
          {mode === 'online' ? (
            <>
              <Field label="Days"><Input type="number" min={1} max={3650} value={f.days} onChange={(e) => set('days', e.target.value)} /></Field>
              <Field label="Password (empty = made for you)"><Input maxLength={40} value={f.password} onChange={(e) => set('password', e.target.value)} placeholder="Made automatically" autoComplete="off" /></Field>
              <div className="flex flex-col justify-end gap-3">
                <Toggle on={f.paid} onChange={(v) => set('paid', v)} label="Payment received" hint="Off = free trial" />
                <Toggle on={f.mustChange} onChange={(v) => set('mustChange', v)} label="Owner sets own password at first sign-in" />
              </div>
            </>
          ) : (
            <>
              <Field label="Install ID of the counter PC *" hint="Shown on the PC after installing; the owner can read it out."><Input value={f.installId} onChange={(e) => set('installId', e.target.value.toUpperCase())} placeholder="SETU-AB12-CD34" className="font-mono" /></Field>
              <Field label="Licence">
                <Select value={f.licPlan} onChange={(e) => set('licPlan', e.target.value)}>
                  <option value="1y">1 Year</option><option value="6m">6 Months</option><option value="3m">3 Months</option><option value="1m">1 Month</option><option value="life">Lifetime</option>
                </Select>
              </Field>
            </>
          )}
        </div>
        <div><Button size="lg" onClick={() => create(false)}>Create client</Button></div>
      </Card>
      {dup && (
        <Dialog title="Mobile number already used" onClose={() => setDup(null)} actions={<><Button variant="secondary" onClick={() => setDup(null)}>Cancel</Button><Button onClick={() => { setDup(null); create(true) }}>Create anyway</Button></>}>
          <p className="text-sm text-muted-foreground">Mobile <b>{f.phone}</b> is already registered for:</p>
          <ul className="list-disc pl-5 text-sm">{dup.list.map((h) => <li key={h.code}><b>{h.name}</b> · {h.code}</li>)}</ul>
          <p className="text-sm text-muted-foreground">Create one more client on the same number (same owner, second outlet)?</p>
        </Dialog>
      )}
    </>
  )
}
