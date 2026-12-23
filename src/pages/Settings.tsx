import QRCode from 'qrcode'
import { Activity, BadgeCheck, Smartphone, ScrollText, Building2, CalendarRange, Cloud as CloudIcon, Download as DownloadIcon, FileSpreadsheet, HardDrive, MessageCircle, Plus, Printer, QrCode, RefreshCw, Trash2, Users as UsersIcon, Wifi } from 'lucide-react'
import { useCallback, useEffect, useState } from 'react'
import { Badge, Button, Card, Input, Segmented } from '../components/ui'
import { v2, v3, type Edition, type Role, type Settings as S, type TableView, type User, type WaMsg, type WaStatus } from '../lib/api'
import { cn } from '../lib/utils'
import { Field } from './Setup'
import { Backup, BillNumbering, CloudSync, Import, PlanFeatures, Printing, Toggle, Updates } from './SettingsMore'
import { loadPerms, useFeatures, type PermInfo } from '../lib/perms'
import { BusinessDetails, DocumentsCard, LogoCard } from './SettingsBusiness'
import { Logs, PrinterHealth } from './SettingsLogs'
import { PhoneApp } from './SettingsPhone'
import { AutoMessages } from './AutoMessages'

const SECTIONS = [
  { id: 'Printing', icon: Printer, color: 'var(--c-indigo)' },
  { id: 'WhatsApp', icon: MessageCircle, color: '#25D366' },
  { id: 'Backup', icon: HardDrive, color: 'var(--c-green)' },
  { id: 'Bulk upload', icon: FileSpreadsheet, color: 'var(--c-teal)' },
  { id: 'QR ordering', icon: QrCode, color: 'var(--c-blue)' },
  { id: 'Users & roles', icon: UsersIcon, color: 'var(--c-orange)' },
  { id: 'Business', icon: Building2, color: 'var(--c-pink)' },
  { id: 'Bill number & year', icon: CalendarRange, color: 'var(--c-purple)' },
  { id: 'Cloud sync', icon: CloudIcon, color: 'var(--c-blue)' },
  { id: 'Plan & features', icon: BadgeCheck, color: 'var(--c-teal)' },
  { id: 'Updates', icon: DownloadIcon, color: 'var(--c-blue)' },
  { id: 'Phone app', icon: Smartphone, color: 'var(--c-blue)' },
  { id: 'Printer health', icon: Activity, color: 'var(--c-green)' },
  { id: 'Logs', icon: ScrollText, color: 'var(--c-orange)' },
] as const
type Section = (typeof SECTIONS)[number]['id']

