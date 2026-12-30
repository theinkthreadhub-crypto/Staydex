import { Boxes, Download, FileSpreadsheet, FolderOpen, HardDrive, History, Printer, RefreshCw, ScanSearch, Upload, Users } from 'lucide-react'
import { planChanged } from '../components/PlanBanner'
import { useCallback, useEffect, useState, type ReactNode } from 'react'
import { Badge, Button, Card, Input, Segmented } from '../components/ui'
import { api, chooseHotels, pickFile, v2, v3, type BackupInfo, type Edition, type ImportResult, type Printer as PrinterT, type CloudStatus, type CloudCopy, type LicenceInfo, type Settings as S, type Station, type UpdateInfo } from '../lib/api'
import { cn } from '../lib/utils'
import { Field } from './Setup'
import { loadFeatures } from '../lib/perms'
import { APP_VERSION } from '../version'
import { HelpBlock } from '../components/HelpDialog'

export function Toggle({ checked, onChange, label, hint }: { checked: boolean; onChange: (v: boolean) => void; label: string; hint?: string }) {
  return (
    <label className="flex cursor-pointer items-start gap-3 py-1.5">
      <button
        role="switch"
        aria-checked={checked}
        onClick={() => onChange(!checked)}
        className={cn('relative mt-0.5 h-6 w-10 shrink-0 cursor-pointer rounded-full transition-colors', checked ? 'bg-success' : 'bg-muted-foreground/30')}
      >
        <span className={cn('absolute top-0.5 size-5 rounded-full bg-white shadow transition-all', checked ? 'left-[18px]' : 'left-0.5')} />
      </button>
      <span className="flex flex-col">
        <span className="text-sm font-semibold">{label}</span>
        {hint && <span className="text-xs text-muted-foreground">{hint}</span>}
      </span>
    </label>
  )
}

// ================================================================ printing

const NETWORK = '__network'

function PrinterPick({ label, printers, value, onChange, allowSame, emptyLabel }: { label: string; printers: PrinterT[]; value: string; onChange: (v: string) => void; allowSame?: boolean; emptyLabel?: string }) {
  const isNet = value.startsWith('IP:')
  const known = printers.some((p) => p.name === value)
  return (
    <Field label={label}>
      <select
        value={isNet ? NETWORK : value}
        onChange={(e) => onChange(e.target.value === NETWORK ? 'IP:' : e.target.value)}
        className="h-11 cursor-pointer rounded-xl bg-muted px-3 text-sm"
      >
        <option value="">{emptyLabel ?? (allowSame ? 'Same as bill printer' : 'Choose a printer…')}</option>
        {printers.map((p) => (
          <option key={p.name} value={p.name}>{p.name}{p.kind === 'thermal' ? ` · thermal ${p.width} mm` : p.kind === 'page' ? ' · A4 / page' : ''}{p.is_default ? ' · default' : ''}</option>
        ))}
        {value && !isNet && !known && <option value={value}>{value} (not found now)</option>}
        <option value={NETWORK}>Network / LAN printer (IP address)…</option>
      </select>
      {isNet && <Input aria-label={`${label} IP address`} placeholder="192.168.1.50 (port 9100)" value={value.slice(3)} onChange={(e) => onChange(`IP:${e.target.value.trim()}`)} />}
    </Field>
  )
}

