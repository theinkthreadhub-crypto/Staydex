/* Single entry point to the database.
 * Desktop (Tauri): Rust + SQLite.  Browser demo: in-memory sample data so the web demo still works. */
import { invoke } from '@tauri-apps/api/core'
import { catalog, type Item, type PaymentMode } from '../data/sample'

export type BillSummary = { no: string; customer: string; mode: PaymentMode; total: number; created_at: string; synced: boolean; token?: number }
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
export type NewBill = { customer: string; phone?: string; mode: PaymentMode; discount: number; lines: { item_id: number; qty: number; opts?: number[] }[] }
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
  getSettings: (): Promise<Settings> => (isDesktop ? invoke('get_settings') : delay({ ...mem.settings, edition: 'retail' })),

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

// ------------------------------------------------------------------ v0.2: users, HoReCa, reports, WhatsApp

export type Role = 'owner' | 'manager' | 'cashier' | 'waiter'
export type User = { id: number; phone: string; name: string; role: Role }
export type Edition = 'retail' | 'restaurant' | 'hotel'
export type RunningView = { order_id: number; kind: 'table' | 'counter' | 'room'; table_id: number | null; name: string; amount: number; unsent: number; opened_at: string; pending_qr: number }
export type KotEvent = { id: number; no: number; place: string; items: string; qty: number; user: string; created_at: string }
export type TableView = { id: number; name: string; area: string; seats: number; qr_token: string; order_id: number | null; guests: number; amount: number; unsent: number; opened_at: string | null; pending_qr: number; booking?: string | null }
export type OrderLine = { id: number; item_id: number; name: string; qty: number; price: number; gst: number; note: string; source: 'pos' | 'qr'; kot_no: number | null; opts?: string }
/** A size (its price replaces the item price) or an add-on (price added); paise before GST. */
export type ItemOption = { id: number; item_id: number; kind: 'size' | 'addon'; name: string; price: number }
/** A KOT on the kitchen display: lines with their station, and ready / served per station. */
export type KdsKot = { no: number; place: string; at: string; user: string; lines: { name: string; qty: number; note: string; station: string }[]; status: Record<string, 'ready' | 'served'> }
/** Kitchen station (Settings → Printing): own KOT printer and the menu categories it makes. */
export type Station = { name: string; printer: string; cats: string[] }
/** Signing in with a mobile number that owns several hotels: the error lists them to choose from. */
export function chooseHotels(err: string): { code: string; name: string }[] {
  const i = err.indexOf('CHOOSE_HOTEL:')
  if (i < 0) return []
  try { return JSON.parse(err.slice(i + 13)) } catch { return [] }
}
export type ComboPart = { combo_id: number; item_id: number; qty: number; name: string }
export type Extras = { options: ItemOption[]; parts: ComboPart[] }
/** A line sent to the PC: item, quantity and the chosen option ids. */
export type LineIn = { item_id: number; qty: number; opts?: number[] }
export type OrderView = { id: number; table: string | null; room: string | null; guests: number; customer: string; phone: string; opened_at: string; lines: OrderLine[] }
export type Kot = { no: number; table: string; created_at: string; lines: [string, number, string][] }
export type QrRequest = { id: number; table: string; name: string; phone: string; created_at: string; lines: [string, number, string, number][] }
export type RoomView = { id: number; no: string; type: string; rate: number; gst: number; status: 'ready' | 'cleaning' | 'blocked' | 'occupied'; stay_id: number | null; guest: string | null; phone: string | null; check_in: string | null; nights: number | null; advance: number | null; service_total: number
  floor: string; capacity: number; stay_rate: number; id_proof: string | null; group: string | null; arrival: Bar | null; due_out: boolean; overdue: boolean }
