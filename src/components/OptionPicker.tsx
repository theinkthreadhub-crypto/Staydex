import { Plus } from 'lucide-react'
import { useEffect, useState } from 'react'
import type { Item } from '../data/sample'
import type { ItemOption } from '../lib/api'
import { optionsOf, partsOf, useExtras, withOptions } from '../lib/extras'
import { cn, inr } from '../lib/utils'
import { Button, Kbd } from './ui'

/** Choose the size and add-ons of an item before it goes on the bill. Enter adds, Esc goes back. */
export function OptionPicker({ item, onPick, onCancel }: { item: Item; onPick: (opts: number[], shown: Item) => void; onCancel: () => void }) {
  const x = useExtras()
  const all = optionsOf(x, item.id)
  const sizes = all.filter((o) => o.kind === 'size')
  const addons = all.filter((o) => o.kind === 'addon')
  const parts = partsOf(x, item.id)
  const [size, setSize] = useState<number | null>(sizes[0]?.id ?? null)
  const [adds, setAdds] = useState<number[]>([])
  const picked: ItemOption[] = all.filter((o) => o.id === size || adds.includes(o.id))
  const shown = withOptions(item, picked)
  const pay = Math.round((shown.price * (100 + item.gst)) / 100)
  const ok = !sizes.length || size !== null
  const confirm = () => ok && onPick(picked.map((o) => o.id), shown)

  useEffect(() => {
    const k = (e: KeyboardEvent) => {
      if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); onCancel() }
      else if (e.key === 'Enter') { e.preventDefault(); e.stopPropagation(); confirm() }
    }
    window.addEventListener('keydown', k, true)
    return () => window.removeEventListener('keydown', k, true)
  })

  const row = (o: ItemOption, on: boolean, click: () => void, extra: boolean) => (
    <button
      key={o.id}
      onClick={click}
      className={cn('flex w-full cursor-pointer items-center gap-3 rounded-2xl border-2 p-3.5 text-left transition-colors', on ? 'border-primary bg-primary-soft' : 'border-transparent bg-muted')}
    >
      <span className="min-w-0 flex-1 text-[15px] font-bold">{o.name}</span>
      <span className="num text-sm font-semibold text-muted-foreground">{extra ? '+ ' : ''}{inr(Math.round((o.price * (100 + item.gst)) / 100), 2)}</span>
      <span className={cn('flex size-6 items-center justify-center rounded-full border-2 text-xs font-bold', on ? 'border-primary bg-primary text-white' : 'border-muted-foreground/40')}>{on ? '✓' : ''}</span>
    </button>
  )

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 p-4 backdrop-blur-sm" role="dialog" aria-modal="true" aria-label={`Choose options for ${item.name}`} onMouseDown={(e) => e.target === e.currentTarget && onCancel()}>
      <div className="animate-pop flex max-h-[90vh] w-full max-w-[420px] flex-col rounded-3xl bg-card p-6 shadow-[0_24px_80px_-12px_rgba(0,0,0,.45)]">
        <p className="text-sm font-semibold text-muted-foreground">{item.name}</p>
        <p className="num text-[40px] leading-tight font-extrabold tracking-tight">{inr(pay, 2)}</p>
        {parts.length > 0 && <p className="text-xs text-muted-foreground">Includes {parts.map((p) => (p.qty > 1 ? `${p.qty} ${p.name}` : p.name)).join(', ')}</p>}
        <div className="mt-4 flex min-h-0 flex-col gap-2 overflow-y-auto">
          {sizes.length > 0 && <span className="text-[13px] font-semibold text-muted-foreground">Size</span>}
          {sizes.map((o) => row(o, size === o.id, () => setSize(o.id), false))}
          {addons.length > 0 && <span className="mt-2 text-[13px] font-semibold text-muted-foreground">Add-ons</span>}
          {addons.map((o) => row(o, adds.includes(o.id), () => setAdds((a) => (a.includes(o.id) ? a.filter((i) => i !== o.id) : [...a, o.id])), true))}
        </div>
        <div className="mt-5 grid grid-cols-[1fr_2fr] gap-2">
          <Button variant="secondary" size="lg" onClick={onCancel}>Back <Kbd className="bg-card">Esc</Kbd></Button>
          <Button size="lg" disabled={!ok} onClick={confirm}><Plus className="size-4" aria-hidden /> Add <Kbd className="bg-white/20 text-white">Enter</Kbd></Button>
        </div>
      </div>
    </div>
  )
}
