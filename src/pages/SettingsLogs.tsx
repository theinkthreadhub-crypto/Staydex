import { CheckCircle2, Copy, OctagonX, PauseCircle, PlayCircle, Printer, RefreshCw, Search, Trash2, TriangleAlert } from 'lucide-react'
import { useCallback, useEffect, useState } from 'react'
import { PRESETS } from '../components/DateRange'
import { Badge, Button, Card, Input, Segmented } from '../components/ui'
import { v3, type LogRow, type PrinterHealth as PH, type Settings as S } from '../lib/api'
import { cn } from '../lib/utils'

const when = (iso: string) => new Date(iso).toLocaleString('en-IN', { day: '2-digit', month: 'short', hour: 'numeric', minute: '2-digit' })
const STATE = {
  ready: { label: 'Ready', tone: 'success' },
  busy: { label: 'Printing', tone: 'primary' },
  paused: { label: 'Paused', tone: 'warning' },
  offline: { label: 'Offline', tone: 'danger' },
  error: { label: 'Problem', tone: 'danger' },
} as const

/** Printer state, waiting jobs (remove them), stop / start printing, and the last 100 print results. */
export function PrinterHealth({ settings, role, notify, onSaved }: { settings: S; role: string; notify: (m: string) => void; onSaved: () => void }) {
  const [list, setList] = useState<PH[] | null>(null)
  const [hist, setHist] = useState<LogRow[]>([])
  const [busy, setBusy] = useState(false)
  const paused = settings.print_paused === '1'
  const can = role === 'owner' || role === 'manager'
  const load = useCallback(async () => {
    setBusy(true)
    try {
      const [l, h] = await Promise.all([v3.printerHealth(), v3.printHistory()])
      setList(l)
      setHist(h)
    } catch (err) {
      notify(String(err))
    } finally {
      setBusy(false)
    }
  }, [notify])
  useEffect(() => {
    load()
    const t = setInterval(load, 10000)
    return () => clearInterval(t)
  }, [load])
  const used = new Set([settings.print_bill_printer, settings.print_kot_printer].filter(Boolean))
  const clear = async (p: PH, ids: number[]) => {
    try {
      const n = await v3.clearPrintQueue(p.name, ids)
      notify(`${n} print job${n === 1 ? '' : 's'} removed from ${p.name}`)
      load()
    } catch (err) {
      notify(String(err).replace(/^Error: /, ''))
    }
  }
  const togglePause = async () => {
    try {
      await v3.setPrintingPaused(!paused)
      notify(paused ? 'Printing started again' : 'Printing stopped: bills and KOTs are saved but not printed')
      onSaved()
    } catch (err) {
      notify(String(err))
    }
  }
  const failed = hist.filter((h) => !h.ok).length
  return (
    <div className="flex flex-col gap-5">
      <Card className={cn('flex flex-wrap items-center gap-4 p-6', paused && 'ring-4 ring-warning/40')}>
        <span className={cn('flex size-11 items-center justify-center rounded-xl text-white', paused ? 'bg-warning' : 'bg-success')}>{paused ? <PauseCircle className="size-6" aria-hidden /> : <Printer className="size-6" aria-hidden />}</span>
        <div className="min-w-0 flex-1">
          <h2 className="text-lg font-extrabold">{paused ? 'Printing is stopped' : 'Printing is on'}</h2>
          <p className="text-sm text-muted-foreground">{paused ? 'Bills and KOTs are still saved; they are just not sent to the printer. Reprint them later from the bill.' : 'Stop printing when a printer is broken or out of paper, so jobs do not pile up.'}</p>
        </div>
        <Button variant={paused ? 'primary' : 'secondary'} disabled={!can} onClick={togglePause}>{paused ? <><PlayCircle className="size-4" aria-hidden /> Start printing</> : <><PauseCircle className="size-4" aria-hidden /> Stop printing</>}</Button>
        <Button variant="ghost" disabled={busy} onClick={load}><RefreshCw className={cn('size-4', busy && 'animate-spin')} aria-hidden /> Check now</Button>
      </Card>

      <div className="grid grid-cols-[repeat(auto-fill,minmax(340px,1fr))] gap-5">
        {list?.map((p) => {
          const st = STATE[p.state] ?? STATE.ready
          return (
            <Card key={p.name} className="flex flex-col gap-3 p-5">
              <div className="flex items-start gap-3">
                <span className="flex size-10 items-center justify-center rounded-xl bg-muted"><Printer className="size-5 text-muted-foreground" aria-hidden /></span>
                <div className="min-w-0 flex-1">
                  <p className="truncate text-[15px] font-extrabold">{p.name}</p>
                  <p className="truncate text-xs text-muted-foreground">{[used.has(p.name) ? 'Used by HoReCa One' : '', p.is_default ? 'Windows default' : '', p.port].filter(Boolean).join(' · ') || '—'}</p>
                </div>
                <Badge tone={st.tone}>{st.label}</Badge>
              </div>
              {p.problems.length > 0 && (
                <ul className="flex flex-col gap-1 rounded-2xl bg-danger-soft p-3 text-sm text-danger">
                  {p.problems.map((x) => <li key={x} className="flex items-center gap-2"><TriangleAlert className="size-4 shrink-0" aria-hidden />{x}</li>)}
                </ul>
              )}
              <div className="flex items-center text-sm">
                <span className="font-semibold">{p.jobs.length ? `${p.jobs.length} job${p.jobs.length === 1 ? '' : 's'} waiting` : 'Nothing waiting'}</span>
                {p.jobs.length > 0 && <Button variant="ghost" size="sm" className="ml-auto text-danger" disabled={!can} onClick={() => clear(p, [])}><Trash2 className="size-4" aria-hidden /> Remove all</Button>}
              </div>
              {p.jobs.length > 0 && (
                <ul className="flex max-h-48 flex-col overflow-y-auto text-xs">
                  {p.jobs.map((j) => (
                    <li key={j.id} className="flex items-center gap-2 border-t py-1.5">
                      <span className="min-w-0 flex-1 truncate">{j.document || `Job ${j.id}`}</span>
                      <span className="text-muted-foreground">{j.status}</span>
                      <button aria-label={`Remove job ${j.id}`} disabled={!can} onClick={() => clear(p, [j.id])} className="cursor-pointer rounded-full p-1 text-muted-foreground hover:text-danger"><OctagonX className="size-4" /></button>
                    </li>
                  ))}
                </ul>
              )}
            </Card>
          )
        })}
        {list && !list.length && <Card className="p-6 text-sm text-muted-foreground">No printer found on this PC. Connect the printer and install its driver.</Card>}
      </div>

      <Card className="flex flex-col gap-2 p-6">
        <h2 className="flex items-center gap-2 text-lg font-extrabold">Last prints {failed > 0 && <Badge tone="danger">{failed} failed</Badge>}</h2>
        <div className="max-h-[360px] overflow-y-auto">
          {hist.map((h) => (
            <div key={h.id} className="flex items-center gap-3 border-t py-2 text-sm first:border-0">
              {h.ok ? <CheckCircle2 className="size-4 shrink-0 text-success" aria-hidden /> : <TriangleAlert className="size-4 shrink-0 text-danger" aria-hidden />}
              <span className="w-32 shrink-0 text-xs text-muted-foreground">{when(h.at)}</span>
              <span className="w-40 shrink-0 truncate font-semibold capitalize">{h.b}</span>
              <span className="min-w-0 flex-1 truncate text-muted-foreground">{h.a}</span>
              {!h.ok && <span className="min-w-0 flex-[2] truncate text-danger" title={h.c}>{h.c}</span>}
            </div>
          ))}
          {!hist.length && <p className="text-sm text-muted-foreground">Nothing printed yet.</p>}
        </div>
      </Card>
    </div>
  )
}

