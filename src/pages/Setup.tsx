import { ArrowRight } from 'lucide-react'
import { useState, type FormEvent, type ReactNode } from 'react'
import { Button, Card, Input } from '../components/ui'

type Values = { shop_name: string; owner_name: string; phone: string; gstin: string; daily_goal: string }

/** Pehli baar software khulne par: dukaan ki jaankari. Ek baar bharna hota hai. */
export function Setup({ onDone }: { onDone: (v: Record<string, string>) => Promise<void> }) {
  const [v, setV] = useState<Values>({ shop_name: '', owner_name: '', phone: '', gstin: '', daily_goal: '' })
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')

  const set = (k: keyof Values) => (e: { target: { value: string } }) => setV((s) => ({ ...s, [k]: e.target.value }))

  const submit = async (e: FormEvent) => {
    e.preventDefault()
    if (!v.shop_name.trim()) return setError('Dukaan ka naam zaroori hai')
    if (v.gstin && !/^[0-9A-Z]{15}$/i.test(v.gstin.trim())) return setError('GSTIN 15 akshar ka hota hai')
    setBusy(true)
    const goalRs = parseInt(v.daily_goal, 10)
    await onDone({
      shop_name: v.shop_name.trim(),
      owner_name: v.owner_name.trim() || 'Sir',
      phone: v.phone.trim(),
      gstin: v.gstin.trim().toUpperCase(),
      daily_goal: String(Number.isFinite(goalRs) && goalRs > 0 ? goalRs * 100 : 5000000),
    }).catch((err) => { setError(String(err)); setBusy(false) })
  }

  return (
    <div className="flex min-h-screen items-center justify-center p-6">
      <Card className="animate-pop w-full max-w-[480px] p-8">
        <div className="flex size-14 items-center justify-center rounded-2xl bg-gradient-to-br from-[#0a84ff] to-[#5e5ce6] text-2xl font-extrabold text-white shadow-[0_10px_24px_-10px_#0a84ff]">S</div>
        <h1 className="mt-6 text-[32px] leading-tight font-extrabold tracking-[-0.035em]">Setu mein swagat hai</h1>
        <p className="mt-2 text-[15px] text-muted-foreground">Bas apni dukaan ki jaankari bhariye. Baad mein Settings se badal sakte hain.</p>

        <form onSubmit={submit} className="mt-7 flex flex-col gap-4">
          <Field label="Dukaan / business ka naam *">
            <Input autoFocus value={v.shop_name} onChange={set('shop_name')} placeholder="Jaise: Gupta Kirana Store" />
          </Field>
          <div className="grid grid-cols-2 gap-3">
            <Field label="Aapka naam">
              <Input value={v.owner_name} onChange={set('owner_name')} placeholder="Ramesh Gupta" />
            </Field>
            <Field label="Mobile">
              <Input value={v.phone} onChange={set('phone')} inputMode="tel" placeholder="98765 43210" />
            </Field>
          </div>
          <Field label="GSTIN (agar hai)">
            <Input value={v.gstin} onChange={set('gstin')} placeholder="09ABCDE1234F1Z5" className="uppercase" />
          </Field>
          <Field label="Roz ki sale ka target (₹)">
            <Input value={v.daily_goal} onChange={(e) => set('daily_goal')({ target: { value: e.target.value.replace(/\D/g, '') } })} inputMode="numeric" placeholder="50000" />
          </Field>
          {error && <p role="alert" className="rounded-xl bg-danger-soft px-4 py-3 text-sm font-medium text-danger">{error}</p>}
          <Button type="submit" size="lg" disabled={busy} className="mt-2 w-full">
            Shuru karein <ArrowRight className="size-5" aria-hidden />
          </Button>
        </form>
        <p className="mt-5 text-center text-xs text-muted-foreground">Aapka saara data isi PC par surakshit rehta hai.</p>
      </Card>
    </div>
  )
}

function Field({ label, children }: { label: string; children: ReactNode }) {
  return (
    <label className="flex flex-col gap-1.5">
      <span className="text-[13px] font-semibold text-muted-foreground">{label}</span>
      {children}
    </label>
  )
}
