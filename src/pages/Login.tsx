import { Lock } from 'lucide-react'
import { useState, type FormEvent } from 'react'
import { Button, Card, Input } from '../components/ui'
import { Field } from './Setup'

/** Sign in with mobile number (login ID) and PIN. */
export function Login({ shopName, onLogin }: { shopName: string; onLogin: (phone: string, pin: string) => Promise<void> }) {
  const [phone, setPhone] = useState(() => localStorage.getItem('setu.lastPhone') ?? '')
  const [pin, setPin] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')

  const submit = async (e: FormEvent) => {
    e.preventDefault()
    setBusy(true)
    setError('')
    try {
      await onLogin(phone, pin)
      try { localStorage.setItem('setu.lastPhone', phone) } catch { /* storage unavailable */ }
    } catch (err) {
      setError(String(err))
      setPin('')
      setBusy(false)
    }
  }

  return (
    <div className="flex min-h-screen items-center justify-center p-6">
      <Card className="animate-pop w-full max-w-[420px] p-8">
        <img src="/horeca-icon.png" alt="HoReCa One" className="size-14 rounded-2xl shadow-[0_10px_24px_-10px_rgba(0,0,0,.5)]" />
        <h1 className="mt-6 text-[30px] leading-tight font-extrabold tracking-[-0.035em]">Welcome back</h1>
        <p className="mt-1 text-[15px] text-muted-foreground">{shopName}</p>
        <form onSubmit={submit} className="mt-6 flex flex-col gap-4">
          <Field label="Mobile number">
            <Input autoFocus={!phone} value={phone} onChange={(e) => setPhone(e.target.value.replace(/\D/g, '').slice(0, 10))} inputMode="numeric" placeholder="9876543210" />
          </Field>
          <Field label="PIN">
            <Input autoFocus={!!phone} type="password" value={pin} onChange={(e) => setPin(e.target.value.replace(/\D/g, '').slice(0, 6))} inputMode="numeric" autoComplete="current-password" />
          </Field>
          {error && <p role="alert" className="rounded-xl bg-danger-soft px-4 py-3 text-sm font-medium text-danger">{error}</p>}
          <Button type="submit" size="lg" disabled={busy || phone.length !== 10 || pin.length < 4} className="w-full">
            <Lock className="size-4" aria-hidden /> Unlock
          </Button>
        </form>
        <p className="mt-5 text-center text-xs text-muted-foreground">5 wrong PINs lock the login for 5 minutes.</p>
      </Card>
    </div>
  )
}
