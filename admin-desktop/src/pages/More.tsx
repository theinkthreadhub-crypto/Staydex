import { useCallback, useEffect, useState } from 'react'
import QRCode from 'qrcode'
import { api, copy, download, isApp, keepOtp, openUrl, phone } from '../lib/api'
import { useAdmin } from '../lib/store'
import { Badge, Button, Card, Input } from '../components/ui'
import { Empty, Field, PageHead, Strip } from '../components/kit'
import { ago, bkState, d8, kb } from '../lib/hotels'
import { AuditRows } from './Client'
import { cn } from '../lib/utils'

export function Backups() {
  const { hotels, run, notify, go } = useAdmin()
  const [q, setQ] = useState('')
  const [f, setF] = useState('all')
  const F: Record<string, string> = { all: 'All', ok: 'Backup OK', delayed: 'Sync delayed', offline: 'Offline', failed: 'No backup', never: 'Never synced' }
  const list = hotels.filter((h) => (f === 'all' || bkState(h)[0] === f) && (!q || `${h.name} ${h.code} ${h.iid || ''}`.toLowerCase().includes(q.toLowerCase())))
  return (
    <>
      <PageHead context="Each client keeps 30 end-of-day backups on the cloud" title="Backups" />
      <div className="flex flex-wrap items-center gap-3 pb-4">
        <Input className="w-full md:w-80" placeholder="Search name, code or Install ID" value={q} onChange={(e) => setQ(e.target.value)} />
        {Object.entries(F).map(([k, v]) => (
          <button key={k} onClick={() => setF(k)} className={cn('h-9 cursor-pointer rounded-full px-3.5 text-[13px] font-semibold', f === k ? 'bg-primary text-white' : 'bg-card text-muted-foreground shadow-soft')}>
            {v} {hotels.filter((h) => k === 'all' || bkState(h)[0] === k).length}
          </button>
        ))}
      </div>
      <Card className="overflow-x-auto">
        <table className="w-full min-w-[720px] text-sm">
          <thead className="bg-muted/60 text-left text-xs font-semibold text-muted-foreground">
            <tr><th className="px-6 py-3">Client</th><th className="px-3 py-3">Last sync</th><th className="px-3 py-3">Last backup</th><th className="px-3 py-3">Backups</th><th className="px-3 py-3">Status</th><th className="px-6 py-3" /></tr>
          </thead>
          <tbody className="divide-y">
            {list.map((h) => {
              const [, label, tone] = bkState(h)
              return (
                <tr key={h.code}>
                  <td className="px-6 py-3"><button className="cursor-pointer text-left font-bold hover:text-primary" onClick={() => go('client', { code: h.code })}>{h.name}</button><div className="text-xs text-muted-foreground">{h.code}</div></td>
                  <td className="px-3 py-3 text-muted-foreground">{h.seen ? ago(h.seen) : '—'}</td>
                  <td className="px-3 py-3 text-muted-foreground">{h.lastbk || '—'}</td>
                  <td className="px-3 py-3 text-muted-foreground">{+(h.bkn || 0)} · {h.bksize ? kb(+h.bksize) : '—'}{h.dsize ? ` · live ${kb(+h.dsize)}` : ''}</td>
                  <td className="px-3 py-3"><Badge tone={tone}>{label}</Badge></td>
                  <td className="px-6 py-3 text-right"><Button size="sm" variant="secondary" onClick={() => run(async () => notify(`Saved: ${await download('/api/admin/backup', { code: h.code }, `setu-${h.code}-backup.json`)}`))}>Download</Button></td>
                </tr>
              )
            })}
          </tbody>
        </table>
        {list.length === 0 && <Empty title="Nothing in this list" />}
      </Card>
    </>
  )
}

