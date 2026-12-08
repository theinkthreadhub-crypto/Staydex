/* Single entry point to the database.
 * Desktop (Tauri): Rust + SQLite.  Browser demo: in-memory sample data so the web demo still works. */
import { invoke } from '@tauri-apps/api/core'
import { catalog, type Item, type PaymentMode } from '../data/sample'

export type BillSummary = { no: string; customer: string; mode: PaymentMode; total: number; created_at: string; synced: boolean }
export type Stats = {
  today_sales: number
  today_bills: number
  yesterday_sales: number
  credit_total: number
  credit_customers: number
  low_stock: string[]
  pending_sync: number
  week: { day: string; amount: number }[]
  mix: Partial<Record<PaymentMode, number>>
}
export type NewBill = { customer: string; mode: PaymentMode; discount: number; lines: { item_id: number; qty: number }[] }
export type Settings = Record<string, string>

export const isDesktop = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window

/* Bill totals — identical to Rust (db.rs compute_totals). Used for display only; Rust computes the saved values. */
export function computeTotals(lines: { price: number; qty: number; gst: number }[], discountPaise: number) {
  const sub = lines.reduce((s, l) => s + l.price * l.qty, 0)
  const discount = Math.min(Math.max(discountPaise, 0), sub)
  const factor = sub ? (sub - discount) / sub : 0
  const gst = Math.round(lines.reduce((s, l) => s + (l.price * l.qty * l.gst) / 100, 0) * factor)
  const raw = sub - discount + gst
  const total = Math.round(raw / 100) * 100
  return { sub, discount, gst, roundOff: total - raw, total, count: lines.reduce((s, l) => s + l.qty, 0) }
}

// ------------------------------------------------------------------ browser demo store

const ymd = (d: Date) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
const daysAgo = (n: number) => { const d = new Date(); d.setDate(d.getDate() - n); return d }

const mem = (() => {
  const items: Item[] = catalog.map((i) => ({ ...i }))
  const bills: (BillSummary & { day: string })[] = []
  const settings: Settings = { shop_name: 'Demo Kirana Store', owner_name: 'Sir', daily_goal: '6000000' }
  // demo sales for the previous 6 days so the chart is not empty
  const pastSales = [3200000, 4100000, 3800000, 4600000, 2900000, 5200000]
  let seq = 0
  pastSales.forEach((amt, i) => {
    const d = daysAgo(6 - i)
    seq++
    bills.push({ no: `INV-${String(seq).padStart(5, '0')}`, customer: 'Walk-in Customer', mode: (['UPI', 'Cash', 'Card', 'Credit'] as const)[i % 4], total: amt, created_at: d.toISOString(), synced: true, day: ymd(d) })
  })
  const today: [string, PaymentMode, number][] = [
    ['Gupta Kirana', 'UPI', 542000], ['Rohit Verma', 'Cash', 86000], ['Sharma Traders', 'Credit', 1860000], ['Walk-in Customer', 'UPI', 124000],
  ]
  today.forEach(([customer, mode, total], i) => {
    seq++
    bills.push({ no: `INV-${String(seq).padStart(5, '0')}`, customer, mode, total, created_at: new Date(Date.now() - (4 - i) * 1800e3).toISOString(), synced: i < 2, day: ymd(new Date()) })
  })
  return { items, bills, settings, next: () => `INV-${String(seq + 1).padStart(5, '0')}`, bump: () => ++seq }
})()

const delay = <T,>(v: T) => new Promise<T>((r) => setTimeout(() => r(v), 60))

// ------------------------------------------------------------------ public API

export const api = {
  getSettings: (): Promise<Settings> => (isDesktop ? invoke('get_settings') : delay({ ...mem.settings })),

  saveSettings: (values: Settings): Promise<void> => {
    if (isDesktop) return invoke('save_settings', { values })
    Object.assign(mem.settings, values)
    return delay(undefined)
  },

  listItems: (): Promise<Item[]> => (isDesktop ? invoke('list_items') : delay(mem.items.map((i) => ({ ...i })))),

  listBills: (limit = 50, offset = 0): Promise<BillSummary[]> =>
    isDesktop ? invoke('list_bills', { limit, offset }) : delay([...mem.bills].reverse().slice(offset, offset + limit)),

  nextBillNo: (): Promise<string> => (isDesktop ? invoke('next_bill_no') : delay(mem.next())),

  saveBill: (bill: NewBill): Promise<BillSummary> => {
    if (isDesktop) return invoke('save_bill', { bill })
    const lines = bill.lines.map((l) => {
      const it = mem.items.find((i) => i.id === l.item_id)!
      it.stock -= l.qty
      return { price: it.price, qty: l.qty, gst: it.gst }
    })
    const t = computeTotals(lines, bill.discount)
    const no = `INV-${String(mem.bump()).padStart(5, '0')}`
    const b = { no, customer: bill.customer.trim() || 'Walk-in Customer', mode: bill.mode, total: t.total, created_at: new Date().toISOString(), synced: false, day: ymd(new Date()) }
    mem.bills.push(b)
    return delay(b)
  },

  stats: (): Promise<Stats> => {
    if (isDesktop) return invoke('stats')
    const t = ymd(new Date())
    const y = ymd(daysAgo(1))
    const sum = (f: (b: (typeof mem.bills)[number]) => boolean) => mem.bills.filter(f).reduce((s, b) => s + b.total, 0)
    const mix: Stats['mix'] = {}
    mem.bills.forEach((b) => (mix[b.mode] = (mix[b.mode] ?? 0) + b.total))
    const credit = mem.bills.filter((b) => b.mode === 'Credit')
    return delay({
      today_sales: sum((b) => b.day === t),
      today_bills: mem.bills.filter((b) => b.day === t).length,
      yesterday_sales: sum((b) => b.day === y),
      credit_total: credit.reduce((s, b) => s + b.total, 0),
      credit_customers: new Set(credit.map((b) => b.customer)).size,
      low_stock: mem.items.filter((i) => i.stock <= 6).sort((a, b) => a.stock - b.stock).map((i) => i.name),
      pending_sync: mem.bills.filter((b) => !b.synced).length,
      week: [6, 5, 4, 3, 2, 1, 0].map((n) => { const d = ymd(daysAgo(n)); return { day: d, amount: sum((b) => b.day === d) } }),
      mix,
    })
  },

  markAllSynced: (): Promise<number> => {
    if (isDesktop) return invoke('mark_all_synced')
    let n = 0
    mem.bills.forEach((b) => { if (!b.synced) { b.synced = true; n++ } })
    return delay(n)
  },
}
