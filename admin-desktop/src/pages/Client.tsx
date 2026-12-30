import { ArrowLeft, Copy, Download, KeyRound, Lock, MessageCircle, MonitorSmartphone, Phone, Play, Pause, ShieldAlert, Trash2, Unlock, UserRound } from 'lucide-react'
import { useCallback, useEffect, useState, type ReactNode } from 'react'
import { AdminError, api, copy, download, openUrl, remoteDesktop, type ErrorRow, type PlanInfo, type Ticket } from '../lib/api'
import { useAdmin } from '../lib/store'
import { Badge, Button, Card, Input, Segmented } from '../components/ui'
import { Avatar, Bars, Choice, Dialog, Empty, Facts, Field, Strip, Textarea, Toggle } from '../components/kit'
import { ago, alertLine, appState, avatarColor, bdays, bills7, billsToday, d8, dt, idleDays, lastErr, licDays, newestVer, notUsing, offline, renewDue, state, telHref, verNum, waHref, DAY } from '../lib/hotels'
import { cn } from '../lib/utils'

const TABS = ['Overview', 'Plan & key', 'Licence', 'Remote support', 'Tickets', 'Errors', 'Controls', 'Activity'] as const
type Tab = (typeof TABS)[number]
const opId = () => 'o' + Date.now().toString(36) + Math.random().toString(36).slice(2, 10)

export function Client({ code, initialTab }: { code: string; initialTab?: string }) {
  const { hotel, go, hotels } = useAdmin()
  const h = hotel(code)
  const [tab, setTab] = useState<Tab>((TABS as readonly string[]).includes(initialTab || '') ? (initialTab as Tab) : 'Overview')
  const [label, tone] = appState(h)
  const al = alertLine(h)
  if (!hotels.some((x) => x.code === code)) return <Empty title="Client not found">It may have been deleted.</Empty>

  return (
    <>
      <button onClick={() => go('clients')} className="mb-4 flex cursor-pointer items-center gap-2 text-[13px] font-semibold text-muted-foreground hover:text-foreground">
        <ArrowLeft className="size-4" /> All clients
      </button>
      <div className="flex flex-wrap items-center gap-4 pb-5">
        <Avatar name={h.name} color={avatarColor(h.code)} size={60} />
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-2 text-[13px] font-semibold text-muted-foreground">
            <button className="cursor-pointer rounded-md bg-muted px-2 py-0.5 font-mono text-foreground" title="Copy Hotel ID" onClick={() => copy(h.code)}>{h.code}</button>
            <Badge tone={tone}>{label}</Badge>
            {offline(h) && <Badge tone="neutral">Offline client</Badge>}
          </div>
          <h1 className="truncate text-[26px] leading-tight font-extrabold tracking-tight md:text-[34px]">{h.name}</h1>
          <div className="text-sm text-muted-foreground">{h.owner || 'Owner —'}{h.phone ? ` · ${h.phone}` : ''}{h.email ? ` · ${h.email}` : ''}</div>
        </div>
        {h.phone && (
          <div className="flex w-full gap-2 md:w-auto">
            <Button variant="secondary" className="flex-1 md:flex-none" onClick={() => openUrl(telHref(h.phone))}><Phone className="size-4" /> Call</Button>
            <Button variant="secondary" className="flex-1 md:flex-none" onClick={() => openUrl(waHref(h.phone, `Hello ${h.owner || ''}, this is Aghanya Devanya Enterprises (HoReCa One).`))}><MessageCircle className="size-4" /> WhatsApp</Button>
          </div>
        )}
      </div>
      {al && <div className="pb-4"><Strip tone={al[0]}>{al[1]}</Strip></div>}
      <div className="-mx-4 mb-5 overflow-x-auto px-4 md:mx-0 md:px-0">
        <Segmented options={TABS} value={tab} onChange={setTab} className="min-w-[820px]" />
      </div>
      {tab === 'Overview' && <Overview code={code} newest={newestVer(hotels)} setTab={setTab} />}
      {tab === 'Plan & key' && <PlanKey code={code} />}
      {tab === 'Licence' && <Licence code={code} />}
      {tab === 'Remote support' && <Remote code={code} />}
      {tab === 'Tickets' && <ClientTickets code={code} />}
      {tab === 'Errors' && <Errors code={code} />}
      {tab === 'Controls' && <Controls code={code} />}
      {tab === 'Activity' && <ClientActivity code={code} />}
    </>
  )
}

// ---------------------------------------------------------------- overview

function Overview({ code, newest, setTab }: { code: string; newest: string; setTab: (t: Tab) => void }) {
  const { hotel } = useAdmin()
  const h = hotel(code)
  const d = licDays(h)
  const e = lastErr(h)
  const b = bdays(h)
  const days = [...Array(14)].map((_, i) => {
    const day = new Date(Date.now() + 330 * 60000 - (13 - i) * DAY).toISOString().slice(0, 10)
    return { label: day.slice(8), n: +b[day] || 0 }
  })
  return (
    <div className="grid gap-5 lg:grid-cols-[1fr_430px]">
      <Card className="p-6">
        <h2 className="pb-2 text-lg font-extrabold">Details</h2>
        <Facts
          rows={[
            ['Owner', `${h.owner || '—'}${h.phone ? ' · ' + h.phone : ''}`],
            ['Business type', h.btype || '—'],
            ['Licence', d === Infinity ? 'Lifetime' : d === null ? '—' : `${d8(Date.parse(h.lic || ''))} · ${d < 0 ? 'ended' : d + ' days left'}`, d === Infinity ? 'success' : d !== null && d <= 5 ? 'danger' : undefined],
            ['Cloud period', h.paid_until ? `${d8(h.paid_until)} · ${state(h)}` : '—'],
            ['Bills', `Today ${billsToday(h)} · 7 days ${bills7(h)} · all ${(+(h.ball || 0)).toLocaleString('en-IN')}`],
            ['Last bill', h.lastbill ? `${d8(Date.parse(h.lastbill))}${idleDays(h) ? ` · ${idleDays(h)} days ago` : ' · today'}` : 'None yet', notUsing(h) ? 'danger' : undefined],
            ['Errors', e ? `${+(h.errs || 0)} in 24 hours · ${e.kya} · ${ago(e.at)}` : 'None', +(h.errs || 0) ? 'danger' : undefined],
            ['Last sync', offline(h) ? 'Offline client (no internet)' : h.seen ? ago(h.seen) : 'Not yet'],
            ['Version', h.appv ? `v${h.appv}${verNum(h.appv) < verNum(newest) ? ` (newest v${newest})` : ''}` : '—', h.appv && verNum(h.appv) < verNum(newest) ? 'warning' : undefined],
            ['Install ID', h.iid ? <button className="cursor-pointer font-mono" onClick={() => copy(h.iid || '')}>{h.iid}</button> : '—'],
            ['Message showing', h.notice || 'No'],
            ['Joined', d8(h.created)],
          ]}
        />
      </Card>
      <div className="flex flex-col gap-5">
        <Card className="p-6">
          <h2 className="pb-4 text-lg font-extrabold">Bills — last 14 days</h2>
          <Bars data={days} height={140} />
        </Card>
        <Card className="grid grid-cols-2 gap-2 p-4">
          <Quick icon={<KeyRound className="size-4" />} label="Plan & key" onClick={() => setTab('Plan & key')} />
          <Quick icon={<KeyRound className="size-4" />} label="Renew licence" onClick={() => setTab('Licence')} />
          <Quick icon={<MonitorSmartphone className="size-4" />} label="Remote support" onClick={() => setTab('Remote support')} />
          <Quick icon={<MessageCircle className="size-4" />} label={`Tickets${h.tickets ? ` (${h.tickets})` : ''}`} onClick={() => setTab('Tickets')} />
          <Quick icon={<ShieldAlert className="size-4" />} label="Lock, message, password" onClick={() => setTab('Controls')} />
          <Quick icon={<Download className="size-4" />} label="Errors" onClick={() => setTab('Errors')} />
        </Card>
      </div>
    </div>
  )
}

