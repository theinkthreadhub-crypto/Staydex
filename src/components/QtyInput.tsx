import { useEffect, useState } from 'react'
import { cn } from '../lib/utils'

/** The quantity between − and +: click and type any number (Enter or leaving the box applies it, Esc undoes). */
/** `live`: apply each number as it is typed (a cart on this screen), so F10 right after typing bills the new quantity. */
export function QtyInput({ value, onChange, label, disabled, className, live }: { value: number; onChange: (n: number) => void; label: string; disabled?: boolean; className?: string; live?: boolean }) {
  const [text, setText] = useState(String(value))
  useEffect(() => setText(String(value)), [value])
  const apply = () => {
    const n = parseInt(text, 10)
    if (!Number.isFinite(n) || n < 0) return setText(String(value))
    if (n !== value) onChange(Math.min(n, 999999))
    else setText(String(value))
  }
  return (
    <input
      aria-label={`Quantity of ${label}`}
      inputMode="numeric"
      disabled={disabled}
      value={text}
      onFocus={(e) => e.target.select()}
      onChange={(e) => {
        const t = e.target.value.replace(/\D/g, '').slice(0, 6)
        setText(t)
        if (live && +t > 0) onChange(+t)
      }}
      onBlur={apply}
      onKeyDown={(e) => {
        if (e.key === 'Enter') { e.preventDefault(); (e.target as HTMLInputElement).blur() }
        if (e.key === 'Escape') { e.stopPropagation(); setText(String(value)); (e.target as HTMLInputElement).blur() }
      }}
      style={{ width: `${Math.max(2, text.length) + 1.2}ch` }}
      className={cn('num h-7 rounded-full bg-transparent text-center text-sm font-bold focus:bg-card focus:outline-none focus:ring-2 focus:ring-primary/40 disabled:opacity-100', className)}
    />
  )
}
