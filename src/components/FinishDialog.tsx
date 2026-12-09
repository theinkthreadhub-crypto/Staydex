import { ChefHat, MessageCircle, Printer } from 'lucide-react'
import { useEffect, type ReactNode } from 'react'
import { inr, cn } from '../lib/utils'
import { Button, Kbd } from './ui'

/** Asked on Charge / Settle: send the bill on WhatsApp, send the KOT, print the bill. Enter saves, Esc goes back. */
export function FinishDialog({ total, phone, horeca, unsentQty, value, onChange, onConfirm, onCancel }: {
  total: number; phone: string; horeca: boolean; unsentQty: number
  value: { wa: boolean; kot: boolean; print: boolean }
  onChange: (v: { wa: boolean; kot: boolean; print: boolean }) => void
  onConfirm: () => void; onCancel: () => void
}) {
  useEffect(() => {
    const k = (e: KeyboardEvent) => {
      if (e.key === 'Escape') { e.preventDefault(); onCancel() }
      else if (e.key === 'Enter' || e.key === 'F10') { e.preventDefault(); e.stopPropagation(); onConfirm() }
    }
    window.addEventListener('keydown', k, true)
    return () => window.removeEventListener('keydown', k, true)
  }, [onConfirm, onCancel])
  const opt = (key: 'wa' | 'kot' | 'print', icon: ReactNode, title: string, hint: string, disabled = false) => (
    <button
      disabled={disabled}
      onClick={() => onChange({ ...value, [key]: !value[key] })}
      className={cn('flex w-full cursor-pointer items-center gap-3 rounded-2xl border-2 p-3.5 text-left transition-colors disabled:cursor-not-allowed disabled:opacity-45', value[key] && !disabled ? 'border-primary bg-primary-soft' : 'border-transparent bg-muted')}
    >
      <span className={cn('flex size-10 items-center justify-center rounded-xl text-white', value[key] && !disabled ? 'bg-primary' : 'bg-muted-foreground/50')}>{icon}</span>
      <span className="min-w-0 flex-1"><span className="block text-[15px] font-bold">{title}</span><span className="block text-xs text-muted-foreground">{hint}</span></span>
      <span className={cn('flex size-6 items-center justify-center rounded-full border-2 text-xs font-bold', value[key] && !disabled ? 'border-primary bg-primary text-white' : 'border-muted-foreground/40')}>{value[key] && !disabled ? '✓' : ''}</span>
    </button>
  )
  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 p-4 backdrop-blur-sm" role="dialog" aria-modal="true" aria-label="Finish bill" onMouseDown={(e) => e.target === e.currentTarget && onCancel()}>
      <div className="animate-pop w-full max-w-[420px] rounded-3xl bg-card p-6 shadow-[0_24px_80px_-12px_rgba(0,0,0,.45)]">
        <p className="text-sm font-semibold text-muted-foreground">Finish bill</p>
        <p className="num text-[40px] leading-tight font-extrabold tracking-tight">{inr(total)}</p>
        <div className="mt-4 flex flex-col gap-2">
          {opt('wa', <MessageCircle className="size-5" aria-hidden />, 'Send bill on WhatsApp', phone.length === 10 ? `To ${phone}` : 'Add a 10-digit mobile number first', phone.length !== 10)}
          {horeca && opt('kot', <ChefHat className="size-5" aria-hidden />, 'Send KOT to kitchen', unsentQty ? `${unsentQty} item${unsentQty === 1 ? '' : 's'} not sent yet · print + kitchen WhatsApp` : 'Already sent', !unsentQty)}
          {opt('print', <Printer className="size-5" aria-hidden />, 'Print bill', 'On the bill printer')}
        </div>
        <div className="mt-5 grid grid-cols-[1fr_2fr] gap-2">
          <Button variant="secondary" size="lg" onClick={onCancel}>Back <Kbd className="bg-card">Esc</Kbd></Button>
          <Button size="lg" onClick={onConfirm}>Save bill <Kbd className="bg-white/20 text-white">Enter</Kbd></Button>
        </div>
      </div>
    </div>
  )
}

