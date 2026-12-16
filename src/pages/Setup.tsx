import { ArrowRight, BedDouble, Coffee, ShoppingBag } from 'lucide-react'
import { useState, type FormEvent, type ReactNode } from 'react'
import { Button, Card, Input } from '../components/ui'
import { chooseHotels, v3, type CloudCopy, type Edition } from '../lib/api'
import { cn } from '../lib/utils'

export type SetupValues = { edition: Edition; shop_name: string; owner_name: string; phone: string; pin: string; gstin: string; daily_goal: string }

const editions: { id: Edition; label: string; sub: string; icon: typeof Coffee }[] = [
  { id: 'restaurant', label: 'Restaurant & Cafe', sub: 'Tables, KOT, QR order', icon: Coffee },
  { id: 'hotel', label: 'Hotel + Restaurant', sub: 'Rooms, tables, KOT, QR order', icon: BedDouble },
  { id: 'retail', label: 'Shop / Retail', sub: 'Fast counter billing', icon: ShoppingBag },
]

/** First run: business type, details and the owner's login (mobile number + PIN). */
export function Setup({ onDone }: { onDone: (v: SetupValues) => Promise<void> }) {
  const [v, setV] = useState<SetupValues>({ edition: 'restaurant', shop_name: '', owner_name: '', phone: '', pin: '', gstin: '', daily_goal: '' })
  const [pin2, setPin2] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const [cloud, setCloud] = useState({ open: false, hotel: '', pw: '', busy: false, linked: '', npw: null as null | { a: string; b: string } })
  // a full backup of this hotel on the cloud: a new PC can take everything back
  const [copy, setCopy] = useState<CloudCopy | null>(null)
  const [restoring, setRestoring] = useState(false)

  // Existing HoReCa One cloud account: Hotel ID + password fills the details and connects sync.
  const [choose, setChoose] = useState<{ code: string; name: string }[]>([])
  const linkCloud = async (pick?: string) => {
    setError('')
    setChoose([])
    if (cloud.npw && (cloud.npw.a.length < 6 || cloud.npw.a !== cloud.npw.b)) return setError(cloud.npw.a.length < 6 ? 'The new password needs at least 6 characters' : 'The two new passwords do not match')
    setCloud((c) => ({ ...c, busy: true }))
    try {
      const r = await v3.cloudLink('', pick ?? cloud.hotel, cloud.pw, cloud.npw?.a ?? '')
      const ed: Edition = /hotel|resort|lodge/.test(r.business_type) ? 'hotel' : /retail|shop|store|bakery|sweet/.test(r.business_type) ? 'retail' : 'restaurant'
      const phone = r.phone.replace(/\D/g, '').slice(-10)
      setV((s) => ({ ...s, edition: ed, shop_name: r.name || s.shop_name, owner_name: r.owner || s.owner_name, phone: /^[6-9]\d{9}$/.test(phone) ? phone : s.phone }))
      setCloud((c) => ({ ...c, pw: '', busy: false, linked: r.name || r.hotel, npw: null }))
      v3.cloudFullInfo().then((x) => setCopy(x.at ? x : null)).catch(() => {})
    } catch (err) {
      const m = String(err).replace(/^Error: /, '')
      if (chooseHotels(m).length) { setChoose(chooseHotels(m)); setCloud((c) => ({ ...c, busy: false })) }
      else if (m.startsWith('MUST_CHANGE_PASSWORD')) { setCloud((c) => ({ ...c, busy: false, npw: { a: '', b: '' } })); setError('The password from support is temporary. Choose your own below.') }
      else { setError(m); setCloud((c) => ({ ...c, busy: false })) }
    }
  }

  const restoreAll = async () => {
    setError('')
    setRestoring(true)
    try {
      await v3.cloudFullRestore()
      window.location.reload()
    } catch (err) {
      setError(String(err).replace(/^Error: /, ''))
      setRestoring(false)
    }
  }

  const set = (k: keyof SetupValues) => (e: { target: { value: string } }) => setV((s) => ({ ...s, [k]: e.target.value }))
  const digits = (k: keyof SetupValues, max: number) => (e: { target: { value: string } }) => setV((s) => ({ ...s, [k]: e.target.value.replace(/\D/g, '').slice(0, max) }))

  const submit = async (e: FormEvent) => {
    e.preventDefault()
    setError('')
    if (!v.shop_name.trim()) return setError('Business name is required')
    if (!v.owner_name.trim()) return setError('Owner name is required')
    if (!/^[6-9]\d{9}$/.test(v.phone)) return setError('Enter a valid 10-digit mobile number')
    if (!/^\d{4,6}$/.test(v.pin)) return setError('PIN must be 4 to 6 digits')
    if (v.pin !== pin2) return setError('The two PINs do not match')
    if (v.gstin && !/^[0-9A-Z]{15}$/i.test(v.gstin.trim())) return setError('GSTIN must be 15 characters')
    setBusy(true)
    await onDone(v).catch((err) => {
      setError(String(err))
      setBusy(false)
    })
  }

  return (
    <div className="flex min-h-[calc(100vh-48px)] items-center justify-center p-6">
      <Card className="animate-pop w-full max-w-[560px] p-8">
        <h1 className="text-[32px] leading-tight font-extrabold tracking-[-0.035em]">Welcome to HoReCa One</h1>
        <p className="mt-2 text-[15px] text-muted-foreground">Set up your business once. You can change details later in Settings.</p>

        <div className="mt-6 rounded-2xl border bg-muted/40 p-4">
          {cloud.linked ? (
            copy ? (
              <div className="flex flex-col gap-3">
                <p className="text-sm font-semibold text-success">Connected to the cloud: {cloud.linked}.</p>
                <p className="text-sm">A full backup of this business is on the cloud: {new Date(copy.at ?? '').toLocaleString('en-IN', { day: '2-digit', month: 'short', year: 'numeric', hour: 'numeric', minute: '2-digit' })} · {copy.bills} bills. Restore it to get the menu, stock, customers, staff, users, bills and settings back on this PC.</p>
                <Button type="button" disabled={restoring} onClick={restoreAll}>{restoring ? 'Restoring… do not close HoReCa One' : 'Restore all data'}</Button>
                <p className="text-xs text-muted-foreground">Or set up as a new business below.</p>
              </div>
            ) : (
              <p className="text-sm font-semibold text-success">Connected to the cloud: {cloud.linked}. Details filled in; just create your PIN.</p>
            )
          ) : !cloud.open ? (
            <button type="button" className="cursor-pointer text-sm font-semibold text-primary" onClick={() => setCloud((c) => ({ ...c, open: true }))}>Already have a HoReCa One cloud account? Connect it</button>
          ) : (
            <div className="flex flex-col gap-3">
              <p className="text-sm font-semibold">Connect your HoReCa One cloud account</p>
              <div className="grid grid-cols-2 gap-3">
                <Field label="Hotel ID or owner mobile"><Input value={cloud.hotel} onChange={(e) => setCloud((c) => ({ ...c, hotel: e.target.value.toUpperCase().replace(/[^A-Z0-9+ -]/g, '') }))} placeholder="SHUBH123 or 98765 43210" /></Field>
                <Field label="Owner password"><Input type="password" value={cloud.pw} onChange={(e) => setCloud((c) => ({ ...c, pw: e.target.value }))} onKeyDown={(e) => { if (e.key === 'Enter') { e.preventDefault(); linkCloud() } }} /></Field>
              </div>
              {cloud.npw && (
                <div className="grid grid-cols-2 gap-3">
                  <Field label="Your new password"><Input type="password" value={cloud.npw.a} onChange={(e) => setCloud((c) => ({ ...c, npw: { a: e.target.value, b: c.npw?.b ?? '' } }))} /></Field>
                  <Field label="New password again"><Input type="password" value={cloud.npw.b} onChange={(e) => setCloud((c) => ({ ...c, npw: { a: c.npw?.a ?? '', b: e.target.value } }))} /></Field>
                </div>
              )}
              {choose.length > 0 && (
                <div className="flex flex-col gap-2">
                  <p className="text-sm font-semibold">This mobile number has more than one business. Choose one:</p>
                  <div className="flex flex-wrap gap-2">{choose.map((h) => <Button key={h.code} type="button" variant="secondary" size="sm" onClick={() => { setCloud((c) => ({ ...c, hotel: h.code })); linkCloud(h.code) }}>{h.name || h.code} · {h.code}</Button>)}</div>
                </div>
              )}
              <Button type="button" variant="secondary" disabled={cloud.busy || !cloud.hotel || !cloud.pw} onClick={() => linkCloud()}>{cloud.busy ? 'Connecting…' : 'Connect and fill details'}</Button>
            </div>
          )}
        </div>

        <form onSubmit={submit} className="mt-5 flex flex-col gap-4">
          <fieldset className="flex flex-col gap-1.5">
            <legend className="mb-1.5 text-[13px] font-semibold text-muted-foreground">Business type</legend>
            <div className="grid grid-cols-3 gap-2">
              {editions.map((ed) => (
                <button
                  key={ed.id}
                  type="button"
                  aria-pressed={v.edition === ed.id}
                  onClick={() => setV((s) => ({ ...s, edition: ed.id }))}
                  className={cn(
                    'flex cursor-pointer flex-col items-start gap-1.5 rounded-2xl border p-3 text-left transition-colors',
                    v.edition === ed.id ? 'border-2 border-primary bg-primary-soft' : 'bg-card hover:bg-muted',
                  )}
                >
                  <ed.icon className="size-5 text-primary" aria-hidden />
                  <span className="text-[13px] font-bold">{ed.label}</span>
                  <span className="text-[11px] text-muted-foreground">{ed.sub}</span>
                </button>
              ))}
            </div>
          </fieldset>
          <Field label="Business name *">
            <Input autoFocus value={v.shop_name} onChange={set('shop_name')} placeholder="e.g. Shree Bhojnalaya" />
          </Field>
          <div className="grid grid-cols-2 gap-3">
            <Field label="Owner name *">
              <Input value={v.owner_name} onChange={set('owner_name')} placeholder="Ramesh Gupta" />
            </Field>
            <Field label="Owner mobile (login ID) *">
              <Input value={v.phone} onChange={digits('phone', 10)} inputMode="numeric" placeholder="9876543210" />
            </Field>
          </div>
          <div className="grid grid-cols-2 gap-3">
            <Field label="Create PIN (4–6 digits) *">
              <Input type="password" value={v.pin} onChange={digits('pin', 6)} inputMode="numeric" autoComplete="new-password" />
            </Field>
            <Field label="Confirm PIN *">
              <Input type="password" value={pin2} onChange={(e) => setPin2(e.target.value.replace(/\D/g, '').slice(0, 6))} inputMode="numeric" autoComplete="new-password" />
            </Field>
          </div>
          <div className="grid grid-cols-2 gap-3">
            <Field label="GSTIN (optional)">
              <Input value={v.gstin} onChange={set('gstin')} placeholder="09ABCDE1234F1Z5" className="uppercase" />
            </Field>
            <Field label="Daily sales target (₹)">
              <Input value={v.daily_goal} onChange={digits('daily_goal', 9)} inputMode="numeric" placeholder="25000" />
            </Field>
          </div>
          {error && <p role="alert" className="rounded-xl bg-danger-soft px-4 py-3 text-sm font-medium text-danger">{error}</p>}
          <Button type="submit" size="lg" disabled={busy} className="mt-2 w-full">
            Get started <ArrowRight className="size-5" aria-hidden />
          </Button>
        </form>
        <p className="mt-5 text-center text-xs text-muted-foreground">The owner's mobile number is the login ID. The Day Book is sent to it on WhatsApp.</p>
      </Card>
    </div>
  )
}

export function Field({ label, children }: { label: string; children: ReactNode }) {
  return (
    <label className="flex flex-col gap-1.5">
      <span className="text-[13px] font-semibold text-muted-foreground">{label}</span>
      {children}
    </label>
  )
}
