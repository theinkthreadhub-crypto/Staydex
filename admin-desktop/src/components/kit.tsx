// Small building blocks in the Setu design (same tokens and shapes as HoReCa One).
import { X } from 'lucide-react'
import { useEffect, type ReactNode, type SelectHTMLAttributes, type TextareaHTMLAttributes } from 'react'
import { cn } from '../lib/utils'
import { Badge, Button, Card } from './ui'
import type { Tone } from '../lib/hotels'

export function Field({ label, hint, children, className }: { label: string; hint?: ReactNode; children: ReactNode; className?: string }) {
  return (
    <label className={cn('flex flex-col gap-1.5', className)}>
      <span className="text-[13px] font-semibold text-muted-foreground">{label}</span>
      {children}
      {hint && <span className="text-xs text-muted-foreground">{hint}</span>}
    </label>
  )
}

export function Textarea({ className, ...props }: TextareaHTMLAttributes<HTMLTextAreaElement>) {
  return <textarea className={cn('min-h-24 w-full rounded-xl bg-muted px-4 py-3 text-sm text-foreground placeholder:text-muted-foreground focus:bg-card focus:outline-none focus:ring-4 focus:ring-primary/25', className)} {...props} />
}

export function Select({ className, children, ...props }: SelectHTMLAttributes<HTMLSelectElement>) {
  return (
    <select className={cn('h-11 w-full cursor-pointer rounded-xl bg-muted px-4 text-sm text-foreground focus:bg-card focus:outline-none focus:ring-4 focus:ring-primary/25', className)} {...props}>
      {children}
    </select>
  )
}

export function Toggle({ on, onChange, label, hint, disabled }: { on: boolean; onChange: (v: boolean) => void; label: string; hint?: string; disabled?: boolean }) {
  return (
    <button type="button" role="switch" aria-checked={on} disabled={disabled} onClick={() => onChange(!on)} className="flex w-full cursor-pointer items-center gap-3 text-left disabled:opacity-50">
      <span className="min-w-0 flex-1">
        <span className="block text-sm font-semibold">{label}</span>
        {hint && <span className="block text-xs text-muted-foreground">{hint}</span>}
      </span>
      <span className={cn('relative h-7 w-12 shrink-0 rounded-full transition-colors', on ? 'bg-c-green' : 'bg-muted')}>
        <span className={cn('absolute top-0.5 size-6 rounded-full bg-white shadow transition-all', on ? 'left-[22px]' : 'left-0.5')} />
      </span>
    </button>
  )
}

/** A choice tile (plan, business type, days) */
export function Choice({ on, onClick, title, sub }: { on: boolean; onClick: () => void; title: string; sub?: string }) {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-pressed={on}
      className={cn('flex cursor-pointer flex-col items-start rounded-2xl px-4 py-3 text-left transition-all', on ? 'bg-primary text-white shadow-[0_6px_16px_-6px_var(--primary)]' : 'bg-muted hover:brightness-95 dark:hover:brightness-125')}
    >
      <span className="text-sm font-bold">{title}</span>
      {sub && <span className={cn('text-xs', on ? 'text-white/80' : 'text-muted-foreground')}>{sub}</span>}
    </button>
  )
}

export function Stat({ label, value, sub, tone, onClick }: { label: string; value: ReactNode; sub?: ReactNode; tone?: Tone; onClick?: () => void }) {
  return (
    <Card className={cn('flex flex-col gap-1 p-5', onClick && 'cursor-pointer transition-transform hover:-translate-y-0.5')} onClick={onClick} data-kb={onClick ? '' : undefined} tabIndex={onClick ? 0 : undefined}>
      <span className="text-[13px] font-semibold text-muted-foreground">{label}</span>
      <span className={cn('num text-[26px] leading-tight font-extrabold md:text-[34px]', tone === 'danger' && 'text-danger', tone === 'warning' && 'text-warning', tone === 'success' && 'text-success')}>{value}</span>
      {sub && <span className="text-xs text-muted-foreground">{sub}</span>}
    </Card>
  )
}

