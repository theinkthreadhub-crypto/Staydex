import { Headset, MonitorSmartphone, ShieldCheck, X } from 'lucide-react'
import { useEffect, useRef, useState } from 'react'
import { isDesktop, v3, type SupportState } from '../lib/api'
import { Button } from './ui'

/**
 * Remote support (DESIGN.md §9). Help → "Allow remote support" makes a 6-digit code for 30 minutes; HoReCa One
 * support types it in Setu Pro Admin. While it is open a blue band shows on every screen with Stop, and messages
 * from support pop up. "Full-screen help" opens the built-in screen sharing (RustDesk, installed with HoReCa One) for work outside HoReCa One.
 */

const OFF: SupportState = { on: false, minutes_left: 0, message: '', message_at: '', actions: [] }

/** Polls the session state; every screen and the Help card share it. */
function useSupport(every: number) {
  const [s, setS] = useState<SupportState>(OFF)
  useEffect(() => {
    if (!isDesktop) return
    let live = true
    const load = () => v3.supportState().then((x) => live && setS(x)).catch(() => {})
    load()
    const t = setInterval(load, every)
    return () => { live = false; clearInterval(t) }
  }, [every])
  return [s, setS] as const
}

/** The band on every screen while support is connected, and support's messages. */
export function SupportBand() {
  const [s, setS] = useSupport(4000)
  const [shown, setShown] = useState('')
  const seen = useRef('')
  useEffect(() => {
    if (s.on && s.message && s.message_at && s.message_at !== seen.current) { seen.current = s.message_at; setShown(s.message) }
  }, [s])
  if (!s.on) return null
  return (
    <>
      <div role="status" className="fixed inset-x-0 bottom-0 z-[310] flex items-center justify-center gap-3 bg-primary px-4 py-2.5 text-sm font-bold text-white">
        <Headset className="size-4" aria-hidden />
        <span>HoReCa One support is connected · {s.minutes_left} min left</span>
        <button onClick={() => v3.supportStop().then(() => setS(OFF)).catch(() => {})} className="ml-2 cursor-pointer rounded-full bg-white px-4 py-1 text-xs font-extrabold text-primary">Stop</button>
      </div>
      {shown && (
        <div className="fixed inset-0 z-[320] flex items-center justify-center bg-black/40 p-4 backdrop-blur-sm" role="dialog" aria-modal="true" aria-label="Message from HoReCa One support">
          <div className="animate-pop w-full max-w-[460px] rounded-3xl bg-card p-6 shadow-[0_24px_80px_-12px_rgba(0,0,0,.45)]">
            <div className="flex items-center gap-2">
              <Headset className="size-5 text-primary" aria-hidden />
              <h2 className="text-lg font-extrabold">Message from HoReCa One support</h2>
              <button onClick={() => setShown('')} aria-label="Close" className="ml-auto cursor-pointer rounded-full p-1 text-muted-foreground"><X className="size-5" aria-hidden /></button>
            </div>
            <p className="mt-3 text-[15px] whitespace-pre-line">{shown}</p>
            <Button className="mt-5 w-full" onClick={() => setShown('')}>OK</Button>
          </div>
        </div>
      )}
    </>
  )
}

/** The Help page card: allow support with a code, see what support did, full-screen help. */
export function RemoteSupportCard() {
  const [s, setS] = useSupport(3000)
  const [code, setCode] = useState('')
  const [busy, setBusy] = useState(false)
  const [err, setErr] = useState('')
  const [note, setNote] = useState('')
  useEffect(() => { if (!s.on) setCode('') }, [s.on])

  const allow = () => {
    setBusy(true); setErr('')
    v3.supportStart().then((c) => { setCode(c); return v3.supportState().then(setS) }).catch((e) => setErr(String(e))).finally(() => setBusy(false))
  }
  const stop = () => v3.supportStop().then(() => { setCode(''); setS(OFF) }).catch((e) => setErr(String(e)))

  return (
    <div className="flex flex-col gap-3">
      <h2 className="flex items-center gap-2 text-lg font-extrabold"><ShieldCheck className="size-5 text-primary" aria-hidden /> Remote support</h2>
      {!s.on ? (
        <>
          <p className="text-sm text-muted-foreground">Lets HoReCa One support check this PC from their office: errors, settings, printer, sync and backup. They cannot see passwords or change bills. It ends by itself after 30 minutes, or when you press Stop.</p>
          <Button disabled={busy || !isDesktop} onClick={allow}><Headset className="size-4" aria-hidden /> Allow remote support</Button>
        </>
      ) : (
        <div className="flex flex-col gap-3 rounded-2xl bg-primary-soft p-4">
          {code ? (
            <>
              <p className="text-sm font-semibold text-primary-soft-foreground">Read this code to HoReCa One support</p>
              <p className="num text-[44px] leading-none font-extrabold tracking-[0.18em]">{code.slice(0, 3)} {code.slice(3)}</p>
            </>
          ) : <p className="text-sm font-semibold text-primary-soft-foreground">Support session is open</p>}
          <p className="text-xs text-muted-foreground">{s.minutes_left} min left. Never share this code with anyone else.</p>
          {s.actions.length > 0 && (
            <div className="flex flex-col gap-1 text-xs">
              <p className="font-bold">What support did</p>
              {s.actions.map(([at, what]) => <p key={at + what}><span className="num text-muted-foreground">{at.slice(11, 16)}</span> · {what}</p>)}
            </div>
          )}
          <Button variant="secondary" onClick={stop}>Stop support</Button>
        </div>
      )}
      <div className="flex flex-col gap-2 border-t pt-3">
        <p className="text-sm text-muted-foreground">Full-screen help (for Windows, printer drivers and other programs): shares this screen only while it is open. Read its ID and one-time password to support; close it to end.</p>
        <Button variant="secondary" disabled={!isDesktop} onClick={() => v3.remoteHelp().then((r) => setNote(r === 'opened' ? 'Screen sharing is open. Read its ID and one-time password to support. Close that window to end.' : 'Screen sharing is not on this PC. Install it from the page that opened, then press this button again.')).catch((e) => setErr(String(e)))}>
          <MonitorSmartphone className="size-4" aria-hidden /> Full-screen help
        </Button>
        {note && <p className="text-xs font-semibold text-primary">{note}</p>}
      </div>
      {err && <p className="text-sm font-semibold text-danger">{err}</p>}
    </div>
  )
}
