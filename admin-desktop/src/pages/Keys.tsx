import { Copy, KeyRound, MessageCircle, Save } from 'lucide-react'
import { useCallback, useEffect, useState } from 'react'
import { api, copy, openUrl, saveText } from '../lib/api'
import { useAdmin } from '../lib/store'
import { Button, Card, Input } from '../components/ui'
import { Choice, Field, PageHead, Select, Strip, Textarea, Toggle } from '../components/kit'
import { d8, DAY, waHref } from '../lib/hotels'

const PLANS: [string, string, string][] = [['1m', '1 Month', '30 days'], ['3m', '3 Months', '90 days'], ['6m', '6 Months', '180 days'], ['1y', '1 Year', '365 days'], ['life', 'Lifetime', 'forever'], ['demo24h', 'Demo', '24 hours'], ['days', 'Custom days', 'any number'], ['reset', 'Password reset', 'owner forgot']]
const DAYS: Record<string, number> = { '1m': 30, '3m': 90, '6m': 180, '1y': 365 }

/** Activation keys (old Setu counter PCs and offline PCs), the Master Key, and Keygen setup */
export function Keys({ code }: { code?: string }) {
  const { hotels, hotel, run, notify } = useAdmin()
  const [ready, setReady] = useState<{ ready: boolean; from?: string } | null>(null)
  const [iid, setIid] = useState(code ? hotel(code).iid || '' : '')
  const [plan, setPlan] = useState('1m')
  const [days, setDays] = useState(30)
  const [fromToday, setFromToday] = useState(true)
  const [send, setSend] = useState(true)
  const [res, setRes] = useState<{ key: string; label: string; sentTo?: string; note?: string } | null>(null)
  const [mdays, setMdays] = useState(7)
  const [master, setMaster] = useState<{ key: string; label: string; usableTill: number; days: number } | null>(null)
  const [pem, setPem] = useState('')

  const load = useCallback(() => run(() => api('/api/admin/keygen', {})).then((r) => r && setReady(r)), [run])
  useEffect(() => { load() }, [load])

  const norm = (s: string) => s.toUpperCase().replace(/[^A-Z0-9]/g, '')
  const match = hotels.find((h) => h.iid && norm(h.iid).replace(/^SETU/, '') === norm(iid).replace(/^SETU/, ''))
  const kgDays = plan === 'days' ? days : DAYS[plan] || 0
  const old = match && match.lic && match.lic !== 'lifetime' ? Date.parse(match.lic) : null
  const base = fromToday || !old || old < Date.now() ? Date.now() : old

  const make = () =>
    run(async () => {
      if (!iid.trim()) throw new Error('Type the Install ID')
      const r = await api('/api/admin/keygen', { installId: iid.trim().toUpperCase(), plan: plan === 'days' ? '' : plan, days, set: fromToday && !!kgDays, send: send && !!match && plan !== 'reset', code: send && match ? match.code : '' })
      setRes(r)
      notify(r.sentTo ? 'Key sent to the PC' : 'Key made')
    })

  if (!ready) return <Card className="p-6 text-sm text-muted-foreground">Loading…</Card>
  if (!ready.ready)
    return (
      <>
        <PageHead context="Keys" title="Keygen setup" />
        <Card className="flex max-w-2xl flex-col gap-4 p-6">
          <Strip tone="danger">Keygen is not set up yet. Save the key file once; then plan keys, activation keys, the Master Key and password reset keys all work.</Strip>
          <p className="text-sm text-muted-foreground">Open <b>setu-license-private.pem</b> (the key file you were given) in Notepad, copy all of its text and paste it below. The cloud refuses a wrong file. Never send this file to anyone.</p>
          <Textarea className="min-h-40 font-mono text-xs" value={pem} onChange={(e) => setPem(e.target.value)} placeholder="-----BEGIN PRIVATE KEY-----" />
          <div><Button onClick={() => run(async () => { if (!/PRIVATE KEY|^MI/.test(pem.trim())) throw new Error('Paste the text of the .pem file first'); setReady(await api('/api/admin/keygen', { setKey: pem.trim() })); notify('Keygen is on') })}><Save className="size-4" /> Save</Button></div>
        </Card>
      </>
    )

  return (
    <>
      <PageHead context={`Keygen is on (${ready.from === 'secret' ? 'Cloudflare secret' : 'saved key file'})`} title="Keys" />
      <p className="max-w-3xl pb-5 text-sm text-muted-foreground">HoReCa One clients get their features and business type with a <b>plan key</b>: open the client → <b>Plan & key</b>. This page makes activation keys for an Install ID (older Setu counter PCs and offline PCs) and the Master Key for your pen drive.</p>
      <div className="grid gap-5 lg:grid-cols-[1fr_430px]">
        <Card className="flex flex-col gap-5 p-6">
          <h2 className="text-lg font-extrabold">Activation key</h2>
          <div className="grid gap-4 md:grid-cols-2">
            <Field label="Install ID (on the PC's activation screen)"><Input value={iid} onChange={(e) => setIid(e.target.value)} placeholder="SETU-XXXX-XXXX" className="font-mono uppercase" /></Field>
            <Field label="… or choose a connected client">
              <Select value={match?.code || ''} onChange={(e) => setIid(hotel(e.target.value).iid || '')}>
                <option value="">Choose…</option>
                {hotels.filter((h) => h.iid).map((h) => <option key={h.code} value={h.code}>{h.name} ({h.code})</option>)}
              </Select>
            </Field>
          </div>
          {iid && <p className="text-sm">{match ? <>Client: <b>{match.name}</b> ({match.code}) · connected to the cloud</> : 'This PC is not connected to the cloud yet: type the key on the PC yourself.'}</p>}
          <Field label="For how many days?">
            <div className="grid grid-cols-2 gap-2 md:grid-cols-4">{PLANS.map(([k, l, s]) => <Choice key={k} on={plan === k} onClick={() => setPlan(k)} title={l} sub={s} />)}</div>
          </Field>
          {plan === 'days' && <Field label="Days"><Input type="number" min={1} max={3650} value={days} onChange={(e) => setDays(+e.target.value)} className="max-w-40" /></Field>}
          {!!kgDays && (
            <Field label="How should the date apply?">
              <div className="grid grid-cols-2 gap-2">
                <Choice on={fromToday} onClick={() => setFromToday(true)} title={`${kgDays} days from today`} sub="Replaces the old date" />
                <Choice on={!fromToday} onClick={() => setFromToday(false)} title="Add to the old date" sub={`Days left + ${kgDays} days`} />
              </div>
              <span className="pt-1 text-sm">Licence until: <b>{d8(base + kgDays * DAY)}</b></span>
            </Field>
          )}
          {match && plan !== 'reset' && <Toggle on={send} onChange={setSend} label="Send straight to this client's PC through the cloud" />}
          <div><Button size="lg" onClick={make}><KeyRound className="size-4" /> Make key</Button></div>
          {res && (
            <Card className="flex flex-col gap-2 bg-success-soft p-4 shadow-none">
              <b className="text-success">Key made · {res.label}</b>
              <span className="text-sm">{res.sentTo ? `${hotel(res.sentTo).name}: sent to the PC through the cloud. It activates as soon as the PC is online.` : `${res.note ? res.note + ' ' : ''}Type this key in the PC's activation box.`}</span>
              <code className="rounded-xl bg-card p-3 font-mono text-xs break-all select-all">{res.key}</code>
              <div className="flex gap-2">
                <Button variant="secondary" onClick={() => copy(res.key).then(() => notify('Key copied'))}><Copy className="size-4" /> Copy</Button>
                {match?.phone && <Button variant="secondary" onClick={() => openUrl(waHref(match.phone, `Activation key (${res.label}):\n${res.key}`))}><MessageCircle className="size-4" /> WhatsApp</Button>}
              </div>
            </Card>
          )}
        </Card>
        <Card className="flex flex-col gap-4 p-6">
          <h2 className="text-lg font-extrabold">Master Key (pen drive)</h2>
          <p className="text-sm text-muted-foreground">One key for any new PC: it runs only for these days (it stops by itself). As soon as the PC activates it appears in Clients; then give the real days. Usable on new PCs for 180 days.</p>
          <div className="flex items-center gap-3">
            <Input type="number" min={1} max={30} value={mdays} onChange={(e) => setMdays(+e.target.value)} className="w-24" /> <span className="text-sm">days</span>
            <Button className="flex-1" onClick={() => run(async () => { setMaster(await api('/api/admin/keygen', { master: true, days: mdays })); notify('Master Key made') })}><KeyRound className="size-4" /> Make Master Key</Button>
          </div>
          {master && (
            <>
              <code className="rounded-xl bg-muted p-3 font-mono text-xs break-all select-all">{master.key}</code>
              <span className="text-xs text-muted-foreground">{master.label} · usable on new PCs until {d8(master.usableTill)}</span>
              <div className="flex gap-2">
                <Button variant="secondary" onClick={() => copy(master.key).then(() => notify('Master Key copied'))}><Copy className="size-4" /> Copy</Button>
                <Button variant="secondary" onClick={() => saveText('Setu-Master-Key.txt', `HoReCa One — Master Key (${master.days} days)\r\nAghanya Devanya Enterprises\r\n\r\n${master.key}\r\n\r\nUsable on new PCs until ${d8(master.usableTill)}. Do not share.\r\n`).then((p) => notify(`Saved: ${p}`))}><Save className="size-4" /> Save file</Button>
              </div>
            </>
          )}
          {ready.from === 'saved' && (
            <Button variant="ghost" className="mt-auto text-danger" onClick={() => run(async () => { setReady(await api('/api/admin/keygen', { setKey: '' })); notify('Key file removed') })}>Remove the saved key file</Button>
          )}
        </Card>
      </div>
    </>
  )
}
