import { Plus, X } from 'lucide-react'
import { useEffect, useState } from 'react'
import type { PaymentMode } from '../data/sample'
import { v3, type Customer, type Pay } from '../lib/api'
import { cn, inr } from '../lib/utils'
import { Segmented } from './ui'

/* Discount as ₹ amount or % — and payment in one mode or split across several (e.g. ₹500 cash + ₹500 due). */

export type Discount = { kind: '₹' | '%'; value: string }
export const noDiscount: Discount = { kind: '₹', value: '' }

export function discountPaise(d: Discount, sub: number): number {
  const v = parseFloat(d.value) || 0
  if (d.kind === '%') return Math.round((sub * Math.min(Math.max(v, 0), 100)) / 100)
  return Math.round(Math.max(v, 0) * 100)
}

export function DiscountInput({ value, onChange, id, inputRef }: { value: Discount; onChange: (d: Discount) => void; id?: string; inputRef?: React.Ref<HTMLInputElement> }) {
  return (
    <div className="ml-auto flex items-center gap-1.5">
      <div className="flex rounded-lg bg-card p-0.5" role="radiogroup" aria-label="Discount type">
        {(['₹', '%'] as const).map((k) => (
          <button key={k} role="radio" aria-checked={value.kind === k} onClick={() => onChange({ ...value, kind: k })} className={cn('h-7 w-7 cursor-pointer rounded-md text-xs font-bold', value.kind === k ? 'bg-foreground text-background' : 'text-muted-foreground')}>{k}</button>
        ))}
      </div>
      <input
        id={id}
        ref={inputRef}
        inputMode="decimal"
        value={value.value}
        onChange={(e) => onChange({ ...value, value: e.target.value.replace(/[^\d.]/g, '') })}
        placeholder="0"
        className="num h-8 w-20 rounded-lg bg-card px-2.5 text-right font-semibold focus:ring-4 focus:ring-primary/25 focus:outline-none"
      />
    </div>
  )
}

const LABEL: Record<PaymentMode, string> = { Cash: 'Cash', UPI: 'UPI', Card: 'Card', Credit: 'Due' }
const FROM_LABEL: Record<string, PaymentMode> = { Cash: 'Cash', UPI: 'UPI', Card: 'Card', Due: 'Credit' }
const OPTIONS = ['Cash', 'UPI', 'Card', 'Due', 'Split'] as const

export type PayState = { mode: PaymentMode; split: boolean; parts: { mode: PaymentMode; amount: string }[] }
export const newPay = (mode: PaymentMode = 'Cash'): PayState => ({ mode, split: false, parts: [{ mode: 'Cash', amount: '' }, { mode: 'UPI', amount: '' }] })

/** What the backend needs. The last split part always takes the remaining amount. */
export function payPayload(p: PayState, total: number): { mode: PaymentMode; split: Pay[]; error: string | null; due: number } {
  if (!p.split) return { mode: p.mode, split: [], error: null, due: p.mode === 'Credit' ? total : 0 }
  const fixed = p.parts.slice(0, -1).map((x) => ({ mode: x.mode, amount: Math.round((parseFloat(x.amount) || 0) * 100) }))
  const rest = total - fixed.reduce((s, x) => s + x.amount, 0)
  const parts = [...fixed, { mode: p.parts[p.parts.length - 1].mode, amount: rest }].filter((x) => x.amount !== 0)
  const error = rest < 0 ? `Parts are ${inr(-rest)} more than the bill` : parts.length < 2 ? 'Enter the first amount' : null
  return { mode: parts[0]?.mode ?? p.mode, split: parts, error, due: parts.filter((x) => x.mode === 'Credit').reduce((s, x) => s + x.amount, 0) }
}