export function Printing({ settings, role, notify, onSaved }: { settings: S; role: string; notify: (m: string) => void; onSaved: () => void }) {
  const keys = ['print_bill_printer', 'print_bill_width', 'print_bill_copies', 'print_bill_format', 'print_kot_printer', 'print_kot_width', 'print_kot_copies', 'print_kot_big', 'print_auto_bill', 'print_auto_kot', 'print_cut', 'print_drawer', 'print_gst_breakup', 'print_show_cashier', 'print_upi_qr', 'upi_id', 'print_header', 'print_footer', 'token_on', 'popup_kot', 'popup_qr', 'sound_off', 'kot_stations', 'idle_on', 'idle_min', 'idle_menu'] as const
  type K = (typeof keys)[number]
  const defaults: Record<K, string> = {
    print_bill_printer: '', print_bill_width: '80', print_bill_copies: '1', print_bill_format: 'thermal', print_kot_printer: '', print_kot_width: '80', print_kot_copies: '1', print_kot_big: '1',
    print_auto_bill: '0', print_auto_kot: '0', print_cut: '1', print_drawer: '0', print_gst_breakup: '1', print_show_cashier: '1', print_upi_qr: '0', upi_id: '', print_header: '', print_footer: 'Thank you! Please visit again.', token_on: '0', popup_kot: '1', popup_qr: '1', sound_off: '0', kot_stations: '', idle_on: '1', idle_min: '3', idle_menu: '1',
  }
  const [f, setF] = useState<Record<K, string>>(() => Object.fromEntries(keys.map((k) => [k, settings[k] ?? defaults[k]])) as Record<K, string>)
  const [printers, setPrinters] = useState<PrinterT[]>([])
  const [preview, setPreview] = useState({ bill: '', kot: '' })
  const [scanning, setScanning] = useState(false)
  const can = role !== 'cashier'
  const set = (k: K, v: string) => setF((x) => ({ ...x, [k]: v }))
  // kitchen stations (Bar, Tandoor…): each prints its own part of a KOT on its own printer
  const [cats, setCats] = useState<string[]>([])
  useEffect(() => { api.listItems().then((it) => setCats(Array.from(new Set(it.filter((i) => i.kind === 'menu').map((i) => i.cat))))).catch(() => {}) }, [])
  const stationList: Station[] = (() => { try { return f.kot_stations ? JSON.parse(f.kot_stations) : [] } catch { return [] } })()
  const setStations = (v: Station[]) => set('kot_stations', v.length ? JSON.stringify(v) : '')
  const on = (k: K) => f[k] === '1'

  const loadPreview = useCallback(() => {
    Promise.all([v3.printPreview('bill'), v3.printPreview('kot')]).then(([bill, kot]) => setPreview({ bill, kot })).catch(() => {})
  }, [])

  const scan = useCallback(async (auto: boolean, quiet = false) => {
    setScanning(true)
    try {
      const p = await v3.listPrinters()
      setPrinters(p)
      if (auto) {
        const thermal = p.filter((x) => x.kind === 'thermal')
        const pick = thermal[0] ?? p.find((x) => x.is_default)
        if (!pick) return quiet ? undefined : notify('No printer found. Connect the printer, install its driver, then try again.')
        // the same printer often appears twice ("POS-58", "POS-58 (copy 1)"): print KOTs on the bill printer
        const found = { print_bill_printer: pick.name, print_bill_width: String(pick.width), print_kot_printer: '', print_kot_width: String(pick.width), print_bill_format: pick.kind === 'page' ? 'a4' : 'thermal', print_auto_kot: '1', print_auto_bill: '1' }
        setF((x) => ({ ...x, ...found }))
        await v2.saveSettingsAny(found)
        onSaved()
        loadPreview()
        notify(thermal.length ? `${pick.name} (${pick.width} mm) set for bills and KOTs. Bill and KOT print automatically.` : `No thermal printer found; ${pick.name} set for bills.`)
      }
    } catch (err) {
      notify(String(err))
    } finally {
      setScanning(false)
    }
  }, [notify, onSaved, loadPreview])

  useEffect(() => {
    scan(!settings.print_bill_printer, true)
    loadPreview()
  }, [scan, loadPreview, settings.print_bill_printer])

  const save = async () => {
    try {
      await v2.saveSettingsAny(f)
      notify('Printing settings saved')
      onSaved()
      loadPreview()
    } catch (err) {
      notify(String(err))
    }
  }
  const test = async (printer: string, width: string) => {
    try {
      await v3.printTest(printer || f.print_bill_printer, Number(width))
      notify('Test page sent to the printer')
    } catch (err) {
      notify(String(err))
    }
  }

  return (
    <div className="flex flex-wrap items-start gap-5">
      <div className="flex min-w-0 flex-[999_1_520px] flex-col gap-5">
        <Card className="flex flex-col gap-4 p-6">
          <div className="flex flex-wrap items-center gap-3">
            <span className="flex size-10 items-center justify-center rounded-xl bg-[var(--c-indigo)] text-white"><Printer className="size-5" aria-hidden /></span>
            <div className="min-w-0 flex-1">
              <h2 className="text-lg font-extrabold">Printers</h2>
              <p className="text-sm text-muted-foreground">{printers.length} found on this PC · thermal 58 mm / 80 mm, USB or network</p>
            </div>
            <Button variant="secondary" disabled={scanning || !can} onClick={() => scan(true)}>{scanning ? <RefreshCw className="size-4 animate-spin" aria-hidden /> : <ScanSearch className="size-4" aria-hidden />} Auto-detect</Button>
          </div>

          <div className="grid gap-4 rounded-2xl bg-muted/50 p-4 sm:grid-cols-2">
            <div className="flex flex-col gap-3">
              <p className="text-sm font-extrabold">Bill printer</p>
              <PrinterPick label="Printer" printers={printers} value={f.print_bill_printer} onChange={(v) => set('print_bill_printer', v)} />
              <Field label="Bill paper"><Segmented options={['Thermal', 'A4', 'A5', 'A6'] as const} value={(['a4', 'a5', 'a6'].includes(f.print_bill_format) ? f.print_bill_format.toUpperCase() : 'Thermal') as 'Thermal' | 'A4' | 'A5' | 'A6'} onChange={(v) => set('print_bill_format', v === 'Thermal' ? 'thermal' : v.toLowerCase())} /></Field>
              {!['a4', 'a5', 'a6'].includes(f.print_bill_format) && <Field label="Paper width"><Segmented options={['58 mm', '80 mm'] as const} value={f.print_bill_width === '58' ? '58 mm' : '80 mm'} onChange={(v) => set('print_bill_width', v.slice(0, 2))} /></Field>}
              <Field label="Copies"><Segmented options={['1', '2', '3'] as const} value={(['1', '2', '3'].includes(f.print_bill_copies) ? f.print_bill_copies : '1') as '1'} onChange={(v) => set('print_bill_copies', v)} /></Field>
              <Button variant="secondary" size="sm" disabled={!f.print_bill_printer} onClick={() => test(f.print_bill_printer, f.print_bill_width)}>Test print</Button>
            </div>
            <div className="flex flex-col gap-3">
              <p className="text-sm font-extrabold">KOT printer (kitchen)</p>
              <PrinterPick label="Printer" printers={printers} value={f.print_kot_printer} onChange={(v) => set('print_kot_printer', v)} allowSame />
              {f.print_kot_printer && <Field label="Paper width"><Segmented options={['58 mm', '80 mm'] as const} value={f.print_kot_width === '58' ? '58 mm' : '80 mm'} onChange={(v) => set('print_kot_width', v.slice(0, 2))} /></Field>}
              <Field label="Copies"><Segmented options={['1', '2', '3'] as const} value={(['1', '2', '3'].includes(f.print_kot_copies) ? f.print_kot_copies : '1') as '1'} onChange={(v) => set('print_kot_copies', v)} /></Field>
              <Button variant="secondary" size="sm" disabled={!(f.print_kot_printer || f.print_bill_printer)} onClick={() => test(f.print_kot_printer, f.print_kot_printer ? f.print_kot_width : f.print_bill_width)}>Test print</Button>
            </div>
          </div>

          <div className="flex flex-col gap-3 rounded-2xl bg-muted/50 p-4">
            <div>
              <p className="text-sm font-extrabold">Kitchen stations</p>
              <p className="text-xs text-muted-foreground">Bar, Tandoor, Chinese… Each station gets only its items on its own KOT printer and its own view on the KOT screen. Categories not chosen go to the main kitchen (KOT printer).</p>
            </div>
            {stationList.map((st, n) => (
              <div key={n} className="flex flex-col gap-2 rounded-xl bg-card p-3">
                <div className="grid gap-2 sm:grid-cols-2">
                  <Field label="Station name"><Input value={st.name} placeholder="Bar" onChange={(e) => setStations(stationList.map((x, i) => (i === n ? { ...x, name: e.target.value } : x)))} /></Field>
                  <PrinterPick label="Printer" printers={printers} value={st.printer} emptyLabel="Same as KOT printer" onChange={(v) => setStations(stationList.map((x, i) => (i === n ? { ...x, printer: v } : x)))} />
                </div>
                <span className="text-[13px] font-semibold text-muted-foreground">Menu categories it makes</span>
                <div className="flex flex-wrap gap-1.5">
                  {cats.map((c) => {
                    const onC = st.cats.includes(c)
                    return <button key={c} onClick={() => setStations(stationList.map((x, i) => (i === n ? { ...x, cats: onC ? x.cats.filter((y) => y !== c) : [...x.cats, c] } : x)))} className={cn('h-8 cursor-pointer rounded-full px-3 text-xs font-semibold', onC ? 'bg-foreground text-background' : 'bg-muted text-muted-foreground')}>{c}</button>
                  })}
                </div>
                <Button variant="ghost" size="sm" className="self-start" onClick={() => setStations(stationList.filter((_, i) => i !== n))}>Remove station</Button>
              </div>
            ))}
            <Button variant="secondary" size="sm" className="self-start" disabled={!can} onClick={() => setStations([...stationList, { name: '', printer: '', cats: [] }])}>Add station</Button>
          </div>

          <div className="grid gap-x-6 sm:grid-cols-2">
            <Toggle checked={on('print_auto_bill')} onChange={(v) => set('print_auto_bill', v ? '1' : '0')} label="Print bill automatically" hint="Right after the bill is saved" />
            <Toggle checked={on('print_auto_kot')} onChange={(v) => set('print_auto_kot', v ? '1' : '0')} label="Print KOT automatically" hint="When a KOT is sent or a QR order accepted" />
            <Toggle checked={on('token_on')} onChange={(v) => set('token_on', v ? '1' : '0')} label="Token number on counter bills" hint="Printed big on the bill; shows on the token TV (KOT page)" />
            <Toggle checked={on('popup_kot')} onChange={(v) => set('popup_kot', v ? '1' : '0')} label="Show every new KOT" hint="A card with the items pops up on any screen" />
            <Toggle checked={on('popup_qr')} onChange={(v) => set('popup_qr', v ? '1' : '0')} label="Pop up new QR orders" hint="Accept or reject from any screen" />
            <Toggle checked={!on('sound_off')} onChange={(v) => set('sound_off', v ? '0' : '1')} label="Sounds" hint="Chime for new orders and KOTs, a tone when a bill is saved" />
            <Toggle checked={on('print_kot_big')} onChange={(v) => set('print_kot_big', v ? '1' : '0')} label="Large text on KOT" hint="Easier to read in the kitchen" />
            <Toggle checked={on('print_gst_breakup')} onChange={(v) => set('print_gst_breakup', v ? '1' : '0')} label="CGST / SGST break-up" hint="Rate-wise tax lines on the bill" />
            <Toggle checked={on('print_cut')} onChange={(v) => set('print_cut', v ? '1' : '0')} label="Cut paper after printing" hint="For printers with an auto-cutter" />
            <Toggle checked={on('print_drawer')} onChange={(v) => set('print_drawer', v ? '1' : '0')} label="Open cash drawer on cash bills" hint="Drawer connected to the printer" />
            <Toggle checked={on('print_show_cashier')} onChange={(v) => set('print_show_cashier', v ? '1' : '0')} label="Show cashier name" />
            <Toggle checked={on('print_upi_qr')} onChange={(v) => set('print_upi_qr', v ? '1' : '0')} label="UPI QR on UPI bills" hint="Customer scans; the amount is filled in" />
          </div>
          <div className="flex flex-col gap-2 rounded-2xl bg-muted/60 p-4">
            <Toggle checked={on('idle_on')} onChange={(v) => set('idle_on', v ? '1' : '0')} label="Idle screen" hint="When nobody uses this PC for a while: a puppy with the clock and festival wishes. Any touch, click or key brings back the same screen" />
            {on('idle_on') && (
              <div className="flex flex-wrap items-end gap-x-6 gap-y-2 pl-[52px]">
                <Field label="Comes after"><Segmented options={['1 min', '3 min', '5 min', '10 min'] as const} value={(`${['1', '3', '5', '10'].includes(f.idle_min) ? f.idle_min : '3'} min`) as '3 min'} onChange={(v) => set('idle_min', v.split(' ')[0])} /></Field>
                {settings.edition !== 'retail' && <Toggle checked={on('idle_menu')} onChange={(v) => set('idle_menu', v ? '1' : '0')} label="Show the menu" hint="Dishes and prices take turns with the puppy" />}
              </div>
            )}
          </div>
          {on('print_upi_qr') && <Field label="Your UPI ID"><Input value={f.upi_id} placeholder="shopname@okaxis" onChange={(e) => set('upi_id', e.target.value.trim())} /></Field>}
          <div className="grid gap-3 sm:grid-cols-2">
            <Field label="Extra header lines (FSSAI no., website…)">
              <textarea value={f.print_header} rows={3} onChange={(e) => set('print_header', e.target.value)} className="rounded-xl bg-muted p-3 text-sm focus:bg-card focus:ring-4 focus:ring-primary/25 focus:outline-none" />
            </Field>
            <Field label="Footer">
              <textarea value={f.print_footer} rows={3} onChange={(e) => set('print_footer', e.target.value)} className="rounded-xl bg-muted p-3 text-sm focus:bg-card focus:ring-4 focus:ring-primary/25 focus:outline-none" />
            </Field>
          </div>
          <p className="text-xs text-muted-foreground">Business name, address, phone and GSTIN come from Settings → Business. Thermal printers print English letters; item names typed in Hindi print as “?”.</p>
          <Button size="lg" disabled={!can} onClick={save}>Save printing settings</Button>
        </Card>
      </div>
      <Card className="flex min-w-0 flex-[1_1_340px] max-w-[460px] flex-col gap-3 p-6">
        <div className="flex items-center"><h2 className="text-lg font-extrabold">Paper preview</h2><Button variant="ghost" size="sm" className="ml-auto" onClick={loadPreview}><RefreshCw className="size-4" aria-hidden /> Refresh</Button></div>
        <p className="text-xs text-muted-foreground">Last bill, exactly as it prints at the saved width.</p>
        <pre className="overflow-x-auto rounded-xl bg-white p-3 text-[10.5px] leading-[1.45] text-black shadow-inner" style={{ fontFamily: "ui-monospace, 'Cascadia Mono', Consolas, 'DejaVu Sans Mono', 'Liberation Mono', monospace" }}>{preview.bill || '…'}</pre>
        <p className="text-xs text-muted-foreground">Last KOT</p>
        <pre className="overflow-x-auto rounded-xl bg-white p-3 text-[10.5px] leading-[1.45] text-black shadow-inner" style={{ fontFamily: "ui-monospace, 'Cascadia Mono', Consolas, 'DejaVu Sans Mono', 'Liberation Mono', monospace" }}>{preview.kot || '…'}</pre>
      </Card>
    </div>
  )
}

