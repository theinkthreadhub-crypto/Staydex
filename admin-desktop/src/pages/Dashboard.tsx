import { useEffect, useState } from 'react'
import { api } from '../lib/api'
import { useAdmin } from '../lib/store'
import { Badge, Card } from '../components/ui'
import { Avatar, Bars, Empty, PageHead, Stat } from '../components/kit'
import { alertLine, appState, avatarColor, bills7, billsToday, d8, dt, FILTERS, last7, licDays, notUsing, rs, state, urgency } from '../lib/hotels'

type Stats = { paid30: { s: number; n: number }; recent: { code: string; name?: string; plan: string; amount: number; at: number }[] }

export function Dashboard() {
  const { hotels, unread, go, meta, run } = useAdmin()
  const [stats, setStats] = useState<Stats | null>(null)
  useEffect(() => { run(() => api<Stats>('/api/admin/stats')).then((s) => s && setStats(s)) }, [run])

  const live = hotels.filter((h) => state(h) !== 'suspended')
  const today = hotels.reduce((a, h) => a + billsToday(h), 0)
  const usingToday = live.filter((h) => billsToday(h) > 0).length
  const need = hotels.filter((h) => urgency(h) > 0).sort((a, b) => urgency(b) - urgency(a))
  const renewSoon = hotels.filter((h) => { const d = licDays(h); return d !== null && d !== Infinity && d <= 15 }).sort((a, b) => (licDays(a) || 0) - (licDays(b) || 0))
  const monthly = (tier?: string) => Object.values(meta.plans || {}).find((p) => p.tier === tier && p.days <= 31)?.price || 0
  const mrr = hotels.filter((h) => state(h) === 'active').reduce((a, h) => a + monthly(h.tier), 0)
  const count = (k: string) => hotels.filter(FILTERS[k][1]).length

  return (
    <>
      <PageHead context={new Date().toLocaleDateString('en-IN', { weekday: 'long', day: 'numeric', month: 'long' })} title="Dashboard" />
      <div className="grid grid-cols-2 gap-4 lg:grid-cols-4">
        <Stat label="Clients" value={hotels.length} sub={`${live.length} running · ${hotels.length - live.length} suspended`} onClick={() => go('clients')} />
        <Stat label="Bills today (all clients)" value={today} sub={`${usingToday} of ${live.length} clients billed today`} />
        <Stat label="Need attention" value={need.length} tone={need.length ? 'warning' : 'success'} sub="Licence, tickets, errors, no bills" onClick={() => go('clients', { search: '', tab: 'need' })} />
        <Stat label="Open ticket messages" value={unread} tone={unread ? 'warning' : undefined} sub="Tap to reply" onClick={() => go('tickets')} />
        <Stat label="Payments (30 days)" value={rs((stats?.paid30.s || 0) / 100)} sub={`${stats?.paid30.n || 0} payments`} />
        <Stat label="Monthly income (estimate)" value={rs(mrr)} sub="Active clients × monthly price" />
        <Stat label="Renewal due (15 days)" value={renewSoon.length} tone={renewSoon.length ? 'warning' : undefined} onClick={() => go('clients', { search: '', tab: 'renew' })} />
        <Stat label="No bills (3+ days)" value={count('idle')} tone={count('idle') ? 'danger' : undefined} sub="Call these clients" onClick={() => go('clients', { search: '', tab: 'idle' })} />
      </div>

      <div className="mt-5 grid gap-5 lg:grid-cols-[1fr_430px]">
        <Card className="p-6">
          <h2 className="pb-4 text-lg font-extrabold">Needs attention</h2>
          {need.length === 0 && <Empty title="All clients are fine">No licence ending, no tickets, no errors and every client is billing.</Empty>}
          <div className="divide-y">
            {need.slice(0, 12).map((h) => {
              const [label, tone] = appState(h)
              const al = alertLine(h)
              return (
                <button key={h.code} data-kb onClick={() => go('client', { code: h.code })} className="flex w-full cursor-pointer items-center gap-4 py-3 text-left hover:bg-muted/50">
                  <Avatar name={h.name} color={avatarColor(h.code)} size={40} />
                  <span className="min-w-0 flex-1">
                    <span className="block truncate text-sm font-bold">{h.name}</span>
                    <span className={`block truncate text-xs font-semibold ${al?.[0] === 'danger' ? 'text-danger' : 'text-warning'}`}>{al?.[1] || (notUsing(h) ? 'No bills' : '')}</span>
                  </span>
                  <Badge tone={tone}>{label}</Badge>
                </button>
              )
            })}
          </div>
        </Card>
        <div className="flex flex-col gap-5">
          <Card className="p-6">
            <h2 className="pb-4 text-lg font-extrabold">Bills — last 7 days</h2>
            <Bars data={last7(hotels)} height={150} />
          </Card>
          <Card className="p-6">
            <h2 className="pb-3 text-lg font-extrabold">Renewals coming up</h2>
            {renewSoon.length === 0 && <p className="text-sm text-muted-foreground">No licence ends in the next 15 days.</p>}
            <div className="divide-y">
              {renewSoon.slice(0, 8).map((h) => {
                const d = licDays(h) || 0
                return (
                  <button key={h.code} data-kb onClick={() => go('client', { code: h.code, tab: 'Licence' })} className="flex w-full cursor-pointer items-center gap-3 py-2.5 text-left">
                    <span className="min-w-0 flex-1 truncate text-sm font-semibold">{h.name}</span>
                    <Badge tone={d < 0 ? 'danger' : 'warning'}>{d < 0 ? 'ended' : `${d} days`}</Badge>
                  </button>
                )
              })}
            </div>
          </Card>
          <Card className="p-6">
            <h2 className="pb-3 text-lg font-extrabold">Recent payments</h2>
            {!stats?.recent.length && <p className="text-sm text-muted-foreground">None yet.</p>}
            <div className="divide-y">
              {stats?.recent.slice(0, 8).map((p, i) => (
                <div key={i} className="flex items-center gap-3 py-2.5 text-sm">
                  <span className="min-w-0 flex-1">
                    <span className="block truncate font-semibold">{p.name || p.code}</span>
                    <span className="block text-xs text-muted-foreground">{p.plan} · {dt(p.at)}</span>
                  </span>
                  <span className="num font-bold">{p.amount ? rs(p.amount / 100) : 'manual'}</span>
                </div>
              ))}
            </div>
          </Card>
        </div>
      </div>
      <p className="pt-4 text-xs text-muted-foreground">Bills in the last 7 days: {hotels.reduce((a, h) => a + bills7(h), 0)} · newest client joined {d8(Math.max(0, ...hotels.map((h) => h.created || 0)))}</p>
    </>
  )
}
