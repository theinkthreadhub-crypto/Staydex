import { Ban, CircleCheck, Pencil, Plus, Trash2, X } from 'lucide-react'
import { useState } from 'react'
import { Button, Card, Input, Segmented } from '../components/ui'
import type { Item } from '../data/sample'
import { v2, v3, type Edition } from '../lib/api'
import { inr } from '../lib/utils'
import { optionsOf, partsOf, setExtras, useExtras } from '../lib/extras'
import { Field } from './Setup'

const GST = ['0', '5', '12', '18', '28', '40'] as const
const INCL = ['GST extra', 'GST included'] as const
const remembered = () => { try { return localStorage.getItem('setu.menu.gstIncl') === '1' } catch { return false } }
/** Price the customer pays (paise). */
const withGst = (p: number, g: number) => Math.round((p * (100 + g)) / 100)
/** Sizes, add-ons and combo parts as typed on the form (prices in ₹, as the GST choice says). */
type OptRow = { id: number; name: string; price: string }
type Draft = { sizes: OptRow[]; addons: OptRow[]; parts: { name: string; qty: string }[] }
const noDraft: Draft = { sizes: [], addons: [], parts: [] }
const rupees = (p: number) => String(Math.round(p) / 100)

/** Add and edit menu items (or goods for retail). */
export function Menu({ items, edition, notify, onChanged, initialSearch }: { items: Item[]; edition: Edition; notify: (m: string) => void; onChanged: () => void; initialSearch?: string }) {
  const kind = edition === 'retail' ? 'goods' : 'menu'
  const list = items.filter((i) => i.kind === kind)
  const blank = { id: undefined as number | undefined, name: '', cat: kind === 'menu' ? 'Main Course' : 'Grocery', price: '', gst: (kind === 'menu' ? '5' : '18') as (typeof GST)[number], veg: true, incl: remembered() }
  const [f, setF] = useState(blank)
  const [q, setQ] = useState(initialSearch ?? '')
  const extras = useExtras()
  const [draft, setDraft] = useState<Draft>(noDraft)
  const [loaded, setLoaded] = useState('')
  const byName = (n: string) => list.find((i) => i.name.toLowerCase() === n.trim().toLowerCase())
  const edit = (it: Item) => {
    const incl = !!it.gst_incl
    const show = (p: number) => rupees(incl ? withGst(p, it.gst) : p)
    const os = optionsOf(extras, it.id)
    const d: Draft = {
      sizes: os.filter((o) => o.kind === 'size').map((o) => ({ id: o.id, name: o.name, price: show(o.price) })),
      addons: os.filter((o) => o.kind === 'addon').map((o) => ({ id: o.id, name: o.name, price: show(o.price) })),
      parts: partsOf(extras, it.id).map((p) => ({ name: p.name, qty: String(p.qty) })),
    }
    setDraft(d)
    setLoaded(JSON.stringify(d))
    setF({ id: it.id, name: it.name, cat: it.cat, price: String((incl ? withGst(it.price, it.gst) : it.price) / 100), gst: String(it.gst) as (typeof GST)[number], veg: it.veg !== false, incl })
  }
  const reset = (incl: boolean) => { setF({ ...blank, incl }); setDraft(noDraft); setLoaded('') }
  const saveExtras = async (id: number) => {
    if (kind !== 'menu' || JSON.stringify(draft) === (loaded || JSON.stringify(noDraft))) return
    const paise = (s: string) => Math.round((parseFloat(s) || 0) * 100)
    const options = [
      ...draft.sizes.filter((o) => o.name.trim()).map((o) => ({ id: o.id, kind: 'size' as const, name: o.name, price: paise(o.price) })),
      ...draft.addons.filter((o) => o.name.trim()).map((o) => ({ id: o.id, kind: 'addon' as const, name: o.name, price: paise(o.price) })),
    ]
    const parts = draft.parts.filter((p) => p.name.trim()).map((p) => {
      const it = byName(p.name)
      if (!it) throw new Error(`${p.name} is not on the menu`)
      return { item_id: it.id, qty: Math.max(1, Number(p.qty) || 1) }
    })
    setExtras(await v3.saveItemExtras(id, options, parts, f.incl))
  }

  const save = async () => {
    try {
      const it = await v2.saveItem({ id: f.id, name: f.name, cat: f.cat, price: Math.round((parseFloat(f.price) || 0) * 100), gst: Number(f.gst), veg: f.veg, kind, gst_incl: f.incl })
      try { localStorage.setItem('setu.menu.gstIncl', f.incl ? '1' : '0') } catch { /* ignore */ }
      try {
        await saveExtras(it.id)
      } catch (err) {
        notify(`${it.name} saved, but sizes / add-ons not saved: ${String(err).replace(/^Error: /, '')}`)
        setF({ ...f, id: it.id })
        onChanged()
        return
      }
      notify(`${it.name} saved`)
      reset(f.incl)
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
                      {(() => {
                        const os = optionsOf(extras, it.id), ps = partsOf(extras, it.id)
                        const sizes = os.filter((o) => o.kind === 'size').map((o) => o.name).join(' / ')
                        const adds = os.filter((o) => o.kind === 'addon').length
                        const bits = [sizes, adds ? `${adds} add-on${adds === 1 ? '' : 's'}` : '', ps.length ? `Combo: ${ps.map((p) => p.name).join(', ')}` : ''].filter(Boolean)
                        return bits.length ? <span className="block text-xs font-normal text-muted-foreground">{bits.join(' · ')}</span> : null
                      })()}
                    </td>
                    <td className="px-3 text-muted-foreground">{it.cat}</td>
                    <td className="px-3 text-right font-semibold">{inr(it.price, it.price % 100 ? 2 : 0)}</td>
                    <td className="px-3 text-right text-muted-foreground">{it.gst}%</td>
                    <td className="px-3 text-right font-bold">{inr(withGst(it.price, it.gst), 2)}{it.gst_incl && <span className="ml-1 text-[10px] font-semibold text-muted-foreground">incl.</span>}</td>
                    <td className="px-3 text-right">
                      <Button variant="ghost" size="icon" aria-label={it.off ? `Mark ${it.name} available` : `Mark ${it.name} sold out`} title={it.off ? 'Mark available' : 'Mark sold out'} onClick={() => v3.setItemOff(it.id, !it.off).then(() => { notify(it.off ? `${it.name} is available again` : `${it.name} marked sold out (hidden from QR menus)`); onChanged() }).catch((err) => notify(String(err)))}>{it.off ? <CircleCheck className="size-4 text-success" /> : <Ban className="size-4" />}</Button>
                      <Button variant="ghost" size="icon" aria-label={`Edit ${it.name}`} onClick={() => edit(it)}><Pencil className="size-4" /></Button>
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
          {kind === 'menu' && (['sizes', 'addons'] as const).map((k) => (
            <div key={k} className="flex flex-col gap-2">
              <span className="text-[13px] font-semibold text-muted-foreground">{k === 'sizes' ? 'Sizes (Half / Full) — price of each size' : 'Add-ons — extra price'}{f.incl ? ' with GST' : ' before GST'}</span>
              {draft[k].map((o, n) => (
                <div key={n} className="flex items-center gap-2">
                  <Input aria-label={k === 'sizes' ? 'Size name' : 'Add-on name'} placeholder={k === 'sizes' ? (n ? 'Full' : 'Half') : 'Extra cheese'} value={o.name} onChange={(e) => setDraft({ ...draft, [k]: draft[k].map((x, i) => (i === n ? { ...x, name: e.target.value } : x)) })} />
                  <Input aria-label="Price (₹)" placeholder="₹" className="w-24 shrink-0" inputMode="decimal" value={o.price} onChange={(e) => setDraft({ ...draft, [k]: draft[k].map((x, i) => (i === n ? { ...x, price: e.target.value.replace(/[^\d.]/g, '') } : x)) })} />
                  <Button variant="ghost" size="icon" aria-label="Remove" onClick={() => setDraft({ ...draft, [k]: draft[k].filter((_, i) => i !== n) })}><X className="size-4" /></Button>
                </div>
              ))}
              <Button variant="secondary" size="sm" className="self-start" onClick={() => setDraft({ ...draft, [k]: [...draft[k], { id: 0, name: '', price: '' }] })}><Plus className="size-4" aria-hidden /> {k === 'sizes' ? 'Add size' : 'Add add-on'}</Button>
            </div>
          ))}
          {kind === 'menu' && (
            <div className="flex flex-col gap-2">
              <span className="text-[13px] font-semibold text-muted-foreground">Combo — items inside (for the kitchen and stock)</span>
              {draft.parts.map((p, n) => (
                <div key={n} className="flex items-center gap-2">
                  <Input aria-label="Item in the combo" list="combo-items" placeholder="Item name" value={p.name} onChange={(e) => setDraft({ ...draft, parts: draft.parts.map((x, i) => (i === n ? { ...x, name: e.target.value } : x)) })} />
                  <Input aria-label="Quantity" className="w-16 shrink-0" inputMode="numeric" value={p.qty} onChange={(e) => setDraft({ ...draft, parts: draft.parts.map((x, i) => (i === n ? { ...x, qty: e.target.value.replace(/\D/g, '').slice(0, 2) } : x)) })} />
                  <Button variant="ghost" size="icon" aria-label="Remove" onClick={() => setDraft({ ...draft, parts: draft.parts.filter((_, i) => i !== n) })}><X className="size-4" /></Button>
                </div>
              ))}
              <datalist id="combo-items">{list.filter((i) => i.id !== f.id && !partsOf(extras, i.id).length).map((i) => <option key={i.id} value={i.name} />)}</datalist>
              <Button variant="secondary" size="sm" className="self-start" onClick={() => setDraft({ ...draft, parts: [...draft.parts, { name: '', qty: '1' }] })}><Plus className="size-4" aria-hidden /> Add item to combo</Button>
            </div>
          )}
          <Button size="lg" onClick={save} disabled={!f.name.trim() || !f.price}><Plus className="size-4" aria-hidden /> {f.id ? 'Save changes' : 'Add item'}</Button>
          {f.id && <Button variant="ghost" onClick={() => reset(f.incl)}>Cancel edit</Button>}
          <p className="text-xs text-muted-foreground">Restaurant food is usually 5% GST. Check rates with your CA.</p>
        </Card>
      </div>
    </div>
  )
}