// ================================================================ backup and restore

const size = (b: number) => (b > 1e9 ? `${(b / 1e9).toFixed(2)} GB` : b > 1e6 ? `${(b / 1e6).toFixed(1)} MB` : `${Math.max(1, Math.round(b / 1e3))} KB`)

export function Backup({ role, notify }: { role: string; notify: (m: string) => void }) {
  const [info, setInfo] = useState<BackupInfo | null>(null)
  const [busy, setBusy] = useState(false)
  const load = useCallback(() => v3.backupInfo().then(setInfo).catch((e) => notify(String(e))), [notify])
  useEffect(() => { load() }, [load])
  const owner = role === 'owner'
  const can = role !== 'cashier'

  const run = async (fn: () => Promise<void>) => {
    setBusy(true)
    try { await fn() } catch (err) { notify(String(err)) } finally { setBusy(false) }
  }
  const choose = (path: string) => run(async () => {
    const dir = await v3.setBackupDir(path)
    notify(dir ? `Backups will also be saved in ${dir}` : 'Extra backup folder removed')
    load()
  })
  const browse = () => run(async () => {
    const p = await pickFile({ directory: true, title: 'Choose a folder for backups' })
    if (p) {
      const dir = await v3.setBackupDir(p)
      notify(`Backups will also be saved in ${dir}`)
      load()
    }
  })
  const restore = (path: string) => run(async () => {
    if (!confirm(`Restore data from\n${path}?\n\nAll current data will be replaced by this backup. A copy of the current data is saved first.`)) return
    const safety = await v3.restoreBackup(path)
    alert(`Data restored.\n\nYour previous data was saved as:\n${safety}\n\nHoReCa One will now reload.`)
    window.location.reload()
  })
  const restoreFile = () => run(async () => {
    const p = await pickFile({ filters: [{ name: 'HoReCa One backup', extensions: ['db'] }], title: 'Choose a backup file' })
    if (p) await restore(p)
  })

  return (
    <div className="flex flex-wrap items-start gap-5">
      <Card className="flex min-w-0 flex-[1_1_380px] max-w-[520px] flex-col gap-4 p-6">
        <div className="flex items-center gap-3">
          <span className="flex size-10 items-center justify-center rounded-xl bg-[var(--c-green)] text-white"><HardDrive className="size-5" aria-hidden /></span>
          <div><h2 className="text-lg font-extrabold">Backup</h2><p className="text-sm text-muted-foreground">Data size {info ? size(info.db_size) : '…'} · daily backup is automatic</p></div>
        </div>
        <div className="rounded-2xl bg-muted p-4 text-sm">
          <p className="font-semibold">1. On this PC (always)</p>
          <p className="mt-0.5 break-all text-xs text-muted-foreground">{info?.default_dir}</p>
          <p className="mt-3 font-semibold">2. Second copy on another drive or pen drive</p>
          <p className="mt-0.5 break-all text-xs text-muted-foreground">{info?.extra_dir || 'Not set — choose a drive below (recommended: D: drive or a pen drive)'}</p>
          <div className="mt-3 flex flex-wrap gap-2">
            {info?.drives.filter((d) => !d.toUpperCase().startsWith('C:')).map((d) => (
              <Button key={d} size="sm" variant={info.extra_dir.toUpperCase().startsWith(d.toUpperCase()) ? 'primary' : 'secondary'} disabled={!can || busy} onClick={() => choose(d)}><HardDrive className="size-4" aria-hidden /> {d}</Button>
            ))}
            <Button size="sm" variant="secondary" disabled={!can || busy} onClick={browse}><FolderOpen className="size-4" aria-hidden /> Choose folder…</Button>
            {info?.extra_dir && <Button size="sm" variant="ghost" disabled={!can || busy} onClick={() => choose('')}>Remove</Button>}
          </div>
        </div>
        <Button size="lg" disabled={busy} onClick={() => run(async () => { const p = await v3.backupNow(); notify(`Backup saved: ${p.join(' and ')}`); load() })}>
          {busy ? <RefreshCw className="size-4 animate-spin" aria-hidden /> : <Download className="size-4" aria-hidden />} Backup now
        </Button>
        <p className="text-xs text-muted-foreground">The last 7 daily backups are kept in each folder. Keep the second copy on a different drive, so a disk failure cannot take both.</p>
      </Card>
      <Card className="min-w-0 flex-[999_1_460px] p-6">
        <div className="mb-3 flex items-center gap-2">
          <History className="size-5 text-primary" aria-hidden /><h2 className="text-lg font-extrabold">Restore</h2>
          <Button variant="secondary" size="sm" className="ml-auto" disabled={!owner || busy} onClick={restoreFile}><Upload className="size-4" aria-hidden /> Restore from file…</Button>
        </div>
        {!owner && <p className="mb-2 text-sm text-muted-foreground">Only the owner can restore data.</p>}
        {info?.backups.map((b) => (
          <div key={b.path} className="flex items-center gap-3 border-t py-3 text-sm">
            <div className="min-w-0 flex-1">
              <p className="font-semibold">{b.modified.replace('T', ' · ')}</p>
              <p className="truncate text-xs text-muted-foreground" title={b.path}>{b.path}</p>
            </div>
            <Badge tone="neutral">{size(b.size)}</Badge>
            <Button size="sm" variant="secondary" disabled={!owner || busy} onClick={() => restore(b.path)}>Restore</Button>
          </div>
        ))}
        {info && !info.backups.length && <p className="py-6 text-center text-sm text-muted-foreground">No backups yet. The first one is made automatically today.</p>}
      </Card>
    </div>
  )
}

