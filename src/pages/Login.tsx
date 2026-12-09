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
    <div className="flex min-h-[calc(100vh-48px)] items-center justify-center p-6">
      <Card className="animate-pop w-full max-w-[420px] p-8">
        <div aria-hidden className="flex size-14 items-center justify-center rounded-2xl bg-gradient-to-br from-[#0a84ff] to-[#5e5ce6] text-2xl font-extrabold text-white">{(shopName.trim()[0] ?? 'H').toUpperCase()}</div>
        <h1 className="mt-6 text-[30px] leading-tight font-extrabold tracking-[-0.035em]">{shopName}</h1>
        <p className="mt-1 text-[15px] text-muted-foreground">Welcome back. Sign in to continue.</p>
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
