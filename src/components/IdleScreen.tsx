import { useEffect, useRef, useState } from 'react'
import { Hand } from 'lucide-react'
import { v3, type Settings as S, type Token } from '../lib/api'
import type { Item } from '../data/sample'
import { has } from '../lib/perms'
import { cn, inr } from '../lib/utils'
import { Puppy, type PuppyLook } from '../assets/Puppy'

/**
 * Idle screen (DESIGN.md §9): after a few minutes with no mouse, keyboard or touch, a full-screen puppy with the clock
 * comes up; with the menu on, it takes turns with a slideshow of the menu; ready tokens take over the screen.
 * Any touch, click, key or real mouse move closes it and the app is exactly where it was (nothing is unmounted).
 * It never comes while someone is typing or a dialog is open. No sales figures: customers can see the counter.
 */

/** Festival days (the puppy and a greeting change a day before to a day after). Moon festivals are approximate. */
const FESTIVALS: Record<string, Fest> = {
  '2026-12-25': 'xmas', '2027-12-25': 'xmas', '2028-12-25': 'xmas', '2029-12-25': 'xmas',
  '2027-10-29': 'diwali', '2028-10-17': 'diwali', '2029-11-05': 'diwali',
  '2027-03-22': 'holi', '2028-03-11': 'holi', '2029-03-01': 'holi',
  '2027-03-10': 'eid', '2028-02-27': 'eid', '2029-02-15': 'eid',
}
type Fest = 'diwali' | 'holi' | 'eid' | 'xmas'
const GREET: Record<Fest, [string, string, PuppyLook]> = {
  diwali: ['Happy Diwali!', 'wishes you and your family light, sweets and joy.', { front: 'diya' }],
  holi: ['Happy Holi!', 'wishes you a colourful, happy Holi.', { body: 'holi' }],
  eid: ['Eid Mubarak!', 'wishes you peace, happiness and a sweet Eid.', { front: 'moon' }],
  xmas: ['Merry Christmas!', 'wishes you a joyful Christmas and a happy new year.', { head: 'cap', neck: 'muffler' }],
}

const day = (d: Date) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
function festivalOn(now: Date): Fest | null {
  for (const off of [0, -1, 1]) {
    const f = FESTIVALS[day(new Date(now.getTime() + off * 86400000))]
    if (f) return f
  }
  return null
}

/** The puppy's look for this moment: festival, then night, morning chai, monsoon, winter. */
function lookFor(now: Date): { look: PuppyLook; night: boolean; fest: Fest | null } {
  const h = now.getHours(), m = now.getMonth() + 1
  const fest = festivalOn(now)
  const night = h >= 22 || h < 6
  if (fest) return { look: GREET[fest][2], night, fest }
  if (night) return { look: { sleep: true }, night, fest }
  const season: PuppyLook = m >= 7 && m <= 9 ? { back: 'umbrella', front: 'rain' } : m === 12 || m === 1 ? { head: 'cap', neck: 'muffler' } : {}
  // morning chai goes with the winter cap too; in the rain the umbrella stays
  if (h >= 6 && h < 11 && !season.front) return { look: { ...season, front: 'chai' }, night, fest }
  return { look: season, night, fest }
}

/** Someone is in the middle of something: typing in a filled box, or a dialog is open. */
function busy() {
  const a = document.activeElement as HTMLInputElement | null
  if (a && /^(INPUT|TEXTAREA|SELECT)$/.test(a.tagName) && a.value) return true
  return Boolean(document.querySelector('[role="dialog"], [aria-modal="true"]'))
}

const priceOf = (i: Item) => (i.gst_incl ? i.price : Math.round(i.price * (1 + (i.gst || 0) / 100)))

