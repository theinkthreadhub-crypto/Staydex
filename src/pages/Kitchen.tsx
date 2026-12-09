import { ChefHat, Monitor, Printer, RefreshCw } from 'lucide-react'
import { useCallback, useEffect, useState } from 'react'
import { PRESETS } from '../components/DateRange'
import { Button, Card, Input } from '../components/ui'
import { v3, type Token } from '../lib/api'
import { useFeatures } from '../lib/perms'
import { cn } from '../lib/utils'

type Kot = [number, string, string, string, number, string]

/** Every KOT sent today (tables, room service, counter), newest first. Refreshes every 5 seconds. */
export function Kitchen({ notify }: { notify: (m: string) => void }) {
  const [kots, setKots] = useState<Kot[]>([])
  const [q, setQ] = useState('')
  const [day, setDay] = useState<'Today' | 'Yesterday'>('Today')
  const [tokens, setTokens] = useState<Token[]>([])
  const has = useFeatures()
  const load = useCallback(() => {
    const r = PRESETS[day === 'Today' ? 0 : 1].get()
    v3.listKots(r.from, r.to).then(setKots).catch((e) => notify(String(e)))
    v3.listTokens().then(setTokens).catch(() => {})
  }, [day, notify])
  useEffect(() => {
    load()
    const t = setInterval(load, 5000)
    return () => clearInterval(t)
  }, [load])
  const shown = kots.filter((k) => !q || `${k[0]} ${k[1]} ${k[3]}`.toLowerCase().includes(q.toLowerCase()))
  const reprint = (no: number) => v3.printKot(no).then(() => notify(`Printing KOT #${no}`)).catch((e) => notify(String(e)))
  const mins = (at: string) => Math.max(0, Math.round((Date.now() - new Date(at).getTime()) / 60000))
  return (
    <div className="flex flex-col gap-5">
      <div className="flex flex-wrap items-end gap-4">
        <div>
          <p className="text-sm font-semibold text-muted-foreground">Kitchen order tickets · {shown.length} KOTs · {shown.reduce((s, k) => s + k[4], 0)} items</p>
          <h1 className="mt-1 text-[34px] leading-tight font-extrabold tracking-[-0.035em]">KOT</h1>
        </div>
        <div className="ml-auto flex flex-wrap items-center gap-2">
          <div className="flex rounded-full bg-muted p-1">
            {(['Today', 'Yesterday'] as const).map((d) => (
              <button key={d} onClick={() => setDay(d)} className={cn('h-9 cursor-pointer rounded-full px-4 text-[13px] font-semibold', day === d ? 'bg-card shadow-[0_1px_3px_rgba(0,0,0,.12)]' : 'text-muted-foreground')}>{d}</button>
            ))}
          </div>
          <Input aria-label="Search KOTs" placeholder="KOT no., table or item" value={q} onChange={(e) => setQ(e.target.value)} className="w-[260px]" />
          <Button variant="secondary" size="icon" aria-label="Refresh" onClick={load}><RefreshCw className="size-4" /></Button>
        </div>
      </div>
      {has('tokens') && (
        <Card className="flex flex-wrap items-center gap-3 p-4">
          <span className="text-[15px] font-extrabold">Tokens</span>
          {!tokens.length && <span className="text-sm text-muted-foreground">No open tokens. Turn on tokens in Settings → Printing to give every counter bill a token.</span>}
          {tokens.map((t) => (
            <div key={t.no} className="flex items-center gap-1 rounded-full bg-muted py-1 pr-1 pl-3">
              <b className={cn('num text-lg', t.status === 'ready' ? 'text-success' : 'text-warning')}>{t.no}</b>
              {t.status === 'preparing'
                ? <Button size="sm" className="h-8" onClick={() => v3.setToken(t.no, 'ready').then(load)}>Ready</Button>
                : <Button size="sm" variant="secondary" className="h-8" onClick={() => v3.setToken(t.no, 'served').then(load)}>Served</Button>}
            </div>
          ))}
          <Button variant="secondary" size="sm" className="ml-auto" onClick={() => v3.openTokenTv().catch((e) => notify(String(e)))}><Monitor className="size-4" aria-hidden /> Open token TV</Button>
        </Card>
      )}
      {!shown.length && (
        <Card className="flex flex-col items-center gap-2 p-12 text-center">
          <ChefHat className="size-10 text-muted-foreground" aria-hidden />
          <p className="font-bold">No KOT yet {day === 'Today' ? 'today' : 'yesterday'}</p>
          <p className="text-sm text-muted-foreground">Open a table or the Counter, add items and press <b>Send KOT</b> (F4). It shows here and prints in the kitchen.</p>
        </Card>
      )}
      <div className="grid grid-cols-[repeat(auto-fill,minmax(260px,1fr))] gap-4">
        {shown.map(([no, place, at, items, qty, user], i) => {
          const m = mins(at)
          return (
            <Card key={`${no}-${i}`} className="animate-pop flex flex-col p-5">
              <div className="flex items-start gap-2">
                <div>
                  <p className="text-xs font-semibold text-muted-foreground">{new Date(at).toLocaleTimeString('en-IN', { hour: 'numeric', minute: '2-digit' })}{day === 'Today' && ` · ${m < 1 ? 'just now' : `${m} min ago`}`}</p>
                  <h2 className="text-xl font-extrabold tracking-tight">KOT #{no}</h2>
                </div>
                <span className={cn('ml-auto rounded-full px-2.5 py-1 text-xs font-bold', place.startsWith('Counter') ? 'bg-primary-soft text-primary-soft-foreground' : place.startsWith('Room') ? 'bg-warning-soft text-warning' : 'bg-success-soft text-success')}>{place}</span>
              </div>
              <ul className="mt-3 flex-1 space-y-1.5 border-t pt-3 text-[15px]">
                {items.split(', ').map((it, j) => {
                  const [n, ...rest] = it.split(' x ')
                  return <li key={j} className="flex gap-2"><b className="num w-7 text-right">{n}×</b><span>{rest.join(' x ')}</span></li>
                })}
              </ul>
              <div className="mt-3 flex items-center gap-2 border-t pt-3 text-xs text-muted-foreground">
                <span>{qty} {qty === 1 ? "item" : "items"}{user && ` · ${user}`}</span>
                <Button variant="secondary" size="sm" className="ml-auto" onClick={() => reprint(no)}><Printer className="size-4" aria-hidden /> Reprint</Button>
              </div>
            </Card>
          )
        })}
      </div>
    </div>
  )
}
