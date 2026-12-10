import { BellRing, Check, ChefHat, GlassWater, Printer, QrCode, ReceiptText, X } from 'lucide-react'
import { useEffect, useRef, useState } from 'react'
import { v2, v3, type GuestCall, type KotEvent, type QrRequest, type Settings } from '../lib/api'
import { play } from '../lib/sound'
import { Badge, Button } from './ui'

const timeOf = (iso: string) => new Date(iso).toLocaleTimeString('en-IN', { hour: 'numeric', minute: '2-digit' }).toUpperCase()

/**
 * Pop-ups over every screen: a new QR order (Accept / Reject) and every new KOT (from this PC, the captain
 * app or an accepted QR order), each with a sound. KOT cards close by themselves after 12 seconds.
 */
export function LiveAlerts({ settings, notify, showKot, showQr }: { settings: Settings; notify: (m: string) => void; showKot: boolean; showQr: boolean }) {
  const [kots, setKots] = useState<KotEvent[]>([])
  const [qr, setQr] = useState<QrRequest | null>(null)
  const lastKot = useRef<number | null>(null)
  const seenQr = useRef<Set<number>>(new Set())
  const firstQr = useRef(true)
  const [busy, setBusy] = useState(false)
  const [calls, setCalls] = useState<GuestCall[]>([])
  const seenCalls = useRef<Set<number> | null>(null)

  // guest buttons on the QR page: call waiter, water, bill
  useEffect(() => {
    if (!showQr) return
    const poll = () => v3.listCalls().then((list) => {
      const fresh = seenCalls.current ? list.filter((c) => !seenCalls.current!.has(c.id)) : []
      seenCalls.current = new Set(list.map((c) => c.id))
      if (fresh.length) play('order')
      setCalls(list)
    }).catch(() => {})
    poll()
    const t = setInterval(poll, 4000)
    return () => clearInterval(t)
  }, [showQr])
  const doneCall = (id: number) => v3.doneCall(id).then(() => setCalls((c) => c.filter((x) => x.id !== id))).catch((err) => notify(String(err)))

  useEffect(() => {
    if (!showKot) return
    const poll = async () => {
      try {
        if (lastKot.current === null) {
          const k = await v3.kotsAfter(0)
          lastKot.current = k[0]?.id ?? 0
          return
        }
        const k = await v3.kotsAfter(lastKot.current)
        if (k.length) {
          lastKot.current = k[k.length - 1].id
          setKots((old) => [...old, ...k].slice(-4))
          play('kot')
        }
      } catch { /* not a desktop session */ }
    }
    poll()
    const t = setInterval(poll, 3000)
    return () => clearInterval(t)
  }, [showKot])

  useEffect(() => {
    if (!kots.length) return
    const t = setTimeout(() => setKots((k) => k.slice(1)), 12000)
    return () => clearTimeout(t)
  }, [kots])

  useEffect(() => {
    if (!showQr) return
    const poll = () => v2.listQrRequests().then((list) => {
      const fresh = list.filter((r) => !seenQr.current.has(r.id))
      list.forEach((r) => seenQr.current.add(r.id))
      if (firstQr.current) { firstQr.current = false; if (list.length) setQr(list[0]); return }
      if (fresh.length) { setQr((cur) => cur ?? fresh[0]); play('order') }
      setQr((cur) => (cur && !list.some((r) => r.id === cur.id) ? null : cur))
    }).catch(() => {})
    poll()
    const t = setInterval(poll, 4000)
    return () => clearInterval(t)
  }, [showQr])

  const decide = async (accept: boolean) => {
    if (!qr || busy) return
    setBusy(true)
    try {
      if (accept) {
        const k = await v2.acceptQr(qr.id)
        notify(k ? `Table ${qr.table}: KOT #${k.no} sent to kitchen` : `Table ${qr.table}: order accepted`)
        if (k && settings.print_auto_kot === '1') v3.printKot(k.no).catch((err) => notify(`KOT saved, but printing failed: ${String(err).replace(/^Error: /, '')}`))
      } else {
        await v2.rejectQr(qr.id)
        notify(`Table ${qr.table}: QR order rejected`)
      }
      setQr(null)
      v2.listQrRequests().then((l) => setQr(l[0] ?? null)).catch(() => {})
    } catch (err) {
      notify(String(err).replace(/^Error: /, ''))
    } finally {
      setBusy(false)
    }
  }

  const CALL = { waiter: { label: 'Call waiter', icon: BellRing, color: 'var(--c-blue)' }, water: { label: 'Water please', icon: GlassWater, color: 'var(--c-teal)' }, bill: { label: 'Bill please', icon: ReceiptText, color: 'var(--c-purple)' } } as const
  return (
    <>
      {calls.length > 0 && (
        <div className="fixed bottom-20 left-5 z-40 flex w-[300px] max-w-[calc(100vw-40px)] flex-col gap-2" aria-live="polite">
          {calls.slice(0, 5).map((c) => {
            const k = CALL[c.kind] ?? CALL.waiter
            return (
              <div key={c.id} role="status" className="animate-pop flex items-center gap-3 rounded-3xl bg-card p-3 pr-3 shadow-[0_16px_48px_-10px_rgba(0,0,0,.35)]">
                <span className="flex size-10 items-center justify-center rounded-xl text-white" style={{ background: k.color }}><k.icon className="size-5" aria-hidden /></span>
                <div className="min-w-0 flex-1 leading-tight">
                  <p className="text-[15px] font-extrabold">Table {c.table}</p>
                  <p className="text-xs text-muted-foreground">{k.label} · {timeOf(c.created_at)}</p>
                </div>
                <Button size="sm" onClick={() => doneCall(c.id)}><Check className="size-4" aria-hidden /> Done</Button>
              </div>
            )
          })}
        </div>
      )}
      {kots.length > 0 && (
        <div className="fixed right-5 bottom-20 z-40 flex w-[320px] max-w-[calc(100vw-40px)] flex-col gap-3" aria-live="polite">
          {kots.map((k) => (
            <div key={k.id} role="status" className="animate-pop rounded-3xl bg-card p-4 shadow-[0_16px_48px_-10px_rgba(0,0,0,.35)]">
              <div className="flex items-center gap-2">
                <span className="flex size-9 items-center justify-center rounded-xl bg-[var(--c-orange)] text-white"><ChefHat className="size-5" aria-hidden /></span>
                <div className="min-w-0 leading-tight">
                  <p className="text-[15px] font-extrabold">KOT #{k.no} · {k.place}</p>
                  <p className="text-xs text-muted-foreground">{timeOf(k.created_at)}{k.user && ` · ${k.user}`} · {k.qty} items</p>
                </div>
                <button aria-label="Close" onClick={() => setKots((x) => x.filter((y) => y.id !== k.id))} className="ml-auto flex size-7 cursor-pointer items-center justify-center rounded-full bg-muted text-muted-foreground hover:text-foreground"><X className="size-3.5" /></button>
              </div>
              <p className="mt-2 line-clamp-3 text-sm">{k.items}</p>
              <Button variant="secondary" size="sm" className="mt-3 w-full" onClick={() => v3.printKot(k.no).then(() => notify(`Printing KOT #${k.no}`)).catch((err) => notify(String(err).replace(/^Error: /, '')))}><Printer className="size-4" aria-hidden /> Print KOT</Button>
            </div>
          ))}
        </div>
      )}
      {qr && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 p-4 backdrop-blur-sm" role="dialog" aria-modal="true" aria-label="New QR order">
          <div className="animate-pop w-full max-w-[420px] rounded-3xl bg-card p-6 shadow-[0_24px_80px_-12px_rgba(0,0,0,.45)]">
            <div className="flex items-center gap-2">
              <span className="flex size-10 items-center justify-center rounded-xl bg-primary text-white"><QrCode className="size-5" aria-hidden /></span>
              <div className="leading-tight">
                <p className="text-sm font-semibold text-muted-foreground">New QR order · {timeOf(qr.created_at)}</p>
                <p className="text-[22px] font-extrabold">Table {qr.table}</p>
              </div>
              <Badge tone="primary" className="ml-auto">QR</Badge>
            </div>
            {(qr.name || qr.phone) && <p className="mt-2 text-sm text-muted-foreground">{qr.name} {qr.phone && `· ${qr.phone.replace(/^91/, '')}`}</p>}
            <ul className="mt-3 flex max-h-[260px] flex-col gap-1.5 overflow-y-auto rounded-2xl bg-muted p-4 text-sm">
              {qr.lines.map(([n, q, note], i) => (
                <li key={i} className="flex gap-2"><b className="num">{q} ×</b> {n} {note && <span className="text-muted-foreground">· {note}</span>}</li>
              ))}
            </ul>
            <div className="mt-4 grid grid-cols-2 gap-2">
              <Button size="lg" disabled={busy} onClick={() => decide(true)}><Check className="size-4" aria-hidden /> Accept</Button>
              <Button size="lg" variant="secondary" disabled={busy} onClick={() => decide(false)}><X className="size-4" aria-hidden /> Reject</Button>
            </div>
            <button className="mt-3 w-full cursor-pointer text-center text-[13px] font-semibold text-muted-foreground hover:text-foreground" onClick={() => setQr(null)}>Decide later</button>
          </div>
        </div>
      )}
    </>
  )
}