export function IdleScreen({ settings, items, horeca }: { settings: S; items: Item[]; horeca: boolean }) {
  const enabled = settings.idle_on !== '0'
  const minutes = Math.max(1, Number(settings.idle_min) || 3)
  const showMenu = horeca && settings.idle_menu !== '0'
  const [open, setOpen] = useState(false)
  const last = useRef(Date.now())

  // watch for activity; open after the idle minutes
  useEffect(() => {
    if (!enabled) return
    const bump = () => { last.current = Date.now() }
    const evs = ['mousedown', 'keydown', 'touchstart', 'wheel', 'mousemove'] as const
    evs.forEach((e) => window.addEventListener(e, bump, { passive: true, capture: true }))
    const t = setInterval(() => {
      if (document.hidden) { last.current = Date.now(); return }
      if (Date.now() - last.current > minutes * 60000) { if (busy()) last.current = Date.now(); else setOpen(true) }
    }, 5000)
    return () => { evs.forEach((e) => window.removeEventListener(e, bump, { capture: true })); clearInterval(t) }
  }, [enabled, minutes])

  if (!enabled || !open) return null
  const close = () => {
    last.current = Date.now()
    setOpen(false)
    // the click that closed it must not also press a button under it
    const stop = (e: Event) => { e.preventDefault(); e.stopPropagation() }
    window.addEventListener('click', stop, { capture: true, once: true })
    setTimeout(() => window.removeEventListener('click', stop, { capture: true }), 700)
  }
  return <Overlay settings={settings} items={items} showMenu={showMenu} onClose={close} />
}