function Quick({ icon, label, onClick }: { icon: ReactNode; label: string; onClick: () => void }) {
  return (
    <button onClick={onClick} className="flex cursor-pointer items-center gap-2 rounded-2xl bg-muted px-4 py-3 text-left text-sm font-semibold hover:brightness-95 dark:hover:brightness-125">
      <span className="text-primary">{icon}</span> {label}
    </button>
  )
}

// ---------------------------------------------------------------- plan key (HoReCa One features + business type)

function PlanKey({ code }: { code: string }) {
  const { hotel, run, notify } = useAdmin()
  const h = hotel(code)
  const [info, setInfo] = useState<PlanInfo | null>(null)
  const [edition, setEdition] = useState('restaurant')
  const [on, setOn] = useState<Set<string>>(new Set())
  const [business, setBusiness] = useState('')
  // how long the plan runs: days from today, or added after the current end; 0 = lifetime
  const [days, setDays] = useState(30)
  const [custom, setCustom] = useState(false)
  const [extend, setExtend] = useState(true)
  const load = useCallback(async () => {
    const d = await run(() => api<PlanInfo>('/api/admin/planKey', { code }))
    if (!d) return
    setInfo(d)
    const p = d.plan
    setEdition(p?.edition || (/hotel|resort|lodge/i.test(h.btype || '') ? 'hotel' : /retail|shop|store/i.test(h.btype || '') ? 'retail' : 'restaurant'))
    setOn(new Set(p?.features || []))
    setBusiness(p?.business || String(h.phone || '').replace(/\D/g, '').slice(-10))
  }, [code, run, h.btype, h.phone])
  useEffect(() => { load() }, [load])

  // while a key waits for the shop PC, look again every 20 seconds
  useEffect(() => {
    if (!info?.plan?.key || info.plan.report) return
    const t = setInterval(() => api<PlanInfo>('/api/admin/planKey', { code }).then(setInfo).catch(() => {}), 20000)
    return () => clearInterval(t)
  }, [info, code])

  if (!info) return <Card className="p-6 text-sm text-muted-foreground">Loading…</Card>
  const p = info.plan
  // the last day the shop PC may bill (India date, end of day)
  const istToday = Date.parse(new Date(Date.now() + 330 * 60000).toISOString().slice(0, 10))
  const curEnd = p?.until && p.until >= istToday ? Date.parse(new Date(p.until + 330 * 60000).toISOString().slice(0, 10)) : null
  const base = extend && curEnd ? curEnd + DAY : istToday
  const until = days > 0 ? base + (days - 1) * DAY + 12 * 3600e3 : null
  const save = () =>
    run(async () => {
      if (!/^[6-9]\d{9}$/.test(business)) throw new Error('Business ID: the owner\u2019s 10-digit mobile, as shown on the PC in Settings → Plan & features')
      if (days < 0 || (custom && !days)) throw new Error('Type the number of days')
      await api('/api/admin/planKey', { code, edition, features: [...on], business, ...(until ? { until } : { lifetime: true }) })
      notify('Key made and sent. The shop PC switches it on within 2 minutes (HoReCa One open, Cloud sync on).')
      await load()
    })
  const status = !p?.key ? null : p.report ? (p.report.ok ? ['success', `Applied on the shop PC ${ago(p.report.at)}`] : ['danger', `Not applied on the shop PC: ${p.report.error}`]) : p.pulled ? ['warning', `Reached the shop PC ${ago(p.pulled)} — applying…`] : ['warning', 'Waiting for the shop PC. HoReCa One must be open with Cloud sync on (Settings → Cloud sync). Or copy the key and paste it on the PC in Settings → Plan & features.']

  return (
    <div className="grid gap-5 lg:grid-cols-[1fr_430px]">
      <Card className="flex flex-col gap-5 p-6">
        <div>
          <h2 className="text-lg font-extrabold">Business type and features</h2>
          <p className="text-sm text-muted-foreground">Basic is always on: billing, tables and KOT, menu, customers, reports, printing, backups. Tick only what the client paid for. The client cannot change these.</p>
        </div>
        <Field label="Business type">
          <div className="grid grid-cols-3 gap-2">
            {[['retail', 'Shop', 'Billing only'], ['restaurant', 'Restaurant', 'Tables, KOT, bookings'], ['hotel', 'Hotel', 'Rooms + restaurant']].map(([k, l, s]) => <Choice key={k} on={edition === k} onClick={() => setEdition(k)} title={l} sub={s} />)}
          </div>
        </Field>
        <Field label={`Features (${on.size} on)`}>
          <div className="grid grid-cols-2 gap-2 xl:grid-cols-3">
            {info.features.map(([k, l]) => (
              <Choice key={k} on={on.has(k)} onClick={() => setOn((s) => { const n = new Set(s); if (n.has(k)) n.delete(k); else n.add(k); return n })} title={l} sub={on.has(k) ? 'On' : 'Off'} />
            ))}
          </div>
        </Field>
        <Field label="How long does the plan run?" hint={until ? `The shop PC bills till ${d8(until)}. 7 days before, it shows a renew warning; after that only billing works until a new key is entered (offline too).` : 'Lifetime: the key never ends.'}>
          <div className="grid grid-cols-3 gap-2 xl:grid-cols-7">
            {[[30, 'Trial / 1 Month', '30 days'], [90, '3 Months', '90 days'], [180, '6 Months', '180 days'], [365, '1 Year', '365 days'], [730, '2 Years', '730 days'], [0, 'Lifetime', 'No end date']].map(([n, l, s]) => <Choice key={n} on={!custom && days === n} onClick={() => { setDays(+n); setCustom(false) }} title={String(l)} sub={String(s)} />)}
            <Choice on={custom} onClick={() => { setCustom(true); setDays(15) }} title="Custom" sub="Any days" />
          </div>
        </Field>
        {custom && <Field label="Days"><Input type="number" min={1} max={3650} value={days} onChange={(e) => setDays(Math.max(0, +e.target.value))} className="max-w-40" /></Field>}
        {curEnd && days > 0 && (
          <Field label="Renewal">
            <div className="grid grid-cols-2 gap-2">
              <Choice on={extend} onClick={() => setExtend(true)} title={`Add after ${d8(curEnd)}`} sub="Current plan end + new days" />
              <Choice on={!extend} onClick={() => setExtend(false)} title="From today" sub="Replaces the current end date" />
            </div>
          </Field>
        )}
        <Field label="Business ID (owner's mobile)" hint="Must match the number on the shop PC: Settings → Plan & features → Business ID.">
          <Input inputMode="numeric" maxLength={10} value={business} onChange={(e) => setBusiness(e.target.value.replace(/\D/g, ''))} className="max-w-xs" />
        </Field>
        <div><Button size="lg" onClick={save}><KeyRound className="size-4" /> Make key & send</Button></div>
      </Card>
      <Card className="flex flex-col gap-3 p-6">
        <h2 className="text-lg font-extrabold">Current key</h2>
        {!p?.key && <p className="text-sm text-muted-foreground">No key made yet. Until a key arrives, only the basic software runs on the shop PC.</p>}
        {p?.key && (
          <>
            <Facts rows={[['Made', dt(p.at)], ['Valid till', p.until ? `${d8(p.until)}${p.until < Date.now() ? ' · ended' : ` · ${Math.ceil((p.until - Date.now()) / DAY)} days left`}` : 'Lifetime', p.until && p.until < Date.now() ? 'danger' : undefined], ['Business type', p.edition === 'retail' ? 'Shop' : p.edition], ['Features', p.features.length ? p.features.map((f) => info.features.find((x) => x[0] === f)?.[1] || f).join(', ') : 'Basic only'], ['Business ID', p.business]]} />
            {status && <Strip tone={status[0] as 'success'}>{status[1]}</Strip>}
            {p.short && (
              <div className="flex flex-wrap items-center gap-3 rounded-xl bg-muted p-3">
                <div className="min-w-0 flex-1">
                  <div className="text-xs font-semibold text-muted-foreground">Plan code (read it out on the phone)</div>
                  <div className="font-mono text-xl font-extrabold tracking-[0.08em] whitespace-nowrap tabular-nums select-all md:text-2xl">{p.short}</div>
                </div>
                <Button variant="secondary" size="sm" onClick={() => copy(p.short!).then(() => notify('Plan code copied'))}><Copy className="size-4" /> Copy code</Button>
              </div>
            )}
            <div className="text-xs font-semibold text-muted-foreground">Long key (safest: send on WhatsApp)</div>
            <code className="max-h-28 overflow-auto rounded-xl bg-muted p-3 font-mono text-[11px] break-all select-all">{p.key}</code>
            <div className="flex flex-wrap gap-2">
              <Button variant="secondary" onClick={() => copy(p.key).then(() => notify('Key copied'))}><Copy className="size-4" /> Copy key</Button>
              {h.phone && <Button variant="secondary" onClick={() => openUrl(waHref(h.phone, `HoReCa One plan for ${h.name}${p.short ? `\n\nPlan code: ${p.short}` : ''}\n\nKey:\n${p.key}\n\nOn the counter PC: Settings → Plan & features → type the plan code or paste the key → Apply key.`))}><MessageCircle className="size-4" /> Send on WhatsApp</Button>}
              <Button variant="secondary" onClick={load}>Check status</Button>
            </div>
          </>
        )}
      </Card>
    </div>
  )
}

