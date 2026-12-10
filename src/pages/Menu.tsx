import { Ban, CircleCheck, Pencil, Plus, Trash2 } from 'lucide-react'
import { useState } from 'react'
import { Button, Card, Input, Segmented } from '../components/ui'
import type { Item } from '../data/sample'
import { v2, v3, type Edition } from '../lib/api'
import { inr } from '../lib/utils'
import { Field } from './Setup'

const GST = ['0', '5', '12', '18', '28', '40'] as const
const INCL = ['GST extra', 'GST included'] as const
const remembered = () => { try { return localStorage.getItem('setu.menu.gstIncl') === '1' } catch { return false } }
/** Price the customer pays (paise). */
const withGst = (p: number, g: number) => Math.round((p * (100 + g)) / 100)

/** Add and edit menu items (or goods for retail). */
export function Menu({ items, edition, notify, onChanged }: { items: Item[]; edition: Edition; notify: (m: string) => void; onChanged: () => void }) {
  const kind = edition === 'retail' ? 'goods' : 'menu'
  const list = items.filter((i) => i.kind === kind)
  const blank = { id: undefined as number | undefined, name: '', cat: kind === 'menu' ? 'Main Course' : 'Grocery', price: '', gst: (kind === 'menu' ? '5' : '18') as (typeof GST)[number], veg: true, incl: remembered() }
  const [f, setF] = useState(blank)
  const [q, setQ] = useState('')

  const save = async () => {
    try {
      const it = await v2.saveItem({ id: f.id, name: f.name, cat: f.cat, price: Math.round((parseFloat(f.price) || 0) * 100), gst: Number(f.gst), veg: f.veg, kind, gst_incl: f.incl })
      try { localStorage.setItem('setu.menu.gstIncl', f.incl ? '1' : '0') } catch { /* ignore */ }
      notify(`${it.name} saved`)
      setF({ ...blank, incl: f.incl })
      onChanged()
    } catch (err) {
      notify(String(err))
    }
  }
  const remove = async (it: Item) => {
    if (!confirm(`Remove ${it.name} from the menu?`)) return
    await v2.deleteItem(it.id)
    notify(`${it.name} removed`)
    onChanged()
  }
  const shown = list.filter((i) => !q || i.name.toLowerCase().includes(q.toLowerCase()) || i.cat.toLowerCase().includes(q.toLowerCase()))
  const cats = Array.from(new Set(list.map((i) => i.cat)))

  return (
    <div className="flex flex-col gap-6">
      <header className="animate-pop">
        <p className="text-sm font-semibold text-muted-foreground">{list.length} items · {cats.length} categories</p>
        <h1 className="mt-1 text-[34px] leading-tight font-extrabold tracking-[-0.035em]">{kind === 'menu' ? 'Menu' : 'Items'}</h1>
      </header>
      <div className="flex flex-wrap items-start gap-6">
        <Card className="min-w-0 flex-[999_1_560px] p-3">
          <div className="p-3"><Input aria-label="Search" placeholder="Search by name or category" value={q} onChange={(e) => setQ(e.target.value)} /></div>
          <div className="overflow-x-auto">
            <table className="num w-full min-w-[560px] text-sm">
              <thead><tr className="bg-muted text-left text-xs text-muted-foreground"><th className="px-4 py-2.5">Item</th><th className="px-3">Category</th><th className="px-3 text-right">Before GST</th><th className="px-3 text-right">GST</th><th className="px-3 text-right">Customer pays</th><th className="w-24" /></tr></thead>
              <tbody>
                {shown.map((it) => (
                  <tr key={it.id} className="border-t">
                    <td className="px-4 py-3 font-semibold">
                      <span className={`mr-2 inline-block size-2.5 rounded-full ${it.veg === false ? 'bg-danger' : 'bg-success'}`} aria-label={it.veg === false ? 'Non-veg' : 'Veg'} />
                      {it.name}
                      {it.off && <span className="ml-2 rounded-full bg-danger/10 px-2 py-0.5 text-[11px] font-bold text-danger">Sold out</span>}
                    </td>
                    <td className="px-3 text-muted-foreground">{it.cat}</td>
                    <td className="px-3 text-right font-semibold">{inr(it.price, it.price % 100 ? 2 : 0)}</td>
                    <td className="px-3 text-right text-muted-foreground">{it.gst}%</td>
                    <td className="px-3 text-right font-bold">{inr(withGst(it.price, it.gst), 2)}{it.gst_incl && <span className="ml-1 text-[10px] font-semibold text-muted-foreground">incl.</span>}</td>
                    <td className="px-3 text-right">
                      <Button variant="ghost" size="icon" aria-label={it.off ? `Mark ${it.name} available` : `Mark ${it.name} sold out`} title={it.off ? 'Mark available' : 'Mark sold out'} onClick={() => v3.setItemOff(it.id, !it.off).then(() => { notify(it.off ? `${it.name} is available again` : `${it.name} marked sold out (hidden from QR menus)`); onChanged() }).catch((err) => notify(String(err)))}>{it.off ? <CircleCheck className="size-4 text-success" /> : <Ban className="size-4" />}</Button>
                      <Button variant="ghost" size="icon" aria-label={`Edit ${it.name}`} onClick={() => setF({ id: it.id, name: it.name, cat: it.cat, price: String((it.gst_incl ? withGst(it.price, it.gst) : it.price) / 100), gst: String(it.gst) as (typeof GST)[number], veg: it.veg !== false, incl: !!it.gst_incl })}><Pencil className="size-4" /></Button>
                      <Button variant="ghost" size="icon" aria-label={`Remove ${it.name}`} onClick={() => remove(it)}><Trash2 className="size-4" /></Button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </Card>
        <Card className="flex min-w-0 flex-[1_1_320px] max-w-[400px] flex-col gap-3 p-6">
          <h2 className="text-xl font-extrabold">{f.id ? 'Edit item' : 'Add item'}</h2>
          <Field label="Name *"><Input value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} /></Field>
          <Field label="Category">
            <Input list="cats" value={f.cat} onChange={(e) => setF({ ...f, cat: e.target.value })} />
            <datalist id="cats">{cats.map((c) => <option key={c} value={c} />)}</datalist>
          </Field>
          <span className="text-[13px] font-semibold text-muted-foreground">Is GST in this price?</span>
          <Segmented options={INCL} value={f.incl ? 'GST included' : 'GST extra'} onChange={(v) => setF({ ...f, incl: v === 'GST included' })} />
          <Field label={f.incl ? 'Price with GST — what the customer pays (₹) *' : 'Price before GST (₹) *'}><Input value={f.price} inputMode="decimal" onChange={(e) => setF({ ...f, price: e.target.value.replace(/[^\d.]/g, '') })} /></Field>
          <span className="text-[13px] font-semibold text-muted-foreground">GST rate</span>
          <Segmented options={GST} value={f.gst} onChange={(g) => setF({ ...f, gst: g })} />
          {Number(f.price) > 0 && (() => {
            const p = Math.round(parseFloat(f.price) * 100), g = Number(f.gst)
            const base = f.incl ? Math.round((p * 100) / (100 + g)) : p
            const pay = withGst(base, g)
            return <p className="rounded-xl bg-muted px-3 py-2 text-[13px]">Price {inr(base, 2)} + GST {g}% {inr(pay - base, 2)} = <b>Customer pays {inr(pay, 2)}</b></p>
          })()}
          {kind === 'menu' && <Segmented options={['Veg', 'Non-veg'] as const} value={f.veg ? 'Veg' : 'Non-veg'} onChange={(v) => setF({ ...f, veg: v === 'Veg' })} />}
          <Button size="lg" onClick={save} disabled={!f.name.trim() || !f.price}><Plus className="size-4" aria-hidden /> {f.id ? 'Save changes' : 'Add item'}</Button>
          {f.id && <Button variant="ghost" onClick={() => setF(blank)}>Cancel edit</Button>}
          <p className="text-xs text-muted-foreground">Restaurant food is usually 5% GST. Check rates with your CA.</p>
        </Card>
      </div>
    </div>
  )
}
