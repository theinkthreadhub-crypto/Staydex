import { AlertTriangle, Lock } from 'lucide-react'
import { useEffect, useState } from 'react'
import { isDesktop, v3, type LicenceInfo } from '../lib/api'
import { Button } from './ui'

/** The plan at the top of every screen: a warning before the plan or trial ends, or why billing is stopped. */
export function PlanBanner({ onRenew }: { onRenew: () => void }) {
  const [info, setInfo] = useState<LicenceInfo | null>(null)
  useEffect(() => {
    if (!isDesktop) return
    const load = () => v3.licenceInfo().then(setInfo).catch(() => {})
    load()
    const t = setInterval(load, 60000)
    window.addEventListener('setu:plan', load)
    return () => { clearInterval(t); window.removeEventListener('setu:plan', load) }
  }, [])
  if (!info || (!info.blocked && !info.warning)) return null
  const stop = !!info.blocked
  return (
    <div role="alert" className={stop ? 'bg-danger-soft text-danger' : 'bg-warning-soft text-warning'}>
      <div className="mx-auto flex max-w-[1400px] items-center gap-3 px-6 py-2.5 text-sm font-semibold min-[1700px]:max-w-[1640px]">
        {stop ? <Lock className="size-4 shrink-0" aria-hidden /> : <AlertTriangle className="size-4 shrink-0" aria-hidden />}
        <span className="min-w-0 flex-1">{stop ? `Billing is stopped. ${info.blocked}` : info.warning}</span>
        <Button size="sm" variant="secondary" onClick={onRenew}>Enter plan key</Button>
      </div>
    </div>
  )
}

/** Ask every plan banner to read the plan again (after a key was applied). */
export const planChanged = () => window.dispatchEvent(new Event('setu:plan'))