// ---------------------------------------------------------------- licence (days)

function Licence({ code }: { code: string }) {
  const { hotel, run, notify, reload, go } = useAdmin()
  const h = hotel(code)
  const d = licDays(h)
  const [days, setDays] = useState(30)
  const [custom, setCustom] = useState(false)
  const [life, setLife] = useState(false)
  const [fromToday, setFromToday] = useState(true)
  const [amount, setAmount] = useState('')
  const [op] = useState(opId)
  const [renew, setRenew] = useState<{ key: string; label: string; until?: number; lifetime?: boolean } | null>(null)
  const [renewPlan, setRenewPlan] = useState('1y')
  const old = h.lic === 'lifetime' ? null : h.paid_until
  const base = fromToday || !old || old < Date.now() ? Date.now() : old

  const apply = () =>
    run(async () => {
      if (!life && !(days >= 1)) throw new Error('Type the days')
      const u = life ? { lifetime: true } : fromToday ? { setDays: days } : { days, amount: +amount || 0 }
      await api('/api/admin/hotel', { code, update: u, opId: op })
      notify(life ? 'Lifetime given' : 'Days applied')
      await reload()
    })
  const makeRenew = () =>
    run(async () => {
      const j = await api('/api/admin/offline/renew', { code, licPlan: renewPlan, opId: op })
      setRenew(j)
      await reload()
    })

  return (
    <div className="grid gap-5 lg:grid-cols-[1fr_430px]">
      <Card className="flex flex-col gap-5 p-6">
        <div>
          <h2 className="text-lg font-extrabold">Give days</h2>
          <p className="text-sm text-muted-foreground">Now: {d === Infinity ? 'Lifetime' : d === null ? 'no licence date yet' : `${d8(Date.parse(h.lic || ''))} (${d < 0 ? 'ended' : d + ' days left'})`}.</p>
        </div>
        {offline(h) && h.iid ? (
          <>
            <Strip tone="warning">Offline client (no internet at the shop): renew with a licence key typed on its PC.</Strip>
            <Field label="Licence">
              <div className="grid grid-cols-5 gap-2">
                {[['1m', '1 Month'], ['3m', '3 Months'], ['6m', '6 Months'], ['1y', '1 Year'], ['life', 'Lifetime']].map(([k, l]) => <Choice key={k} on={renewPlan === k} onClick={() => setRenewPlan(k)} title={l} />)}
              </div>
            </Field>
            <div><Button size="lg" onClick={makeRenew}><KeyRound className="size-4" /> Make renewal key</Button></div>
            {renew && (
              <Card className="flex flex-col gap-2 bg-success-soft p-4 shadow-none">
                <b className="text-success">Renewal key · {renew.label} · till {renew.lifetime ? 'lifetime' : d8(renew.until)}</b>
                <code className="rounded-xl bg-card p-3 font-mono text-xs break-all select-all">{renew.key}</code>
                <div className="flex gap-2">
                  <Button variant="secondary" onClick={() => copy(renew.key).then(() => notify('Key copied'))}><Copy className="size-4" /> Copy</Button>
                  {h.phone && <Button variant="secondary" onClick={() => openUrl(waHref(h.phone, `HoReCa One licence key for ${h.name} (${renew.label}):\n\n${renew.key}`))}><MessageCircle className="size-4" /> WhatsApp</Button>}
                </div>
              </Card>
            )}
          </>
        ) : h.plan === 'counter' ? (
          <>
            <p className="text-sm">This client's licence is on its counter PC. Make an activation key for its Install ID; it goes straight to the PC through the cloud.</p>
            <div><Button size="lg" onClick={() => go('keys', { code })}><KeyRound className="size-4" /> Make activation key</Button></div>
          </>
        ) : (
          <>
            <Field label="How many days?">
              <div className="grid grid-cols-3 gap-2 xl:grid-cols-6">
                {[[30, '1 Month'], [90, '3 Months'], [180, '6 Months'], [365, '1 Year']].map(([n, l]) => <Choice key={n} on={!life && !custom && days === n} onClick={() => { setDays(+n); setLife(false); setCustom(false) }} title={String(l)} sub={`${n} days`} />)}
                <Choice on={life} onClick={() => { setLife(true); setCustom(false) }} title="Lifetime" sub="Forever" />
                <Choice on={!life && custom} onClick={() => { setLife(false); setCustom(true) }} title="Custom" sub="Any number" />
              </div>
            </Field>
            {custom && !life && <Field label="Days"><Input type="number" min={1} max={3650} value={days} onChange={(e) => setDays(+e.target.value)} className="max-w-40" /></Field>}
            {!life && (
              <Field label="How should the date apply?">
                <div className="grid grid-cols-2 gap-2">
                  <Choice on={fromToday} onClick={() => setFromToday(true)} title={`${days || '?'} days from today`} sub="Replaces the old date" />
                  <Choice on={!fromToday} onClick={() => setFromToday(false)} title="Add to the old date" sub="Days left + new days" />
                </div>
              </Field>
            )}
            {!life && <p className="text-sm">Licence until: <b>{days ? d8(base + days * DAY) : '—'}</b></p>}
            <Field label="Payment received (₹, optional)"><Input type="number" min={0} value={amount} onChange={(e) => setAmount(e.target.value)} placeholder="e.g. 4999" className="max-w-40" /></Field>
            <div><Button size="lg" onClick={apply}>Apply</Button></div>
          </>
        )}
      </Card>
      <Card className="p-6">
        <h2 className="pb-2 text-lg font-extrabold">Licence and payment</h2>
        <Facts rows={[['Licence', d === Infinity ? 'Lifetime' : d === null ? '—' : d8(Date.parse(h.lic || ''))], ['Cloud period', h.paid_until ? d8(h.paid_until) : '—'], ['Plan', h.plan || '—'], ['Tier', h.tier || '—'], ['Renewal due', renewDue(h) ? 'Yes' : 'No']]} />
      </Card>
    </div>
  )
}

