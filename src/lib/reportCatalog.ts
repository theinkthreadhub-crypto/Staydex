/* The report catalog. Every report is a definition run by one engine (Rust reports::run),
 * so new reports are added here as data, never as new SQL. */

export type Measure = 'sales' | 'bills' | 'avg' | 'discount' | 'gst' | 'qty'
export type ReportDef = {
  id: string
  group: string
  name: string
  level: 'bill' | 'line'
  dim: string
  measure: Measure
  mode?: 'Cash' | 'UPI' | 'Card' | 'Credit'
  source?: 'counter' | 'table' | 'room'
  hotelOnly?: boolean
  horecaOnly?: boolean
}

const billDims: { dim: string; label: string; hotelOnly?: boolean; horecaOnly?: boolean }[] = [
  { dim: 'day', label: 'by day' },
  { dim: 'month', label: 'by month' },
  { dim: 'weekday', label: 'by weekday' },
  { dim: 'hour', label: 'by hour' },
  { dim: 'mode', label: 'by payment mode' },
  { dim: 'source', label: 'by counter / table / room', horecaOnly: true },
  { dim: 'customer', label: 'by customer' },
  { dim: 'cashier', label: 'by cashier' },
  { dim: 'table', label: 'by table', horecaOnly: true },
  { dim: 'room', label: 'by room', hotelOnly: true },
]
const billMeasures: { m: Measure; label: string }[] = [
  { m: 'sales', label: 'Sales' },
  { m: 'bills', label: 'Bill count' },
  { m: 'avg', label: 'Average bill' },
  { m: 'discount', label: 'Discounts' },
  { m: 'gst', label: 'GST collected' },
]
const lineDims = [
  { dim: 'item', label: 'by item' },
  { dim: 'category', label: 'by category' },
  { dim: 'gst_rate', label: 'by GST rate' },
  { dim: 'veg', label: 'by veg / non-veg', horecaOnly: true },
]
const lineMeasures: { m: Measure; label: string }[] = [
  { m: 'qty', label: 'Quantity sold' },
  { m: 'sales', label: 'Item sales' },
  { m: 'gst', label: 'GST on items' },
]
const modes = ['Cash', 'UPI', 'Card', 'Credit'] as const
const sources = [
  { s: 'counter', label: 'Counter' },
  { s: 'table', label: 'Dine-in' },
  { s: 'room', label: 'Rooms', hotelOnly: true },
] as const

function build(): ReportDef[] {
  const out: ReportDef[] = []
  const add = (r: Omit<ReportDef, 'id'>) => out.push({ ...r, id: String(out.length + 1) })
  // 1. Sales and bills by every bill dimension
  for (const d of billDims)
    for (const m of billMeasures) add({ group: m.label, name: `${m.label} ${d.label}`, level: 'bill', dim: d.dim, measure: m.m, hotelOnly: d.hotelOnly, horecaOnly: d.horecaOnly })
  // 2. Items, categories and tax
  for (const d of lineDims)
    for (const m of lineMeasures) add({ group: 'Items and tax', name: `${m.label} ${d.label}`, level: 'line', dim: d.dim, measure: m.m, horecaOnly: d.horecaOnly })
  add({ group: 'Items and tax', name: 'Quantity sold by day', level: 'line', dim: 'day', measure: 'qty' })
  add({ group: 'Items and tax', name: 'Quantity sold by month', level: 'line', dim: 'month', measure: 'qty' })
  // 3. One payment mode at a time
  for (const mode of modes) {
    for (const d of ['day', 'month', 'hour', 'customer', 'cashier']) {
      const dd = billDims.find((x) => x.dim === d)!
      add({ group: `${mode} payments`, name: `${mode} sales ${dd.label}`, level: 'bill', dim: d, measure: 'sales', mode })
    }
    for (const d of lineDims.slice(0, 2))
      for (const m of lineMeasures.slice(0, 2)) add({ group: `${mode} payments`, name: `${mode} · ${m.label.toLowerCase()} ${d.label}`, level: 'line', dim: d.dim, measure: m.m, mode })
  }
  // 4. Counter vs dine-in vs rooms
  for (const src of sources) {
    for (const d of ['day', 'month', 'hour', 'cashier']) {
      const dd = billDims.find((x) => x.dim === d)!
      add({ group: `${src.label} sales`, name: `${src.label} sales ${dd.label}`, level: 'bill', dim: d, measure: 'sales', source: src.s, horecaOnly: true, hotelOnly: 'hotelOnly' in src })
    }
    for (const d of lineDims.slice(0, 2))
      for (const m of lineMeasures.slice(0, 2)) add({ group: `${src.label} sales`, name: `${src.label} · ${m.label.toLowerCase()} ${d.label}`, level: 'line', dim: d.dim, measure: m.m, source: src.s, horecaOnly: true, hotelOnly: 'hotelOnly' in src })
  }
  return out
}

export const REPORTS: ReportDef[] = build()

export const weekdayName = (k: string) => ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'][Number(k)] ?? k
export const hourName = (k: string) => {
  const h = Number(k)
  return `${((h + 11) % 12) + 1} ${h < 12 ? 'AM' : 'PM'} – ${((h + 12) % 12) + 1} ${h + 1 < 12 || h + 1 === 24 ? 'AM' : 'PM'}`
}
