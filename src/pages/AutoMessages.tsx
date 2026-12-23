import { Bell, Star, Zap } from 'lucide-react'
import { useEffect, useState } from 'react'
import { DateRange, PRESETS } from '../components/DateRange'
import { Badge, Button, Card, Input } from '../components/ui'
import { v2, type AutoSettings, type Edition, type FeedbackList } from '../lib/api'
import { Field } from './Setup'
import { Toggle } from './SettingsMore'

/** Settings → WhatsApp → Automatic messages: owner alerts, greetings, "we miss you", feedback, hotel welcome. */
export function AutoMessages({ edition, notify }: { edition: Edition; notify: (m: string) => void }) {
  const [s, setS] = useState<AutoSettings | null>(null)
  useEffect(() => { v2.autoSettings().then(setS).catch((e) => notify(String(e))) }, [notify])
  if (!s) return null
  const set = <K extends keyof AutoSettings>(k: K, v: AutoSettings[K]) => setS({ ...s, [k]: v })
  const num = (v: string) => Number(v.replace(/\D/g, '').slice(0, 4)) || 0
  const save = async (n: AutoSettings = s) => {
    try { await v2.saveAutoSettings(n); setS(n); notify('Automatic messages saved') } catch (err) { notify(String(err)) }
  }
  const flip = (k: 'alerts_on' | 'fb_on' | 'auto_bday' | 'auto_miss' | 'welcome_on') => (v: boolean) => save({ ...s, [k]: v })
  return (
    <Card className="flex w-full flex-col gap-4 p-6">
      <h2 className="flex items-center gap-2 text-lg font-extrabold"><Zap className="size-5 text-primary" aria-hidden /> Automatic messages</h2>
      <p className="text-xs text-muted-foreground">Sent on WhatsApp by themselves while WhatsApp is linked. Each one is off until you turn it on.</p>

      <Toggle checked={s.alerts_on} onChange={flip('alerts_on')} label="Owner alerts" hint="The moment a bill is cancelled or deleted, an item is removed after the KOT, an order is cancelled, a big discount is given, or a customer gives a low rating." />
      {s.alerts_on && (
        <div className="grid grid-cols-2 gap-2">
          <Field label="Owner's WhatsApp (empty = owner login)"><Input value={s.alert_phone} inputMode="numeric" onChange={(e) => set('alert_phone', e.target.value.replace(/\D/g, '').slice(0, 10))} /></Field>
          <Field label="Alert when discount is at least (%)"><Input value={String(s.alert_discount_pct)} inputMode="numeric" onChange={(e) => set('alert_discount_pct', num(e.target.value))} /></Field>
        </div>
      )}

      <Toggle checked={s.fb_on} onChange={flip('fb_on')} label="Feedback after the bill" hint="A rating link a while after the bill (once a week per customer). A low rating alerts you; a good one is offered your Google review page. Needs the cloud." />
      {s.fb_on && (
        <div className="grid grid-cols-[120px_1fr] gap-2">
          <Field label="Send after (min)"><Input value={String(s.fb_delay_min)} inputMode="numeric" onChange={(e) => set('fb_delay_min', num(e.target.value))} /></Field>
          <Field label="Google review link"><Input value={s.google_review_url} placeholder="https://g.page/r/…/review" onChange={(e) => set('google_review_url', e.target.value.trim())} /></Field>
        </div>
      )}

      <Toggle checked={s.auto_bday} onChange={flip('auto_bday')} label="Birthday and anniversary wishes" hint="At 10 AM on the day, to customers with a birthday or anniversary saved. {name} and {shop} are filled in." />
      {s.auto_bday && (
        <>
          <Field label="Birthday message"><Input value={s.auto_bday_msg} onChange={(e) => set('auto_bday_msg', e.target.value)} /></Field>
          <Field label="Anniversary message"><Input value={s.auto_anniv_msg} onChange={(e) => set('auto_anniv_msg', e.target.value)} /></Field>
        </>
      )}

      <Toggle checked={s.auto_miss} onChange={flip('auto_miss')} label="We miss you" hint="To regular customers (2+ visits) whose last visit was this many days ago; once in 60 days each." />
      {s.auto_miss && (
        <div className="grid grid-cols-[120px_1fr] gap-2">
          <Field label="After (days)"><Input value={String(s.miss_days)} inputMode="numeric" onChange={(e) => set('miss_days', num(e.target.value))} /></Field>
          <Field label="Message"><Input value={s.auto_miss_msg} onChange={(e) => set('auto_miss_msg', e.target.value)} /></Field>
        </div>
      )}

      {edition === 'hotel' && (
        <>
          <Toggle checked={s.welcome_on} onChange={flip('welcome_on')} label="Welcome at check-in" hint="Room number, Wi-Fi, checkout time and the front desk number to the guest's WhatsApp." />
          {s.welcome_on && (
            <div className="grid grid-cols-3 gap-2">
              <Field label="Wi-Fi name"><Input value={s.wifi_name} onChange={(e) => set('wifi_name', e.target.value)} /></Field>
              <Field label="Wi-Fi password"><Input value={s.wifi_password} onChange={(e) => set('wifi_password', e.target.value)} /></Field>
              <Field label="Checkout time"><Input value={s.checkout_time} onChange={(e) => set('checkout_time', e.target.value.replace(/[^\d:]/g, '').slice(0, 5))} /></Field>
            </div>
          )}
        </>
      )}
      <Button variant="secondary" className="self-start" onClick={() => save()}><Bell className="size-4" aria-hidden /> Save messages</Button>
    </Card>
  )
}