// ---------------------------------------------------------------- remote support

type Overview = Record<string, unknown> & { printers_on_pc?: string[] }

function Remote({ code }: { code: string }) {
  const { hotel, notify } = useAdmin()
  const h = hotel(code)
  const [pin, setPin] = useState('')
  const [connected, setConnected] = useState<string | null>(null)
  const [view, setView] = useState<'Overview' | 'Settings' | 'Errors'>('Overview')
  const [data, setData] = useState<Overview | null>(null)
  const [sets, setSets] = useState<[string, string][] | null>(null)
  const [errs, setErrs] = useState<{ at: string; source: string; message: string }[] | null>(null)
  const [busy, setBusy] = useState(false)
  const [rdId, setRdId] = useState('')
  const [rdPw, setRdPw] = useState('')
  const [edit, setEdit] = useState<{ key: string; value: string } | null>(null)
  const [msg, setMsg] = useState<string | null>(null)

  const why = (e: unknown) => e instanceof AdminError ? (e.code === 'NO_SESSION' ? 'Support is not allowed on the shop PC now. Ask the shop to press Allow again.' : e.code === 'BAD_CODE' ? 'Wrong code. Check the code on the shop PC.' : e.code === 'PC_OFFLINE' ? 'The shop PC is not online. Check its internet and that HoReCa One is open.' : e.message) : String(e)
  const rs = async (cmd: string, args: Record<string, unknown> = {}, p = connected) => {
    setBusy(true)
    try {
      return await api('/api/admin/support', { code, pin: p, cmd, args })
    } catch (e) {
      notify(why(e), true)
      throw e
    } finally {
      setBusy(false)
    }
  }
  const connect = async () => {
    if (pin.length !== 6) return notify('Type the 6-digit code from the shop', true)
    try {
      setData(await rs('overview', {}, pin))
      setConnected(pin)
      setView('Overview')
      notify('Connected to the shop PC')
    } catch { /* shown */ }
  }
  const act = async (cmd: string, ok: string) => {
    try {
      const r = await rs(cmd)
      notify(r?.message || ok)
      setData(await rs('overview'))
    } catch { /* shown */ }
  }
  const tabTo = async (v: typeof view) => {
    setView(v)
    try {
      if (v === 'Settings') setSets((await rs('settings')).settings || [])
      if (v === 'Errors') setErrs((await rs('errors')).errors || [])
    } catch { /* shown */ }
  }
  const o = data || {}
  const row = (k: string, v: unknown, bad?: boolean): [string, ReactNode, 'danger' | undefined] => [k, v === undefined || v === null || v === '' ? '—' : String(v), bad ? 'danger' : undefined]

  return (
    <div className="grid gap-5 lg:grid-cols-[1fr_430px]">
      <Card className="flex flex-col gap-4 p-6">
        {!connected ? (
          <>
            <div>
              <h2 className="text-lg font-extrabold">Connect to the shop PC</h2>
              <p className="text-sm text-muted-foreground">Ask the shop to open <b>Help → Remote support → Allow</b> in HoReCa One and read out the 6-digit code (valid 30 minutes). The shop sees a blue band and can press Stop at any time.</p>
            </div>
            <div className="flex items-center gap-3">
              <Input autoFocus inputMode="numeric" maxLength={6} value={pin} onChange={(e) => setPin(e.target.value.replace(/\D/g, ''))} onKeyDown={(e) => e.key === 'Enter' && connect()} placeholder="000000" className="h-14 max-w-56 text-center text-2xl font-bold tracking-[.4em]" />
              <Button size="lg" disabled={busy} onClick={connect}>{busy ? 'Connecting…' : 'Connect'}</Button>
            </div>
          </>
        ) : (
          <>
            <div className="flex flex-wrap items-center gap-3">
              <div className="min-w-0 flex-1">
                <h2 className="text-lg font-extrabold">Connected to {h.name}</h2>
                <p className="text-sm font-semibold text-success">The shop sees a blue band and can press Stop at any time.</p>
              </div>
              <Segmented options={['Overview', 'Settings', 'Errors'] as const} value={view} onChange={tabTo} className="w-80" />
            </div>
            {view === 'Overview' && (
              <>
                <Facts
                  rows={[
                    row('Shop', o.shop), row('Version', o.version ? 'v' + o.version : ''), row('Business type', o.edition), row('Windows', o.os),
                    row('Database', o.database_mb !== undefined ? `${o.database_mb} MB` : ''), row('Bills today', o.bills_today),
                    row('Waiting to sync', o.bills_waiting_to_sync, +(o.bills_waiting_to_sync as number) > 0), row('Last cloud sync', o.last_cloud_sync),
                    ...(o.cloud_error ? [row('Cloud error', o.cloud_error, true)] : []),
                    row('Last PC backup', o.last_local_backup), row('Last cloud backup', o.last_cloud_full_copy),
                    row('Errors (24 hours)', o.errors_last_24h, +(o.errors_last_24h as number) > 0),
                    row('Bill printer', o.bill_printer), row('KOT printer', o.kot_printer), row('Printers on PC', (o.printers_on_pc || []).join(', ')),
                    row('WhatsApp', o.whatsapp), row('Time left', o.minutes_left !== undefined ? `${o.minutes_left} min` : ''),
                  ]}
                />
                <div className="flex flex-wrap gap-2">
                  <Button variant="secondary" disabled={busy} onClick={() => act('sync_now', 'Sync done')}>Sync now</Button>
                  <Button variant="secondary" disabled={busy} onClick={() => act('backup_now', 'Backup made on the shop PC')}>Back up now</Button>
                  <Button variant="secondary" disabled={busy} onClick={() => act('test_print', 'Test print sent')}>Test print</Button>
                  <Button variant="secondary" disabled={busy} onClick={() => setMsg('')}>Message on the shop screen</Button>
                  <Button variant="secondary" disabled={busy} onClick={async () => { try { setData(await rs('overview')); notify('Updated') } catch { /* shown */ } }}>Refresh</Button>
                  <Button variant="ghost" className="text-danger" onClick={async () => { await rs('end').catch(() => {}); setConnected(null); setPin(''); notify('Remote support ended') }}>End session</Button>
                </div>
              </>
            )}
            {view === 'Settings' && (
              <>
                <p className="text-sm text-muted-foreground">Passwords, keys, plan and business type are never shown or changed here. Click a setting to change it.</p>
                <div className="divide-y">
                  {(sets || []).map(([k, v]) => (
                    <button key={k} onClick={() => setEdit({ key: k, value: String(v) })} className="flex w-full cursor-pointer items-center gap-4 py-2.5 text-left text-sm hover:bg-muted/50">
                      <span className="w-56 shrink-0 font-mono text-xs text-muted-foreground">{k}</span>
                      <span className="min-w-0 flex-1 truncate font-semibold">{String(v)}</span>
                    </button>
                  ))}
                </div>
                {sets === null && <p className="text-sm text-muted-foreground">Loading…</p>}
              </>
            )}
            {view === 'Errors' && (errs === null ? <p className="text-sm text-muted-foreground">Loading…</p> : errs.length === 0 ? <Empty title="No errors on the shop PC" /> : (
              <div className="divide-y">
                {errs.map((e, i) => (
                  <div key={i} className="py-2.5 text-sm">
                    <div className="text-xs text-muted-foreground">{e.at} · {e.source}</div>
                    <div className="font-semibold break-words">{e.message}</div>
                  </div>
                ))}
              </div>
            ))}
          </>
        )}
      </Card>
      <Card className="flex flex-col gap-4 p-6">
        <div>
          <h2 className="text-lg font-extrabold">Full-screen help</h2>
          <p className="text-sm text-muted-foreground">To see and use the shop's whole screen: the shop presses <b>Full-screen help</b> in HoReCa One and reads out its ID and one-time password. Type the ID here and press Open screen; then type the password in the window that opens.</p>
        </div>
        <Field label="ID from the shop"><Input inputMode="numeric" value={rdId} onChange={(e) => setRdId(e.target.value.replace(/[^\d ]/g, ''))} placeholder="123 456 789" className="text-lg font-bold tracking-wider" /></Field>
        <Field label="One-time password from the shop" hint="Copied for you when the screen opens: paste it with Ctrl + V."><Input value={rdPw} onChange={(e) => setRdPw(e.target.value.trim())} placeholder="e.g. a1b2c3" /></Field>
        <Button
          size="lg"
          onClick={async () => {
            try {
              if (rdPw) await copy(rdPw)
              await remoteDesktop(rdId)
              notify(rdPw ? 'Opening the shop screen. Paste the password with Ctrl + V.' : 'Opening the shop screen')
            } catch (e) {
              notify(e instanceof Error ? e.message : String(e), true)
            }
          }}
        >
          <MonitorSmartphone className="size-4" /> Open screen
        </Button>
      </Card>
      {edit && (
        <Dialog title={`Change ${edit.key}`} onClose={() => setEdit(null)} actions={<><Button variant="secondary" onClick={() => setEdit(null)}>Cancel</Button><Button onClick={async () => { try { await rs('set_setting', { key: edit.key, value: edit.value }); notify('Saved on the shop PC'); setEdit(null); setSets((await rs('settings')).settings || []) } catch { /* shown */ } }}>Save on the shop PC</Button></>}>
          <Input autoFocus value={edit.value} onChange={(e) => setEdit({ ...edit, value: e.target.value })} />
        </Dialog>
      )}
      {msg !== null && (
        <Dialog title="Message on the shop screen" onClose={() => setMsg(null)} actions={<><Button variant="secondary" onClick={() => setMsg(null)}>Cancel</Button><Button disabled={!msg.trim()} onClick={async () => { try { await rs('message', { text: msg.trim() }); notify('Message shown on the shop PC'); setMsg(null) } catch { /* shown */ } }}>Send</Button></>}>
          <Textarea autoFocus maxLength={300} value={msg} onChange={(e) => setMsg(e.target.value)} placeholder="For example: Please restart the printer and tell me" />
        </Dialog>
      )}
    </div>
  )
}