export function Settings({ settings, edition, role, notify, onSaved, onChanged, initial }: { settings: S; edition: Edition; role: string; notify: (m: string) => void; onSaved: () => void; onChanged: () => void; initial?: string }) {
  const has = useFeatures()
  const sections = SECTIONS.filter((s) => (s.id !== 'QR ordering' || (edition !== 'retail' && has('qr'))) && (s.id !== 'WhatsApp' || has('whatsapp')) && (s.id !== 'Logs' || role === 'owner' || role === 'manager') && (s.id !== 'Phone app' || edition !== 'retail'))
  const [sec, setSec] = useState<Section>(SECTIONS.some((x) => x.id === initial) ? (initial as Section) : 'Printing')
  return (
    <div className="flex flex-col gap-5">
      <header className="animate-pop flex flex-wrap items-end gap-4">
        <h1 className="text-[34px] leading-tight font-extrabold tracking-[-0.035em]">Settings</h1>
      </header>
      <div className="flex flex-wrap items-start gap-5">
        <nav aria-label="Settings sections" className="flex w-full flex-row gap-1 overflow-x-auto rounded-3xl bg-card p-2 shadow-soft lg:w-[220px] lg:flex-col">
          {sections.map((x) => (
            <button key={x.id} onClick={() => setSec(x.id)} className={cn('flex shrink-0 cursor-pointer items-center gap-3 rounded-2xl px-3 py-2.5 text-left text-sm font-semibold transition-colors', sec === x.id ? 'bg-muted text-foreground' : 'text-muted-foreground hover:text-foreground')}>
              <span className="flex size-7 items-center justify-center rounded-lg text-white" style={{ background: x.color }}><x.icon className="size-4" aria-hidden /></span>
              {x.id}
            </button>
          ))}
        </nav>
        <div className="min-w-0 flex-1">
          {sec === 'Printing' && <Printing settings={settings} role={role} notify={notify} onSaved={onSaved} />}
          {sec === 'WhatsApp' && <WhatsApp settings={settings} role={role} notify={notify} onSaved={onSaved} />}
          {sec === 'WhatsApp' && <AutoMessages edition={edition} notify={notify} />}
          {sec === 'Backup' && <Backup role={role} notify={notify} />}
          {sec === 'Bulk upload' && <Import edition={edition} role={role} notify={notify} onChanged={onChanged} />}
          {sec === 'QR ordering' && <QrOrdering notify={notify} settings={settings} onSaved={onSaved} />}
          {sec === 'Users & roles' && <Users role={role} notify={notify} />}
          {sec === 'Business' && <Business settings={settings} edition={edition} role={role} notify={notify} onSaved={onSaved} />}
          {sec === 'Cloud sync' && <CloudSync role={role} notify={notify} />}
          {sec === 'Plan & features' && <PlanFeatures role={role} notify={notify} />}
          {sec === 'Updates' && <Updates role={role} notify={notify} />}
          {sec === 'Phone app' && <PhoneApp role={role} notify={notify} />}
          {sec === 'Printer health' && <PrinterHealth settings={settings} role={role} notify={notify} onSaved={onSaved} />}
          {sec === 'Logs' && <Logs role={role} notify={notify} />}
          {sec === 'Bill number & year' && <BillNumbering settings={settings} role={role} notify={notify} onSaved={onSaved} />}
        </div>
      </div>
    </div>
  )
}

const to12 = (t: string) => { const [h, m] = t.split(':').map(Number); return { h: ((h + 11) % 12) + 1, m: m || 0, pm: h >= 12 } }
const fmt12 = (t: string) => { const x = to12(t); return `${x.h}:${String(x.m).padStart(2, '0')} ${x.pm ? 'PM' : 'AM'}` }

/** Time in 12-hour form (hour, minute, AM / PM); stored as HH:MM. */
function TimeAmPm({ value, onChange }: { value: string; onChange: (t: string) => void }) {
  const { h, m, pm } = to12(value || '22:00')
  const out = (hh: number, mm: number, p: boolean) => onChange(`${String((hh % 12) + (p ? 12 : 0)).padStart(2, '0')}:${String(mm).padStart(2, '0')}`)
  const sel = 'h-9 cursor-pointer rounded-xl bg-muted px-2 text-sm font-semibold'
  return (
    <span className="flex items-center gap-1.5">
      <select aria-label="Hour" className={sel} value={h} onChange={(e) => out(Number(e.target.value), m, pm)}>{Array.from({ length: 12 }, (_, i) => i + 1).map((x) => <option key={x} value={x}>{x}</option>)}</select>
      <span>:</span>
      <select aria-label="Minute" className={sel} value={m} onChange={(e) => out(h, Number(e.target.value), pm)}>{Array.from({ length: 12 }, (_, i) => i * 5).map((x) => <option key={x} value={x}>{String(x).padStart(2, '0')}</option>)}</select>
      <Segmented options={['AM', 'PM'] as const} value={pm ? 'PM' : 'AM'} onChange={(v) => out(h, m, v === 'PM')} className="min-w-[110px]" />
    </span>
  )
}