// ================================================================ bulk upload

const MENU_TEMPLATE = 'Code,Item Name,Category,Price,GST %,Veg/Non-veg,Stock,HSN\nC01,Masala Chai,Beverages,20,5,Veg,,\nS01,Paneer Tikka,Starters,240,5,Veg,,\nM01,Butter Chicken,Main Course,320,5,Non-veg,,\n'
const GOODS_TEMPLATE = 'Code,Item Name,Category,Price,GST %,Stock,HSN\nR101,Basmati Rice 5kg,Grocery,540,5,40,1006\nG201,Ghee 1L,Dairy,620,12,20,0405\n'
const CUSTOMERS_TEMPLATE = 'Name,Mobile,Address,GSTIN,Birthday,Anniversary,Due\nAsha Verma,9000000001,Station Road,,15-08-1990,,1250\nRavi Kumar,9000000002,,,,20-11-2015,0\nShyam Traders,9000000003,Main Market,09ABCDE1234F1Z5,,,4800\n'
const STOCK_TEMPLATE = 'Code,Name,Stock,Unit,Min Stock,Cost\nR101,Basmati Rice 5kg,40,,,\n,Paneer,5,kg,2,320\n,Milk,20,ltr,5,56\n'
const BILLS_TEMPLATE = 'Bill No,Date,Time,Customer,Mobile,Payment,Item,Qty,Rate,GST %\n1001,15-03-2025,13:30,Asha,9000000001,UPI,Masala Chai,2,20,5\n1001,15-03-2025,13:30,Asha,9000000001,UPI,Samosa,3,15,5\n1002,15-03-2025,14:05,,,Cash,Veg Thali,1,180,5\n'