// ---------------------------------------------------------------- tickets, errors, activity

function ClientTickets({ code }: { code: string }) {
  const { run } = useAdmin()
  const [list, setList] = useState<Ticket[] | null>(null)
  const load = useCallback(() => run(() => api<{ tickets: Ticket[] }>('/api/admin/tickets', { code, read: true })).then((r) => r && setList(r.tickets)), [code, run])
  useEffect(() => { load() }, [load])
  return <TicketList list={list} reload={load} />
}

export function TicketList({ list, reload, showClient }: { list: Ticket[] | null; reload: () => void; showClient?: boolean }) {
  const { run, notify, hotel } = useAdmin()
  const [open, setOpen] = useState<Ticket | null>(null)
  const [reply, setReply] = useState('')
  const send = (resolve: boolean, status?: string) =>
    run(async () => {
      if (!open) return
      if (!reply.trim() && !resolve && !status) throw new Error('Write a reply')
      await api('/api/admin/ticket', { code: open.code, id: open.id, reply: reply.trim(), status: status || (resolve ? 'resolved' : undefined) })
      notify('Sent')
      setOpen(null)
      setReply('')
      reload()
    })
  if (!list) return <Card className="p-6 text-sm text-muted-foreground">Loading…</Card>
  return (
    <Card className="overflow-hidden">
      {list.length === 0 && <Empty title="No tickets">Clients write from HoReCa One → Help & Support. Your reply shows there.</Empty>}
      <div className="divide-y">
        {list.map((t) => (
          <button key={t.id} data-kb onClick={() => setOpen(t)} className="flex w-full cursor-pointer items-start gap-4 px-6 py-4 text-left hover:bg-muted/50">
            <span className="min-w-0 flex-1">
              <span className="flex items-center gap-2"><b className="truncate">{t.subject}</b>{t.unread_admin ? <Badge tone="danger">New</Badge> : null}</span>
              {showClient && <span className="block text-xs text-muted-foreground">{t.hotel_name || hotel(t.code).name} · {t.code}</span>}
              <span className="block truncate text-sm text-muted-foreground">{(t.msgs || []).slice(-1)[0]?.text || ''}</span>
            </span>
            <span className="flex shrink-0 flex-col items-end gap-1">
              <Badge tone={t.status === 'resolved' ? 'success' : 'warning'}>{t.status === 'resolved' ? 'Resolved' : 'Open'}</Badge>
              <span className="text-xs text-muted-foreground">{dt(t.updated)}</span>
            </span>
          </button>
        ))}
      </div>
      {open && (
        <Dialog wide title={open.subject} onClose={() => setOpen(null)} actions={<><Button variant="ghost" onClick={() => send(false, open.status === 'resolved' ? 'open' : 'resolved')}>{open.status === 'resolved' ? 'Reopen' : 'Mark resolved'}</Button><Button variant="secondary" onClick={() => send(true)}>Reply & resolve</Button><Button onClick={() => send(false)}>Send reply</Button></>}>
          <p className="text-sm text-muted-foreground">{open.hotel_name || hotel(open.code).name} · {open.code} · {open.status}</p>
          <div className="flex flex-col gap-2">
            {(open.msgs || []).map((m, i) => (
              <div key={i} className={cn('max-w-[80%] rounded-2xl px-4 py-2.5 text-sm', m.by === 'admin' ? 'self-end bg-primary text-white' : 'self-start bg-muted')}>
                <div className="whitespace-pre-wrap">{m.text}</div>
                <div className={cn('pt-1 text-[11px]', m.by === 'admin' ? 'text-white/75' : 'text-muted-foreground')}>{m.by === 'admin' ? 'You' : 'Client'} · {dt(m.at)}</div>
              </div>
            ))}
          </div>
          <Textarea autoFocus value={reply} onChange={(e) => setReply(e.target.value)} placeholder="Type your reply to the client" />
        </Dialog>
      )}
    </Card>
  )
}

