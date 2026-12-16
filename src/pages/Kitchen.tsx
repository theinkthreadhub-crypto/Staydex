import { Check, ChefHat, Monitor, Printer, RefreshCw, Undo2 } from 'lucide-react'
import { useCallback, useEffect, useMemo, useState } from 'react'
import { PRESETS } from '../components/DateRange'
import { Button, Card, Input } from '../components/ui'
import { v3, type KdsKot, type Token } from '../lib/api'
import { useFeatures } from '../lib/perms'
import { cn } from '../lib/utils'

type Show = 'Cooking' | 'Ready' | 'All'

/** Kitchen display: every KOT (tables, room service, counter), newest first, per kitchen station.
 *  The station marks its part Ready, then Served. Refreshes every 5 seconds. */
export function Kitchen({ notify }: { notify: (m: string) => void }) {
  const [kots, setKots] = useState<KdsKot[]>([])
  const [q, setQ] = useState('')
  const [day, setDay] = useState<'Today' | 'Yesterday'>('Today')
  const [station, setStation] = useState('All')
  const [show, setShow] = useState<Show>('Cooking')
  const [tokens, setTokens] = useState<Token[]>([])
  const has = useFeatures()
  const load = useCallback(() => {
    const r = PRESETS[day === 'Today' ? 0 : 1].get()
    v3.kitchenDisplay(r.from, r.to).then(setKots).catch((e) => notify(String(e)))
    v3.listTokens().then(setTokens).catch(() => {})
  }, [day, notify])
  useEffect(() => {
    load()
    const t = setInterval(load, 5000)
    return () => clearInterval(t)
  }, [load])
  const stations = useMemo(() => Array.from(new Set(kots.flatMap((k) => k.lines.map((l) => l.station)))), [kots])
  // the part of each KOT this screen shows, and how far it is
  const cards = kots.map((k) => {
    const lines = k.lines.filter((l) => station === 'All' || l.station === station)
    const mine = Array.from(new Set(lines.map((l) => l.station)))
    const st = mine.every((s) => k.status[s] === 'served') ? 'served' : mine.every((s) => k.status[s]) ? 'ready' : 'cooking'
    return { k, lines, mine, st }
  }).filter((c) => c.lines.length && (!q || `${c.k.no} ${c.k.place} ${c.lines.map((l) => l.name).join(' ')}`.toLowerCase().includes(q.toLowerCase())))
  const shown = cards.filter((c) => show === 'All' || (show === 'Cooking' ? c.st === 'cooking' : c.st === 'ready'))
  const count = (s: Show) => cards.filter((c) => s === 'All' || (s === 'Cooking' ? c.st === 'cooking' : c.st === 'ready')).length
  const mark = (no: number, mine: string[], status: string) =>
    Promise.all(mine.map((s) => v3.setKotStatus(no, s, status))).then(load).catch((e) => notify(String(e)))
  const reprint = (no: number) => v3.printKot(no).then(() => notify(`Printing KOT #${no}`)).catch((e) => notify(String(e)))
  const mins = (at: string) => Math.max(0, Math.round((Date.now() - new Date(at).getTime()) / 60000))
  const chip = (on: boolean, label: string, f: () => void) => (
    <button key={label} onClick={f} className={cn('h-9 cursor-pointer rounded-full px-4 text-[13px] font-semibold', on ? 'bg-card shadow-[0_1px_3px_rgba(0,0,0,.12)]' : 'text-muted-foreground')}>{label}</button>
  )
  return (
    <div className="flex flex-col gap-5">
      <div className="flex flex-wrap items-end gap-4">
        <div>
          <p className="text-sm font-semibold text-muted-foreground">Kitchen display · {count('Cooking')} cooking · {count('Ready')} ready</p>
          <h1 className="mt-1 text-[34px] leading-tight font-extrabold tracking-[-0.035em]">KOT</h1>
        </div>
        <div className="ml-auto flex flex-wrap items-center gap-2">
          <div className="flex rounded-full bg-muted p-1">{(['Today', 'Yesterday'] as const).map((d) => chip(day === d, d, () => setDay(d)))}</div>
          <Input aria-label="Search KOTs" placeholder="KOT no., table or item" value={q} onChange={(e) => setQ(e.target.value)} className="w-[260px]" />
          <Button variant="secondary" size="icon" aria-label="Refresh" onClick={load}><RefreshCw className="size-4" /></Button>
        </div>
      </div>
      <div className="flex flex-wrap items-center gap-2">
        <div className="flex rounded-full bg-muted p-1">{(['Cooking', 'Ready', 'All'] as const).map((s) => chip(show === s, `${s} · ${count(s)}`, () => setShow(s)))}</div>
        {stations.length > 1 && <div className="flex rounded-full bg-muted p-1">{['All', ...stations].map((s) => chip(station === s, s === 'All' ? 'All stations' : s, () => setStation(s)))}</div>}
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
          <p className="font-bold">{show === 'Cooking' ? 'Nothing to cook right now' : show === 'Ready' ? 'Nothing waiting to be served' : `No KOT ${day === 'Today' ? 'today' : 'yesterday'}`}</p>
          <p className="text-sm text-muted-foreground">Open a table or the Counter, add items and press <b>Send KOT</b> (F4). It shows here and prints in the kitchen.</p>
        </Card>
      )}
      <div className="grid grid-cols-[repeat(auto-fill,minmax(260px,1fr))] gap-4">
        {shown.map(({ k, lines, mine, st }, i) => {
          const m = mins(k.at)
          const late = day === 'Today' && st === 'cooking' && m >= 15
          return (
            <Card key={`${k.no}-${i}`} className={cn('animate-pop flex flex-col p-5', st !== 'cooking' && 'opacity-70')}>
              <div className="flex items-start gap-2">
                <div>
                  <p className={cn('text-xs font-semibold', late ? 'text-danger' : 'text-muted-foreground')}>{new Date(k.at).toLocaleTimeString('en-IN', { hour: 'numeric', minute: '2-digit' })}{day === 'Today' && ` · ${m < 1 ? 'just now' : `${m} min ago`}`}</p>
                  <h2 className="text-xl font-extrabold tracking-tight">KOT #{k.no}</h2>
                </div>
                <span className={cn('ml-auto rounded-full px-2.5 py-1 text-xs font-bold', k.place.startsWith('Counter') ? 'bg-primary-soft text-primary-soft-foreground' : k.place.startsWith('Room') ? 'bg-warning-soft text-warning' : 'bg-success-soft text-success')}>{k.place}</span>
              </div>
              {stations.length > 1 && <p className="mt-1 text-xs font-semibold text-muted-foreground">{mine.join(' · ')}{st !== 'cooking' && ` · ${st === 'ready' ? 'Ready' : 'Served'}`}</p>}
              <ul className="mt-3 flex-1 space-y-1.5 border-t pt-3 text-[15px]">
                {lines.map((l, j) => (
                  <li key={j} className="flex gap-2"><b className="num w-7 shrink-0 text-right">{l.qty}×</b><span>{l.name}{l.note && <span className="block text-xs text-muted-foreground">{l.note}</span>}</span></li>
                ))}
              </ul>
              <div className="mt-3 flex items-center gap-2 border-t pt-3 text-xs text-muted-foreground">
                <span>{(() => { const n = lines.reduce((s, l) => s + l.qty, 0); return `${n} ${n === 1 ? 'item' : 'items'}` })()}{k.user && ` · ${k.user}`}</span>
                <Button variant="ghost" size="icon" className="ml-auto" aria-label={`Reprint KOT ${k.no}`} title="Reprint" onClick={() => reprint(k.no)}><Printer className="size-4" /></Button>
                {has('kitchen') && st === 'cooking' && <Button size="sm" onClick={() => mark(k.no, mine, 'ready')}><Check className="size-4" aria-hidden /> Ready</Button>}
                {has('kitchen') && st === 'ready' && <Button variant="secondary" size="sm" onClick={() => mark(k.no, mine, 'served')}>Served</Button>}
                {has('kitchen') && st !== 'cooking' && <Button variant="ghost" size="icon" aria-label="Back to cooking" title="Back to cooking" onClick={() => mark(k.no, mine, '')}><Undo2 className="size-4" /></Button>}
              </div>
            </Card>
          )
        })}
      </div>
    </div>
  )
}
