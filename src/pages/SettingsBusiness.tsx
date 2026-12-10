import { FileText, ImagePlus, Paperclip, Trash2 } from 'lucide-react'
import { useCallback, useEffect, useRef, useState } from 'react'
import { Button, Card, Input } from '../components/ui'
import { pickFile, v2, v3, type DocInfo, type Settings as S } from '../lib/api'
import { Field } from './Setup'
import { Toggle } from './SettingsMore'

/** Optional business details: printed on bills where they apply and kept for inspections. */
const DETAILS: { key: string; label: string; hint?: string; upper?: boolean }[] = [
  { key: 'legal_name', label: 'Legal / firm name', hint: 'If different from the business name' },
  { key: 'gstin', label: 'GSTIN', upper: true },
  { key: 'pan', label: 'PAN', upper: true },
  { key: 'fssai', label: 'FSSAI licence no.', hint: 'Printed on bills' },
  { key: 'fssai_valid', label: 'FSSAI valid till', hint: 'DD-MM-YYYY' },
  { key: 'trade_licence', label: 'Trade / shop licence no.' },
  { key: 'email', label: 'Email' },
  { key: 'website', label: 'Website' },
  { key: 'city', label: 'City' },
  { key: 'state', label: 'State' },
  { key: 'pincode', label: 'PIN code' },
  { key: 'bank_details', label: 'Bank account (for A4 invoices)', hint: 'Bank, A/c no., IFSC' },
]

export function BusinessDetails({ settings, canEdit, notify, onSaved }: { settings: S; canEdit: boolean; notify: (m: string) => void; onSaved: () => void }) {
  const init = () => ({
    shop_name: settings.shop_name ?? '',
    phone: settings.phone ?? '',
    address: settings.address ?? '',
    daily_goal: String(Math.round(Number(settings.daily_goal || 0) / 100) || ''),
    ...Object.fromEntries(DETAILS.map((d) => [d.key, settings[d.key] ?? ''])),
  })
  const [f, setF] = useState<Record<string, string>>(init)
  const set = (k: string, v: string) => setF((x) => ({ ...x, [k]: v }))
  const save = async () => {
    try {
      await v2.saveSettingsAny({ ...f, daily_goal: String((Number(f.daily_goal) || 0) * 100) })
      notify('Business details saved')
      onSaved()
    } catch (err) {
      notify(String(err).replace(/^Error: /, ''))
    }
  }
  return (
    <Card className="flex w-full max-w-[560px] flex-col gap-3 p-6">
      <h2 className="text-lg font-extrabold">Business details</h2>
      <p className="-mt-2 text-xs text-muted-foreground">Only the name is required. Fill the rest when you have it.</p>
      <Field label="Business name"><Input disabled={!canEdit} value={f.shop_name} onChange={(e) => set('shop_name', e.target.value)} /></Field>
      <Field label="Address (printed on bills)"><Input disabled={!canEdit} value={f.address} onChange={(e) => set('address', e.target.value)} /></Field>
      <div className="grid grid-cols-[repeat(auto-fill,minmax(160px,1fr))] gap-3">
        <Field label="Business phone"><Input disabled={!canEdit} value={f.phone} onChange={(e) => set('phone', e.target.value)} /></Field>
        {DETAILS.map((d) => (
          <Field key={d.key} label={d.label}>
            <Input disabled={!canEdit} value={f[d.key]} placeholder={d.hint} onChange={(e) => set(d.key, d.upper ? e.target.value.toUpperCase() : e.target.value)} />
          </Field>
        ))}
        <Field label="Daily sales target (₹)"><Input disabled={!canEdit} value={f.daily_goal} inputMode="numeric" onChange={(e) => set('daily_goal', e.target.value.replace(/\D/g, ''))} /></Field>
      </div>
      <Button disabled={!canEdit || !f.shop_name.trim()} onClick={save}>Save details</Button>
    </Card>
  )
}