export function Updates() {
  const { hotels, run, notify } = useAdmin()
  const [u, setU] = useState<{ version?: string; at?: string; hold?: boolean; notes?: string } | null>(null)
  const [notes, setNotes] = useState('')
  const load = useCallback(() => run(() => api('/api/admin/update')).then((r) => { if (r) { setU(r); setNotes(r.notes || '') } }), [run])
  useEffect(() => { load() }, [load])
  const save = (hold: boolean | null) => run(async () => { await api('/api/admin/update', { ...(hold === null ? {} : { hold }), notes }); notify(hold === true ? 'Updates paused' : hold === false ? 'Update released' : 'Saved'); load() })
  const behind = hotels.filter((h) => h.appv && u?.version && h.appv !== u.version)
  return (
    <>
      <PageHead context="Older Setu counter PCs (Setu POS EXE)" title="Software updates" />
      {u && (
        <div className="grid gap-5 lg:grid-cols-2">
          <Card className="flex flex-col gap-4 p-6">
            <p className="text-sm">Newest: <b>{u.version ? `Setu v${u.version}` : 'not published yet'}</b>{u.at ? ` (${u.at.slice(0, 10)})` : ''}</p>
            <Strip tone={u.hold ? 'danger' : 'success'}>{u.hold ? 'Paused: no PC is offered this update' : 'Released to all PCs'}</Strip>
            <Field label="Message shown with the update (optional)"><Input maxLength={300} value={notes} onChange={(e) => setNotes(e.target.value)} /></Field>
            <div className="flex gap-2">{u.hold ? <Button onClick={() => save(false)}>Release to all PCs</Button> : <Button variant="secondary" className="text-danger" onClick={() => save(true)}>Pause updates</Button>}<Button variant="secondary" onClick={() => save(null)}>Save message</Button></div>
            <p className="text-xs text-muted-foreground">HoReCa One PCs update from Settings → Updates (GitHub releases).</p>
          </Card>
          <Card className="p-6">
            <h2 className="pb-2 text-lg font-extrabold">PCs on an older version ({behind.length})</h2>
            <div className="divide-y">{behind.map((h) => <div key={h.code} className="flex items-center justify-between py-2 text-sm"><span><b>{h.name}</b> <span className="text-muted-foreground">{h.code}</span></span><Badge tone="warning">v{h.appv}</Badge></div>)}</div>
            {behind.length === 0 && <p className="text-sm text-muted-foreground">All connected PCs are on the newest version.</p>}
          </Card>
        </div>
      )}
    </>
  )
}

export function Activity() {
  return (
    <>
      <PageHead context="Every change, support session and new client" title="Activity log" />
      <AuditRows />
    </>
  )
}

export function Blocked() {
  const { run, notify } = useAdmin()
  const [list, setList] = useState<{ iid: string; code: string; name?: string; at: number }[] | null>(null)
  const load = useCallback(() => run(() => api('/api/admin/blocked')).then((r) => r && setList(r.blocked || [])), [run])
  useEffect(() => { load() }, [load])
  return (
    <>
      <PageHead context="These Install IDs cannot join the cloud again" title="Blocked computers" />
      <Card className="overflow-hidden">
        {list?.length === 0 && <Empty title="No blocked computer" />}
        <div className="divide-y">
          {(list || []).map((b) => (
            <div key={b.iid} className="flex items-center gap-4 px-6 py-3 text-sm">
              <span className="flex-1"><b>{b.name || b.code}</b><span className="block font-mono text-xs text-muted-foreground">{b.iid} · {b.code} · {d8(b.at)}</span></span>
              <Button size="sm" variant="secondary" onClick={() => run(async () => { await api('/api/admin/unblock', { iid: b.iid }); notify('Unblocked'); load() })}>Unblock</Button>
            </div>
          ))}
        </div>
      </Card>
    </>
  )
}