/** A booking (`resv`) or an in-house guest (`stay`) on the room calendar. */
export type Bar = { kind: 'resv' | 'stay'; id: number; room_id: number; start: string; nights: number; guest: string; phone: string; group: string; advance: number; overdue: boolean }
export type RoomCalendar = { days: string[]; rooms: { id: number; no: string; type: string; floor: string; rate: number; status: string }[]; bars: Bar[] }
export type FolioLine = { id: number; kind: string; name: string; qty: number; price: number; gst: number; folio: 'guest' | 'company'; at: string; user: string; void: boolean }
export type FolioPay = { id: number; kind: 'advance' | 'payment' | 'refund'; mode: string; amount: number; note: string; at: string; user: string }
export type Folio = { stay_id: number; room_no: string; room_type: string; guest: string; phone: string; check_in: string; nights: number; rate: number; gst: number; company: string; company_gstin: string; company_pays: '' | 'room' | 'all'; lines: FolioLine[]; payments: FolioPay[]; guest_total: number; company_total: number; paid: number; balance: number }
export type HkRoom = { id: number; no: string; type: string; floor: string; state: 'dirty' | 'stayover' | 'clean' | 'maintenance'; by: string; guest: string; arrival: boolean; tickets: number }
export type Ticket = { id: number; room_id: number | null; room: string; issue: string; priority: 'low' | 'normal' | 'urgent'; status: 'open' | 'done'; block: boolean; note: string; created_at: string; done_at: string | null; user: string }
export type Found = { id: number; room: string; item: string; found_by: string; found_at: string; status: 'kept' | 'returned' | 'disposed'; returned_to: string; done_at: string | null }
export type AuditDay = { day: string; at: string; user: string; rooms: number; occupied: number; room_revenue: number; posted: number; no_shows: number; sales: number; cash: number; online: number }
export type HotelReport = { days: { day: string; occupied: number; rooms: number; room_revenue: number }[]; rooms: number; room_nights: number; room_revenue: number; occupancy_bp: number; adr: number; revpar: number; sources: [string, number, number][]; arrivals: number; departures: number; no_shows: number; cancellations: number }
export type RateRules = { weekend_pct: number; busy_at: number; busy_pct: number; seasons: { name: string; from: string; to: string; pct: number }[] }
export type WebBooking = { on: boolean; cloud: boolean; link: string; note: string; checkin: string }
/** Table bookings: online page, opening hours, how long a booking holds the table (minutes), WhatsApp reminders. */
export type TableBooking = { on: boolean; cloud: boolean; link: string; note: string; open: string; close: string; slot: number; reminders: boolean }
export type RoomInput = { id?: number; no: string; type: string; floor: string; rate: number; gst: number; capacity: number }
export type CheckInInput = { room_id: number; guest: string; phone: string; id_proof: string; guests: number; nights: number; advance: number; id_type?: string; address?: string; resv_id?: number | null; rate?: number; reg?: GuestReg | null }
/** Settings → WhatsApp → Automatic messages (auto.rs). */
export type AutoSettings = { alerts_on: boolean; alert_phone: string; alert_discount_pct: number; fb_on: boolean; fb_delay_min: number; google_review_url: string; auto_bday: boolean; auto_bday_msg: string; auto_anniv_msg: string; auto_miss: boolean; miss_days: number; auto_miss_msg: string; welcome_on: boolean; wifi_name: string; wifi_password: string; checkout_time: string }
export type FeedbackList = { items: { at: string; kind: string; bill: string; name: string; phone: string; stars: number; comment: string }[]; sent: number; answered: number; average: number }
/** Reports → Owner reports (owner.rs). Money in paise. */
export type OwnerReportKind = 'cancellations' | 'purchases' | 'consumption' | 'item_profit' | 'dues' | 'pnl'
export type Cancellations = {
  bills: { no: string; day: string; total: number; cashier: string; by: string; at: string; reason: string; deleted: boolean }[]
  edits: { no: string; total: number; by: string; at: string; reason: string }[]
  items: { at: string; place: string; item: string; qty: number; amount: number; by: string }[]
  orders: { at: string; by: string; detail: string }[]
  by_user: { user: string; bills: number; bill_amount: number; items: number; item_amount: number; edits: number }[]
}
export type PurchaseSummary = {
  suppliers: { supplier: string; invoices: number; taxable: number; gst: number; total: number; paid: number; due: number }[]
  items: { name: string; unit: string; qty: number; amount: number; avg_rate: number; min_rate: number; max_rate: number; last_rate: number }[]
}
export type Consumption = {
  materials: { name: string; unit: string; cost: number; opening: number; purchased: number; used: number; wasted: number; adjusted: number; closing: number; used_value: number; wasted_value: number; adjusted_value: number }[]
  waste: { at: string; material: string; unit: string; qty: number; value: number; note: string; by: string }[]
  used_value: number; wasted_value: number; missing_value: number
}
export type ItemProfits = {
  items: { item_id: number; name: string; category: string; qty: number; sales: number; unit_cost: number; cost: number; profit: number; cost_pct: number; cost_from: '' | 'recipe' | 'purchase' }[]
  sales: number; cost: number; profit: number; unknown_sales: number
}
export type Ageing = { name: string; phone: string; due: number; d0_30: number; d31_60: number; d61_90: number; d90: number; oldest: string }
export type DuesAgeing = { customers: Ageing[]; suppliers: Ageing[]; customer_total: Ageing; supplier_total: Ageing }
export type ProfitLoss = { sales: number; gst_collected: number; other_income: { name: string; amount: number }[]; purchases: number; purchase_gst: number; expenses: { name: string; amount: number }[]; total_income: number; total_cost: number; profit: number; recipe_cost: number }
/** Police register / Form C details of a guest (Rooms → Guest register). */
export type ForeignDoc = { dob: string; passport_no: string; passport_place: string; passport_issued: string; passport_expiry: string; visa_no: string; visa_type: string; visa_place: string; visa_issued: string; visa_expiry: string; arrived_india: string; arrived_from: string; contact_abroad: string }
export type GuestReg = { gender: string; age: number; nationality: string; coming_from: string; going_to: string; purpose: string; foreign: ForeignDoc }
export type RegRow = { stay_id: number; room: string; guest: string; phone: string; address: string; id_type: string; id_proof: string; guests: number; check_in: string; check_out: string | null; status: 'in' | 'out'; reg: GuestReg; has_photo: boolean; missing: string[] }
export type GuestEdit = { stay_id: number; guest: string; phone: string; id_type: string; id_proof: string; address: string; reg: GuestReg }
export type PreCheck = { guest: string; phone: string; address: string; id_type: string; id_proof: string; guests: number; eta: string; reg: GuestReg }
export type PreCheckView = { data: PreCheck | null; at: string; has_photo: boolean; link_sent: boolean }
export type LinkSent = { url: string; message: string; queued: boolean }
export type GroupInput = { guest: string; phone: string; start_at: string; nights: number; rooms: number[]; advance: number; note: string; group?: string; source?: string; rate?: number; agent_id?: number | null }
export type ReportQuery = { level: 'bill' | 'line'; dim: string; from: string; to: string; mode?: string; source?: string }
export type ReportRow = { key: string; bills: number; qty: number; sales: number; avg: number; discount: number; gst: number }
export type DayBook = { from: string; to: string; bills: number; sales: number; taxable: number; gst: number; discount: number; by_mode: [string, number, number][]; by_source: [string, number, number][]; top_items: [string, number, number][]; first_bill: string | null; last_bill: string | null; kots: number; cancelled_items: number; cancelled_orders: number; qr_accepted: number; qr_rejected: number; check_ins: number; check_outs: number; open_tables: number; credit_outstanding: number }
export type BillRow = { no: string; created_at: string; customer: string; phone: string; mode: string; source: string; user: string; discount: number; gst: number; total: number }
export type WaStatus = { available: boolean; running: boolean; state: 'off' | 'connecting' | 'qr' | 'open' | 'logged_out' | 'error'; qr: string | null; me: string | null; error: string | null }
export type WaMsg = { id: number; to_number: string; body: string; kind: string; status: 'pending' | 'sent' | 'failed'; attempts: number; last_error: string; created_at: string }
export type ItemInput = { id?: number; name: string; cat: string; price: number; gst: number; veg: boolean; kind: 'menu' | 'goods'; code?: string; gst_incl?: boolean }

