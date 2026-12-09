import { useEffect, useState } from 'react'
import { api, v3, type Token } from '../lib/api'

/** Full-screen token display for a TV (opened as its own window). Read-only; refreshes every 3 seconds. */
export function TokenTv() {
  const [tokens, setTokens] = useState<Token[]>([])
  const [shop, setShop] = useState('')
  useEffect(() => {
    document.documentElement.classList.add('dark')
    const load = () => v3.listTokens().then(setTokens).catch(() => {})
    load()
    api.getSettings().then((s) => setShop(s.shop_name ?? '')).catch(() => {})
    const t = setInterval(load, 3000)
    return () => clearInterval(t)
  }, [])
  const col = (title: string, list: Token[], tone: string) => (
    <section className="flex flex-1 flex-col rounded-3xl bg-card p-8">
      <h2 className={`text-4xl font-extrabold tracking-tight ${tone}`}>{title}</h2>
      <div className="mt-6 grid grid-cols-[repeat(auto-fill,minmax(180px,1fr))] content-start gap-5">
        {list.map((t) => <div key={t.no} className={`num animate-pop rounded-3xl bg-muted py-6 text-center text-[88px] leading-none font-extrabold ${tone}`}>{t.no}</div>)}
      </div>
    </section>
  )
  return (
    <div className="flex min-h-screen flex-col gap-6 bg-background p-8 text-foreground">
      <h1 className="text-center text-3xl font-extrabold tracking-tight">{shop}</h1>
      <div className="flex flex-1 gap-6">
        {col('Preparing', tokens.filter((t) => t.status === 'preparing'), 'text-warning')}
        {col('Ready — please collect', tokens.filter((t) => t.status === 'ready'), 'text-success')}
      </div>
      <p className="text-center text-sm font-semibold text-muted-foreground">HoReCa One</p>
    </div>
  )
}
