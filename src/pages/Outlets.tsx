import { Building2, FolderOpen, Trash2 } from 'lucide-react'
import { useCallback, useEffect, useState } from 'react'
import { DateRange, PRESETS, type Range } from '../components/DateRange'
import { Badge, Button, Card, Input } from '../components/ui'
import { pickFile, v3, type OutletLink, type OutletSummary } from '../lib/api'
import { inr } from '../lib/utils'
import { Field } from './Setup'

/** Multi-outlet: this outlet plus other outlets read from their backup files (never changed). */
export function Outlets({ owner, notify }: { owner: boolean; notify: (m: string) => void }) {
  const [range, setRange] = useState<Range>(PRESETS[0].get())
  const [rows, setRows] = useState<OutletSummary[]>([])
  const [links, setLinks] = useState<OutletLink[]>([])
  const [name, setName] = useState('')
  const load = useCallback(() => {
    v3.outlets(range.from, range.to).then(setRows).catch((e) => notify(String(e)))
    v3.outletLinks().then(setLinks).catch(() => {})
  }, [range, notify])
  useEffect(() => { load() }, [load])
  const add = async () => {
    if (!name.trim()) return notify('Enter the outlet name first')
    const path = await pickFile({ filters: [{ name: 'Outlet backup', extensions: ['db'] }], title: 'Choose the outlet backup file' })
    if (!path) return
    try {
      await v3.setOutletLinks([...links.filter((l) => l.name !== name.trim()), { name: name.trim(), path }])
      setName('')
      notify('Outlet added')
      load()
    } catch (err) {
      notify(String(err))
    }
  }
  const remove = async (n: string) => {
    try { await v3.setOutletLinks(links.filter((l) => l.name !== n)); load() } catch (err) { notify(String(err)) }
  }
  const total = rows.reduce((s, r) => ({ bills: s.bills + r.bills, sales: s.sales + r.sales, gst: s.gst + r.gst, due: s.due + r.due }), { bills: 0, sales: 0, gst: 0, due: 0 })
  return (
    <div className="flex flex-col gap-5">
      <div className="flex flex-wrap items-end gap-4">
        <div>
          <p className="text-sm font-semibold text-muted-foreground">{rows.length} outlets · {total.bills} bills</p>
          <h1 className="mt-1 text-[34px] leading-tight font-extrabold tracking-[-0.035em]">Outlets</h1>
        </div>
      </div>
      <DateRange value={range} onChange={setRange} />
      <div className="grid grid-cols-[repeat(auto-fit,minmax(220px,1fr))] gap-4">
        {[['All outlets sales', inr(total.sales)], ['Bills', String(total.bills)], ['GST', inr(total.gst)], ['Dues to collect', inr(total.due)]].map(([a, b]) => (
          <Card key={a} className="p-5"><p className="text-[13px] font-semibold text-muted-foreground">{a}</p><p className="num mt-1 text-[26px] font-extrabold tracking-tight">{b}</p></Card>
        ))}
      </div>
      <div className="flex flex-wrap items-start gap-5">
        <Card className="min-w-0 flex-[999_1_560px] p-4">
          <table className="num w-full text-sm">
            <thead><tr className="bg-muted text-left text-xs text-muted-foreground"><th className="px-3 py-2.5">Outlet</th><th className="px-3 text-right">Bills</th><th className="px-3 text-right">Sales</th><th className="px-3 text-right">GST</th><th className="px-3 text-right">Dues</th><th className="px-3">Data up to</th><th /></tr></thead>
            <tbody>
              {rows.map((r) => (
                <tr key={r.name + r.path} className="border-t">
                  <td className="px-3 py-2.5 font-semibold">{r.name} {r.this_pc && <Badge tone="primary">This PC</Badge>}{r.error && <span className="block text-xs font-normal text-danger">Cannot read the file. Pick a new backup.</span>}</td>
                  <td className="px-3 text-right">{r.bills}</td><td className="px-3 text-right font-bold">{inr(r.sales)}</td><td className="px-3 text-right">{inr(r.gst)}</td><td className="px-3 text-right">{inr(r.due)}</td>
                  <td className="px-3 text-muted-foreground">{r.last_bill ? new Date(r.last_bill).toLocaleString('en-IN', { day: '2-digit', month: 'short', hour: 'numeric', minute: '2-digit' }) : '—'}</td>
                  <td className="px-2 text-right">{!r.this_pc && owner && <Button variant="ghost" size="icon" aria-label={`Remove ${r.name}`} onClick={() => remove(r.name)}><Trash2 className="size-4" /></Button>}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </Card>
        <Card className="flex w-full max-w-[400px] flex-[1_1_340px] flex-col gap-3 p-5">
          <h2 className="flex items-center gap-2 text-lg font-extrabold"><Building2 className="size-5" aria-hidden /> Add an outlet</h2>
          <p className="text-xs text-muted-foreground">On the other outlet's PC: Settings → Backup → Backup now, and copy the file here (pen drive or Google Drive folder). Pick it below. Pick a newer backup any time to refresh. Live all-outlet view over the internet comes with HoReCa One Cloud.</p>
          <Field label="Outlet name"><Input value={name} onChange={(e) => setName(e.target.value)} placeholder="e.g. Station Road branch" /></Field>
          <Button size="lg" disabled={!owner} onClick={add}><FolderOpen className="size-4" aria-hidden /> Pick backup file</Button>
          {!owner && <p className="text-xs text-muted-foreground">Only the owner can add outlets.</p>}
        </Card>
      </div>
    </div>
  )
}
