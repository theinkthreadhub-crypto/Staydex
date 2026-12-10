import { MessageCircle, Phone, X } from 'lucide-react'
import { useEffect } from 'react'
import payQr from '../assets/pay-qr.png'
import { APP_VERSION } from '../version'
import { v3 } from '../lib/api'
import { Button } from './ui'

/** HoReCa One helpdesk (shown in Help, on the plan-expired notice and in Plan & features). */
export const HELPLINE = '9277208955'
export const HELPLINE_TEXT = '92772 08955'

/** Call / WhatsApp the helpdesk and the payment QR for renewing the plan. */
export function HelpBlock({ reason }: { reason?: string }) {
  const wa = `https://wa.me/91${HELPLINE}?text=${encodeURIComponent(`Hello, I need help with HoReCa One v${APP_VERSION}.${reason ? ` ${reason}` : ''}`)}`
  return (
    <div className="flex flex-wrap items-center gap-5">
      <div className="flex min-w-[200px] flex-1 flex-col gap-2">
        <p className="text-sm font-semibold text-muted-foreground">Helpdesk</p>
        <p className="num text-[28px] leading-none font-extrabold tracking-tight">{HELPLINE_TEXT}</p>
        <p className="text-xs text-muted-foreground">Call or WhatsApp, 9 AM – 9 PM</p>
        <div className="mt-1 flex gap-2">
          <Button variant="secondary" className="flex-1" onClick={() => v3.openLink(`tel:+91${HELPLINE}`).catch(() => {})}><Phone className="size-4" aria-hidden /> Call</Button>
          <Button variant="secondary" className="flex-1" onClick={() => v3.openLink(wa).catch(() => {})}><MessageCircle className="size-4" aria-hidden /> WhatsApp</Button>
        </div>
      </div>
      <div className="flex flex-col items-center gap-1.5">
        <img src={payQr} alt="Payment QR for HoReCa One" className="size-[150px] rounded-2xl bg-black object-contain p-1" />
        <p className="text-xs font-semibold text-muted-foreground">Scan to pay for your plan</p>
      </div>
    </div>
  )
}

export function HelpDialog({ title = 'Help & support', message, onClose, tone }: { title?: string; message?: string; onClose: () => void; tone?: 'danger' }) {
  useEffect(() => {
    const k = (e: KeyboardEvent) => { if (e.key === 'Escape') onClose() }
    window.addEventListener('keydown', k)
    return () => window.removeEventListener('keydown', k)
  }, [onClose])
  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 p-4 backdrop-blur-sm" role="dialog" aria-modal="true" aria-label={title} onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="animate-pop w-full max-w-[520px] rounded-3xl bg-card p-6 shadow-[0_24px_80px_-12px_rgba(0,0,0,.45)]">
        <div className="flex items-center">
          <h2 className="text-xl font-extrabold tracking-tight">{title}</h2>
          <button aria-label="Close" onClick={onClose} className="ml-auto flex size-8 cursor-pointer items-center justify-center rounded-full bg-muted text-muted-foreground hover:text-foreground"><X className="size-4" /></button>
        </div>
        {message && <p className={tone === 'danger' ? 'mt-3 rounded-xl bg-danger-soft px-3 py-2 text-sm text-danger' : 'mt-2 text-sm text-muted-foreground'}>{message}</p>}
        <div className="mt-5"><HelpBlock reason={tone === 'danger' ? message : undefined} /></div>
      </div>
    </div>
  )
}
