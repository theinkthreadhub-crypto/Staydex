import { ArrowRight, BedDouble, Coffee, ShoppingBag } from 'lucide-react'
import { useState, type FormEvent, type ReactNode } from 'react'
import { Button, Card, Input } from '../components/ui'
import type { Edition } from '../lib/api'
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
    <div className="flex min-h-screen items-center justify-center p-6">
      <Card className="animate-pop w-full max-w-[560px] p-8">
        <div className="flex size-14 items-center justify-center rounded-2xl bg-gradient-to-br from-[#0a84ff] to-[#5e5ce6] text-2xl font-extrabold text-white shadow-[0_10px_24px_-10px_#0a84ff]">S</div>
        <h1 className="mt-6 text-[32px] leading-tight font-extrabold tracking-[-0.035em]">Welcome to Setu</h1>
        <p className="mt-2 text-[15px] text-muted-foreground">Set up your business once. You can change details later in Settings.</p>

        <form onSubmit={submit} className="mt-7 flex flex-col gap-4">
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