function AutoDayBook({ settings, role, notify, onSaved }: { settings: S; role: string; notify: (m: string) => void; onSaved: () => void }) {
  const [on, setOn] = useState(settings.wa_daybook_auto === '1')
  const [time, setTime] = useState(settings.wa_daybook_time || '22:00')
  const save = async (o: boolean, t: string) => {
    await v2.saveSettingsAny({ wa_daybook_auto: o ? '1' : '0', wa_daybook_time: t })
    notify(o ? `Day Book will go to the owner's WhatsApp every day at ${fmt12(t)}` : 'Automatic Day Book switched off')
    onSaved()
  }
  return (
    <div className="flex flex-col gap-2 border-t pt-4">
      <Toggle checked={on} onChange={(v) => { if (role === 'cashier') return; setOn(v); save(v, time) }} label="Send Day Book to owner every day" hint="Sales, payments, expenses and cash in hand, on the owner's login mobile" />
      {on && (
        <div className="flex flex-wrap items-center gap-2 pl-[52px] text-sm font-semibold">At <TimeAmPm value={time} onChange={(t) => { setTime(t); save(true, t) }} /></div>
      )}
    </div>
  )
}

function WhatsApp({ settings, role, notify, onSaved }: { settings: S; role: string; notify: (m: string) => void; onSaved: () => void }) {
  const [st, setSt] = useState<WaStatus | null>(null)
  const [qrImg, setQrImg] = useState('')
  const [msgs, setMsgs] = useState<WaMsg[]>([])
  const [kitchen, setKitchen] = useState((settings.wa_kitchen ?? '').replace(/^91/, ''))
  const [test, setTest] = useState('')

  const refresh = useCallback(async () => {
    try {
      const s = await v2.waStatus()
      setSt(s)
      setQrImg(s.qr ? await QRCode.toDataURL(s.qr, { margin: 1, width: 260 }) : '')
      setMsgs(await v2.waRecent(30))
    } catch (err) {
      notify(String(err))
    }
  }, [notify])
  useEffect(() => {
    refresh()
    const t = setInterval(refresh, 2500)
    return () => clearInterval(t)
  }, [refresh])

  const saveKitchen = async () => {
    await v2.saveSettingsAny({ wa_kitchen: kitchen ? `91${kitchen}` : '' })
    notify(kitchen ? 'Kitchen WhatsApp number saved' : 'Kitchen WhatsApp switched off')
    onSaved()
  }
  const state = st?.state ?? 'off'
  const stateText = { off: 'Off', connecting: 'Connecting…', qr: 'Scan the QR code', open: 'Connected', logged_out: 'Logged out — scan again', error: 'Error' }[state]

  return (
    <div className="flex flex-wrap items-start gap-5">
      <Card className="flex min-w-0 flex-[1_1_360px] max-w-[460px] flex-col gap-4 p-6">
        <div className="flex items-center gap-3">
          <span className="flex size-10 items-center justify-center rounded-xl bg-[#25D366] text-white"><MessageCircle className="size-5" aria-hidden /></span>
          <div>
            <h2 className="text-lg font-extrabold">WhatsApp</h2>
            <p className="text-sm text-muted-foreground">KOTs, final bills and the Day Book</p>
          </div>
          <Badge tone={state === 'open' ? 'success' : state === 'off' ? 'neutral' : 'warning'} className="ml-auto">{stateText}</Badge>
        </div>
        {st && !st.available && <p className="rounded-xl bg-warning-soft p-3 text-sm font-medium text-warning">The WhatsApp engine is not installed on this PC. Reinstall HoReCa One with the full installer.</p>}
        {state === 'open' && <p className="text-sm">Linked number: <b>+{st?.me}</b></p>}
        {state === 'qr' && qrImg && (
          <div className="flex flex-col items-center gap-3 rounded-2xl bg-muted p-4">
            <img src={qrImg} alt="WhatsApp link QR code" className="size-[240px] rounded-xl bg-white p-2" />
            <ol className="list-decimal pl-5 text-sm text-muted-foreground">
              <li>Open WhatsApp on the business phone</li>
              <li>Settings → Linked devices → Link a device</li>
              <li>Scan this code</li>
            </ol>
          </div>
        )}
        {state === 'connecting' && <p className="text-sm text-muted-foreground">Connecting to WhatsApp. This needs internet; messages wait in the queue until then.{st?.error ? ` (${st.error})` : ''}</p>}
        <div className="flex flex-wrap gap-2">
          {state === 'off' || !st?.running ? (
            <Button onClick={async () => { await v2.waStart(); refresh() }} disabled={!st?.available}>Link WhatsApp</Button>
          ) : (
            <Button variant="secondary" onClick={async () => { await v2.waStop(); refresh() }}>Turn off</Button>
          )}
          {state === 'open' && role === 'owner' && <Button variant="secondary" onClick={async () => { if (confirm('Unlink this WhatsApp number?')) { await v2.waLogout(); refresh() } }}>Unlink number</Button>}
        </div>
        <p className="rounded-xl bg-muted p-3 text-xs text-muted-foreground">Uses the same method as WhatsApp Web (unofficial). Send only to customers who gave their number; WhatsApp can restrict numbers that send spam.</p>
        <div className="flex flex-col gap-2 border-t pt-4">
          <Field label="Kitchen WhatsApp number (KOTs go here)"><Input value={kitchen} inputMode="numeric" placeholder="10-digit mobile" onChange={(e) => setKitchen(e.target.value.replace(/\D/g, '').slice(0, 10))} /></Field>
          <Button variant="secondary" onClick={saveKitchen}>Save kitchen number</Button>
        </div>
        <AutoDayBook settings={settings} role={role} notify={notify} onSaved={onSaved} />
        <div className="flex gap-2 border-t pt-4">
          <Input aria-label="Test number" value={test} inputMode="numeric" placeholder="Send a test to…" onChange={(e) => setTest(e.target.value.replace(/\D/g, '').slice(0, 10))} />
          <Button variant="secondary" disabled={test.length !== 10} onClick={async () => { try { await v2.waTest(test); notify('Test message queued') } catch (err) { notify(String(err)) } }}>Send test</Button>
        </div>
      </Card>
      <Card className="min-w-0 flex-[999_1_480px] p-6">
        <div className="mb-3 flex items-center"><h2 className="text-lg font-extrabold">Message log</h2><Button variant="ghost" size="sm" className="ml-auto" onClick={refresh}><RefreshCw className="size-4" aria-hidden /> Refresh</Button></div>
        {msgs.length === 0 && <p className="text-sm text-muted-foreground">No messages yet.</p>}
        {msgs.map((m) => (
          <div key={m.id} className="flex items-start gap-3 border-t py-3 text-sm first:border-0">
            <Badge tone={m.status === 'sent' ? 'success' : m.status === 'failed' ? 'danger' : 'warning'} className="mt-0.5 capitalize">{m.status}</Badge>
            <div className="min-w-0 flex-1">
              <p className="font-semibold">{m.kind.toUpperCase()} → +{m.to_number}</p>
              <p className="line-clamp-2 whitespace-pre-line text-muted-foreground">{m.body.split("\n").filter((l) => l.trim()).slice(0, 3).join("\n")}</p>
              {m.last_error && <p className="text-xs text-danger">{m.last_error}</p>}
            </div>
            {m.status === 'failed' && <Button size="sm" variant="secondary" onClick={async () => { await v2.waRetry(m.id); refresh() }}>Retry</Button>}
          </div>
        ))}
      </Card>
    </div>
  )
}