/** Resizes the logo for screens and A4 bills, and makes a 1-bit picture for thermal printers. */
async function prepareLogo(file: File): Promise<{ png: string; w: number; h: number; hex: string }> {
  // read as a data: URL (the app's security rules allow data: pictures, not blob: links)
  const url = await new Promise<string>((ok, bad) => { const r = new FileReader(); r.onload = () => ok(String(r.result)); r.onerror = () => bad(new Error('This file cannot be opened')); r.readAsDataURL(file) })
  {
    const img = await new Promise<HTMLImageElement>((ok, bad) => { const i = new Image(); i.onload = () => ok(i); i.onerror = () => bad(new Error('This picture cannot be read. Use a PNG or JPG file.')); i.src = url })
    const scale = Math.min(1, 320 / Math.max(img.width, img.height))
    const c = document.createElement('canvas')
    c.width = Math.max(1, Math.round(img.width * scale)); c.height = Math.max(1, Math.round(img.height * scale))
    c.getContext('2d')!.drawImage(img, 0, 0, c.width, c.height)
    const png = c.toDataURL('image/png')
    // thermal: 256 dots wide at most, 160 high, white background, black where dark
    let w = Math.min(256, img.width), h = Math.round((img.height / img.width) * w)
    if (h > 160) { h = 160; w = Math.round((img.width / img.height) * h) }
    w = Math.max(8, Math.floor(w / 8) * 8)
    const r = document.createElement('canvas')
    r.width = w; r.height = h
    const ctx = r.getContext('2d')!
    ctx.fillStyle = '#fff'; ctx.fillRect(0, 0, w, h); ctx.drawImage(img, 0, 0, w, h)
    const px = ctx.getImageData(0, 0, w, h).data
    const bytes = new Uint8Array((w / 8) * h)
    for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
      const i = (y * w + x) * 4
      if (0.299 * px[i] + 0.587 * px[i + 1] + 0.114 * px[i + 2] < 150) bytes[y * (w / 8) + (x >> 3)] |= 0x80 >> (x & 7)
    }
    return { png, w, h, hex: Array.from(bytes, (b) => b.toString(16).padStart(2, '0')).join('') }
  }
}

export function LogoCard({ settings, canEdit, notify, onSaved }: { settings: S; canEdit: boolean; notify: (m: string) => void; onSaved: () => void }) {
  const input = useRef<HTMLInputElement>(null)
  const logo = settings.logo_png ?? ''
  const upload = async (file: File | undefined) => {
    if (!file) return
    if (file.size > 5 * 1024 * 1024) return notify('Choose a picture under 5 MB')
    try {
      const l = await prepareLogo(file)
      await v2.saveSettingsAny({ logo_png: l.png, logo_raster: l.hex, logo_raster_w: String(l.w), logo_raster_h: String(l.h) })
      notify('Logo saved. It prints on bills and shows on top.')
      onSaved()
    } catch (err) {
      notify(String(err).replace(/^Error: /, ''))
    }
  }
  return (
    <Card className="flex w-full max-w-[420px] flex-col gap-3 p-6">
      <h2 className="text-lg font-extrabold">Logo</h2>
      <div className="flex items-center gap-4">
        <div className="flex size-24 shrink-0 items-center justify-center overflow-hidden rounded-2xl bg-muted">
          {logo ? <img src={logo} alt="Business logo" className="max-h-full max-w-full object-contain" /> : <ImagePlus className="size-8 text-muted-foreground" aria-hidden />}
        </div>
        <p className="text-xs text-muted-foreground">PNG or JPG, square or wide. A dark logo on a white background prints best on thermal paper.</p>
      </div>
      <input ref={input} type="file" accept="image/png,image/jpeg,image/webp,image/gif,image/bmp" className="hidden" onChange={(e) => { upload(e.target.files?.[0]); e.target.value = '' }} />
      <div className="flex gap-2">
        <Button className="flex-1" disabled={!canEdit} onClick={() => input.current?.click()}><ImagePlus className="size-4" aria-hidden /> {logo ? 'Change logo' : 'Upload logo'}</Button>
        {logo && <Button variant="secondary" disabled={!canEdit} onClick={async () => { await v2.saveSettingsAny({ logo_png: '', logo_raster: '', logo_raster_w: '', logo_raster_h: '' }); notify('Logo removed'); onSaved() }}>Remove</Button>}
      </div>
      {logo && <Toggle checked={settings.print_logo !== '0'} onChange={async (v) => { await v2.saveSettingsAny({ print_logo: v ? '1' : '0' }); onSaved() }} label="Print logo on bills" hint="Thermal, A4, A5, A6 and PDF bills" />}
    </Card>
  )
}