export function Facts({ rows }: { rows: [string, ReactNode, Tone?][] }) {
  return (
    <dl className="divide-y">
      {rows.map(([k, v, tone]) => (
        <div key={k} className="flex items-start gap-4 py-2.5 text-sm">
          <dt className="w-28 shrink-0 text-muted-foreground sm:w-40">{k}</dt>
          <dd className={cn('min-w-0 flex-1 font-semibold break-words', tone === 'danger' && 'text-danger', tone === 'warning' && 'text-warning', tone === 'success' && 'text-success')}>{v === '' || v === null || v === undefined ? '—' : v}</dd>
        </div>
      ))}
    </dl>
  )
}

export function Bars({ data, height = 120 }: { data: { label: string; n: number }[]; height?: number }) {
  const max = Math.max(1, ...data.map((d) => d.n))
  return (
    <div className="flex items-end gap-2" style={{ height }}>
      {data.map((d, i) => (
        <div key={i} className="flex flex-1 flex-col items-center gap-1 text-[11px] text-muted-foreground">
          <span className="num font-bold text-foreground">{d.n}</span>
          <span className={cn('w-full rounded-md', d.n ? 'bg-primary' : 'bg-muted')} style={{ height: Math.round(((height - 40) * d.n) / max) + 4 }} />
          {d.label}
        </div>
      ))}
    </div>
  )
}

export function ToneBadge({ tone, children }: { tone: Tone; children: ReactNode }) {
  return <Badge tone={tone}>{children}</Badge>
}

export function Empty({ title, children }: { title: string; children?: ReactNode }) {
  return (
    <div className="flex flex-col items-center gap-1 px-6 py-12 text-center">
      <span className="text-base font-bold">{title}</span>
      {children && <span className="max-w-md text-sm text-muted-foreground">{children}</span>}
    </div>
  )
}

export function Strip({ tone, children }: { tone: Tone; children: ReactNode }) {
  return (
    <div className={cn('rounded-xl px-3 py-2 text-[13px] font-semibold', tone === 'danger' ? 'bg-danger-soft text-danger' : tone === 'warning' ? 'bg-warning-soft text-warning' : tone === 'success' ? 'bg-success-soft text-success' : 'bg-muted text-muted-foreground')}>
      {children}
    </div>
  )
}

/** A centred dialog. Esc and the backdrop close it. */
export function Dialog({ title, children, actions, onClose, wide }: { title: string; children: ReactNode; actions?: ReactNode; onClose: () => void; wide?: boolean }) {
  useEffect(() => {
    const k = (e: KeyboardEvent) => e.key === 'Escape' && onClose()
    window.addEventListener('keydown', k)
    return () => window.removeEventListener('keydown', k)
  }, [onClose])
  return (
    <div className="fixed inset-0 z-40 flex items-center justify-center bg-black/30 p-3 backdrop-blur-sm md:p-6" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <Card role="dialog" aria-modal="true" aria-label={title} className={cn('animate-pop flex max-h-[88vh] w-full flex-col', wide ? 'max-w-3xl' : 'max-w-lg')}>
        <div className="flex items-center gap-3 px-6 pt-5 pb-3">
          <h2 className="flex-1 text-lg font-extrabold">{title}</h2>
          <Button variant="ghost" size="icon" aria-label="Close" onClick={onClose}>
            <X className="size-4" />
          </Button>
        </div>
        <div className="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto px-6 pb-2">{children}</div>
        {actions && <div className="flex flex-wrap justify-end gap-2 px-6 pt-3 pb-5">{actions}</div>}
      </Card>
    </div>
  )
}

export function PageHead({ context, title, actions }: { context?: ReactNode; title: string; actions?: ReactNode }) {
  return (
    <div className="flex flex-wrap items-end gap-4 pb-6">
      <div className="min-w-0 flex-1">
        {context && <div className="text-[13px] font-semibold text-muted-foreground">{context}</div>}
        <h1 className="truncate text-[28px] leading-tight font-extrabold tracking-tight md:text-[34px]">{title}</h1>
      </div>
      {actions && <div className="flex flex-wrap items-center gap-2">{actions}</div>}
    </div>
  )
}

export function Avatar({ name, color, size = 44 }: { name: string; color: string; size?: number }) {
  return (
    <span className="flex shrink-0 items-center justify-center rounded-2xl font-extrabold text-white" style={{ background: color, width: size, height: size, fontSize: size * 0.42 }}>
      {(name || '?').trim()[0]?.toUpperCase()}
    </span>
  )
}