export function Security() {
  const { run, notify } = useAdmin()
  const [on, setOn] = useState<boolean | null>(null)
  const [setup, setSetup] = useState<{ secret: string; uri: string; qr: string } | null>(null)
  const [code, setCode] = useState('')
  const load = useCallback(() => run(() => api('/api/admin/totp')).then((r) => r && setOn(!!r.on)), [run])
  useEffect(() => { load() }, [load])
  return (
    <>
      <PageHead context="Admin Key + a code from your phone" title="Sign-in security" />
      <div className="grid gap-5 lg:grid-cols-2">
        <Card className="flex flex-col gap-4 p-6">
          <p className="text-sm text-muted-foreground">With the Authenticator app on, the Admin Key alone is not enough: a new PC or phone also needs the 6-digit code from your Authenticator app (once per device, every 30 days).</p>
          {on !== null && <Strip tone={on ? 'success' : 'danger'}>{on ? 'On' : 'Off'}</Strip>}
          {on === false && !setup && <div><Button onClick={() => run(async () => { const s = await api('/api/admin/totp/setup'); setSetup({ ...s, qr: await QRCode.toDataURL(s.uri, { margin: 1, width: 220 }) }) })}>Switch on</Button></div>}
          {setup && (
            <>
              <ol className="list-decimal pl-5 text-sm leading-7">
                <li>Install Google Authenticator or Microsoft Authenticator on your phone.</li>
                <li>Scan this code, or choose "Enter a setup key" and type: <code className="font-mono font-bold break-all">{setup.secret.replace(/(.{4})/g, '$1 ').trim()}</code></li>
                <li>Type the 6-digit code the app shows.</li>
              </ol>
              <img src={setup.qr} alt="Authenticator setup code" className="size-[220px] rounded-xl bg-white p-2" />
              <div className="flex gap-2">
                <Input inputMode="numeric" maxLength={6} value={code} onChange={(e) => setCode(e.target.value.replace(/\D/g, ''))} className="w-40 text-center tracking-[.3em]" />
                <Button onClick={() => run(async () => { const r = await api('/api/admin/totp/enable', { code }); await keepOtp(r.session); notify('Authenticator app is on'); setSetup(null); load() })}>Verify & switch on</Button>
              </div>
              <p className="text-xs text-muted-foreground">Keep the setup key somewhere safe (not in WhatsApp). It shows only now.</p>
            </>
          )}
          {on && (
            <div className="flex gap-2">
              <Input inputMode="numeric" maxLength={6} placeholder="Current code" value={code} onChange={(e) => setCode(e.target.value.replace(/\D/g, ''))} className="w-40 text-center" />
              <Button variant="secondary" className="text-danger" onClick={() => run(async () => { await api('/api/admin/totp/disable', { code }); await keepOtp(''); notify('Authenticator app is off'); load() })}>Switch off</Button>
            </div>
          )}
        </Card>
        {phone && <PhoneLock />}
        <Card className="flex flex-col gap-3 p-6">
          <h2 className="text-lg font-extrabold">Lost the phone?</h2>
          <p className="text-sm text-muted-foreground">On Cloudflare (Workers → setu-cloud → Settings → Variables) add <code>ADMIN_TOTP_OFF</code> = <code>1</code>. The code is not asked any more; switch it off here, set it up again, then delete that variable.</p>
          <h2 className="pt-3 text-lg font-extrabold">Admin Key locked?</h2>
          <p className="text-sm text-muted-foreground">Too many wrong Admin Keys lock sign-in for a while. Clear every lock now:</p>
          <div><Button variant="secondary" onClick={() => run(async () => { await api('/api/admin/unlock'); notify('All Admin Key locks cleared') })}>Clear locks</Button></div>
        </Card>
      </div>
    </>
  )
}

export function SetuAI() {
  const { run, notify } = useAdmin()
  const [j, setJ] = useState<{ hasKey?: boolean; keyEnd?: string; model?: string; limit?: number; today?: number; hotelsToday?: number; test?: { ok: boolean; answer?: string; error?: string } } | null>(null)
  const [key, setKey] = useState('')
  const [limit, setLimit] = useState(30)
  const [model, setModel] = useState('')
  useEffect(() => { run(() => api('/api/admin/ai', {})).then((r) => { if (r) { setJ(r); setLimit(+r.limit || 30); setModel(r.model || '') } }) }, [run])
  const save = (test: boolean) => run(async () => { const r = await api('/api/admin/ai', { set: true, key: key.trim(), limit, model: model.trim(), test }); setJ(r); setKey(''); notify(test ? (r.test?.ok ? 'The key works' : 'Test failed') : 'Saved') })
  return (
    <>
      <PageHead context="One Gemini key for all clients; it stays on the cloud" title="Setu AI" />
      <Card className="flex max-w-2xl flex-col gap-4 p-6">
        <p className="text-sm text-muted-foreground">aistudio.google.com → Get API key → Create. Paste the key and press Save.</p>
        <Field label={`Gemini API Key${j?.hasKey ? ` (saved …${j.keyEnd}; type only to change it)` : ''}`}><Input type="password" value={key} onChange={(e) => setKey(e.target.value)} placeholder={j?.hasKey ? '••••••••••••' : 'AIza… or AQ.…'} autoComplete="off" /></Field>
        <div className="grid grid-cols-2 gap-4">
          <Field label="Daily limit per client (questions)"><Input type="number" min={1} max={1000} value={limit} onChange={(e) => setLimit(+e.target.value)} /></Field>
          <Field label="Model"><Input value={model} onChange={(e) => setModel(e.target.value)} /></Field>
        </div>
        <div className="flex gap-2"><Button onClick={() => save(false)}>Save</Button><Button variant="secondary" onClick={() => save(true)}>Save & test</Button></div>
        {j?.test && <Strip tone={j.test.ok ? 'success' : 'danger'}>{j.test.ok ? `The key works. Gemini answered: ${j.test.answer}` : j.test.error}</Strip>}
        <p className="text-sm text-muted-foreground">Status: {j?.hasKey ? 'key saved' : 'no key, AI is off'} · today {j?.today || 0} questions, {j?.hotelsToday || 0} clients</p>
      </Card>
    </>
  )
}