export function PayBox({ value, onChange, total, customer }: { value: PayState; onChange: (p: PayState) => void; total: number; customer: string }) {
  const sel = value.split ? 'Split' : LABEL[value.mode]
  const pick = (o: (typeof OPTIONS)[number]) => (o === 'Split' ? onChange({ ...value, split: true }) : onChange({ ...value, split: false, mode: FROM_LABEL[o] }))
  const info = payPayload(value, total)
  const setPart = (i: number, patch: Partial<PayState['parts'][number]>) => onChange({ ...value, parts: value.parts.map((x, j) => (j === i ? { ...x, ...patch } : x)) })
  const walkIn = !customer.trim() || customer.trim() === 'Walk-in Customer'
  return (
    <div className="flex flex-col gap-2.5">
      <Segmented options={OPTIONS} value={sel as (typeof OPTIONS)[number]} onChange={pick} />
      {value.split && (
        <div className="flex flex-col gap-2 rounded-2xl bg-muted p-3">
          {value.parts.map((p, i) => {
            const last = i === value.parts.length - 1
            return (
              <div key={i} className="flex items-center gap-2">
                <select aria-label={`Part ${i + 1} mode`} value={p.mode} onChange={(e) => setPart(i, { mode: e.target.value as PaymentMode })} className="h-9 cursor-pointer rounded-lg bg-card px-2 text-sm font-semibold focus:outline-none">
                  {(['Cash', 'UPI', 'Card', 'Credit'] as const).map((m) => <option key={m} value={m}>{LABEL[m]}</option>)}
                </select>
                {last ? (
                  <span className="num ml-auto flex h-9 items-center rounded-lg px-2.5 text-sm font-bold">{inr(Math.max(total - value.parts.slice(0, -1).reduce((s, x) => s + Math.round((parseFloat(x.amount) || 0) * 100), 0), 0), 2)} <span className="ml-1.5 text-xs font-semibold text-muted-foreground">rest</span></span>
                ) : (
                  <input aria-label={`Part ${i + 1} amount`} inputMode="decimal" placeholder="₹ 0" value={p.amount} onChange={(e) => setPart(i, { amount: e.target.value.replace(/[^\d.]/g, '') })} className="num ml-auto h-9 w-28 rounded-lg bg-card px-2.5 text-right text-sm font-semibold focus:ring-4 focus:ring-primary/25 focus:outline-none" />
                )}
                {value.parts.length > 2 && (
                  <button aria-label={`Remove part ${i + 1}`} onClick={() => onChange({ ...value, parts: value.parts.filter((_, j) => j !== i) })} className="flex size-7 cursor-pointer items-center justify-center rounded-full text-muted-foreground hover:bg-card"><X className="size-3.5" /></button>
                )}
              </div>
            )
          })}
          {value.parts.length < 4 && (
            <button onClick={() => onChange({ ...value, parts: [...value.parts.slice(0, -1), { mode: 'Card', amount: '' }, value.parts[value.parts.length - 1]] })} className="flex cursor-pointer items-center gap-1 self-start text-xs font-semibold text-primary"><Plus className="size-3.5" /> Add part</button>
          )}
          {info.error && <p className="text-xs font-semibold text-danger">{info.error}</p>}
        </div>
      )}
      {info.due > 0 && (
        <p className={cn('rounded-xl p-2.5 text-[13px] font-medium', walkIn ? 'bg-danger-soft text-danger' : 'bg-warning-soft text-warning')}>
          {walkIn ? 'Enter the customer name for a due bill.' : `Due ${inr(info.due)} goes to ${customer.trim()}'s account.`}
        </p>
      )}
    </div>
  )
}

/** Looks up a 10-digit number and fills in the saved customer name. */
export function useCustomerLookup(phone: string, name: string, setName: (n: string) => void) {
  const [found, setFound] = useState<Customer | null>(null)
  useEffect(() => {
    if (phone.length !== 10) { setFound(null); return }
    let live = true
    v3.findCustomer(phone).then((c) => {
      if (!live) return
      setFound(c)
      if (c?.name && (!name.trim() || name === 'Walk-in Customer')) setName(c.name)
    }).catch(() => {})
    return () => { live = false }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [phone])
  return found
}

export function CustomerHint({ c }: { c: Customer | null }) {
  if (!c) return null
  return (
    <p className="text-xs font-medium text-muted-foreground">
      {c.visits > 0 ? `Regular · ${c.visits} visit${c.visits === 1 ? '' : 's'} · ${inr(c.spent)} spent` : 'Saved customer'}
      {c.due > 0 && <span className="font-semibold text-warning"> · Due {inr(c.due)}</span>}
      {(c.points ?? 0) > 0 && <span className="font-semibold text-success"> · {c.points} points</span>}
    </p>
  )
}

/** Loyalty: points the customer can use on this bill (1 point = ₹1), when loyalty is on and they have enough. */
export function usablePoints(settings: Record<string, string | undefined>, c: Customer | null, billPaise: number) {
  if (settings.loyalty_on !== '1' || !c?.points) return 0
  const min = Number(settings.loyalty_min ?? '100') || 0
  if (c.points < min) return 0
  return Math.max(0, Math.min(c.points, Math.floor(billPaise / 100)))
}

/** "Use 120 points (−₹120)" switch under the discount. */
export function PointsToggle({ points, on, onChange }: { points: number; on: boolean; onChange: (v: boolean) => void }) {
  if (!points) return null
  return (
    <button onClick={() => onChange(!on)} className={cn('flex w-full cursor-pointer items-center gap-2 rounded-xl px-3 py-2 text-left text-[13px] font-semibold', on ? 'bg-success-soft text-success' : 'bg-card text-muted-foreground')}>
      <span className={cn('flex size-5 items-center justify-center rounded-full border-2 text-[10px]', on ? 'border-success bg-success text-white' : 'border-muted-foreground/40')}>{on ? '✓' : ''}</span>
      Use {points} loyalty points (− {inr(points * 100)})
    </button>
  )
}
