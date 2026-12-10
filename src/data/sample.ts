/* Types + browser-demo items. In the desktop app items come from SQLite. All amounts are integer paise. */

export type Item = {
  id: number
  code: string
  name: string
  hsn: string
  price: number // paise, GST se pehle
  gst: number // percent
  stock: number
  cat: Category
  kind?: 'goods' | 'menu' | 'service'
  veg?: boolean
  track_stock?: boolean
  gst_incl?: boolean
  /** sold out for now: hidden from QR menus, cannot be ordered */
  off?: boolean
}

export type Category = 'Grocery' | 'Dairy' | 'Home Care' | 'Snacks' | 'Personal' | 'Beverages' | 'Main Course' | 'Breads' | 'Rice' | 'Desserts'
export const categories = ['All', 'Grocery', 'Dairy', 'Home Care', 'Snacks', 'Personal'] as const

/** Fixed colour per category (CSS variable) */
export const catColor: Record<Category, string> = {
  Grocery: 'var(--c-orange)',
  Dairy: 'var(--c-blue)',
  'Home Care': 'var(--c-teal)',
  Snacks: 'var(--c-pink)',
  Personal: 'var(--c-purple)',
  Beverages: 'var(--c-teal)',
  'Main Course': 'var(--c-orange)',
  Breads: 'var(--c-indigo)',
  Rice: 'var(--c-green)',
  Desserts: 'var(--c-purple)',
}

export type PaymentMode = 'Cash' | 'UPI' | 'Card' | 'Credit'

export const catalog: Item[] = [
  { id: 1, code: 'R101', name: 'Basmati Rice 5kg', hsn: '1006', price: 54000, gst: 5, stock: 42, cat: 'Grocery' },
  { id: 2, code: 'G201', name: 'Amul Ghee 1L', hsn: '0405', price: 62000, gst: 12, stock: 18, cat: 'Dairy' },
  { id: 3, code: 'S301', name: 'Tata Salt 1kg', hsn: '2501', price: 2800, gst: 0, stock: 120, cat: 'Grocery' },
  { id: 4, code: 'D401', name: 'Surf Excel 2kg', hsn: '3402', price: 39800, gst: 18, stock: 6, cat: 'Home Care' },
  { id: 5, code: 'B501', name: 'Parle-G Family Pack', hsn: '1905', price: 8500, gst: 18, stock: 64, cat: 'Snacks' },
  { id: 6, code: 'O601', name: 'Fortune Mustard Oil 1L', hsn: '1514', price: 17500, gst: 5, stock: 3, cat: 'Grocery' },
  { id: 7, code: 'T701', name: 'Tata Tea Gold 500g', hsn: '0902', price: 31000, gst: 5, stock: 25, cat: 'Grocery' },
  { id: 8, code: 'A801', name: 'Aashirvaad Atta 10kg', hsn: '1101', price: 46500, gst: 0, stock: 14, cat: 'Grocery' },
  { id: 9, code: 'C901', name: 'Colgate Strong Teeth 200g', hsn: '3306', price: 11800, gst: 18, stock: 2, cat: 'Personal' },
  { id: 10, code: 'M110', name: 'Maggi Noodles 12 Pack', hsn: '1902', price: 16800, gst: 12, stock: 30, cat: 'Snacks' },
]
