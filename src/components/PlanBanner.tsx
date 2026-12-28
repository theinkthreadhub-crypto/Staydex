import { AlertTriangle, Lock, Receipt } from 'lucide-react'
import { useEffect, useState } from 'react'
import { isDesktop, v3, type LicenceInfo } from '../lib/api'
import { Button, Card, IconTile } from './ui'

/** The plan as every screen sees it (read again each minute and after a key was applied). */
export function usePlan() {
  const [info, setInfo] = useState<LicenceInfo | null>(null)
  useEffect(() => {
    if (!isDesktop) return
    const load = () => v3.licenceInfo().then(setInfo).catch(() => {})
    load()
    const t = setInterval(load, 60000)
    window.addEventListener('setu:plan', load)
    return () => { clearInterval(t); window.removeEventListener('setu:plan', load) }
  }, [])
  return info
}

/** Pages that still open in billing-only mode (the plan or trial ended). */
export const BILLING_ONLY_PAGES = ['billing', 'tables', 'rooms']

/** Shown on every other page in billing-only mode. */
export function BillingOnly({ message, onBilling, onRenew }: { message: string; onBilling: () => void; onRenew: () => void }) {
  return (
    <Card className="mx-auto max-w-xl p-8 text-center">
      <div className="flex justify-center"><IconTile color="var(--c-orange)"><Lock className="size-5" aria-hidden /></IconTile></div>
      <h1 className="mt-4 text-2xl font-extrabold tracking-tight">Only billing works now</h1>
      <p className="mt-2 text-sm text-muted-foreground">{message}</p>
      <div className="mt-6 flex flex-wrap justify-center gap-3">
        <Button onClick={onBilling}><Receipt className="size-4" aria-hidden /> Open billing</Button>
        <Button variant="secondary" onClick={onRenew}>Enter plan key</Button>
      </div>
    </Card>
  )
}

/** The plan at the top of every screen: a warning before the plan or trial ends, or why billing is stopped. */
export function PlanBanner({ info, onRenew }: { info: LicenceInfo | null; onRenew: () => void }) {
  if (!info || (!info.blocked && !info.limited && !info.warning)) return null
  const stop = !!info.blocked || !!info.limited
  return (
    <div role="alert" className={stop ? 'bg-danger-soft text-danger' : 'bg-warning-soft text-warning'}>
      <div className="mx-auto flex max-w-[1400px] items-center gap-3 px-6 py-2.5 text-sm font-semibold min-[1700px]:max-w-[1640px]">
        {stop ? <Lock className="size-4 shrink-0" aria-hidden /> : <AlertTriangle className="size-4 shrink-0" aria-hidden />}
        <span className="min-w-0 flex-1">{info.blocked ? `Billing is stopped. ${info.blocked}` : info.limited || info.warning}</span>
        <Button size="sm" variant="secondary" onClick={onRenew}>Enter plan key</Button>
      </div>
    </div>
  )
}

/** Ask every plan banner to read the plan again (after a key was applied). */
export const planChanged = () => window.dispatchEvent(new Event('setu:plan'))