function QrOrdering({ notify, settings, onSaved }: { notify: (m: string) => void; settings: S; onSaved: () => void }) {
  const [lan, setLan] = useState<{ ip: string | null; port: number; running: boolean } | null>(null)
  const [tables, setTables] = useState<TableView[]>([])
  const [imgs, setImgs] = useState<Record<number, string>>({})
  const [links, setLinks] = useState<Record<number, string>>({})
  const [nt, setNt] = useState({ name: '', area: 'Ground', seats: '4' })
  const load = useCallback(async () => {
    const [l, t, cloud] = await Promise.all([v2.lanInfo(), v2.listTables(), v3.qrLinks().catch(() => ({} as Record<number, string>))])
    setLan(l)
    setTables(t)
    setLinks(cloud)
    const out: Record<number, string> = {}
    for (const tb of t) {
      // the cloud link works on the guest's own mobile data; otherwise the shop Wi-Fi link
      const link = cloud[tb.id] ?? (l.ip ? `http://${l.ip}:${l.port}/t/${tb.qr_token}` : '')
      if (link) out[tb.id] = await QRCode.toDataURL(link, { margin: 1, width: 220 })
    }
    setImgs(out)
  }, [])
  useEffect(() => { load().catch((e) => notify(String(e))) }, [load, notify])
  const base = lan?.ip ? `http://${lan.ip}:${lan.port}` : ''
  return (
    <div className="flex flex-col gap-5">
      <Card className="flex flex-wrap items-center gap-4 p-6">
        <span className="flex size-10 items-center justify-center rounded-xl bg-[var(--c-blue)] text-white"><Wifi className="size-5" aria-hidden /></span>
        <div className="min-w-0 flex-1">
          <h2 className="text-lg font-extrabold">QR ordering on your Wi-Fi</h2>
          <p className="text-sm text-muted-foreground">
            {lan?.running ? <>Guests connected to the shop Wi-Fi scan the table QR and order from their phone. No internet needed. Server: <b className="text-foreground">{base || 'no network found'}</b></> : 'Starting…'}
          </p>
          <div className="mt-3 max-w-[520px]">
            <Toggle checked={settings.qr_on !== '0'} onChange={async (v) => { await v2.saveSettingsAny({ qr_on: v ? '1' : '0' }); onSaved(); notify(v ? 'QR ordering is on' : 'QR ordering is off: guests see "ask your waiter"') }} label="QR ordering on" hint="Turn off when the kitchen is closed or busy. Guests can still see what they ordered." />
          </div>
          <div className="max-w-[520px]">
            <Toggle checked={settings.qr_cloud !== '0'} onChange={async (v) => { await v2.saveSettingsAny({ qr_cloud: v ? '1' : '0' }); onSaved(); notify(v ? 'QR codes now work on the guest\'s own internet (print them again)' : 'QR codes work on the shop Wi-Fi only (print them again)'); load().catch(() => {}) }} label="Guests order on their own internet" hint={Object.keys(links).length ? 'On: QR codes open the HoReCa One cloud, so mobile data works. New orders reach this PC in about 10 seconds.' : 'Needs Settings → Cloud sync to be connected. Until then QR codes work on the shop Wi-Fi.'} />
          </div>
          <p className="mt-1 text-xs text-muted-foreground">Guests also get Call waiter, Water and Bill please buttons; requests pop up on every screen. After changing how guests order, print the table QR codes again.</p>
          <p className="mt-1 text-xs text-muted-foreground">On first start Windows may ask to allow HoReCa One on private networks: choose Allow. Keep this PC's IP fixed in the router so printed QR codes keep working. Ordering over mobile data (cloud) comes with HoReCa One Cloud.</p>
        </div>
        <Button variant="secondary" onClick={() => window.print()}><Printer className="size-4" aria-hidden /> Print QR cards</Button>
      </Card>
      <div className="grid grid-cols-[repeat(auto-fill,minmax(200px,1fr))] gap-4">
        {tables.map((t) => (
          <Card key={t.id} className="flex flex-col items-center gap-2 p-5 text-center print:break-inside-avoid print:shadow-none">
            <b className="text-xl">Table {t.name}</b>
            {imgs[t.id] ? <img src={imgs[t.id]} alt={`QR code for table ${t.name}`} className="size-[160px]" /> : <div className="size-[160px] rounded-xl bg-muted" />}
            <span className="text-xs text-muted-foreground">Scan to see the menu and order</span>
          </Card>
        ))}
        <Card className="flex flex-col gap-2 p-5 print:hidden">
          <b>Add table</b>
          <Input aria-label="Table name" placeholder="Name, e.g. T9" value={nt.name} onChange={(e) => setNt({ ...nt, name: e.target.value })} />
          <Input aria-label="Area" placeholder="Area" value={nt.area} onChange={(e) => setNt({ ...nt, area: e.target.value })} />
          <Input aria-label="Seats" placeholder="Seats" inputMode="numeric" value={nt.seats} onChange={(e) => setNt({ ...nt, seats: e.target.value.replace(/\D/g, '') })} />
          <Button onClick={async () => { try { await v2.addTable(nt.name, nt.area, Number(nt.seats) || 4); setNt({ ...nt, name: '' }); load() } catch (err) { notify(String(err)) } }} disabled={!nt.name.trim()}><Plus className="size-4" aria-hidden /> Add</Button>
        </Card>
      </div>
    </div>
  )
}