export function Drive() {
  const { run, notify } = useAdmin()
  const [j, setJ] = useState<{ connected?: boolean; email?: string; hasClient?: boolean; clientEnd?: string; redirect?: string; keepDays?: number; last?: { at: number; day?: string; sent?: number; total?: number; failed?: number; error?: string } } | null>(null)
  const [id, setId] = useState('')
  const [sec, setSec] = useState('')
  useEffect(() => { run(() => api('/api/admin/drive', {})).then((r) => r && setJ(r)) }, [run])
  if (!j) return null
  return (
    <>
      <PageHead context="Every client's backup to your Google Drive, every night" title="Google Drive backup" />
      <div className="grid gap-5 lg:grid-cols-2">
        <Card className="flex flex-col gap-4 p-6">
          <Strip tone={j.connected ? 'success' : 'danger'}>{j.connected ? `Connected to ${j.email || 'Google Drive'}` : j.hasClient ? 'Not connected — press Connect Google Drive' : 'Not set up'}</Strip>
          {j.last && <p className="text-sm text-muted-foreground">Last run: {new Date(j.last.at).toLocaleString()}{j.last.day ? ` · ${j.last.sent || 0} of ${j.last.total || 0} clients saved on ${j.last.day}` : ''}{j.last.failed ? ` · ${j.last.failed} failed` : ''}{j.last.error ? ` · ${j.last.error}` : ''}</p>}
          <div className="flex flex-wrap gap-2">
            {j.hasClient && <Button onClick={() => run(async () => { const r = await api('/api/admin/drive', { start: true }); await openUrl(r.url); notify('Finish the Google sign-in in the browser, then come back') })}>{j.connected ? 'Connect again' : 'Connect Google Drive'}</Button>}
            {j.connected && <Button variant="secondary" onClick={() => run(async () => { const r = await api('/api/admin/drive', { run: true }); notify(r.skipped || `${(r.now || []).length} clients saved to Drive`); setJ(r.status) })}>Back up now</Button>}
            {j.connected && <Button variant="ghost" className="text-danger" onClick={() => run(async () => setJ(await api('/api/admin/drive', { disconnect: true })))}>Disconnect</Button>}
          </div>
        </Card>
        <Card className="flex flex-col gap-4 p-6">
          <h2 className="text-lg font-extrabold">Google sign-in (one time)</h2>
          <p className="text-sm text-muted-foreground">console.cloud.google.com → new project → enable "Google Drive API" → OAuth consent screen → Credentials → OAuth client ID (Web application) with this redirect address:</p>
          <button className="cursor-pointer rounded-xl bg-muted p-3 text-left font-mono text-xs break-all" onClick={() => copy(j.redirect || '').then(() => notify('Copied'))}>{j.redirect}</button>
          <Field label={`Client ID${j.hasClient ? ` (saved, ${j.clientEnd}…)` : ''}`}><Input value={id} onChange={(e) => setId(e.target.value)} placeholder="1234-abc.apps.googleusercontent.com" /></Field>
          <Field label="Client secret"><Input type="password" value={sec} onChange={(e) => setSec(e.target.value)} placeholder={j.hasClient ? '••••••••' : 'GOCSPX-…'} /></Field>
          <div><Button onClick={() => run(async () => { setJ(await api('/api/admin/drive', { set: true, clientId: id.trim(), clientSecret: sec.trim() })); notify('Saved') })}>Save</Button></div>
        </Card>
      </div>
    </>
  )
}

/** Phone app only: open the app with the fingerprint or screen lock, and hide it from screenshots. */
function PhoneLock() {
  const { notify } = useAdmin()
  const read = () => { try { return JSON.parse(phone!.lockState()) as { available: boolean; on: boolean } } catch { return { available: false, on: false } } }
  const [st, setSt] = useState(read)
  useEffect(() => {
    const w = window as unknown as { SAevent?: (n: string, d: { on: boolean; error?: string }) => void }
    w.SAevent = (n, d) => { if (n === 'lock') { setSt(read()); notify(d.error ? 'Set a screen lock on this phone first' : d.on ? 'App lock is on' : 'App lock is off', !!d.error) } }
    return () => { delete w.SAevent }
  }, [notify])
  return (
    <Card className="flex flex-col gap-3 p-6">
      <h2 className="text-lg font-extrabold">App lock on this phone</h2>
      <p className="text-sm text-muted-foreground">Ask for the fingerprint or screen lock every time Setu Pro Admin opens. Screenshots of the app are blocked while it is on.</p>
      <Strip tone={st.on ? 'success' : 'neutral'}>{st.on ? 'On' : st.available ? 'Off' : 'This phone has no screen lock'}</Strip>
      <div><Button variant="secondary" disabled={!st.available} onClick={() => phone!.lockSet(!st.on)}>{st.on ? 'Switch off' : 'Switch on'}</Button></div>
    </Card>
  )
}