const desktopOnly = <T,>(): Promise<T> => Promise.reject(new Error('Available in the Setu desktop app'))
const call = <T,>(cmd: string, args?: Record<string, unknown>): Promise<T> => (isDesktop ? invoke<T>(cmd, args).catch((err) => { reportError(`command ${cmd}`, err); throw err }) : desktopOnly<T>())

/** Sends a failure to the Error log (Settings → Logs); never throws. */
export function reportError(source: string, err: unknown, detail = '') {
  if (!isDesktop || source === 'command log_error') return
  const message = String((err as Error)?.message ?? err).replace(/^Error: /, '')
  invoke('log_error', { source, message, detail: detail || String((err as Error)?.stack ?? '').slice(0, 2000) }).catch(() => {})
}
export const invokeRaw = call

export type SearchHit = { kind: 'customer' | 'item' | 'bill' | 'booking' | 'guest' | 'room' | 'table'; key: string; label: string; sub: string }

export const v2 = {
  saveSettingsAny: (values: Settings): Promise<void> => api.saveSettings(values),
  hasUsers: (): Promise<boolean> => (isDesktop ? invoke('has_users') : delay(true)),
  login: (phone: string, pin: string): Promise<User> =>
    isDesktop ? invoke('login', { phone, pin }) : delay({ id: 1, phone, name: 'Demo Owner', role: 'owner' as Role }),
  logout: (): Promise<void> => (isDesktop ? invoke('logout') : delay(undefined)),
  setupBusiness: (input: { edition: Edition; values: Settings; owner_name: string; owner_phone: string; pin: string }): Promise<User> => call('setup_business', { input }),
  listUsers: (): Promise<User[]> => call('list_users'),
  addUser: (phone: string, name: string, role: Role, pin: string): Promise<User> => call('add_user', { phone, name, role, pin }),
  removeUser: (id: number): Promise<void> => call('remove_user', { id }),

  saveItem: (item: ItemInput): Promise<Item> => call('save_item', { item }),
  deleteItem: (id: number): Promise<void> => call('delete_item', { id }),

  listTables: (): Promise<TableView[]> => call('list_tables'),
  addTable: (name: string, area: string, seats: number): Promise<void> => call('add_table', { name, area, seats }),
  openTable: (tableId: number, guests: number): Promise<OrderView> => call('open_table', { tableId, guests }),
  getOrder: (orderId: number): Promise<OrderView> => call('get_order', { orderId }),
  addOrderItem: (orderId: number, itemId: number, qty: number, note = '', opts: number[] = []): Promise<OrderView> => call('add_order_item', { orderId, itemId, qty, note, opts }),
  setLineQty: (lineId: number, qty: number): Promise<OrderView> => call('set_line_qty', { lineId, qty }),
  setOrderCustomer: (orderId: number, customer: string, phone: string, guests: number): Promise<void> => call('set_order_customer', { orderId, customer, phone, guests }),
  sendKot: (orderId: number): Promise<Kot | null> => call('send_kot', { orderId }),
  billOrder: (input: { order_id: number; mode: PaymentMode; discount: number; customer: string; phone: string }): Promise<BillSummary> => call('bill_order', { input }),
  cancelOrder: (orderId: number, reason: string): Promise<void> => call('cancel_order', { orderId, reason }),
  listQrRequests: (): Promise<QrRequest[]> => call('list_qr_requests'),
  acceptQr: (id: number): Promise<Kot | null> => call('accept_qr_request', { id }),
  rejectQr: (id: number): Promise<void> => call('reject_qr_request', { id }),
  lanInfo: (): Promise<{ ip: string | null; port: number; running: boolean }> => call('lan_info'),

  listRooms: (): Promise<RoomView[]> => call('list_rooms'),
  checkIn: (input: CheckInInput): Promise<number> => call('check_in', { input }),
  guestRegister: (from: string, to: string): Promise<RegRow[]> => call('guest_register', { from, to }),
  autoSettings: (): Promise<AutoSettings> => call('auto_settings'),
  saveAutoSettings: (input: AutoSettings): Promise<void> => call('save_auto_settings', { input }),
  feedbackList: (from: string, to: string): Promise<FeedbackList> => call('feedback_list', { from, to }),
  ownerReport: <T,>(kind: OwnerReportKind, from: string, to: string): Promise<T> => call('owner_report', { kind, from, to }),
  editGuest: (input: GuestEdit): Promise<void> => call('edit_guest', { input }),
  sendCheckinLink: (resvId: number, whatsapp: boolean): Promise<LinkSent> => call('send_checkin_link', { resvId, whatsapp }),
  onlineCheckin: (resvId: number): Promise<PreCheckView> => call('online_checkin', { resvId }),
  saveRoom: (input: RoomInput): Promise<number> => call('save_room', { input }),
  deleteRoom: (id: number): Promise<void> => call('delete_room', { id }),
  roomCalendar: (from: string, days: number): Promise<RoomCalendar> => call('room_calendar', { from, days }),
  /** drag-and-drop on the calendar: booking to another room / day */
  moveBooking: (id: number, roomId: number, start: string): Promise<void> => call('move_booking', { id, roomId, start }),
  saveGroupBooking: (input: GroupInput): Promise<number[]> => call('save_group_booking', { input }),
  extendStay: (stayId: number, nights: number): Promise<void> => call('extend_stay', { stayId, nights }),
  getFolio: (stayId: number, nights?: number): Promise<Folio> => call('get_folio', { stayId, nights: nights ?? null }),
  /** kind: laundry | minibar | extra_bed | late_checkout | other; price in paise */
  postCharge: (input: { stay_id: number; kind: string; name: string; qty: number; price: number; gst: number; gst_incl: boolean; folio?: string }): Promise<number> => call('post_charge', { input }),
  voidCharge: (id: number, reason: string): Promise<void> => call('void_charge', { id, reason }),
  folioPayment: (stayId: number, kind: 'advance' | 'payment' | 'refund', mode: string, amount: number, note = ''): Promise<number> => call('folio_payment', { stayId, kind, mode, amount, note }),
  setFolioCompany: (stayId: number, company: string, gstin: string, pays: '' | 'room' | 'all'): Promise<void> => call('set_folio_company', { stayId, company, gstin, pays }),
  /** counter lines, or a whole table order, to a guest's room folio */
  postToRoom: (stayId: number, lines: { item_id: number; qty: number; opts?: number[] }[], orderId?: number): Promise<number> => call('post_to_room', { stayId, lines, orderId: orderId ?? null }),
  checkOutFolio: (input: { stay_id: number; nights: number; mode: PaymentMode; split: Pay[]; discount: number; company_mode?: string }): Promise<BillSummary[]> => call('check_out_folio', { input }),
  housekeeping: (): Promise<HkRoom[]> => call('housekeeping'),
  hkAssign: (roomId: number, by: string): Promise<void> => call('hk_assign', { roomId, by }),
  hkClean: (roomId: number): Promise<void> => call('hk_clean', { roomId }),
  maintTickets: (openOnly: boolean): Promise<Ticket[]> => call('maint_tickets', { openOnly }),
  addMaintTicket: (roomId: number | null, issue: string, priority: string, block: boolean): Promise<number> => call('add_maint_ticket', { roomId, issue, priority, block }),
  closeMaintTicket: (id: number, note: string): Promise<void> => call('close_maint_ticket', { id, note }),
  lostFound: (): Promise<Found[]> => call('lost_found'),
  addLostFound: (roomId: number | null, item: string, foundBy: string): Promise<number> => call('add_lost_found', { roomId, item, foundBy }),
  closeLostFound: (id: number, status: 'returned' | 'disposed', to: string): Promise<void> => call('close_lost_found', { id, status, to }),
  nightAudit: (day: string, noShows: boolean): Promise<AuditDay> => call('night_audit', { day, noShows }),
  /** → [next day to close, last audits] */
  nightAudits: (): Promise<[string, AuditDay[]]> => call('night_audits'),
  hotelReport: (from: string, to: string): Promise<HotelReport> => call('hotel_report', { from, to }),
  rateRules: (): Promise<RateRules> => call('rate_rules'),
  saveRateRules: (rules: RateRules): Promise<void> => call('save_rate_rules', { rules }),
  /** → [average per night, total] before GST, rate rules applied */
  suggestRate: (roomId: number, start: string, nights: number): Promise<[number, number]> => call('suggest_rate', { roomId, start, nights }),
  webBookingInfo: (): Promise<WebBooking> => call('web_booking_info'),
  saveWebBooking: (on: boolean, note: string, checkin: string): Promise<void> => call('save_web_booking', { on, note, checkin }),
  tableBookingInfo: (): Promise<TableBooking> => call('table_booking_info'),
  saveTableBooking: (t: TableBooking): Promise<void> => call('save_table_booking', { on: t.on, note: t.note, open: t.open, close: t.close, slot: t.slot, reminders: t.reminders }),
  /** keepRate: the guest keeps paying the old room's rate */
  transferRoom: (stayId: number, toRoom: number, reason: string, keepRate: boolean): Promise<void> => call('transfer_room', { stayId, toRoom, reason, keepRate }),
  roomServiceOrder: (stayId: number): Promise<OrderView> => call('room_service_order', { stayId }),
  checkOut: (input: { stay_id: number; nights: number; mode: PaymentMode; discount: number }): Promise<BillSummary> => call('check_out', { input }),
  setRoomStatus: (roomId: number, status: 'ready' | 'cleaning' | 'blocked'): Promise<void> => call('set_room_status', { roomId, status }),

  runReport: (query: ReportQuery): Promise<ReportRow[]> => call('run_report', { query }),
  dayBook: (from: string, to: string): Promise<DayBook> => call('day_book', { from, to }),
  sendDayBook: (from: string, to: string): Promise<string> => call('send_day_book', { from, to }),
  billRegister: (from: string, to: string, search: string, limit = 100, offset = 0, mode = '', source = ''): Promise<BillRow[]> => call('bill_register', { from, to, search, mode, source, limit, offset }),
  registerSummary: (from: string, to: string, search: string, mode = '', source = ''): Promise<RegisterSummary> => call('register_summary', { from, to, search, mode, source }),
  sendReportWhatsapp: (to: string, text: string, name: string, bytes: Uint8Array): Promise<string> => call('send_report_whatsapp', { to, text, name, bytes: Array.from(bytes) }),
  exportCsv: (name: string, content: string): Promise<string> => call('export_csv', { name, content }),

  waStatus: (): Promise<WaStatus> => call('wa_status'),
  waStart: (): Promise<WaStatus> => call('wa_start'),
  waStop: (): Promise<void> => call('wa_stop'),
  waLogout: (): Promise<void> => call('wa_logout'),
  waRecent: (limit = 50): Promise<WaMsg[]> => call('wa_recent', { limit }),
  waRetry: (id: number): Promise<void> => call('wa_retry', { id }),
  waTest: (to: string): Promise<void> => call('wa_test', { to }),
}

