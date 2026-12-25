import { Plus, Search } from 'lucide-react'
import { useMemo, useState } from 'react'
import { useAdmin } from '../lib/store'
import { Badge, Button, Card, Input } from '../components/ui'
import { Avatar, Empty, PageHead } from '../components/kit'
import { ago, alertLine, appState, avatarColor, bills7, billsToday, FILTERS, licDays, newestVer, offline, urgency, verNum } from '../lib/hotels'
import { cn } from '../lib/utils'

export function Clients({ initialSearch, initialFilter }: { initialSearch?: string; initialFilter?: string }) {
  const { hotels, go } = useAdmin()
  const [q, setQ] = useState(initialSearch ?? '')
  const [f, setF] = useState(initialFilter && FILTERS[initialFilter] ? initialFilter : 'all')
  const newest = newestVer(hotels)
  const list = useMemo(() => {
    const words = q.toLowerCase().split(/\s+/).filter(Boolean)
    return hotels
      .filter(FILTERS[f][1])
      .filter((h) => words.every((w) => [h.name, h.code, h.phone, h.owner, h.iid, h.email].join(' ').toLowerCase().includes(w)))
      .sort((a, b) => urgency(b) - urgency(a) || b.created - a.created)
  }, [hotels, q, f])

  return (
    <>
      <PageHead context={`${hotels.length} clients`} title="Clients" actions={<Button onClick={() => go('new')}><Plus className="size-4" /> New client</Button>} />
      <div className="flex flex-wrap items-center gap-3 pb-4">
        <div className="relative w-full md:w-[360px]">
          <Search className="absolute top-3.5 left-4 size-4 text-muted-foreground" />
          <Input autoFocus aria-label="Search clients" className="pl-10" placeholder="Search name, code, mobile or Install ID" value={q} onChange={(e) => setQ(e.target.value)} />
        </div>
        <div className="-mx-4 flex gap-1.5 overflow-x-auto px-4 pb-1 md:mx-0 md:flex-wrap md:overflow-visible md:px-0 md:pb-0">
          {Object.entries(FILTERS).map(([k, [label, fn]]) => {
            const n = hotels.filter(fn).length
            return (
              <button key={k} onClick={() => setF(k)} className={cn('flex h-9 shrink-0 cursor-pointer items-center gap-1.5 rounded-full px-3.5 text-[13px] font-semibold transition-all', f === k ? 'bg-primary text-white' : 'bg-card text-muted-foreground shadow-soft hover:text-foreground')}>
                {label} <span className={cn('num rounded-full px-1.5 text-[11px]', f === k ? 'bg-white/25' : 'bg-muted')}>{n}</span>
              </button>
            )
          })}
        </div>
      </div>
      {/* phone: one card per client */}
      <div className="flex flex-col gap-3 md:hidden">
        {list.map((h) => {
          const [label, tone] = appState(h)
          const d = licDays(h)
          const al = alertLine(h)
          return (
            <Card key={h.code} data-kb tabIndex={0} onClick={() => go('client', { code: h.code })} className="flex cursor-pointer flex-col gap-2 p-4">
              <div className="flex items-center gap-3">
                <Avatar name={h.name} color={avatarColor(h.code)} size={40} />
                <div className="min-w-0 flex-1">
                  <div className="truncate font-bold">{h.name}</div>
                  <div className="truncate text-xs text-muted-foreground">{h.code}{h.phone ? ` · ${h.phone}` : ''}</div>
                </div>
                <Badge tone={tone}>{label}</Badge>
              </div>
              <div className="flex flex-wrap gap-x-4 gap-y-1 text-xs text-muted-foreground">
                <span>Licence: <b className="text-foreground">{d === Infinity ? 'Lifetime' : d === null ? '—' : d < 0 ? 'Ended' : `${d} days`}</b></span>
                {!offline(h) && <span>Bills today <b className="text-foreground">{billsToday(h)}</b> · 7 days <b className="text-foreground">{bills7(h)}</b></span>}
                <span>{offline(h) ? 'Offline client' : h.seen ? `Sync ${ago(h.seen)}` : 'Not synced yet'}</span>
              </div>
              {al && <span className={cn('text-xs font-semibold', al[0] === 'danger' ? 'text-danger' : 'text-warning')}>{al[1]}</span>}
            </Card>
          )
        })}
        {list.length === 0 && <Card><Empty title={hotels.length ? 'No client in this list' : 'No clients yet'}>{hotels.length ? 'Try another filter or search.' : 'Create the first client with New client.'}</Empty></Card>}
      </div>
      <Card className="hidden overflow-hidden md:block">
        <table className="w-full text-sm">
          <thead className="bg-muted/60 text-left text-xs font-semibold text-muted-foreground">
            <tr>
              <th className="px-5 py-3">Client</th>
              <th className="px-3 py-3">Status</th>
              <th className="px-3 py-3">Licence</th>
              <th className="px-3 py-3 text-right">Bills today · 7 days</th>
              <th className="px-3 py-3">Last sync</th>
              <th className="px-3 py-3">Version</th>
              <th className="px-5 py-3">What to do</th>
            </tr>
          </thead>
          <tbody className="divide-y">
            {list.map((h) => {
              const [label, tone] = appState(h)
              const d = licDays(h)
              const al = alertLine(h)
              const old = h.appv && verNum(h.appv) < verNum(newest)
              return (
                <tr key={h.code} data-kb tabIndex={0} onClick={() => go('client', { code: h.code })} onKeyDown={(e) => e.key === 'Enter' && go('client', { code: h.code })} className="cursor-pointer hover:bg-muted/50">
                  <td className="px-5 py-3">
                    <div className="flex items-center gap-3">
                      <Avatar name={h.name} color={avatarColor(h.code)} size={38} />
                      <div className="min-w-0">
                        <div className="truncate font-bold">{h.name}</div>
                        <div className="truncate text-xs text-muted-foreground">{h.code}{h.owner ? ` · ${h.owner}` : ''}{h.phone ? ` · ${h.phone}` : ''}</div>
                      </div>
                    </div>
                  </td>
                  <td className="px-3 py-3"><Badge tone={tone}>{label}</Badge></td>
                  <td className="px-3 py-3">
                    <Badge tone={d === Infinity ? 'success' : d === null ? 'neutral' : d < 0 ? 'danger' : d <= 7 ? 'warning' : 'success'}>{d === Infinity ? 'Lifetime' : d === null ? '—' : d < 0 ? 'Ended' : `${d} days`}</Badge>
                  </td>
                  <td className="num px-3 py-3 text-right font-semibold">{offline(h) ? '—' : `${billsToday(h)} · ${bills7(h)}`}</td>
                  <td className="px-3 py-3 text-muted-foreground">{offline(h) ? 'Offline client' : h.seen ? ago(h.seen) : 'Not yet'}</td>
                  <td className="px-3 py-3">{h.appv ? <span className={old ? 'font-semibold text-warning' : ''}>v{h.appv}</span> : '—'}</td>
                  <td className="max-w-[320px] px-5 py-3">{al ? <span className={cn('line-clamp-2 text-xs font-semibold', al[0] === 'danger' ? 'text-danger' : 'text-warning')}>{al[1]}</span> : <span className="text-xs text-muted-foreground">Nothing</span>}</td>
                </tr>
              )
            })}
          </tbody>
        </table>
        {list.length === 0 && <Empty title={hotels.length ? 'No client in this list' : 'No clients yet'}>{hotels.length ? 'Try another filter or search.' : 'Create the first client with New client.'}</Empty>}
      </Card>
    </>
  )
}