/** Who did what (audit log) and what went wrong (error log, with Copy for support). */
export function Logs({ role, notify }: { role: string; notify: (m: string) => void }) {
  const [tab, setTab] = useState<'Audit log' | 'Error log'>('Audit log')
  const [range, setRange] = useState(PRESETS[2].get())
  const [q, setQ] = useState('')
  const [rows, setRows] = useState<LogRow[]>([])
  const load = useCallback(() => {
    const p = tab === 'Audit log' ? v3.auditLog(range.from, range.to, q) : v3.errorLog()
    p.then(setRows).catch((e) => notify(String(e)))
  }, [tab, range, q, notify])
  useEffect(() => { const t = setTimeout(load, 200); return () => clearTimeout(t) }, [load])
  const text = (r: LogRow) => tab === 'Audit log' ? `${r.at}\t${r.a || '-'}\t${r.b}\t${r.c}` : `${r.at}\t${r.a}\t${r.b}\t${r.c}`
  const copy = (s: string, what: string) => navigator.clipboard?.writeText(s).then(() => notify(`${what} copied`)).catch(() => notify('Could not copy'))
  const copyAll = () => copy([`HoReCa One ${tab} · ${new Date().toLocaleString('en-IN')}`, ...rows.map(text)].join('\n'), `${rows.length} rows`)
  return (
    <Card className="flex flex-col gap-3 p-6">
      <div className="flex flex-wrap items-center gap-3">
        <Segmented options={['Audit log', 'Error log'] as const} value={tab} onChange={setTab} className="min-w-[260px]" />
        {tab === 'Audit log' && (
          <>
            <div className="flex flex-wrap gap-1.5">
              {PRESETS.slice(0, 5).map((p) => (
                <button key={p.label} onClick={() => setRange(p.get())} className={cn('h-8 cursor-pointer rounded-full px-3 text-[13px] font-semibold', range.from === p.get().from && range.to === p.get().to ? 'bg-foreground text-background' : 'bg-muted text-muted-foreground')}>{p.label}</button>
              ))}
            </div>
            <div className="relative min-w-[220px] flex-1">
              <Search className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground" aria-hidden />
              <Input value={q} onChange={(e) => setQ(e.target.value)} placeholder="Search action, user or bill no." className="pl-9" />
            </div>
          </>
        )}
        <span className="ml-auto flex gap-2">
          <Button variant="secondary" size="sm" disabled={!rows.length} onClick={copyAll}><Copy className="size-4" aria-hidden /> Copy all</Button>
          {tab === 'Error log' && role === 'owner' && <Button variant="ghost" size="sm" onClick={() => v3.clearErrorLog().then(() => { notify('Error log cleared'); load() }).catch((e) => notify(String(e)))}><Trash2 className="size-4" aria-hidden /> Clear</Button>}
        </span>
      </div>
      <p className="text-xs text-muted-foreground">{tab === 'Audit log' ? 'Every bill cancel, delete, edit, discount, stock change, settings and permission change, with who did it and when.' : 'Failures from this PC: printing, cloud, WhatsApp, screens. Copy and send to the helpdesk or developer on WhatsApp.'}</p>
      <div className="max-h-[560px] overflow-y-auto">
        <table className="w-full text-sm">
          <thead className="sticky top-0 bg-card">
            <tr className="text-left text-xs text-muted-foreground">
              <th className="py-2 pr-3">Time</th><th className="pr-3">{tab === 'Audit log' ? 'User' : 'Where'}</th><th className="pr-3">{tab === 'Audit log' ? 'Action' : 'Error'}</th><th className="pr-3">Detail</th><th className="w-10" />
            </tr>
          </thead>
          <tbody>
            {rows.map((r) => (
              <tr key={r.id} className="border-t align-top">
                <td className="py-2 pr-3 text-xs whitespace-nowrap text-muted-foreground">{when(r.at)}</td>
                <td className="pr-3 py-2 text-xs font-semibold">{r.a || '—'}</td>
                <td className={cn('pr-3 py-2', tab === 'Error log' ? 'text-danger' : 'font-semibold')}>{tab === 'Audit log' ? r.b.replace(/_/g, ' ') : r.b}</td>
                <td className="pr-3 py-2 text-xs break-all text-muted-foreground">{r.c}</td>
                <td className="py-1.5"><button aria-label="Copy this row" title="Copy" onClick={() => copy(text(r), 'Row')} className="cursor-pointer rounded-full p-1.5 text-muted-foreground hover:bg-muted hover:text-foreground"><Copy className="size-3.5" /></button></td>
              </tr>
            ))}
            {!rows.length && <tr><td colSpan={5} className="py-8 text-center text-muted-foreground">{tab === 'Error log' ? 'No errors. All good.' : 'Nothing in this period.'}</td></tr>}
          </tbody>
        </table>
      </div>
    </Card>
  )
}
