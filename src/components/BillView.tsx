import { Ban, FileDown, FileText, History, Pencil, Printer, Trash2, X } from 'lucide-react'
import { useCallback, useEffect, useState } from 'react'
import { v3, type BillDetail, type Settings } from '../lib/api'
import { myRole, usePerms } from '../lib/perms'
import { downloadPdf, printA4, printBill } from '../lib/print'
import { cn, inr } from '../lib/utils'
import { Badge, Button, Input } from './ui'

const where = (s: string) => ({ table: 'Dine-in', room: 'Room', counter: 'Counter', import: 'Imported' })[s] ?? s

/** Full detail of one saved bill: items, payment, history; print / PDF / edit / cancel from here. */
export function BillView({ no, settings, notify, onClose, onEdit, onChanged }: {
  no: string
  settings: Settings
  notify: (m: string) => void
  onClose: () => void
  /** Opens the bill on the Counter screen for editing. */
  onEdit?: (no: string) => void
  onChanged?: () => void
}) {
  const can = usePerms()
  const [d, setD] = useState<BillDetail | null>(null)
  const [hist, setHist] = useState<[string, string, string, string, string][]>([])
  const [cancel, setCancel] = useState<string | null>(null)
  const [del, setDel] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const load = useCallback(() => {
    v3.billDetail(no).then(setD).catch((e) => notify(String(e)))
    v3.billHistory(no).then(setHist).catch(() => setHist([]))
  }, [no, notify])
  useEffect(() => { load() }, [load])
  useEffect(() => {
    const k = (e: KeyboardEvent) => { if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); onClose() } }
    window.addEventListener('keydown', k, true)
    return () => window.removeEventListener('keydown', k, true)
  }, [onClose])

  const run = (p: Promise<unknown>, ok: string) => p.then(() => notify(ok)).catch((e) => notify(String(e).replace(/^Error: /, '')))
  const doCancel = async () => {
    if (!cancel || cancel.trim().length < 3) return notify('Write a reason for cancelling')
    setBusy(true)
    try {
      await v3.cancelBill(no, cancel)
      notify(`${no} cancelled`)
      setCancel(null)
      load()
      onChanged?.()
    } catch (e) {
      notify(String(e).replace(/^Error: /, ''))
    } finally {
      setBusy(false)
    }
  }
  const doDelete = async () => {
    if (!del || del.trim().length < 3) return notify('Write why this bill is being deleted')
    setBusy(true)
    try {
      await v3.deleteBill(no, del)
      notify(`${no} deleted`)
      onChanged?.()
      onClose()
    } catch (e) {
      notify(String(e).replace(/^Error: /, ''))
    } finally {
      setBusy(false)
    }
  }
  const time = d ? new Date(d.created_at) : null
  const editable = d && !d.cancelled && d.source !== 'import'

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 p-4 backdrop-blur-sm" role="dialog" aria-modal="true" aria-label={`Bill ${no}`} onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="animate-pop flex max-h-[92vh] w-full max-w-[560px] flex-col rounded-3xl bg-card shadow-[0_24px_80px_-12px_rgba(0,0,0,.45)]">
        <div className="flex items-start gap-3 border-b p-6 pb-4">
          <div className="min-w-0">
            <p className="text-sm font-semibold text-muted-foreground">{d ? `${where(d.source)}${d.place ? ` · ${d.place}` : ''} · ${time!.toLocaleDateString('en-IN')} · ${time!.toLocaleTimeString('en-IN', { hour: 'numeric', minute: '2-digit' })}` : '…'}</p>
            <h2 className="flex flex-wrap items-center gap-2 text-2xl font-extrabold tracking-tight">{no} {d?.cancelled && <Badge tone="danger">{d.deleted ? 'Deleted' : 'Cancelled'}</Badge>}{hist.some((h) => h[2] === 'edit') && <Badge tone="warning">Edited</Badge>}</h2>
          </div>
          <Button variant="ghost" size="icon" className="ml-auto" aria-label="Close" onClick={onClose}><X className="size-5" /></Button>
        </div>
        {d && (
          <div className="flex-1 overflow-y-auto p-6 pt-4">
            {d.cancelled && <p className="mb-3 rounded-xl bg-danger-soft px-3 py-2 text-sm text-danger">{d.deleted ? 'Deleted (wrong bill)' : 'Cancelled'}{d.cancel_reason ? `: ${d.cancel_reason}` : ''}. Not counted in sales; kept here as a record.</p>}
            <div className="mb-3 grid grid-cols-2 gap-3 text-sm">
              <div className="rounded-2xl bg-muted px-4 py-3"><p className="text-xs font-semibold text-muted-foreground">Customer</p><p className="font-bold">{d.customer}</p>{d.phone && <p className="text-muted-foreground">{d.phone.replace(/^91/, '')}</p>}</div>
              <div className="rounded-2xl bg-muted px-4 py-3"><p className="text-xs font-semibold text-muted-foreground">Payment</p><p className="font-bold">{d.payments.map(([m, a]) => `${m === 'Credit' ? 'Due' : m} ${inr(a)}`).join(' + ')}</p>{d.user && <p className="text-muted-foreground">By {d.user}</p>}</div>
            </div>
            <table className="num w-full text-sm">
              <thead><tr className="text-left text-xs text-muted-foreground"><th className="py-1.5">Item</th><th className="text-right">Qty</th><th className="text-right">Rate</th><th className="text-right">GST</th><th className="text-right">Amount</th></tr></thead>
              <tbody>{d.lines.map((l, i) => <tr key={i} className="border-t"><td className="py-2 font-medium">{l.name}</td><td className="text-right">{l.qty}</td><td className="text-right">{inr(l.price, 2)}</td><td className="text-right text-muted-foreground">{l.gst}%</td><td className="text-right font-semibold">{inr(l.amount, 2)}</td></tr>)}</tbody>
            </table>
            <div className="num mt-3 ml-auto flex w-64 flex-col gap-1 text-sm">
              <div className="flex"><span>Subtotal</span><span className="ml-auto">{inr(d.subtotal, 2)}</span></div>
              {d.discount > 0 && <div className="flex"><span>Discount</span><span className="ml-auto">−{inr(d.discount, 2)}</span></div>}
              <div className="flex"><span>GST</span><span className="ml-auto">{inr(d.gst, 2)}</span></div>
              {d.round_off !== 0 && <div className="flex"><span>Round off</span><span className="ml-auto">{inr(d.round_off, 2)}</span></div>}
              <div className="flex border-t pt-1.5 text-lg font-extrabold"><span>Total</span><span className="ml-auto">{inr(d.total)}</span></div>
            </div>
            {hist.length > 0 && (
              <div className="mt-4 rounded-2xl bg-muted p-3">
                <p className="mb-1 flex items-center gap-1.5 text-xs font-bold text-muted-foreground uppercase"><History className="size-3.5" aria-hidden /> History</p>
                {hist.map(([at, user, kind, reason, before]) => (
                  <details key={at} className="border-t py-1.5 text-[13px] first-of-type:border-0">
                    <summary className="cursor-pointer"><b>{kind === 'edit' ? 'Edited' : kind === 'delete' ? 'Deleted' : 'Cancelled'}</b> {new Date(at).toLocaleString('en-IN', { day: '2-digit', month: 'short', hour: 'numeric', minute: '2-digit' })}{user && ` by ${user}`}{reason && ` · ${reason}`}</summary>
                    <pre className="mt-1 text-xs whitespace-pre-wrap text-muted-foreground">Before: {before}</pre>
                  </details>
                ))}
              </div>
            )}
            {cancel !== null && (
              <div className="mt-4 flex flex-col gap-2 rounded-2xl border-2 border-danger/40 p-3">
                <p className="text-sm font-bold text-danger">Cancel {no}? Stock and due go back. The number is not reused.</p>
                <Input autoFocus placeholder="Reason (required) — e.g. guest left, wrong bill" value={cancel} onChange={(e) => setCancel(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && doCancel()} />
                <div className="flex gap-2"><Button variant="secondary" onClick={() => setCancel(null)}>Keep bill</Button><Button className="flex-1 bg-danger hover:bg-danger/90" disabled={busy} onClick={doCancel}><Ban className="size-4" aria-hidden /> Cancel bill</Button></div>
              </div>
            )}
            {del !== null && (
              <div className="mt-4 flex flex-col gap-2 rounded-2xl border-2 border-danger/40 p-3">
                <p className="text-sm font-bold text-danger">Delete {no}? It goes out of every list and report; stock and due go back. A copy stays in the audit log. This cannot be undone.</p>
                <Input autoFocus placeholder="Reason (required) — e.g. made by mistake, duplicate" value={del} onChange={(e) => setDel(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && doDelete()} />
                <div className="flex gap-2"><Button variant="secondary" onClick={() => setDel(null)}>Keep bill</Button><Button className="flex-1 bg-danger hover:bg-danger/90" disabled={busy} onClick={doDelete}><Trash2 className="size-4" aria-hidden /> Delete bill</Button></div>
              </div>
            )}
          </div>
        )}
        {d && (
          <div className="flex flex-wrap gap-2 border-t p-4">
            {can('reprint') && <>
              <Button variant="secondary" size="sm" onClick={() => run(printBill(no, settings), `Printing ${no}`)}><Printer className="size-4" aria-hidden /> Print</Button>
              <Button variant="secondary" size="sm" onClick={() => run(printA4(no), `Printing ${no}`)}><FileText className="size-4" aria-hidden /> A4</Button>
              <Button variant="secondary" size="sm" onClick={() => downloadPdf(no).then((p) => notify(`PDF saved: ${p}`)).catch((e) => notify(String(e)))}><FileDown className="size-4" aria-hidden /> PDF</Button>
            </>}
            <span className="flex-1" />
            {can('bill_delete') && !d.deleted && del === null && cancel === null && <Button variant="ghost" size="sm" className="text-danger" onClick={() => setDel('')}><Trash2 className="size-4" aria-hidden /> Delete</Button>}
            {editable && can('bill_cancel') && ['owner', 'manager'].includes(myRole()) && cancel === null && del === null && <Button variant="ghost" size="sm" className="text-danger" onClick={() => setCancel('')}><Ban className="size-4" aria-hidden /> Cancel bill</Button>}
            {editable && can('bill_edit') && onEdit && <Button size="sm" className={cn()} onClick={() => onEdit(no)}><Pencil className="size-4" aria-hidden /> Edit bill</Button>}
          </div>
        )}
      </div>
    </div>
  )
}