export const ymdLocal = (d: Date) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`

// ------------------------------------------------------------------ v0.3: printing, payments, customers, bookings, accounts, staff, import, backup

export type Pay = { mode: PaymentMode; amount: number }
export type Printer = { name: string; is_default: boolean; kind: 'thermal' | 'page' | 'unknown'; width: 58 | 80 }
export type BillDetail = {
  no: string; created_at: string; customer: string; phone: string; customer_gstin: string; customer_address: string; place: string; user: string
  lines: { item_id: number; name: string; qty: number; price: number; gst: number; amount: number; opts?: string }[]
  subtotal: number; discount: number; gst: number; round_off: number; total: number
  gst_rows: { rate: number; taxable: number; tax: number }[]; payments: [string, number][]; shop: Settings
  mode: string; source: string; cancelled: boolean; deleted?: boolean; cancel_reason: string
}
export type Customer = { id: number; phone: string; name: string; address: string; gstin: string; birthday: string; anniversary: string; notes: string; visits: number; spent: number; last_visit: string | null; due: number; points?: number }
export type CustomerInput = { phone: string; name: string; address: string; gstin: string; birthday: string; anniversary: string; notes: string }
export type Reservation = { id: number; kind: 'table' | 'room'; guest: string; phone: string; party: number; table_id: number | null; room_id: number | null; place: string; start_at: string; nights: number; advance: number; note: string; status: 'booked' | 'arrived' | 'cancelled' | 'no_show'; group?: string; source?: string; rate?: number; agent_id?: number | null; ci_sent?: boolean; ci_at?: string }
export type ResvInput = { id?: number; kind: 'table' | 'room'; guest: string; phone: string; party: number; table_id: number | null; room_id: number | null; start_at: string; nights: number; advance: number; note: string; group?: string; source?: string; rate?: number; agent_id?: number | null }
export type CashMode = 'Cash' | 'UPI' | 'Card' | 'Bank'
export type CashEntry = { id: number; day: string; kind: 'income' | 'expense'; category: string; amount: number; mode: CashMode; note: string; user: string; created_at: string; auto: boolean }
export type Employee = { id?: number; name: string; phone: string; job: string; pay_type: 'monthly' | 'daily'; salary: number; joined: string; active: boolean }
export type SalaryRow = { employee_id: number; name: string; phone: string; pay_type: 'monthly' | 'daily'; rate: number; days_in_month: number; present: number; absent: number; half: number; leave: number; unmarked: number; paid_days: number; gross: number; advance: number; paid: [number, string] | null }
export type SupportState = { on: boolean; minutes_left: number; message: string; message_at: string; actions: [string, string][] }
export type ImportResult = { added: number; updated: number; skipped: number; errors: string[] }
export type BackupFile = { path: string; name: string; size: number; modified: string }
export type BackupInfo = { default_dir: string; extra_dir: string; drives: string[]; backups: BackupFile[]; db_size: number }
export type DayBook3 = DayBook & { income: number; expense: number; income_by: [string, number, number][]; expense_by: [string, number, number][]; cash_in_hand: number; net: number; reservations: number; cancelled_bills: [number, number]; deleted_bills: [number, number] }

export const v3 = {
  saveBill: (bill: NewBill & { split: Pay[]; whatsapp?: boolean; channel?: string; day?: string; redeem?: number }): Promise<BillSummary> => (isDesktop ? invoke('save_bill', { bill }) : api.saveBill(bill)),
  billOrder: (input: { order_id: number; mode: PaymentMode; discount: number; customer: string; phone: string; split: Pay[]; whatsapp?: boolean; redeem?: number }): Promise<BillSummary> => call('bill_order', { input }),
  checkOut: (input: { stay_id: number; nights: number; mode: PaymentMode; discount: number; split: Pay[] }): Promise<BillSummary> => call('check_out', { input }),

  listPrinters: (): Promise<Printer[]> => call('list_printers'),
  printBill: (no: string): Promise<void> => call('print_bill', { no }),
  printKot: (kotNo: number): Promise<void> => call('print_kot', { kotNo }),
  kitchenDisplay: (from: string, to: string): Promise<KdsKot[]> => call('kitchen_display', { from, to }),
  /** status: 'ready' | 'served' | '' (back to cooking) */
  setKotStatus: (no: number, station: string, status: string): Promise<void> => call('set_kot_status', { no, station, status }),
  printTest: (printer: string, width: number): Promise<void> => call('print_test', { printer, width }),
  printOrder: (orderId: number, discount: number): Promise<void> => call('print_order', { orderId, discount }),
  counterKot: (lines: LineIn[], customer: string, print: boolean): Promise<number> => call('counter_kot', { lines, customer, print }),
  printPreview: (kind: 'bill' | 'kot'): Promise<string> => call('print_preview', { kind }),
  billDetail: (no: string): Promise<BillDetail> => call('bill_detail', { no }),
  saveDownload: (name: string, bytes: Uint8Array, open = true): Promise<string> => call('save_download', { name, bytes: Array.from(bytes), open }),
  fySessions: (): Promise<[string, string, string, number, number][]> => call('fy_sessions'),
  cancelBill: (no: string, reason: string): Promise<void> => call('cancel_bill', { no, reason }),
  deleteBill: (no: string, reason: string): Promise<void> => call('delete_bill', { no, reason }),
  openCounterOrder: (customer: string, phone: string, lines: LineIn[], sent: LineIn[], kotNo: number | null): Promise<OrderView> => call('open_counter_order', { customer, phone, lines, sent, kotNo }),
  listRunning: (): Promise<RunningView[]> => call('list_running'),
  kotsAfter: (after: number): Promise<KotEvent[]> => call('kots_after', { after }),
  editBill: (input: { no: string; customer: string; phone: string; mode: PaymentMode; discount: number; lines: LineIn[]; split: Pay[]; reason: string }): Promise<BillSummary> => call('edit_bill', { input }),
  billHistory: (no: string): Promise<[string, string, string, string, string][]> => call('bill_history', { no }),
  reportBills: (q: { level: string; dim: string; from: string; to: string; mode?: string; source?: string }, key: string): Promise<BillRow[]> => call('report_bills', { q, key }),
  listKots: (from: string, to: string): Promise<[number, string, string, string, number, string][]> => call('list_kots', { from, to }),
  setRolePerms: (role: string, perms: string[]): Promise<void> => call('set_role_perms', { role, perms }),
  licenceInfo: (): Promise<LicenceInfo> => call('licence_info'),
  applyFeatureKey: (key: string): Promise<LicenceInfo> => call('apply_feature_key', { key }),
  /** Asks the cloud for a new plan key now; the answer says what happened */
  checkPlanKey: (): Promise<string> => call('check_plan_key'),
  setEdition: (edition: Edition): Promise<void> => call('set_edition', { edition }),
  listMaterials: (): Promise<Material[]> => call('list_materials'),
  saveMaterial: (m: Material): Promise<Material> => call('save_material', { m }),
  deleteMaterial: (id: number): Promise<void> => call('delete_material', { id }),
  adjustStock: (id: number, qty: number, kind: 'wastage' | 'adjust', note: string): Promise<void> => call('adjust_stock', { id, qty, kind, note }),
  listMoves: (from: string, to: string): Promise<StockMove[]> => call('list_moves', { from, to }),
  getRecipe: (itemId: number): Promise<RecipeRow[]> => call('get_recipe', { itemId }),
  recipeItems: (): Promise<number[]> => call('recipe_items'),
  saveRecipe: (itemId: number, rows: RecipeRow[]): Promise<void> => call('save_recipe', { itemId, rows }),
  listSuppliers: (): Promise<Supplier[]> => call('list_suppliers'),
  saveSupplier: (s: Supplier): Promise<number> => call('save_supplier', { s }),
  paySupplier: (id: number, amount: number, mode: string, note: string): Promise<void> => call('pay_supplier', { id, amount, mode, note }),
  savePurchase: (p: PurchaseInput): Promise<number> => call('save_purchase', { p }),
  listPurchases: (from: string, to: string): Promise<PurchaseRow[]> => call('list_purchases', { from, to }),
  cancelPurchase: (id: number): Promise<void> => call('cancel_purchase', { id }),
  listTokens: (): Promise<Token[]> => call('list_tokens'),
  setToken: (no: number, status: 'preparing' | 'ready' | 'served'): Promise<void> => call('set_token', { no, status }),
  openTokenTv: (): Promise<void> => call('open_token_tv'),
  outletLinks: (): Promise<OutletLink[]> => call('outlet_links'),
  setOutletLinks: (links: OutletLink[]): Promise<void> => call('set_outlet_links', { links }),
  outlets: (from: string, to: string): Promise<OutletSummary[]> => call('outlets', { from, to }),
  checkUpdate: (): Promise<UpdateInfo> => call('check_update'),
  cloudStatus: (): Promise<CloudStatus> => call('cloud_status'),
  cloudSave: (url: string, hotel: string, key: string, on: boolean, every: number): Promise<void> => call('cloud_save', { url, hotel, key, on, every }),
  cloudLink: (url: string, hotel: string, password: string, newPassword = ''): Promise<CloudLink> => call('cloud_link', { url, hotel, password, newPassword }),
  cloudTest: (): Promise<string> => call('cloud_test'),
  cloudSyncNow: (): Promise<number> => call('cloud_sync_now'),
  cloudFullBackup: (): Promise<string> => call('cloud_full_backup'),
  cloudFullInfo: (): Promise<CloudCopy> => call('cloud_full_info'),
  cloudFullRestore: (): Promise<string> => call('cloud_full_restore'),
  installUpdate: (url: string): Promise<void> => call('install_update', { url }),
  installUpdateFile: (path: string): Promise<void> => call('install_update_file', { path }),
  openLink: (url: string): Promise<void> => call('open_link', { url }),
  supportStart: (): Promise<string> => call('support_start'),
  supportStop: (): Promise<void> => call('support_stop'),
  supportState: (): Promise<SupportState> => call('support_state'),
  remoteHelp: (): Promise<'opened' | 'download'> => call('remote_help'),
  listCalls: (): Promise<GuestCall[]> => call('list_calls'),
  doneCall: (id: number): Promise<void> => call('done_call', { id }),
  attendanceLink: (): Promise<string> => call('attendance_link'),
  setAttPin: (employeeId: number, pin: string): Promise<void> => call('set_att_pin', { employeeId, pin }),
  attPunches: (day: string): Promise<PunchRow[]> => call('att_punches', { day }),
  crmAudience: (kind: string): Promise<Customer[]> => call('crm_audience', { kind }),
  setItemOff: (id: number, off: boolean): Promise<Item> => call('set_item_off', { id, off }),
  listItemExtras: (): Promise<Extras> => call('list_item_extras'),
  /** Tally Prime import XML for a period → [saved path, bills] */
  tallyExport: (from: string, to: string): Promise<[string, number]> => call('tally_export', { from, to }),
  /** GST e-invoice JSON (B2B bills) for a period → [saved path, invoices, skipped bills with reason] */
  einvoiceExport: (from: string, to: string): Promise<[string, number, string[]]> => call('einvoice_export', { from, to }),
  saveItemExtras: (itemId: number, options: Omit<ItemOption, 'item_id'>[], parts: { item_id: number; qty: number }[], gstIncl: boolean): Promise<Extras> => call('save_item_extras', { itemId, options, parts, gstIncl }),
  mobileInfo: (): Promise<MobileInfo> => call('mobile_info'),
  mobileSignOut: (id: number): Promise<void> => call('mobile_sign_out', { id }),
  qrLinks: (): Promise<Record<number, string>> => call('qr_links'),
  printerHealth: (): Promise<PrinterHealth[]> => call('printer_health'),
  clearPrintQueue: (printer: string, ids: number[]): Promise<number> => call('clear_print_queue', { printer, ids }),
  setPrintingPaused: (paused: boolean): Promise<void> => call('set_printing_paused', { paused }),
  printHistory: (): Promise<LogRow[]> => call('print_history'),
  auditLog: (from: string, to: string, search: string): Promise<LogRow[]> => call('audit_log', { from, to, search }),
  errorLog: (): Promise<LogRow[]> => call('error_log'),
  clearErrorLog: (): Promise<void> => call('clear_error_log'),
  sendOffer: (phones: string[], message: string): Promise<number> => call('send_offer', { phones, message }),
  listDocuments: (): Promise<DocInfo[]> => call('list_documents'),
  addDocument: (path: string, name: string): Promise<void> => call('add_document', { path, name }),
  openDocument: (id: number): Promise<void> => call('open_document', { id }),
  removeDocument: (id: number): Promise<void> => call('remove_document', { id }),

  listCustomers: (search: string, limit = 100, offset = 0): Promise<Customer[]> => call('list_customers', { search, limit, offset }),
  /** Top-bar search (Ctrl + K): customers, items, bills, bookings, guests, rooms, tables */
  globalSearch: (q: string): Promise<SearchHit[]> => call('global_search', { q }),
  findCustomer: (phone: string): Promise<Customer | null> => (isDesktop ? invoke('find_customer', { phone }) : delay(null)),
  saveCustomer: (input: CustomerInput): Promise<void> => call('save_customer', { input }),
  customerBills: (phone: string, name: string): Promise<{ no: string; day: string; total: number; mode: string }[]> => call('customer_bills', { phone, name }),
  listDues: (): Promise<[string, number][]> => call('list_dues'),
  receiveDue: (customer: string, amount: number, mode: CashMode): Promise<number> => call('receive_due', { customer, amount, mode }),

  saveReservation: (input: ResvInput): Promise<number> => call('save_reservation', { input }),
  listReservations: (from: string, to: string): Promise<Reservation[]> => call('list_reservations', { from, to }),
  setReservationStatus: (id: number, status: Reservation['status']): Promise<void> => call('set_reservation_status', { id, status }),

  addCash: (input: { kind: 'income' | 'expense'; category: string; amount: number; mode: CashMode; note: string; day?: string }): Promise<number> => call('add_cash', { input }),
  listCash: (from: string, to: string): Promise<CashEntry[]> => call('list_cash', { from, to }),
  deleteCash: (id: number): Promise<void> => call('delete_cash', { id }),

  listEmployees: (): Promise<Employee[]> => call('list_employees'),
  saveEmployee: (input: Employee): Promise<number> => call('save_employee', { input }),
  getAttendance: (day: string): Promise<[number, string][]> => call('get_attendance', { day }),
  markAttendance: (day: string, marks: [number, string][]): Promise<void> => call('mark_attendance', { day, marks }),
  addAdvance: (employeeId: number, amount: number, mode: CashMode, note: string): Promise<void> => call('add_advance', { employeeId, amount, mode, note }),
  salarySheet: (month: string): Promise<SalaryRow[]> => call('salary_sheet', { month }),
  paySalary: (employeeId: number, month: string, bonus: number, deduction: number, mode: CashMode, days?: number): Promise<number> => call('pay_salary', { employeeId, month, bonus, deduction, mode, days: days ?? null }),

  importItems: (path: string, kind: 'menu' | 'goods', priceInclGst: boolean): Promise<ImportResult> => call('import_items', { path, kind, priceInclGst }),
  importBills: (path: string, ratesInclGst: boolean): Promise<ImportResult> => call('import_bills', { path, ratesInclGst }),
  importCustomers: (path: string): Promise<ImportResult> => call('import_customers', { path }),
  importStock: (path: string): Promise<ImportResult> => call('import_stock', { path }),

  backupInfo: (): Promise<BackupInfo> => call('backup_info'),
  backupNow: (): Promise<string[]> => call('backup_now'),
  setBackupDir: (path: string): Promise<string> => call('set_backup_dir', { path }),
  restoreBackup: (path: string): Promise<string> => call('restore_backup', { path }),

  waSendText: (to: string, text: string): Promise<string> => call('wa_send_text', { to, text }),
  dayBook: (from: string, to: string): Promise<DayBook3> => call('day_book', { from, to }),
}

/** Opens the system file / folder picker (desktop only). */
export async function pickFile(opts: { directory?: boolean; filters?: { name: string; extensions: string[] }[]; title?: string }): Promise<string | null> {
  if (!isDesktop) throw new Error('Available in the Setu desktop app')
  return invoke<string | null>('pick_path', { directory: opts.directory ?? false, title: opts.title ?? 'Choose', filters: opts.filters ?? [] })
}

export type LicenceInfo = { valid_until: string; days_left: number | null; blocked: string; limited: string; warning: string; trial: boolean; business_id: string; features: [string, string, boolean][]; key_applied: boolean; edition: string; edition_locked: boolean }
export type Material = { id: number; name: string; unit: string; stock: number; min_stock: number; cost: number }
export type StockMove = { at: string; name: string; unit: string; qty: number; kind: string; reference: string; note: string; user: string }
export type RecipeRow = { material_id: number; qty: number; name?: string; unit?: string }
export type Supplier = { id: number; name: string; phone: string; gstin: string; address: string; due: number; purchases: number }
export type PurchaseInput = { supplier_id: number; invoice_no: string; day: string; lines: { kind: 'material' | 'item'; id: number; qty: number; rate: number; gst: number }[]; paid: number; mode: string; note: string }
export type PurchaseRow = { id: number; day: string; supplier: string; invoice_no: string; items: string; gst: number; total: number; paid: number; cancelled: boolean }
export type Token = { no: number; bill_no: string; status: 'preparing' | 'ready' | 'served'; at: string }
export type OutletLink = { name: string; path: string }
export type OutletSummary = { name: string; path: string; this_pc: boolean; bills: number; sales: number; gst: number; due: number; last_bill: string; error: string }
export type PrinterHealth = { name: string; port: string; driver: string; is_default: boolean; state: 'ready' | 'offline' | 'paused' | 'error' | 'busy'; problems: string[]; jobs: { id: number; document: string; status: string; pages: number; submitted: string }[] }
export type CloudCopy = { at: string | null; size: number; bills: number; last_bill: string; shop: string; version: string; sent_at: string }
export type MobileInfo = { address: string | null; running: boolean; cloud_on: boolean; internet: boolean; shop_code: string; devices: [number, string, string, string, string][] }
export type RegisterSummary = { bills: number; total: number; gst: number; discount: number; cancelled: [number, number]; deleted: [number, number] }
export type LogRow = { id: number; at: string; a: string; b: string; c: string; ok: boolean }
export type GuestCall = { id: number; table: string; kind: 'waiter' | 'water' | 'bill'; created_at: string }
export type PunchRow = { employee_id: number; name: string; first_in: string | null; last_out: string | null; inside: boolean }
export type DocInfo = { id: number; name: string; file: string; size: number; user: string; created_at: string }
export type UpdateInfo = { current: string; latest: string; available: boolean; url: string; notes: string }
export type CloudLink = { hotel: string; name: string; owner: string; phone: string; business_type: string; features: string[] }
export type CloudStatus = { configured: boolean; on: boolean; url: string; hotel: string; every_min: number; pending: number; last_ok: string; last_try: string; last_error: string; sent_total: number }

export type Hall = { id: number; name: string; capacity: number; rate: number; gst: number }
export type EventExtra = { name: string; amount: number; gst: number }
export type EventStatus = 'enquiry' | 'tentative' | 'confirmed' | 'done' | 'cancelled'
export type EventInput = { id: number; hall_id: number; title: string; kind: string; client: string; phone: string; company: string; gstin: string; day: string; start_time: string; end_time: string; guests: number; status: EventStatus; hall_rate: number; plate_rate: number; plate_gst: number; plates: number; extras: EventExtra[]; menu: string; notes: string }
export type EventView = EventInput & { hall: string; hall_gst: number; bill_no: string | null; total: number; paid: number }
export type Agent = { id: number; name: string; phone: string; gstin: string; pct: number; due: number }
export type Commission = { id: number; agent: string; guest: string; bill_no: string | null; base: number; pct: number; amount: number; status: 'due' | 'paid' | 'cancelled'; at: string; paid_at: string | null; mode: string }

/** Banquet & events, travel agents, guest ID photos (HoReCa One 0.9). */
export const v5 = {
  halls: (): Promise<Hall[]> => call('list_halls'),
  saveHall: (hall: Hall): Promise<number> => call('save_hall', { hall }),
  deleteHall: (id: number): Promise<void> => call('delete_hall', { id }),
  events: (from: string, to: string): Promise<EventView[]> => call('list_events', { from, to }),
  saveEvent: (input: EventInput): Promise<number> => call('save_event', { input }),
  setEventStatus: (id: number, status: EventStatus): Promise<void> => call('set_event_status', { id, status }),
  eventPayment: (id: number, kind: 'advance' | 'refund', mode: string, amount: number): Promise<void> => call('event_payment', { id, kind, mode, amount }),
  billEvent: (id: number, mode: PaymentMode, discount: number, split: Pay[]): Promise<BillSummary> => call('bill_event', { id, mode, discount, split }),
  agents: (): Promise<Agent[]> => call('list_agents'),
  saveAgent: (agent: Agent): Promise<number> => call('save_agent', { agent }),
  deleteAgent: (id: number): Promise<void> => call('delete_agent', { id }),
  setAgent: (kind: 'booking' | 'stay', id: number, agent: number | null): Promise<void> => call('set_agent', { kind, id, agent }),
  commissions: (onlyDue: boolean): Promise<Commission[]> => call('agent_commissions', { onlyDue }),
  payAgent: (agentId: number, mode: string): Promise<number> => call('pay_agent', { agentId, mode }),
  saveIdPhoto: (stayId: number, path: string): Promise<void> => call('save_id_photo', { stayId, path }),
  openIdPhoto: (stayId: number): Promise<void> => call('open_id_photo', { stayId }),
}
