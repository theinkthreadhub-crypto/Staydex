import QRCode from 'qrcode'
import { Globe, LogOut, RefreshCw, Smartphone, Wifi } from 'lucide-react'
import { useCallback, useEffect, useState } from 'react'
import { Badge, Button, Card } from '../components/ui'
import { v2, v3, type MobileInfo } from '../lib/api'
import { cn } from '../lib/utils'

/** Download link of the phone app (one app for the owner and the staff). */
export const APP_URL = 'https://github.com/theinkthreadhub-crypto/Staydex/releases/download/horeca-app-v1.1.0/HoReCa-One-App-1.1.0.apk'
const ROLE: Record<string, string> = { owner: 'Owner', manager: 'Manager', cashier: 'Cashier', waiter: 'Waiter' }
const when = (iso: string) => new Date(iso).toLocaleString('en-IN', { day: '2-digit', month: 'short', hour: 'numeric', minute: '2-digit' })

/** Settings → Phone app: download QR, this PC's address, and the phones signed in (sign them out). */
export function PhoneApp({ role, notify }: { role: string; notify: (m: string) => void }) {
  const [info, setInfo] = useState<MobileInfo | null>(null)
  const [qr, setQr] = useState('')
  const [busy, setBusy] = useState(false)
  const can = role === 'owner' || role === 'manager'
  const load = useCallback(async () => {
    setBusy(true)
    try { setInfo(await v3.mobileInfo()) } catch (err) { notify(String(err)) } finally { setBusy(false) }
  }, [notify])
  useEffect(() => { load(); QRCode.toDataURL(APP_URL, { margin: 1, width: 220 }).then(setQr).catch(() => {}) }, [load])
  const out = async (id: number, name: string) => {
    try { await v3.mobileSignOut(id); notify(`${name} signed out of the phone app`); load() } catch (err) { notify(String(err).replace(/^Error: /, '')) }
  }
  return (
    <div className="flex flex-col gap-5">
      <Card className="flex flex-wrap items-center gap-6 p-6">
        {qr && <img src={qr} alt="QR code to download the HoReCa One phone app" className="size-[150px] rounded-2xl bg-white p-2" />}
        <div className="min-w-[260px] flex-1">
          <h2 className="text-lg font-extrabold">HoReCa One phone app</h2>
          <p className="mt-1 text-sm text-muted-foreground">One app for the owner and the staff (Android). Scan this QR with the phone camera to download it and install it. Open it once on the shop Wi-Fi: it finds this PC by itself, and later works outside the shop too (Cloud sync).</p>
          <ul className="mt-3 flex flex-col gap-1 text-sm">
            <li><b>Owner and manager:</b> today's sale, bills (cancelled and deleted shown apart), settle bills, change menu prices, mark items sold out, and see the shop from anywhere (needs Cloud sync).</li>
            <li><b>Cashier:</b> tables, orders, KOT, settle bills. <b>Waiter:</b> tables, orders, KOT (prints here), print the bill, guest calls. Everyone: own attendance IN/OUT.</li>
            <li>What each role may do follows Settings → Users & roles (billing, discount, due, menu, reports).</li>
            <li><b>When this PC is off:</b> the owner and managers still see the last numbers and can make bills in the app (numbered APP/26-27/00001…); they are added here by themselves when this PC is on and online. Sign in on the phone once while this PC is on.</li>
            <li>Sign in with the mobile number and PIN from Settings → Users. Add a user with the Waiter role for each waiter.</li>
          </ul>
        </div>
      </Card>

      <Card className="flex flex-wrap items-center gap-4 p-6">
        <span className={cn('flex size-11 items-center justify-center rounded-xl text-white', info?.address ? 'bg-success' : 'bg-warning')}><Wifi className="size-6" aria-hidden /></span>
        <div className="min-w-0 flex-1">
          <p className="text-sm font-semibold text-muted-foreground">This PC on the Wi-Fi</p>
          <p className="num text-2xl font-extrabold tracking-tight">{info?.address ?? (info ? 'No network found' : '…')}</p>
          <p className="text-sm text-muted-foreground">{info?.running ? 'If the app does not find this PC, type this address in the app.' : 'The phone app works with the restaurant and hotel editions.'}</p>
        </div>
        <Button variant="ghost" disabled={busy} onClick={load}><RefreshCw className={cn('size-4', busy && 'animate-spin')} aria-hidden /> Refresh</Button>
      </Card>

      <Card className="flex flex-wrap items-center gap-4 p-6">
        <span className={cn('flex size-11 items-center justify-center rounded-xl text-white', info?.internet ? 'bg-success' : 'bg-muted-foreground')}><Globe className="size-6" aria-hidden /></span>
        <div className="min-w-[240px] flex-1">
          <p className="text-sm font-semibold text-muted-foreground">Phone app over the internet (mobile data)</p>
          {info?.cloud_on ? (
            <>
              <p className="text-2xl font-extrabold tracking-tight">Shop code <span className="num">{info.shop_code}</span></p>
              <p className="text-sm text-muted-foreground">{info.internet ? 'On. Outside the shop the app works through the cloud while this PC is on and online. Attendance only on the Wi-Fi.' : 'Off. The app works only on the shop Wi-Fi.'}</p>
            </>
          ) : (
            <p className="text-sm text-muted-foreground">Connect Settings → Cloud sync to use the app outside the shop.</p>
          )}
        </div>
        {info?.cloud_on && can && (
          <Button variant="secondary" onClick={() => v2.saveSettingsAny({ phone_cloud: info.internet ? '0' : '1' }).then(() => { notify(info.internet ? 'Phone app: shop Wi-Fi only' : 'Phone app works over the internet'); load() }).catch((err) => notify(String(err)))}>{info.internet ? 'Turn off' : 'Turn on'}</Button>
        )}
      </Card>

      <Card className="p-6">
        <h2 className="text-lg font-extrabold">Phones signed in</h2>
        <p className="text-sm text-muted-foreground">Sign out a lost phone or a staff member who left. Removing a user in Settings → Users also signs them out.</p>
        <div className="mt-4 flex flex-col divide-y">
          {info?.devices.map(([id, name, r, device, seen]) => (
            <div key={id} className="flex items-center gap-3 py-3">
              <span className="flex size-10 items-center justify-center rounded-xl bg-muted"><Smartphone className="size-5 text-muted-foreground" aria-hidden /></span>
              <div className="min-w-0 flex-1">
                <p className="truncate font-bold">{name} <Badge tone={r === 'owner' || r === 'manager' ? 'primary' : 'success'}>{ROLE[r] ?? r}</Badge></p>
                <p className="truncate text-xs text-muted-foreground">{device || 'Phone'} · last used {when(seen)}</p>
              </div>
              <Button variant="ghost" size="sm" disabled={!can} onClick={() => out(id, name)}><LogOut className="size-4" aria-hidden /> Sign out</Button>
            </div>
          ))}
          {info && !info.devices.length && <p className="py-6 text-center text-sm text-muted-foreground">No phone has signed in yet.</p>}
        </div>
      </Card>
    </div>
  )
}
