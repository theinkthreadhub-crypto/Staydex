import { ymdLocal } from '../lib/api'
import { cn } from '../lib/utils'

export type Range = { from: string; to: string }
export const today = () => ymdLocal(new Date())
export const shift = (days: number) => { const d = new Date(); d.setDate(d.getDate() + days); return ymdLocal(d) }
const monthStart = () => { const d = new Date(); return ymdLocal(new Date(d.getFullYear(), d.getMonth(), 1)) }
/** Start year of the financial year (1 April – 31 March) `back` years ago. */
const fyStart = (back = 0) => { const d = new Date(); return (d.getMonth() >= 3 ? d.getFullYear() : d.getFullYear() - 1) - back }
export const PRESETS: { label: string; get: () => Range }[] = [
  { label: 'Today', get: () => ({ from: today(), to: today() }) },
  { label: 'Yesterday', get: () => ({ from: shift(-1), to: shift(-1) }) },
  { label: 'Last 7 days', get: () => ({ from: shift(-6), to: today() }) },
  { label: 'This month', get: () => ({ from: monthStart(), to: today() }) },
  { label: 'Last 30 days', get: () => ({ from: shift(-29), to: today() }) },
  { label: 'This FY', get: () => ({ from: `${fyStart()}-04-01`, to: today() }) },
  { label: 'Last FY', get: () => ({ from: `${fyStart(1)}-04-01`, to: `${fyStart()}-03-31` }) },
]

/** From → To date picker with quick presets. */
export function DateRange({ value, onChange }: { value: Range; onChange: (r: Range) => void }) {
  return (
    <div className="flex flex-wrap items-center gap-2">
      {PRESETS.map((p) => {
        const r = p.get()
        const on = r.from === value.from && r.to === value.to
        return (
          <button key={p.label} onClick={() => onChange(r)} className={cn('h-9 cursor-pointer rounded-full px-3.5 text-[13px] font-semibold', on ? 'bg-foreground text-background' : 'bg-card text-muted-foreground shadow-soft')}>
            {p.label}
          </button>
        )
      })}
      <label className="flex items-center gap-2 rounded-full bg-card px-3 py-1 text-[13px] font-semibold shadow-soft">
        From <input type="date" value={value.from} max={value.to} onChange={(e) => e.target.value && onChange({ ...value, from: e.target.value })} className="bg-transparent font-semibold focus:outline-none" />
      </label>
      <label className="flex items-center gap-2 rounded-full bg-card px-3 py-1 text-[13px] font-semibold shadow-soft">
        To <input type="date" value={value.to} min={value.from} onChange={(e) => e.target.value && onChange({ ...value, to: e.target.value })} className="bg-transparent font-semibold focus:outline-none" />
      </label>
    </div>
  )
}