declare const __APP_VERSION__: string
const REPO = 'theinkthreadhub-crypto/Staydex'
const vnum = (v: string) => v.replace(/^v/, '').split('.').map((n) => +n || 0).concat([0, 0, 0]).slice(0, 3).reduce((a, n) => a * 1000 + n, 0)

/** Update this app: the phone app (APK) or the Windows app (EXE) from the GitHub releases; the browser is always new. */
export function AppUpdate() {
  const { notify } = useAdmin()
  const kind = phone ? 'apk' : isApp ? 'exe' : 'web'
  const mine = phone ? phone.version() : __APP_VERSION__
  const [st, setSt] = useState<{ version: string; url: string; at: string; size: number } | null | 'none'>(null)
  const [err, setErr] = useState('')
  const check = useCallback(async () => {
    setErr('')
    setSt(null)
    try {
      const r = await fetch(`https://api.github.com/repos/${REPO}/releases?per_page=40`)
      if (!r.ok) throw new Error(`GitHub answered ${r.status}`)
      const list: { tag_name: string; published_at: string; draft: boolean; assets: { name: string; browser_download_url: string; size: number }[] }[] = await r.json()
      let best: { version: string; url: string; at: string; size: number } | null = null
      for (const rel of list) {
        if (rel.draft || !rel.tag_name.startsWith('setu-admin-v')) continue
        const a = rel.assets.find((x) => (kind === 'apk' ? /^Setu-Pro-Admin-[\d.]+\.apk$/ : /^Setu-Pro-Admin-Setup-[\d.]+\.exe$/).test(x.name))
        if (!a) continue
        const version = rel.tag_name.replace('setu-admin-v', '')
        if (!best || vnum(version) > vnum(best.version)) best = { version, url: a.browser_download_url, at: rel.published_at, size: a.size }
      }
      setSt(best || 'none')
    } catch (e) {
      setErr(`Could not check for updates: ${e instanceof Error ? e.message : String(e)}. Check the internet and try again.`)
      setSt('none')
    }
  }, [kind])
  useEffect(() => { if (kind !== 'web') check() }, [check, kind])
  const newer = st && st !== 'none' && vnum(st.version) > vnum(mine)
  return (
    <>
      <PageHead context={kind === 'apk' ? 'Phone app' : kind === 'exe' ? 'Windows app' : 'Browser'} title="App update" />
      <Card className="flex max-w-2xl flex-col gap-4 p-6">
        <p className="text-sm">This app: <b>Setu Pro Admin v{mine}</b>{kind === 'web' ? ' (web)' : ''}</p>
        {kind === 'web' ? (
          <Strip tone="success">The browser always opens the newest version. Nothing to install.</Strip>
        ) : st === null ? (
          <p className="text-sm text-muted-foreground">Checking for a new version…</p>
        ) : err ? (
          <Strip tone="danger">{err}</Strip>
        ) : st === 'none' ? (
          <Strip tone="neutral">No release found.</Strip>
        ) : newer ? (
          <>
            <Strip tone="warning">New version v{st.version} is ready ({kb(st.size)}, {st.at.slice(0, 10)}).</Strip>
            <p className="text-sm text-muted-foreground">{kind === 'apk' ? 'Tap Download update; when the download finishes, open it and press Update. If Android asks, allow installing from this source. Your Admin Key stays on the phone.' : 'Download the installer and run it; it updates this app in place. Your saved Admin Key stays.'}</p>
            <div><Button size="lg" onClick={() => openUrl(st.url).then(() => notify('Download started'))}>Download update</Button></div>
          </>
        ) : (
          <Strip tone="success">You have the newest version (v{st.version}).</Strip>
        )}
        {kind !== 'web' && <div><Button variant="secondary" onClick={check}>Check again</Button></div>}
      </Card>
    </>
  )
}