const kb = (n: number) => (n > 1024 * 1024 ? `${(n / 1024 / 1024).toFixed(1)} MB` : `${Math.max(1, Math.round(n / 1024))} KB`)

/** Licences and certificates kept with the business data (they go into every backup). */
export function DocumentsCard({ canEdit, owner, notify }: { canEdit: boolean; owner: boolean; notify: (m: string) => void }) {
  const [docs, setDocs] = useState<DocInfo[]>([])
  const [name, setName] = useState('')
  const load = useCallback(() => v3.listDocuments().then(setDocs).catch(() => {}), [])
  useEffect(() => { load() }, [load])
  const add = async () => {
    try {
      const path = await pickFile({ title: 'Choose a document', filters: [{ name: 'Documents', extensions: ['pdf', 'jpg', 'jpeg', 'png', 'webp', 'doc', 'docx', 'xls', 'xlsx', 'txt'] }] })
      if (!path) return
      await v3.addDocument(path, name)
      setName('')
      notify('Document saved')
      load()
    } catch (err) {
      notify(String(err).replace(/^Error: /, ''))
    }
  }
  return (
    <Card className="flex w-full max-w-[640px] flex-col gap-3 p-6">
      <h2 className="text-lg font-extrabold">Documents</h2>
      <p className="-mt-2 text-xs text-muted-foreground">FSSAI licence, GST certificate, trade licence, rent agreement… Keep them here to show during an inspection. Up to 5 MB each; they are saved in every backup.</p>
      <div className="flex gap-2">
        <Input disabled={!canEdit} value={name} placeholder="Name, e.g. FSSAI licence 2026" onChange={(e) => setName(e.target.value)} />
        <Button disabled={!canEdit} onClick={add}><Paperclip className="size-4" aria-hidden /> Add file</Button>
      </div>
      <ul className="flex flex-col">
        {docs.map((d) => (
          <li key={d.id} className="flex items-center gap-3 border-b py-2.5 last:border-0">
            <span className="flex size-9 items-center justify-center rounded-xl bg-muted"><FileText className="size-4 text-muted-foreground" aria-hidden /></span>
            <button className="min-w-0 flex-1 cursor-pointer text-left" onClick={() => v3.openDocument(d.id).catch((err) => notify(String(err)))} title="Open">
              <p className="truncate text-sm font-semibold">{d.name}</p>
              <p className="truncate text-xs text-muted-foreground">{d.file} · {kb(d.size)} · {new Date(d.created_at).toLocaleDateString('en-IN', { day: '2-digit', month: 'short', year: 'numeric' })}</p>
            </button>
            {owner && <button aria-label={`Remove ${d.name}`} onClick={() => v3.removeDocument(d.id).then(load).catch((err) => notify(String(err)))} className="flex size-8 cursor-pointer items-center justify-center rounded-full text-muted-foreground hover:bg-muted hover:text-danger"><Trash2 className="size-4" /></button>}
          </li>
        ))}
        {!docs.length && <li className="py-3 text-sm text-muted-foreground">No documents yet.</li>}
      </ul>
    </Card>
  )
}