function Errors({ code }: { code: string }) {
  const { run, notify, reload } = useAdmin()
  const [rows, setRows] = useState<ErrorRow[] | null>(null)
  const [n, setN] = useState({ open: 0, cleared: 0 })
  const [showCleared, setShowCleared] = useState(false)
  const load = useCallback(async (extra: Record<string, unknown> = {}) => {
    const r = await run(() => api('/api/admin/errors', { code, showCleared, ...extra }))
    if (r) { setRows(r.errors || []); setN({ open: +r.open || 0, cleared: +r.cleared || 0 }) }
  }, [code, showCleared, run])
  useEffect(() => { load() }, [load])
  if (!rows) return <Card className="p-6 text-sm text-muted-foreground">Loading…</Card>
  return (
    <Card className="flex flex-col gap-3 p-6">
      <div className="flex flex-wrap items-center gap-3">
        <p className="flex-1 text-sm text-muted-foreground">Errors from the client's devices in the last 7 days: {n.open} open{n.cleared ? ` · ${n.cleared} cleared` : ''}.</p>
        {n.cleared > 0 && <div className="w-56"><Toggle on={showCleared} onChange={setShowCleared} label="Show cleared" /></div>}
        {rows.length > 0 && <Button variant="secondary" size="sm" onClick={() => copy(rows.map((e) => `${dt(e.at)} | ${e.dev} | ${e.kya} | ${e.kahan || ''}`).join('\n')).then(() => notify('Copied'))}>Copy</Button>}
        {n.open > 0 && <Button variant="secondary" size="sm" className="text-danger" onClick={async () => { await load({ clear: true }); notify('All errors cleared'); reload() }}>Clear all</Button>}
      </div>
      {rows.length === 0 && <Empty title="No errors">Everything is working.</Empty>}
      {rows.map((e) => (
        <div key={e.id} className={cn('rounded-2xl border-l-4 bg-muted/50 px-4 py-3', e.cleared ? 'border-border opacity-60' : Date.now() - e.at < DAY ? 'border-danger' : 'border-warning')}>
          <div className="flex items-start gap-3">
            <b className="min-w-0 flex-1 break-words">{e.kya}</b>
            {!e.cleared && <Button size="sm" variant="secondary" onClick={async () => { await load({ clear: true, id: e.id, kya: e.kya }); notify('Error dismissed'); reload() }}>Dismiss</Button>}
          </div>
          <div className="pt-1 text-xs text-muted-foreground">{e.dev || '—'}{e.user ? ` · ${e.user}` : ''} · {ago(e.at)}{(e.n || 0) > 1 ? ` · ${e.n} times` : ''}{e.ver && e.ver !== 'dev' ? ` · v${e.ver}` : ''}</div>
          {e.kahan && <div className="pt-1 text-sm"><b>Where:</b> {e.kahan}</div>}
          {e.kaise && <details className="pt-1"><summary className="cursor-pointer text-xs text-muted-foreground">Technical details</summary><pre className="text-[11px] whitespace-pre-wrap">{e.kaise}</pre></details>}
        </div>
      ))}
    </Card>
  )
}