function Users({ role, notify }: { role: string; notify: (m: string) => void }) {
  const [users, setUsers] = useState<User[]>([])
  const [f, setF] = useState({ name: '', phone: '', role: 'cashier' as Role, pin: '' })
  const load = useCallback(() => v2.listUsers().then(setUsers).catch((e) => notify(String(e))), [notify])
  useEffect(() => { load() }, [load])
  const owner = role === 'owner'
  return (
    <div className="flex flex-wrap items-start gap-5">
      <Card className="min-w-0 flex-[999_1_480px] p-4">
        <table className="w-full text-sm">
          <thead><tr className="bg-muted text-left text-xs text-muted-foreground"><th className="px-3 py-2.5">Name</th><th className="px-3">Mobile (login ID)</th><th className="px-3">Role</th><th /></tr></thead>
          <tbody>
            {users.map((u) => (
              <tr key={u.id} className="border-t">
                <td className="px-3 py-3 font-semibold">{u.name}</td>
                <td className="num px-3">{u.phone}</td>
                <td className="px-3 capitalize"><Badge tone={u.role === 'owner' ? 'primary' : 'neutral'}>{u.role}</Badge></td>
                <td className="px-3 text-right">{owner && <Button variant="ghost" size="icon" aria-label={`Remove ${u.name}`} onClick={async () => { if (confirm(`Remove ${u.name}?`)) { try { await v2.removeUser(u.id); load() } catch (err) { notify(String(err)) } } }}><Trash2 className="size-4" /></Button>}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </Card>
      <Card className={cn('flex min-w-0 flex-[1_1_320px] max-w-[400px] flex-col gap-3 p-6', !owner && 'opacity-60')}>
        <h2 className="text-lg font-extrabold">Add staff login</h2>
        <Field label="Name"><Input value={f.name} disabled={!owner} onChange={(e) => setF({ ...f, name: e.target.value })} /></Field>
        <Field label="Mobile (login ID)"><Input value={f.phone} disabled={!owner} inputMode="numeric" onChange={(e) => setF({ ...f, phone: e.target.value.replace(/\D/g, '').slice(0, 10) })} /></Field>
        <Field label="PIN (4–6 digits)"><Input type="password" value={f.pin} disabled={!owner} inputMode="numeric" onChange={(e) => setF({ ...f, pin: e.target.value.replace(/\D/g, '').slice(0, 6) })} /></Field>
        <span className="text-[13px] font-semibold text-muted-foreground">Role</span>
        <div className="grid grid-cols-2 gap-2">
          {(['waiter', 'cashier', 'manager', 'owner'] as Role[]).map((r) => (
            <button key={r} disabled={!owner} onClick={() => setF({ ...f, role: r })} className={cn('h-10 cursor-pointer rounded-xl text-sm font-semibold capitalize', f.role === r ? 'bg-foreground text-background' : 'bg-muted text-muted-foreground')}>{r}</button>
          ))}
        </div>
        <p className="text-xs text-muted-foreground">What each role can do is set in the table below. The owner can do everything.</p>
        <Button disabled={!owner} onClick={async () => { try { await v2.addUser(f.phone, f.name, f.role, f.pin); notify(`${f.name} can now sign in`); setF({ name: '', phone: '', role: 'cashier', pin: '' }); load() } catch (err) { notify(String(err)) } }}>Add user</Button>
        {!owner && <p className="text-xs text-muted-foreground">Only the owner can add users.</p>}
      </Card>
      <RolePermissions owner={owner} notify={notify} />
    </div>
  )
}

const ROLE_COLS = ['manager', 'cashier', 'waiter'] as const

/** Owner ticks what each role may do. Saved per role; the owner always has everything. */
function RolePermissions({ owner, notify }: { owner: boolean; notify: (m: string) => void }) {
  const [info, setInfo] = useState<PermInfo | null>(null)
  const [draft, setDraft] = useState<Record<string, string[]>>({})
  const [dirty, setDirty] = useState(false)
  useEffect(() => { loadPerms().then((i) => { if (i) { setInfo(i); setDraft(Object.fromEntries(i.roles)) } }) }, [])
  if (!info) return null
  const toggle = (role: string, perm: string) => {
    if (!owner) return
    setDraft((d) => ({ ...d, [role]: d[role]?.includes(perm) ? d[role].filter((p) => p !== perm) : [...(d[role] ?? []), perm] }))
    setDirty(true)
  }
  const save = async () => {
    try {
      for (const r of ROLE_COLS) await v3.setRolePerms(r, draft[r] ?? [])
      await loadPerms()
      setDirty(false)
      notify('Permissions saved. Staff see the change on their next screen.')
    } catch (err) {
      notify(String(err))
    }
  }
  return (
    <Card className="w-full p-5">
      <div className="mb-3 flex flex-wrap items-center gap-3">
        <div>
          <h2 className="text-lg font-extrabold">Roles and permissions</h2>
          <p className="text-xs text-muted-foreground">Tick what each role may do. The owner can always do everything.</p>
        </div>
        <Button className="ml-auto" disabled={!owner || !dirty} onClick={save}>Save permissions</Button>
      </div>
      <div className="overflow-x-auto">
        <table className="w-full min-w-[560px] text-sm">
          <thead><tr className="bg-muted text-left text-xs text-muted-foreground"><th className="px-3 py-2.5">Permission</th><th className="px-3 text-center">Owner</th>{ROLE_COLS.map((r) => <th key={r} className="px-3 text-center capitalize">{r}</th>)}</tr></thead>
          <tbody>
            {info.all.map(([key, label]) => (
              <tr key={key} className="border-t">
                <td className="px-3 py-2.5 font-medium">{label}</td>
                <td className="px-3 text-center"><input type="checkbox" checked disabled aria-label={`Owner: ${label}`} className="size-4 accent-[var(--c-blue)]" /></td>
                {ROLE_COLS.map((r) => (
                  <td key={r} className="px-3 text-center">
                    <input type="checkbox" aria-label={`${r}: ${label}`} disabled={!owner} checked={draft[r]?.includes(key) ?? false} onChange={() => toggle(r, key)} className="size-4 cursor-pointer accent-[var(--c-blue)]" />
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {!owner && <p className="mt-2 text-xs text-muted-foreground">Only the owner can change permissions.</p>}
    </Card>
  )
}

/** Loyalty points: earn a share of every bill (by mobile number), use them later as money off. */
function Loyalty({ settings, canEdit, notify, onSaved }: { settings: S; canEdit: boolean; notify: (m: string) => void; onSaved: () => void }) {
  const [f, setF] = useState({ on: settings.loyalty_on === '1', pct: settings.loyalty_pct ?? '2', min: settings.loyalty_min ?? '100' })
  const save = async () => {
    const pct = parseFloat(f.pct)
    if (!(pct > 0 && pct <= 50)) return notify('Points earned must be between 0.1% and 50% of the bill')
    try {
      await v2.saveSettingsAny({ loyalty_on: f.on ? '1' : '0', loyalty_pct: String(pct), loyalty_min: String(Math.max(0, Math.round(Number(f.min) || 0))) })
      notify(f.on ? 'Loyalty points are on' : 'Loyalty points are off')
      onSaved()
    } catch (err) {
      notify(String(err))
    }
  }
  const pct = parseFloat(f.pct) || 0
  return (
    <Card className="flex max-w-[420px] flex-1 flex-col gap-3 p-6">
      <h2 className="text-lg font-extrabold">Loyalty points</h2>
      <p className="text-xs text-muted-foreground">Customers with a mobile number earn points on every bill. 1 point = ₹1 off a later bill. A cancelled bill takes its points back.</p>
      <Toggle checked={f.on} onChange={(v) => setF({ ...f, on: v })} label="Loyalty points on" />
      <div className="grid grid-cols-2 gap-2">
        <Field label="Points earned (% of bill)"><Input value={f.pct} inputMode="decimal" onChange={(e) => setF({ ...f, pct: e.target.value.replace(/[^\d.]/g, '') })} /></Field>
        <Field label="Can use from (points)"><Input value={f.min} inputMode="numeric" onChange={(e) => setF({ ...f, min: e.target.value.replace(/\D/g, '') })} /></Field>
      </div>
      {pct > 0 && <p className="rounded-xl bg-muted px-3 py-2 text-[13px]">A ₹1,000 bill earns <b>{Math.floor(1000 * pct / 100)} points</b> (₹{Math.floor(1000 * pct / 100)} off later).</p>}
      <Button disabled={!canEdit} onClick={save}>Save loyalty</Button>
    </Card>
  )
}

function Business({ settings, edition, role, notify, onSaved }: { settings: S; edition: Edition; role: string; notify: (m: string) => void; onSaved: () => void }) {
  const [type, setType] = useState<Edition>(edition)
  const can = role !== 'cashier'
  const has = useFeatures()
  const [locked, setLocked] = useState(false)
  useEffect(() => { v3.licenceInfo().then((i) => setLocked(i.edition_locked)).catch(() => {}) }, [])
  return (
    <div className="flex flex-wrap items-start gap-5">
      <BusinessDetails settings={settings} canEdit={can} notify={notify} onSaved={onSaved} />
      <div className="flex w-full max-w-[420px] flex-col gap-5">
      <LogoCard settings={settings} canEdit={can} notify={notify} onSaved={onSaved} />
      <Card className="flex max-w-[420px] flex-1 flex-col gap-3 p-6">
        <h2 className="text-lg font-extrabold">Business type</h2>
        <p className="text-xs text-muted-foreground">Changing type keeps all bills, menu and customers. Going to Hotel adds Rooms; Restaurant adds Tables and KOT.</p>
        <div className="grid grid-cols-3 gap-2">
          {(['retail', 'restaurant', 'hotel'] as Edition[]).map((t) => (
            <button key={t} disabled={role !== 'owner' || locked} onClick={() => setType(t)} className={cn('h-11 cursor-pointer rounded-xl text-sm font-semibold capitalize', type === t ? 'bg-foreground text-background' : 'bg-muted text-muted-foreground')}>{t === 'retail' ? 'Shop' : t}</button>
          ))}
        </div>
        {locked && <p className="text-xs text-muted-foreground">The business type comes with your HoReCa One plan. To change it, contact HoReCa One support (92772 08955).</p>}
        <Button disabled={role !== 'owner' || locked || type === edition} onClick={async () => { try { await v3.setEdition(type); notify(`Business type changed to ${type}. Reloading…`); setTimeout(() => location.reload(), 900) } catch (err) { notify(String(err)) } }}>Change business type</Button>
        {role !== 'owner' && <p className="text-xs text-muted-foreground">Only the owner can change this.</p>}
      </Card>
      {has('loyalty') && <Loyalty settings={settings} canEdit={can} notify={notify} onSaved={onSaved} />}
      </div>
      <DocumentsCard canEdit={can} owner={role === 'owner'} notify={notify} />
    </div>
  )
}