function Overlay({ settings, items, showMenu, onClose }: { settings: S; items: Item[]; showMenu: boolean; onClose: () => void }) {
  const [now, setNow] = useState(() => new Date())
  const [scene, setScene] = useState(0)
  const [ready, setReady] = useState<Token[]>([])
  const [preparing, setPreparing] = useState<Token[]>([])
  const shop = settings.shop_name || 'Welcome'
  const menu = useRef(items.filter((i) => i.kind === 'menu' && !i.off).sort(() => Math.random() - 0.5).slice(0, 12)).current
  const scenes = showMenu && menu.length ? 1 + menu.length : 1
  const tokensOn = has('tokens') && settings.token_on === '1'

  // close on any touch, click, key or a real mouse move; the first click or key goes no further
  useEffect(() => {
    let start: [number, number] | null = null
    const close = (e: Event) => { e.preventDefault(); e.stopPropagation(); onClose() }
    const move = (e: MouseEvent) => {
      if (!start) { start = [e.clientX, e.clientY]; return }
      if (Math.abs(e.clientX - start[0]) + Math.abs(e.clientY - start[1]) > 12) onClose()
    }
    const evs = ['pointerdown', 'keydown', 'touchstart', 'wheel'] as const
    evs.forEach((n) => window.addEventListener(n, close, { capture: true }))
    window.addEventListener('mousemove', move, { capture: true })
    return () => { evs.forEach((n) => window.removeEventListener(n, close, { capture: true })); window.removeEventListener('mousemove', move, { capture: true }) }
  }, [onClose])

  useEffect(() => {
    const still = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches
    const clock = setInterval(() => setNow(new Date()), 10000)
    // puppy for 20 s, then each dish for 6 s, then the puppy again
    let timer = 0
    const next = (k: number) => {
      setScene(k)
      if (still || scenes < 2) return
      timer = window.setTimeout(() => next((k + 1) % scenes), k === 0 ? 20000 : 6000)
    }
    next(0)
    return () => { clearInterval(clock); clearTimeout(timer) }
  }, [scenes])

  useEffect(() => {
    if (!tokensOn) return
    const load = () => v3.listTokens().then((t) => { setReady(t.filter((x) => x.status === 'ready')); setPreparing(t.filter((x) => x.status === 'preparing')) }).catch(() => {})
    load()
    const t = setInterval(load, 4000)
    return () => clearInterval(t)
  }, [tokensOn])

  const { look, night, fest } = lookFor(now)
  const time = now.toLocaleTimeString('en-IN', { hour: 'numeric', minute: '2-digit' })
  const date = now.toLocaleDateString('en-IN', { weekday: 'long', day: 'numeric', month: 'long' })
  const dish = scene > 0 ? menu[scene - 1] : null

  return (
    <div role="presentation" className={cn('fixed inset-0 z-[300] flex cursor-pointer flex-col bg-background p-10 text-foreground select-none', night && 'dark')}>
      <style>{'.idle-pulse{animation:idle-pulse 2.4s ease-in-out infinite}@keyframes idle-pulse{0%,100%{opacity:1}50%{opacity:.6}}.idle-in{animation:pop 420ms cubic-bezier(.2,.8,.2,1) both}@media (prefers-reduced-motion: reduce){.idle-pulse{animation:none}}'}</style>
      <header className="flex items-center justify-between">
        <div className="flex items-center gap-3">
          {settings.logo_png ? <img src={settings.logo_png} alt="" className="size-12 rounded-xl object-contain" /> : null}
          <span className="text-2xl font-extrabold tracking-tight">{shop}</span>
        </div>
        {(dish || ready.length > 0) && <span className="num text-3xl font-extrabold tracking-tight">{time}</span>}
      </header>

      <div className="flex min-h-0 flex-1 items-center justify-center">
        {ready.length > 0 ? (
          <div key="tokens" className="idle-in flex w-full max-w-[1200px] gap-6">
            <section className="flex flex-[1.5] flex-col gap-5 rounded-3xl bg-card p-8">
              <h2 className="text-4xl font-extrabold tracking-tight text-success">Ready to collect</h2>
              <div className="flex items-center gap-6">
                <div className="num flex-1 rounded-3xl bg-primary py-8 text-center text-[120px] leading-none font-extrabold text-white">{ready[0].no}</div>
                <Puppy size={260} look={{ head: 'party', front: 'confetti' }} label="Puppy celebrating an order that is ready" />
              </div>
              <p className="text-xl font-bold text-primary">Token {ready[0].no}, your order is ready!</p>
              {ready.length > 1 && (
                <div className="grid grid-cols-4 gap-4">
                  {ready.slice(1, 9).map((t) => <div key={t.no} className="num rounded-2xl bg-success-soft py-5 text-center text-6xl font-extrabold text-success">{t.no}</div>)}
                </div>
              )}
            </section>
            {preparing.length > 0 && (
              <section className="flex flex-1 flex-col gap-5 rounded-3xl bg-card p-8">
                <h2 className="text-4xl font-extrabold tracking-tight text-warning">Preparing</h2>
                <div className="grid grid-cols-2 gap-4">
                  {preparing.slice(0, 8).map((t) => <div key={t.no} className="num rounded-2xl bg-muted py-5 text-center text-6xl font-extrabold">{t.no}</div>)}
                </div>
              </section>
            )}
          </div>
        ) : dish ? (
          <div key={`dish${dish.id}`} className="idle-in flex w-full max-w-[1100px] items-end gap-8">
            <section className="flex flex-1 flex-col gap-4 rounded-3xl bg-card p-12">
              <span className="self-start rounded-full bg-primary-soft px-4 py-1.5 text-base font-bold text-primary-soft-foreground">{dish.cat}</span>
              <h2 className="text-6xl font-extrabold tracking-tight">{dish.name}</h2>
              <div className="flex items-center gap-4">
                {dish.veg !== undefined && <span aria-label={dish.veg ? 'Veg' : 'Non-veg'} className={cn('flex size-7 items-center justify-center rounded-md border-2', dish.veg ? 'border-success' : 'border-danger')}><span className={cn('size-3 rounded-full', dish.veg ? 'bg-success' : 'bg-danger')} /></span>}
                <span className="num text-6xl font-extrabold tracking-tight text-primary">{inr(priceOf(dish))}</span>
              </div>
              <div className="mt-2 flex gap-1.5" aria-hidden>
                {menu.map((m, k) => <span key={m.id} className={cn('h-2.5 rounded-full transition-all', k === scene - 1 ? 'w-7 bg-primary' : 'w-2.5 bg-muted-foreground/30')} />)}
              </div>
            </section>
            <div className="flex flex-col items-center">
              <span className="-mb-8 rounded-2xl rounded-br-md bg-card px-5 py-3 text-lg font-bold">Ask for it at the counter!</span>
              <Puppy size={280} look={night ? {} : look} />
            </div>
          </div>
        ) : (
          <div key="puppy" className="idle-in flex flex-col items-center">
            <Puppy size={440} look={look} />
            {fest ? (
              <>
                <h2 className="mt-2 text-6xl font-extrabold tracking-tight">{GREET[fest][0]}</h2>
                <p className="mt-2 text-xl font-semibold text-muted-foreground">{shop} {GREET[fest][1]}</p>
                <p className="num mt-4 text-3xl font-extrabold tracking-tight">{time}</p>
              </>
            ) : (
              <>
                <p className="num mt-2 text-[96px] leading-none font-extrabold tracking-tight">{time}</p>
                <p className="mt-2 text-xl font-semibold text-muted-foreground">{date}</p>
              </>
            )}
          </div>
        )}
      </div>

      <div className="idle-pulse flex items-center gap-2.5 self-center rounded-full bg-card px-6 py-3.5 text-lg font-bold text-primary">
        <Hand className="size-5" aria-hidden />
        Move the mouse or touch the screen to continue
      </div>
    </div>
  )
}