export function Import({ edition, role, notify, onChanged }: { edition: Edition; role: string; notify: (m: string) => void; onChanged: () => void }) {
  const [incl, setIncl] = useState(edition !== 'retail')
  const [billIncl, setBillIncl] = useState(false)
  const [result, setResult] = useState<{ what: string; r: ImportResult } | null>(null)
  const [busy, setBusy] = useState(false)
  const kind = edition === 'retail' ? 'goods' : 'menu'
  const run = async (what: string, fn: (path: string) => Promise<ImportResult>) => {
    try {
      const path = await pickFile({ filters: [{ name: 'Excel or CSV', extensions: ['xlsx', 'xls', 'xlsm', 'ods', 'csv'] }], title: `Choose the ${what} file` })
      if (!path) return
      setBusy(true)
      const r = await fn(path)
      setResult({ what, r })
      notify(`${what}: ${r.added} added${r.updated ? `, ${r.updated} updated` : ''}${r.skipped ? `, ${r.skipped} skipped` : ''}`)
      onChanged()
    } catch (err) {
      notify(String(err))
    } finally {
      setBusy(false)
    }
  }
  const template = async (name: string, content: string) => {
    try { notify(`Template saved: ${await v2.exportCsv(name, content)}`) } catch (err) { notify(String(err)) }
  }
  const can = role !== 'cashier'
  return (
    <div className="flex flex-wrap items-start gap-5">
      <Block icon={<FileSpreadsheet className="size-5" aria-hidden />} title={edition === 'retail' ? 'Items (bulk upload)' : 'Menu (bulk upload)'} text="Excel (.xlsx, .xls) or CSV. Columns can be in any order: Item Name and Price are needed; Code, Category, GST %, Veg/Non-veg, Stock and HSN are optional. Existing items (same code or name) are updated.">
        <Toggle checked={incl} onChange={setIncl} label="Prices in the file include GST" hint="Turn on if your menu card prices already include GST" />
        <div className="flex flex-wrap gap-2">
          <Button disabled={!can || busy} onClick={() => run(edition === 'retail' ? 'Items' : 'Menu', (p) => v3.importItems(p, kind, incl))}><Upload className="size-4" aria-hidden /> Choose file and upload</Button>
          <Button variant="secondary" onClick={() => template(edition === 'retail' ? 'Items template' : 'Menu template', edition === 'retail' ? GOODS_TEMPLATE : MENU_TEMPLATE)}><Download className="size-4" aria-hidden /> Template</Button>
        </div>
      </Block>
      <Block icon={<History className="size-5" aria-hidden />} title="Old bills (from another software)" text="One row per item, rows with the same Bill No make one bill. Or one row per bill with Bill No, Date and Total. Bills are saved as OLD-<number>, appear in reports and customer history, and do not change stock. Uploading the same file again skips bills already added.">
        <Toggle checked={billIncl} onChange={setBillIncl} label="Rates in the file include GST" />
        <div className="flex flex-wrap gap-2">
          <Button disabled={role !== 'owner' || busy} onClick={() => run('Old bills', (p) => v3.importBills(p, billIncl))}><Upload className="size-4" aria-hidden /> Choose file and upload</Button>
          <Button variant="secondary" onClick={() => template('Old bills template', BILLS_TEMPLATE)}><Download className="size-4" aria-hidden /> Template</Button>
        </div>
        {role !== 'owner' && <p className="text-xs text-muted-foreground">Only the owner can upload old bills.</p>}
      </Block>
      <Block icon={<Users className="size-5" aria-hidden />} title="Customers and their due (udhaar)" text="Name and Mobile; Address, GSTIN, Birthday, Anniversary and Due are optional. Customers are matched by mobile and updated. Due is what the customer owes today: it replaces their balance, so uploading the same file again changes nothing. A row with a name and a due but no mobile only sets the due.">
        <div className="flex flex-wrap gap-2">
          <Button disabled={role !== 'owner' || busy} onClick={() => run('Customers', (p) => v3.importCustomers(p))}><Upload className="size-4" aria-hidden /> Choose file and upload</Button>
          <Button variant="secondary" onClick={() => template('Customers template', CUSTOMERS_TEMPLATE)}><Download className="size-4" aria-hidden /> Template</Button>
        </div>
        {role !== 'owner' && <p className="text-xs text-muted-foreground">Only the owner can upload customers and dues.</p>}
      </Block>
      <Block icon={<Boxes className="size-5" aria-hidden />} title="Opening stock" text="Name (or Code) and Stock. The quantity becomes the stock of that item or raw material, and the change is kept in the stock history. A new name with a Unit (kg, ltr, pcs) is added as a raw material; Min Stock and Cost are optional. Uploading the same file again changes nothing.">
        <div className="flex flex-wrap gap-2">
          <Button disabled={!can || busy} onClick={() => run('Opening stock', (p) => v3.importStock(p))}><Upload className="size-4" aria-hidden /> Choose file and upload</Button>
          <Button variant="secondary" onClick={() => template('Opening stock template', STOCK_TEMPLATE)}><Download className="size-4" aria-hidden /> Template</Button>
        </div>
      </Block>
      {result && (
        <Card className="w-full p-6">
          <h2 className="text-lg font-extrabold">{result.what}: upload result</h2>
          <div className="mt-2 flex gap-2"><Badge tone="success">{result.r.added} added</Badge><Badge tone="primary">{result.r.updated} updated</Badge><Badge tone={result.r.skipped ? 'warning' : 'neutral'}>{result.r.skipped} skipped</Badge></div>
          {result.r.errors.length > 0 && <ul className="mt-3 list-disc pl-5 text-sm text-danger">{result.r.errors.map((e) => <li key={e}>{e}</li>)}</ul>}
        </Card>
      )}
    </div>
  )
}

function Block({ icon, title, text, children }: { icon: ReactNode; title: string; text: string; children: ReactNode }) {
  return (
    <Card className="flex min-w-0 flex-[1_1_420px] flex-col gap-3 p-6">
      <div className="flex items-center gap-3"><span className="flex size-10 items-center justify-center rounded-xl bg-[var(--c-green)] text-white">{icon}</span><h2 className="text-lg font-extrabold">{title}</h2></div>
      <p className="text-sm text-muted-foreground">{text}</p>
      {children}
    </Card>
  )
}

// ================================================================ bill number and financial year

/** Financial-year sessions: bill numbers start again from 1 every 1 April (INV/26-27/00001). */
export function BillNumbering({ settings, role, notify, onSaved }: { settings: S; role: string; notify: (m: string) => void; onSaved: () => void }) {
  const [fy, setFy] = useState(settings.bill_fy !== '0')
  const [prefix, setPrefix] = useState(settings.bill_prefix || 'INV')
  const [next, setNext] = useState('')
  const [years, setYears] = useState<[string, string, string, number, number][]>([])
  const can = role !== 'cashier'
  useEffect(() => { v3.fySessions().then(setYears).catch(() => {}) }, [])
  useEffect(() => { api.nextBillNo().then(setNext).catch(() => {}) }, [settings])
  const save = async () => {
    try {
      await v2.saveSettingsAny({ bill_fy: fy ? '1' : '0', bill_prefix: prefix.replace(/[^A-Za-z0-9-]/g, '').slice(0, 8).toUpperCase() || 'INV' })
      onSaved()
      notify(`Saved. Next bill: ${await api.nextBillNo()}`)
    } catch (err) {
      notify(String(err))
    }
  }
  const sample = fy ? `${(prefix || 'INV').toUpperCase()}/${years[0]?.[0] ?? '26-27'}/00001` : `${(prefix || 'INV').toUpperCase()}-00001`
  return (
    <div className="flex flex-wrap items-start gap-5">
      <Card className="flex min-w-0 flex-[1_1_380px] flex-col gap-4 p-6">
        <h2 className="text-lg font-extrabold">Bill number</h2>
        <p className="rounded-2xl bg-muted px-4 py-3 text-sm">Next bill: <b className="num text-base">{next || '…'}</b></p>
        <Toggle checked={fy} onChange={setFy} label="New series every financial year" hint={`Starts again from 1 on 1 April · like ${sample}`} />
        <Field label="Bill prefix (letters / numbers)"><Input value={prefix} maxLength={8} onChange={(e) => setPrefix(e.target.value.replace(/[^A-Za-z0-9-]/g, '').toUpperCase())} /></Field>
        <Button size="lg" disabled={!can} onClick={save}>Save</Button>
        <p className="text-xs text-muted-foreground">Old bills keep their numbers. GST rules need one unique series per financial year.</p>
      </Card>
      <Card className="flex min-w-0 flex-[1_1_340px] flex-col gap-2 p-6">
        <h2 className="text-lg font-extrabold">Sessions (financial years)</h2>
        {(() => {
          const d = new Date()
          const y = d.getMonth() >= 3 ? d.getFullYear() : d.getFullYear() - 1
          const lab = (a: number) => `${a}-${String((a + 1) % 100).padStart(2, '0')}`
          const p = (prefix || 'INV').toUpperCase()
          return (
            <div className="flex flex-col gap-2 rounded-2xl bg-muted p-4 text-sm">
              <p>Running now: <b>Session {lab(y)}</b></p>
              <p>Next: <b>Session {lab(y + 1)}</b> starts by itself on <b>1 April {y + 1}</b>{fy && <> with bill <b className="num">{p}/{String(y + 1).slice(2)}-{String((y + 2) % 100).padStart(2, '0')}/00001</b></>}. Nothing to do.</p>
              <p className="text-xs text-muted-foreground">To make a late bill for the old session, change the bill date on the Counter screen: it takes that session's number.</p>
            </div>
          )
        })()}
        <p className="text-xs text-muted-foreground">1 April to 31 March. Use “This FY” / “Last FY” in Reports to see a full year.</p>
        {years.map(([label, from, to, n, total]) => (
          <div key={label} className="flex items-center gap-3 border-t py-2.5 text-sm first-of-type:border-0">
            <span className="font-extrabold">FY 20{label}</span>
            <span className="text-xs text-muted-foreground">{from} → {to}</span>
            <span className="ml-auto text-muted-foreground">{n} bills</span>
            <b className="num w-28 text-right">{(total / 100).toLocaleString('en-IN', { style: 'currency', currency: 'INR', maximumFractionDigits: 0 })}</b>
          </div>
        ))}
      </Card>
    </div>
  )
}

