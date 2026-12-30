import { Check, QrCode, Users, X } from 'lucide-react'
import { useCallback, useEffect, useState } from 'react'
import { OrderPanel } from '../components/OrderPanel'
import { RunningStrip, runningTitle, runningChanged } from '../components/RunningStrip'
import { Badge, Button, Card } from '../components/ui'
import type { Item } from '../data/sample'
import { v2, v3, type OrderView, type QrRequest, type Settings, type TableView } from '../lib/api'
import { cn, inr } from '../lib/utils'

type Props = { items: Item[]; settings: Settings; notify: (m: string) => void; onChanged: () => void; onQrCount: (n: number) => void }

const minutesSince = (iso: string | null) => (iso ? Math.max(0, Math.round((Date.now() - new Date(iso).getTime()) / 60000)) : 0)

/** Floor plan, QR order inbox and the table order screen. */
export function Tables({ items, settings, notify, onChanged, onQrCount }: Props) {
  const [tables, setTables] = useState<TableView[]>([])
  const [qr, setQr] = useState<QrRequest[]>([])
  const [order, setOrder] = useState<OrderView | null>(null)
  const [orderTitle, setOrderTitle] = useState<string | null>(null)
  const [area, setArea] = useState('All')

  const refresh = useCallback(async () => {
    try {
      // QR orders are closed in billing-only mode (plan ended): the tables still load
      const [t, q] = await Promise.all([v2.listTables(), v2.listQrRequests().catch(() => [] as QrRequest[])])
      setTables(t)
      setQr(q)
      onQrCount(q.length)
    } catch (err) {
      notify(String(err))
    }
  }, [notify, onQrCount])

  useEffect(() => {
    refresh()
    const t = setInterval(refresh, 5000) // QR orders arrive from guests' phones
    return () => clearInterval(t)
  }, [refresh])

  const open = async (t: TableView) => {
    try {
      setOrder(t.order_id ? await v2.getOrder(t.order_id) : await v2.openTable(t.id, 2))
    } catch (err) {
      notify(String(err))
    }
  }

  const decide = async (r: QrRequest, accept: boolean) => {
    try {
      if (accept) {
        const k = await v2.acceptQr(r.id)
        notify(k ? `Table ${r.table}: KOT #${k.no} sent to kitchen` : `Table ${r.table}: order accepted`)
        if (k && settings.print_auto_kot === '1') v3.printKot(k.no).catch((err) => notify(`KOT saved, but printing failed: ${String(err).replace(/^Error: /, '')}`))
      } else {
        await v2.rejectQr(r.id)
        notify(`Table ${r.table}: QR order rejected`)
      }
      refresh()
    } catch (err) {
      notify(String(err))
    }
  }

  if (order) {
    return (
      <OrderPanel
        order={order}
        items={items}
        title={orderTitle ?? `Table ${order.table}`}
        canBill
        settings={settings}
        onChange={setOrder}
        onClose={() => { setOrder(null); setOrderTitle(null); refresh(); runningChanged() }}
        onBilled={() => { setOrder(null); setOrderTitle(null); refresh(); onChanged(); runningChanged() }}
        notify={notify}
      />
    )
  }

  const areas = ['All', ...Array.from(new Set(tables.map((t) => t.area)))]
  const shown = tables.filter((t) => area === 'All' || t.area === area)
  const busy = tables.filter((t) => t.order_id).length

  return (
    <div className="flex flex-col gap-6">
      <header className="animate-pop flex flex-wrap items-end gap-4">
        <div>
          <p className="text-sm font-semibold text-muted-foreground">{busy} of {tables.length} tables occupied</p>
          <h1 className="mt-1 text-[34px] leading-tight font-extrabold tracking-[-0.035em]">Tables</h1>
        </div>
        <div className="ml-auto flex flex-wrap gap-2">
          {areas.map((a) => (
            <button key={a} onClick={() => setArea(a)} className={cn('h-9 cursor-pointer rounded-full px-4 text-[13px] font-semibold', a === area ? 'bg-foreground text-background' : 'bg-card text-muted-foreground shadow-soft')}>
              {a}
            </button>
          ))}
        </div>
      </header>

      <RunningStrip size="sm" onOpen={async (r) => { try { setOrderTitle(r.kind === 'table' ? null : runningTitle(r)); setOrder(await v2.getOrder(r.order_id)) } catch (err) { notify(String(err)) } }} />

      {qr.length > 0 && (
        <section aria-label="QR orders waiting" className="flex flex-col gap-3">
          <h2 className="flex items-center gap-2 text-lg font-bold"><QrCode className="size-5 text-primary" aria-hidden /> QR orders waiting · {qr.length}</h2>
          <div className="grid grid-cols-[repeat(auto-fill,minmax(300px,1fr))] gap-4">
            {qr.map((r) => (
              <Card key={r.id} className="animate-pop flex flex-col gap-3 border-2 border-primary/40 p-5">
                <div className="flex items-center gap-2">
                  <b className="text-lg">Table {r.table}</b>
                  <span className="text-xs text-muted-foreground">{minutesSince(r.created_at)} min ago</span>
                  <Badge tone="primary" className="ml-auto">QR</Badge>
                </div>
                {(r.name || r.phone) && <p className="text-sm text-muted-foreground">{r.name} {r.phone && `· ${r.phone.replace(/^91/, '')}`}</p>}
                <ul className="flex flex-col gap-1 text-sm">
                  {r.lines.map(([n, q, note], i) => (
                    <li key={i} className="flex gap-2"><b className="num">{q} ×</b> {n} {note && <span className="text-muted-foreground">· {note}</span>}</li>
                  ))}
                </ul>
                <div className="grid grid-cols-2 gap-2">
                  <Button onClick={() => decide(r, true)}><Check className="size-4" aria-hidden /> Accept</Button>
                  <Button variant="secondary" onClick={() => decide(r, false)}><X className="size-4" aria-hidden /> Reject</Button>
                </div>
              </Card>
            ))}
          </div>
        </section>
      )}

      <div className="grid grid-cols-[repeat(auto-fill,minmax(150px,1fr))] gap-4">
        {shown.map((t) => {
          const occupied = !!t.order_id
          return (
            <button
              key={t.id}
              onClick={() => open(t)}
              className={cn(
                'relative flex h-[132px] cursor-pointer flex-col items-center justify-center gap-1 rounded-3xl border-2 bg-card shadow-soft transition-transform hover:-translate-y-0.5',
                occupied ? 'border-primary bg-primary-soft' : 'border-transparent',
                t.pending_qr > 0 && 'ring-4 ring-[var(--c-pink)]/40',
              )}
            >
              {t.pending_qr > 0 && <span className="absolute top-3 right-3 rounded-full bg-[var(--c-pink)] px-2 py-0.5 text-[11px] font-bold text-white">QR {t.pending_qr}</span>}
              {t.booking && <span className="absolute top-3 left-3 rounded-full bg-warning-soft px-2 py-0.5 text-[11px] font-bold text-warning" title={`Booked: ${t.booking}`}>Booked</span>}
              <b className="text-[26px] tracking-tight">{t.name}</b>
              {occupied ? (
                <>
                  <span className="num text-sm font-bold text-primary-soft-foreground">{inr(t.amount)}</span>
                  <span className="flex items-center gap-1 text-xs font-semibold text-muted-foreground">
                    <Users className="size-3" aria-hidden /> {t.guests} · {minutesSince(t.opened_at)} min
                    {t.unsent > 0 && <span className="text-warning"> · {t.unsent} new</span>}
                  </span>
                </>
              ) : (
                t.booking
                  ? <span className="px-2 text-center text-xs font-semibold text-warning">Booked {t.booking}</span>
                  : <span className="text-xs font-semibold text-muted-foreground">{t.area === 'Parcel' ? 'Parcel' : `Free · ${t.seats} seats`}</span>
              )}
            </button>
          )
        })}
      </div>
      <p className="text-center text-xs text-muted-foreground">Click a table to take an order. F4 sends the KOT, F10 settles the bill. Guests can also order by scanning the table QR (Settings → QR ordering).</p>
    </div>
  )
}