const dt = (iso: string) => new Date(iso).toLocaleString('en-IN', { day: '2-digit', month: 'short', hour: 'numeric', minute: '2-digit' })

/** Customers → Feedback: the ratings customers gave from the link after their bill. */
export function FeedbackView({ notify }: { notify: (m: string) => void }) {
  const [range, setRange] = useState(PRESETS[0].get())
  const [d, setD] = useState<FeedbackList | null>(null)
  useEffect(() => { v2.feedbackList(range.from, range.to).then(setD).catch((e) => notify(String(e))) }, [range, notify])
  return (
    <div className="flex flex-col gap-5">
      <DateRange value={range} onChange={setRange} />
      {d && (
        <>
          <div className="grid grid-cols-3 gap-4">
            <Card className="p-5"><p className="text-[13px] font-semibold text-muted-foreground">Average rating</p><p className="num mt-1 text-[26px] font-extrabold tracking-tight">{d.answered ? `${d.average} ★` : '—'}</p></Card>
            <Card className="p-5"><p className="text-[13px] font-semibold text-muted-foreground">Ratings</p><p className="num mt-1 text-[26px] font-extrabold tracking-tight">{d.answered}</p><p className="text-xs text-muted-foreground">of {d.sent} links sent</p></Card>
            <Card className="p-5"><p className="text-[13px] font-semibold text-muted-foreground">Low (1–3 ★)</p><p className="num mt-1 text-[26px] font-extrabold tracking-tight text-danger">{d.items.filter((i) => i.stars <= 3).length}</p></Card>
          </div>
          <Card className="overflow-x-auto p-0">
            <table className="w-full min-w-[640px] text-sm">
              <thead><tr className="bg-muted text-left text-xs text-muted-foreground"><th className="px-5 py-2.5">When</th><th className="px-3">Customer</th><th className="px-3">Rating</th><th className="px-3">Comment</th><th className="px-3">Bill</th></tr></thead>
              <tbody>
                {d.items.map((i, n) => (
                  <tr key={n} className="border-t align-top">
                    <td className="num px-5 py-2.5 whitespace-nowrap">{dt(i.at)}</td>
                    <td className="px-3 py-2.5"><p className="font-semibold">{i.name || 'Customer'}</p><p className="text-xs text-muted-foreground">{i.phone}</p></td>
                    <td className="px-3 py-2.5 whitespace-nowrap"><Badge tone={i.stars >= 4 ? 'success' : i.stars === 3 ? 'warning' : 'danger'}><Star className="size-3" aria-hidden /> {i.stars}</Badge></td>
                    <td className="px-3 py-2.5">{i.comment || '—'}</td>
                    <td className="num px-3 py-2.5">{i.bill}</td>
                  </tr>
                ))}
                {!d.items.length && <tr><td colSpan={5} className="p-10 text-center text-muted-foreground">No ratings in this period. Turn on Settings → WhatsApp → Feedback after the bill.</td></tr>}
              </tbody>
            </table>
          </Card>
        </>
      )}
    </div>
  )
}