// ================================================================ plan & features, updates

/** Which features this client's plan has. The vendor (HoReCa One) gives a feature key for the business (owner's mobile). */
export function PlanFeatures({ role, notify }: { role: string; notify: (m: string) => void }) {
  const [info, setInfo] = useState<LicenceInfo | null>(null)
  const [key, setKey] = useState('')
  const [check, setCheck] = useState<{ ok: boolean; text: string } | null>(null)
  const [checking, setChecking] = useState(false)
  useEffect(() => { v3.licenceInfo().then(setInfo).catch((e) => notify(String(e))) }, [notify])
  const checkNow = async () => {
    setChecking(true)
    try {
      const text = await v3.checkPlanKey()
      setCheck({ ok: true, text })
      setInfo(await v3.licenceInfo())
      await loadFeatures()
      planChanged()
    } catch (err) {
      setCheck({ ok: false, text: String(err).replace(/^Error: /, '') })
    } finally {
      setChecking(false)
    }
  }
  const apply = async () => {
    try {
      const i = await v3.applyFeatureKey(key)
      setInfo(i)
      setKey('')
      await loadFeatures()
      planChanged()
      notify('Feature key applied')
    } catch (err) {
      notify(String(err))
    }
  }
  if (!info) return null
  return (
    <div className="flex flex-wrap items-start gap-5">
      <Card className="flex min-w-0 flex-[1_1_380px] flex-col gap-2 p-6">
        <h2 className="text-lg font-extrabold">Features in your plan</h2>
        {info.features.map(([k, label, on]) => (
          <div key={k} className="flex items-center gap-3 border-t py-2.5 text-sm first-of-type:border-0">
            <span className="font-medium">{label}</span>
            <Badge tone={on ? 'success' : 'neutral'} className="ml-auto">{on ? 'On' : 'Off'}</Badge>
          </div>
        ))}
        <div className={info.blocked || info.limited ? 'rounded-2xl bg-danger-soft px-4 py-3 text-sm font-semibold text-danger' : info.warning ? 'rounded-2xl bg-warning-soft px-4 py-3 text-sm font-semibold text-warning' : 'rounded-2xl bg-success-soft px-4 py-3 text-sm font-semibold text-success'}>
          {info.blocked || info.limited || info.warning || (info.trial ? `Free trial · ${info.days_left} days left (till ${info.valid_until})` : info.valid_until ? `Plan valid till ${info.valid_until} · ${info.days_left} days left` : info.key_applied ? 'Plan: no end date' : 'Basic software')}
        </div>
        {info.edition && <p className="text-sm">Business type: <b className="capitalize">{info.edition === 'retail' ? 'Shop' : info.edition}</b> <span className="text-muted-foreground">(set by your plan)</span></p>}
        {!info.key_applied && <p className="mt-1 text-xs text-muted-foreground">No key yet: only the basic software runs (billing, tables and KOT, menu, customers, reports, printing, backups). HoReCa One support switches on the rest with a key.</p>}
      </Card>
      <Card className="flex min-w-0 flex-[1_1_340px] flex-col gap-3 p-6">
        <h2 className="text-lg font-extrabold">Feature key</h2>
        <p className="text-sm">Business ID: <b className="num select-all">{info.business_id || '—'}</b> <span className="text-muted-foreground">(owner's mobile)</span></p>
        <p className="text-xs text-muted-foreground">HoReCa One support makes the key for this Business ID; with Cloud sync on it arrives by itself within 2 minutes. It works on any PC of this business. On a new PC, restore your backup: the features come back with it, or enter the same key again.</p>
        <Button variant="secondary" disabled={role !== 'owner' || checking} onClick={checkNow}>{checking ? 'Checking…' : 'Check for a new key'}</Button>
        {check && <p className={check.ok ? 'text-sm font-semibold text-success' : 'text-sm font-semibold text-danger'}>{check.text}</p>}
        <Field label="Plan code or feature key"><Input value={key} onChange={(e) => setKey(e.target.value)} placeholder="7K4M-Q2XP-9WRT or SETU-…" /></Field>
        {key.trim() !== '' && !/^SETU-/i.test(key.trim()) && key.replace(/[^a-z0-9]/gi, '').length !== 12 && <p className="text-xs font-semibold text-danger">Enter the 12-letter plan code (like 7K4M-Q2XP-9WRT) or paste the long key that starts with SETU-. Both come from HoReCa One support.</p>}
        <Button disabled={role !== 'owner' || key.trim().length < 20} onClick={apply}>Apply key</Button>
        {role !== 'owner' && <p className="text-xs text-muted-foreground">Only the owner can apply a key.</p>}
      </Card>
      <Card className="flex min-w-0 flex-[1_1_100%] flex-col gap-3 p-6">
        <h2 className="text-lg font-extrabold">Renew or upgrade your plan</h2>
        <HelpBlock />
      </Card>
    </div>
  )
}

/** Checks for a new version and installs it over this one. Bills, menu and settings stay. */
export function Updates({ role, notify }: { role: string; notify: (m: string) => void }) {
  const [u, setU] = useState<UpdateInfo | null>(null)
  const [busy, setBusy] = useState(false)
  const check = async () => {
    setBusy(true)
    try { setU(await v3.checkUpdate()) } catch (err) { notify(String(err)) } finally { setBusy(false) }
  }
  useEffect(() => { check() }, []) // eslint-disable-line react-hooks/exhaustive-deps
  const install = async () => {
    if (!u?.url) return
    setBusy(true)
    notify('Downloading the update… the app will close and restart by itself.')
    try { await v3.installUpdate(u.url) } catch (err) { notify(String(err)); setBusy(false) }
  }
  return (
    <Card className="flex max-w-[560px] flex-col gap-3 p-6">
      <h2 className="text-lg font-extrabold">Software update</h2>
      <p className="text-sm">This PC: <b>HoReCa One v{APP_VERSION}</b></p>
      {u && (u.available
        ? <p className="rounded-xl bg-primary-soft px-3 py-2 text-sm text-primary-soft-foreground">New version <b>v{u.latest}</b> is ready.</p>
        : <p className="rounded-xl bg-success-soft px-3 py-2 text-sm text-success">You have the latest version.</p>)}
      {u?.available && u.notes && <pre className="max-h-40 overflow-y-auto rounded-xl bg-muted p-3 text-xs whitespace-pre-wrap">{u.notes}</pre>}
      <div className="flex gap-2">
        <Button variant="secondary" disabled={busy} onClick={check}>Check again</Button>
        {u?.available && <Button className="flex-1" disabled={busy || role !== 'owner'} onClick={install}>Install v{u.latest}</Button>}
      </div>
      <p className="text-xs text-muted-foreground">The new version installs over this one. Nothing to uninstall; bills, menu, customers and settings stay. Take a backup first if you like.</p>
      <div className="mt-2 flex flex-col gap-2 rounded-2xl bg-muted p-4">
        <p className="text-sm font-bold">Update from a setup file</p>
        <p className="text-xs text-muted-foreground">Got HoReCa-One-Setup-x.y.z.exe on a pen drive or WhatsApp? Choose it here; it installs over this version and keeps all data.</p>
        <Button variant="secondary" disabled={busy || role !== 'owner'} onClick={async () => {
          try {
            const path = await pickFile({ title: 'Choose the HoReCa One setup file', filters: [{ name: 'HoReCa One setup', extensions: ['exe'] }] })
            if (!path) return
            setBusy(true)
            notify('Installing… the app will close and open again by itself.')
            await v3.installUpdateFile(path)
          } catch (err) { notify(String(err).replace(/^Error: /, '')); setBusy(false) }
        }}><FolderOpen className="size-4" aria-hidden /> Choose setup file (.exe)</Button>
      </div>
      {role !== 'owner' && <p className="text-xs text-muted-foreground">Only the owner can install updates.</p>}
    </Card>
  )
}

// ================================================================ cloud sync

const ago = (iso: string) => {
  if (!iso) return 'never'
  const m = Math.round((Date.now() - new Date(iso).getTime()) / 60000)
  return m < 1 ? 'just now' : m < 60 ? `${m} min ago` : new Date(iso).toLocaleString('en-IN', { day: '2-digit', month: 'short', hour: 'numeric', minute: '2-digit' })
}

/** HoReCa One cloud: bills go up every few minutes (hotel code + sync key from HoReCa One support / Super Admin). */
export function CloudSync({ role, notify }: { role: string; notify: (m: string) => void }) {
  const [st, setSt] = useState<CloudStatus | null>(null)
  const [f, setF] = useState({ url: '', hotel: '', key: '', on: true, every: '2' })
  const [busy, setBusy] = useState(false)
  const load = useCallback(() => v3.cloudStatus().then((s) => { setSt(s); return s }), [])
  useEffect(() => {
    load().then((s) => setF({ url: s.url, hotel: s.hotel, key: '', on: s.on || !s.configured, every: String(s.every_min) })).catch((e) => notify(String(e)))
    const t = setInterval(() => { load().catch(() => {}) }, 10000)
    return () => clearInterval(t)
  }, [load, notify])
  const owner = role === 'owner'
  const [pw, setPw] = useState('')
  const [npw, setNpw] = useState<{ a: string; b: string } | null>(null)
  const [choose, setChoose] = useState<{ code: string; name: string }[]>([])
  const connect = async (pick?: string) => {
    setChoose([])
    if (!f.hotel || !pw) return
    if (npw && (npw.a.length < 6 || npw.a !== npw.b)) return notify(npw.a.length < 6 ? 'The new password needs at least 6 characters' : 'The two new passwords do not match')
    setBusy(true)
    try {
      const r = await v3.cloudLink(f.url, pick ?? f.hotel, pw, npw?.a ?? '')
      setPw('')
      setNpw(null)
      setF({ ...f, hotel: r.hotel, on: true })
      notify(`Connected to ${r.name || r.hotel}. Bills now go to the cloud by themselves.`)
      v3.cloudSyncNow().catch(() => {})
    } catch (err) {
      const m = String(err).replace(/^Error: /, '')
      if (chooseHotels(m).length) setChoose(chooseHotels(m))
      else if (m.startsWith('MUST_CHANGE_PASSWORD')) { setNpw({ a: '', b: '' }); notify('Choose your own password to finish connecting') }
      else notify(m)
    } finally {
      setBusy(false)
      load()
    }
  }
  const save = async (f: { url: string; hotel: string; key: string; on: boolean; every: string }) => {
    try {
      await v3.cloudSave(f.url, f.hotel, f.key, f.on, Number(f.every) || 2)
      setF({ ...f, key: '' })
      if (!f.on) notify('Cloud sync turned off')
      else {
        // check at once with the cloud: a wrong Hotel ID, sync key or a hotel not on the cloud shows here
        try { notify(await v3.cloudTest()) } catch (err) { notify(`Saved, but not connected: ${String(err).replace(/^Error: /, '')}`) }
      }
      load()
    } catch (err) {
      notify(String(err))
    }
  }
  const run = async (what: 'test' | 'sync') => {
    setBusy(true)
    try {
      if (what === 'test') notify(await v3.cloudTest())
      else { const n = await v3.cloudSyncNow(); notify(n ? `${n} bills sent to the cloud` : 'Connected · everything is already in the cloud') }
    } catch (err) {
      notify(String(err))
    } finally {
      setBusy(false)
      load()
    }
  }
  if (!st) return null
  const healthy = st.configured && st.on && !st.last_error && !!st.last_ok
  return (
    <div className="flex flex-wrap items-start gap-5">
      <Card className="flex min-w-0 flex-[1_1_360px] flex-col gap-3 p-6">
        <h2 className="text-lg font-extrabold">Cloud sync</h2>
        <div className={cn('rounded-2xl px-4 py-3 text-sm', !st.configured || !st.on ? 'bg-muted' : healthy ? 'bg-success-soft text-success' : 'bg-warning-soft text-warning')}>
          <p className="font-bold">{!st.configured ? 'Not connected' : !st.on ? 'Turned off' : healthy ? 'Connected' : st.last_error ? 'Not connected' : 'Checking the connection…'}</p>
          {st.configured && <p>Last sent: {ago(st.last_ok)} · Waiting: {st.pending} bills · Sent so far: {st.sent_total}</p>}
          {st.last_error && <p className="mt-1 font-semibold">{st.last_error}</p>}
        </div>
        <p className="text-xs text-muted-foreground">Bills, edits and cancellations go to the HoReCa One cloud every few minutes. Without internet they wait on this PC and go later; billing never stops. The owner sees them on the phone and on the cloud dashboard.</p>
        <div className="flex gap-2">
          <Button variant="secondary" disabled={busy || !st.configured} onClick={() => run('test')}>Test connection</Button>
          <Button className="flex-1" disabled={busy || !st.configured} onClick={() => run('sync')}>Sync now</Button>
        </div>
      </Card>
      <Card className="flex min-w-0 flex-[1_1_360px] flex-col gap-3 p-6">
        <h2 className="text-lg font-extrabold">{st.configured ? 'Cloud account' : 'Connect to cloud'}</h2>
        <p className="text-xs text-muted-foreground">Enter the Hotel ID (or the owner's mobile number) and the owner password of the HoReCa One cloud. The sync key and your plan come by themselves; sync starts at once.</p>
        <Field label="Hotel ID or owner mobile"><Input disabled={!owner} value={f.hotel} onChange={(e) => setF({ ...f, hotel: e.target.value.toUpperCase().replace(/[^A-Z0-9+ -]/g, '') })} placeholder="e.g. SHUBH123 or 98765 43210" /></Field>
        <Field label="Owner password (cloud)"><Input disabled={!owner} type="password" value={pw} onChange={(e) => setPw(e.target.value)} onKeyDown={(e) => { if (e.key === 'Enter') connect() }} placeholder="Not saved on this PC" /></Field>
        {choose.length > 0 && (
          <div className="flex flex-col gap-2 rounded-2xl bg-muted p-3">
            <p className="text-sm font-semibold">This mobile number has more than one business. Choose one:</p>
            <div className="flex flex-wrap gap-2">{choose.map((h) => <Button key={h.code} variant="secondary" size="sm" onClick={() => { setF({ ...f, hotel: h.code }); connect(h.code) }}>{h.name || h.code} · {h.code}</Button>)}</div>
          </div>
        )}
        {npw && (
          <div className="flex flex-col gap-2 rounded-2xl bg-warning-soft p-3">
            <p className="text-sm font-semibold text-warning">The password from support is temporary. Choose your own (at least 6 characters):</p>
            <Input type="password" placeholder="New password" value={npw.a} onChange={(e) => setNpw({ ...npw, a: e.target.value })} />
            <Input type="password" placeholder="New password again" value={npw.b} onChange={(e) => setNpw({ ...npw, b: e.target.value })} onKeyDown={(e) => { if (e.key === 'Enter') connect() }} />
          </div>
        )}
        <Button size="lg" disabled={!owner || busy || !f.hotel || !pw} onClick={() => connect()}>{busy ? 'Connecting…' : st.configured ? 'Reconnect' : 'Connect'}</Button>
        {st.configured && <Toggle checked={f.on} onChange={(v) => { const n = { ...f, on: v }; setF(n); save(n) }} label="Sync to cloud" hint="Turn off to keep everything only on this PC" />}
        <details className="text-sm">
          <summary className="cursor-pointer text-muted-foreground">Advanced</summary>
          <div className="mt-3 flex flex-col gap-3">
            <Field label="Send every (minutes)"><Input disabled={!owner} inputMode="numeric" value={f.every} onChange={(e) => setF({ ...f, every: e.target.value.replace(/\D/g, '').slice(0, 2) })} /></Field>
            <Field label="Sync key (only if support gives one)"><Input disabled={!owner} type="password" value={f.key} onChange={(e) => setF({ ...f, key: e.target.value.trim() })} placeholder={st.configured ? '•••••••• saved' : ''} /></Field>
            <Field label="Cloud address"><Input disabled={!owner} value={f.url} onChange={(e) => setF({ ...f, url: e.target.value })} placeholder="HoReCa One cloud" /></Field>
            <Button variant="secondary" disabled={!owner} onClick={() => save(f)}>Save</Button>
          </div>
        </details>
        {!owner && <p className="text-xs text-muted-foreground">Only the owner can change the cloud account.</p>}
      </Card>
      {st.configured && <CloudFullBackup role={role} notify={notify} />}
    </div>
  )
}

/** The whole database on the cloud: newest copy, Back up now, Restore from cloud (new or repaired PC). */
function CloudFullBackup({ role, notify }: { role: string; notify: (m: string) => void }) {
  const [info, setInfo] = useState<CloudCopy | null>(null)
  const [err, setErr] = useState('')
  const [busy, setBusy] = useState('')
  const owner = role === 'owner'
  const load = useCallback(() => { setErr(''); v3.cloudFullInfo().then(setInfo).catch((e) => setErr(String(e).replace(/^Error: /, ''))) }, [])
  useEffect(() => { load() }, [load])
  const mb = (n: number) => `${(n / 1048576).toFixed(1)} MB`
  const backup = async () => {
    setBusy('backup')
    try { notify(await v3.cloudFullBackup()); load() } catch (e) { notify(String(e).replace(/^Error: /, '')) } finally { setBusy('') }
  }
  const restore = async () => {
    if (!info?.at) return
    if (!confirm(`Restore everything from the cloud backup of ${new Date(info.at).toLocaleString('en-IN')} (${info.bills} bills)?\n\nAll data on this PC will be replaced by that backup. A copy of the current data is saved first.`)) return
    setBusy('restore')
    try {
      const safety = await v3.cloudFullRestore()
      alert(`Data restored from the cloud.\n\nYour previous data was saved as:\n${safety}\n\nHoReCa One will now reload.`)
      window.location.reload()
    } catch (e) { notify(String(e).replace(/^Error: /, '')); setBusy('') }
  }
  return (
    <Card className="flex min-w-0 flex-[1_1_360px] flex-col gap-3 p-6">
      <h2 className="text-lg font-extrabold">Full backup on the cloud</h2>
      <div className={cn('rounded-2xl px-4 py-3 text-sm', info?.at ? 'bg-success-soft text-success' : 'bg-muted')}>
        {err ? <p className="font-semibold text-warning">{err}</p> : !info ? <p>Checking…</p> : info.at ? (
          <>
            <p className="font-bold">Newest copy: {new Date(info.at).toLocaleString('en-IN', { day: '2-digit', month: 'short', hour: 'numeric', minute: '2-digit' })}</p>
            <p>{info.bills} bills · {mb(info.size)}{info.version ? ` · HoReCa One ${info.version}` : ''}</p>
          </>
        ) : <p className="font-bold">No full backup yet. The first one goes today.</p>}
      </div>
      <p className="text-xs text-muted-foreground">Once a day the whole database (menu, stock, customers, staff, bills and settings) goes to the cloud. If this PC breaks, install HoReCa One on a new PC, connect the same Hotel ID and restore everything.</p>
      <div className="flex gap-2">
        <Button variant="secondary" disabled={!!busy || role === 'cashier'} onClick={backup}>{busy === 'backup' ? 'Sending…' : 'Back up now'}</Button>
        <Button className="flex-1" disabled={!!busy || !owner || !info?.at} onClick={restore}>{busy === 'restore' ? 'Restoring…' : 'Restore from cloud'}</Button>
      </div>
      {!owner && <p className="text-xs text-muted-foreground">Only the owner can restore data.</p>}
    </Card>
  )
}