export function AuditRows({ code }: { code?: string }) {
  const { run } = useAdmin()
  const [rows, setRows] = useState<{ at: number; actor: string; action: string; code: string; detail: string }[] | null>(null)
  useEffect(() => { run(() => api('/api/admin/audit', { code: code || '' })).then((r) => r && setRows(r.rows || [])) }, [code, run])
  if (!rows) return <Card className="p-6 text-sm text-muted-foreground">Loading…</Card>
  return (
    <Card className="overflow-x-auto">
      {rows.length === 0 && <Empty title="Nothing yet" />}
      <table className="w-full min-w-[640px] text-sm">
        <tbody className="divide-y">
          {rows.map((r, i) => (
            <tr key={i}>
              <td className="w-44 px-6 py-3 text-xs whitespace-nowrap text-muted-foreground">{dt(r.at)}</td>
              <td className="px-3 py-3 font-semibold">{r.action}</td>
              {!code && <td className="px-3 py-3 font-mono text-xs">{r.code}</td>}
              <td className="px-3 py-3 text-muted-foreground">{r.detail}</td>
              <td className="px-6 py-3 text-xs whitespace-nowrap text-muted-foreground">{r.actor}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </Card>
  )
}

function ClientActivity({ code }: { code: string }) {
  return <AuditRows code={code} />
}

// ---------------------------------------------------------------- controls (lock, warning, suspend, message…)

type Ask = { title: string; body: ReactNode; ok: string; danger?: boolean; field?: 'msg' | 'password' | 'confirm'; placeholder?: string; then: (v: string, extra: boolean) => Promise<unknown> }

function Controls({ code }: { code: string }) {
  const { hotel, run, notify, reload, go } = useAdmin()
  const h = hotel(code)
  const lk = +(h.lockv || 0)
  const sus = state(h) === 'suspended'
  const [ask, setAsk] = useState<Ask | null>(null)
  const [val, setVal] = useState('')
  const [extra, setExtra] = useState(false)
  const [wa, setWa] = useState<boolean | null>(null)
  const [delCode, setDelCode] = useState<{ code: string; until: number } | null>(null)
  const [detail, setDetail] = useState<{ features?: Record<string, boolean>; config?: { overrides?: Record<string, unknown> } } | null>(null)

  useEffect(() => { api('/api/admin/hotel', { code }).then((x) => { setDetail(x); setWa(!(x.features && x.features.whatsapp === false)) }).catch(() => {}) }, [code])

  const update = (u: Record<string, unknown>, msg: string) => run(async () => { await api('/api/admin/hotel', { code, update: u }); notify(msg); await reload() })
  const open = (a: Ask) => { setVal(''); setExtra(false); setAsk(a) }

  const tiles: [ReactNode, string, string, () => void, 'danger' | 'warning' | 'success' | undefined][] = [
    lk === 2
      ? [<Unlock className="size-5" />, 'Unlock', 'HoReCa One is locked now', () => update({ lock: { lv: 0 } }, 'Unlocked. The software runs normally.'), 'success']
      : [<Lock className="size-5" />, 'Lock', 'Stops the software on every device', () => open({ title: 'Lock the software?', body: `${h.name}: the software stops on every device and only your message shows. Data stays safe. Unlock turns it back on.`, ok: 'Lock', danger: true, field: 'msg', placeholder: 'e.g. Payment is due. Please contact Aghanya Devanya Enterprises.', then: (m) => update({ lock: { lv: 2, msg: m } }, 'Locked. It applies as soon as the PC is online.') }), 'danger'],
    lk === 1
      ? [<ShieldAlert className="size-5" />, 'Remove warning', 'A warning is showing now', () => update({ lock: { lv: 0 } }, 'Warning removed'), 'warning']
      : [<ShieldAlert className="size-5" />, 'Warning', 'Red bar, the software keeps running', () => open({ title: 'Show a warning?', body: 'The software keeps running; your message shows in a red bar at the top.', ok: 'Show warning', field: 'msg', placeholder: 'e.g. Please pay within 3 days.', then: (m) => update({ lock: { lv: 1, msg: m } }, 'Warning set') }), 'warning'],
    sus
      ? [<Play className="size-5" />, 'Activate account', 'The account is suspended', () => update({ status: 'active' }, 'Account active again'), 'success']
      : [<Pause className="size-5" />, 'Suspend account', 'Software stops, cloud saving pauses', () => open({ title: 'Suspend the account?', body: `${h.name}: the software stops and cloud saving pauses. Data stays safe on the PC. Activate turns it back on.`, ok: 'Suspend', danger: true, then: () => update({ status: 'suspended' }, 'Suspended') }), 'danger'],
    [<MessageCircle className="size-5" />, 'Message', h.notice ? 'A message is showing' : 'A popup in their software', () => { setVal(h.notice || ''); setExtra(false); setAsk({ title: 'Message to the client', body: 'A popup shows in the client\u2019s software as soon as the PC is online. Empty = remove the message.', ok: 'Send', field: 'msg', placeholder: 'e.g. Payment is due, please pay. — Aghanya Devanya Enterprises', then: (m) => update({ notice: m }, m ? 'Message sent' : 'Message removed') }) }, undefined],
    [<MessageCircle className="size-5" />, wa === false ? 'Allow WhatsApp' : 'Stop WhatsApp', wa === false ? 'WhatsApp is stopped' : 'WhatsApp is allowed', () => detail && update({ overrides: { ...(detail.config?.overrides || {}), whatsapp: wa === false } }, wa === false ? 'WhatsApp allowed' : 'WhatsApp stopped').then(() => setWa(wa === false)), undefined],
    [<UserRound className="size-5" />, 'Owner password', 'Set a temporary password', () => open({ title: 'New owner password', body: 'The owner forgot the password? Type a new one. It works on the phone app at once and on the PC after the next sync. The owner chooses a new one at the next sign-in.', ok: 'Set password', field: 'password', placeholder: 'At least 4 characters', then: async (p) => { if (p.length < 4) throw new Error('Password: at least 4 characters'); await update({ ownerPassword: p }, `Temporary password: ${p} — tell the owner`) } }), undefined],
    [<KeyRound className="size-5" />, 'Delete code', 'Allow one bulk delete (30 min)', () => open({ title: 'Allow a bulk delete?', body: `${h.name}: makes a 6-digit code for one bulk delete in their software, valid 30 minutes. A backup is downloaded there before deleting.`, ok: 'Make code', danger: true, then: async () => { const r = await api('/api/admin/delcode', { code }); setDelCode(r) } }), undefined],
    [<Download className="size-5" />, 'Download backup', 'The client\u2019s full data', () => run(async () => { const p = await download('/api/admin/backup', { code }, `setu-${code}-backup.json`); notify(`Saved: ${p}`) }), undefined],
    offline(h)
      ? [<Play className="size-5" />, 'Make online client', 'Now: offline (licence key only)', () => update({ offline: false }, 'Online client (30-day cloud check)'), 'warning']
      : [<Pause className="size-5" />, 'Make offline client', 'For a shop without internet', () => open({ title: 'Make this an offline client?', body: 'For a shop without internet: the software does not lock after 30 days without the cloud; it runs until its licence key ends. Renew with a licence key.', ok: 'Offline client', then: () => update({ offline: true }, 'Offline client. Reaches the PC on its next sync.') }), undefined],
    ...(h.plan === 'counter' ? [[<Play className="size-5" />, 'Website billing 24 h', '5 bills a day normally', () => open({ title: 'Unlock website billing for 24 hours?', body: 'For 24 hours the website has no daily bill limit (normally 5 a day). Use it when the client\u2019s PC is broken.', ok: 'Unlock 24 hours', then: () => update({ webUnlock: true }, 'Website billing unlocked for 24 hours') }), undefined] as (typeof tiles)[number]] : []),
    [<Trash2 className="size-5" />, 'Delete client', 'Removes all cloud data for ever', () => open({ title: 'Delete this client?', body: <>All cloud data, backups, domains and tickets of <b>{h.name}</b> are removed for ever. <b>This cannot be undone.</b> The shop PC keeps its own data. Type the Hotel ID <b>{code}</b> to confirm.</>, ok: 'Yes, delete', danger: true, field: 'confirm', placeholder: code, then: async (c, block) => { await api('/api/admin/delete', { code, confirm: c.toUpperCase(), block }); notify(`${code} deleted`); await reload(); go('clients') } }), 'danger'],
  ]

  return (
    <>
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 sm:gap-4 lg:grid-cols-3 xl:grid-cols-4">
        {tiles.map(([icon, t, s, fn, tone], i) => (
          <Card key={i} data-kb tabIndex={0} onClick={fn} onKeyDown={(e) => e.key === 'Enter' && fn()} className="flex cursor-pointer items-center gap-3 p-4 transition-transform hover:-translate-y-0.5 sm:items-start sm:p-5">
            <span className={cn('flex size-10 shrink-0 items-center justify-center rounded-xl text-white', tone === 'danger' ? 'bg-c-pink' : tone === 'warning' ? 'bg-c-orange' : tone === 'success' ? 'bg-c-green' : 'bg-c-blue')}>{icon}</span>
            <span><span className="block font-bold">{t}</span><span className="block text-xs text-muted-foreground">{s}</span></span>
          </Card>
        ))}
      </div>
      {ask && (
        <Dialog
          title={ask.title}
          onClose={() => setAsk(null)}
          actions={<><Button variant="secondary" onClick={() => setAsk(null)}>Cancel</Button><Button className={ask.danger ? 'bg-danger shadow-none' : ''} onClick={async () => { const a = ask; try { await a.then(val.trim(), extra); setAsk(null) } catch (e) { notify(e instanceof Error ? e.message : String(e), true) } }}>{ask.ok}</Button></>}
        >
          <p className="text-sm text-muted-foreground">{ask.body}</p>
          {ask.field === 'msg' && <Textarea autoFocus maxLength={500} value={val} onChange={(e) => setVal(e.target.value)} placeholder={ask.placeholder} />}
          {ask.field === 'password' && <Input autoFocus maxLength={40} value={val} onChange={(e) => setVal(e.target.value)} placeholder={ask.placeholder} autoComplete="off" />}
          {ask.field === 'confirm' && (
            <>
              <Input autoFocus value={val} onChange={(e) => setVal(e.target.value)} placeholder={ask.placeholder} className="uppercase" />
              {h.iid && <Toggle on={extra} onChange={setExtra} label="Block this computer" hint={`Install ID ${h.iid} cannot connect to the cloud again (unblock later under Blocked computers).`} />}
            </>
          )}
        </Dialog>
      )}
      {delCode && (
        <Dialog title="Delete code" onClose={() => setDelCode(null)} actions={<Button onClick={() => setDelCode(null)}>Done</Button>}>
          <p className="num text-center text-5xl font-extrabold tracking-[.3em]">{delCode.code}</p>
          <p className="text-center text-sm text-muted-foreground">Valid until {new Date(delCode.until).toLocaleTimeString('en-IN')} · one use. The client types it in Import & Delete → Delete.</p>
        </Dialog>
      )}
    </>
  )
}
