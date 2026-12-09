/* Bill printing from the screen: thermal (via Rust, ESC/POS) or A4 invoice (via the system print dialog). */
import { v3, type BillDetail, type Settings } from './api'

const esc = (s: string) => s.replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]!)
const rs = (p: number) => (p / 100).toLocaleString('en-IN', { minimumFractionDigits: 2, maximumFractionDigits: 2 })

const ONES = ['', 'One', 'Two', 'Three', 'Four', 'Five', 'Six', 'Seven', 'Eight', 'Nine', 'Ten', 'Eleven', 'Twelve', 'Thirteen', 'Fourteen', 'Fifteen', 'Sixteen', 'Seventeen', 'Eighteen', 'Nineteen']
const TENS = ['', '', 'Twenty', 'Thirty', 'Forty', 'Fifty', 'Sixty', 'Seventy', 'Eighty', 'Ninety']
function two(n: number) { return n < 20 ? ONES[n] : `${TENS[Math.floor(n / 10)]}${n % 10 ? ` ${ONES[n % 10]}` : ''}` }
function three(n: number) { return n >= 100 ? `${ONES[Math.floor(n / 100)]} Hundred${n % 100 ? ` ${two(n % 100)}` : ''}` : two(n) }

/** 125050 paise → "One Thousand Two Hundred Fifty Rupees and Fifty Paise Only" (Indian system: lakh, crore). */
export function amountInWords(paise: number): string {
  let n = Math.floor(paise / 100)
  const p = paise % 100
  if (n === 0 && p === 0) return 'Zero Rupees Only'
  const parts: string[] = []
  const crore = Math.floor(n / 1e7); n %= 1e7
  const lakh = Math.floor(n / 1e5); n %= 1e5
  const thousand = Math.floor(n / 1000); n %= 1000
  if (crore) parts.push(`${three(crore)} Crore`)
  if (lakh) parts.push(`${two(lakh)} Lakh`)
  if (thousand) parts.push(`${two(thousand)} Thousand`)
  if (n) parts.push(three(n))
  let out = parts.length ? `${parts.join(' ')} Rupees` : ''
  if (p) out += `${out ? ' and ' : ''}${two(p)} Paise`
  return `${out} Only`
}

export function a4Html(d: BillDetail): string {
  const s = d.shop
  const gstin = s.gstin?.trim()
  const pay = d.payments.map(([m, a]) => `${m === 'Credit' ? 'Due' : m} ₹${rs(a)}`).join(' + ')
  const date = new Date(d.created_at)
  const rows = d.lines
    .map((l, i) => `<tr><td>${i + 1}</td><td>${esc(l.name)}</td><td class="r">${l.qty}</td><td class="r">${rs(l.price)}</td><td class="r">${l.gst}%</td><td class="r">${rs(l.amount)}</td></tr>`)
    .join('')
  const gstRows = d.gst_rows
    .filter((g) => g.rate > 0)
    .map((g) => `<tr><td>${g.rate}%</td><td class="r">${rs(g.taxable)}</td><td class="r">${rs(Math.floor(g.tax / 2))}</td><td class="r">${rs(g.tax - Math.floor(g.tax / 2))}</td><td class="r">${rs(g.tax)}</td></tr>`)
    .join('')
  return `<!DOCTYPE html><html><head><meta charset="utf-8"><title>${esc(d.no)}</title><style>
@page{size:A4;margin:14mm}
*{box-sizing:border-box}body{font-family:'Segoe UI',Arial,sans-serif;color:#111;font-size:12px;margin:0}
h1{font-size:22px;margin:0}.muted{color:#555}.r{text-align:right}
.top{display:flex;justify-content:space-between;align-items:flex-start;border-bottom:2px solid #111;padding-bottom:10px}
.tag{font-size:15px;font-weight:700;letter-spacing:.08em;border:1.5px solid #111;padding:4px 10px;border-radius:4px}
.grid{display:grid;grid-template-columns:1fr 1fr;gap:12px;margin:12px 0}
.box{border:1px solid #ccc;border-radius:6px;padding:8px 10px}.box b{display:block;margin-bottom:3px;font-size:11px;color:#555;text-transform:uppercase;letter-spacing:.05em}
table{width:100%;border-collapse:collapse;margin-top:6px}th,td{padding:6px 8px;border-bottom:1px solid #ddd}th{background:#f2f2f2;text-align:left;font-size:11px;text-transform:uppercase}
.tot{width:300px;margin-left:auto;margin-top:8px}.tot td{border:0;padding:3px 8px}.grand td{font-size:16px;font-weight:800;border-top:2px solid #111;padding-top:6px}
.words{margin-top:10px;font-weight:600}.foot{display:flex;justify-content:space-between;margin-top:40px}.sign{text-align:center;border-top:1px solid #111;padding-top:4px;width:200px}
</style></head><body>
<div class="top"><div><h1>${esc(s.shop_name ?? '')}</h1>${s.address ? `<div class="muted">${esc(s.address)}</div>` : ''}${s.phone ? `<div class="muted">Phone: ${esc(s.phone)}</div>` : ''}${gstin ? `<div><b>GSTIN: ${esc(gstin)}</b></div>` : ''}</div>
<div class="tag">${gstin ? 'TAX INVOICE' : 'INVOICE'}</div></div>
<div class="grid"><div class="box"><b>Bill to</b>${esc(d.customer)}${d.phone ? `<br>Mobile: ${esc(d.phone)}` : ''}${d.customer_address ? `<br>${esc(d.customer_address)}` : ''}${d.customer_gstin ? `<br>GSTIN: ${esc(d.customer_gstin)}` : ''}</div>
<div class="box"><b>Invoice</b>No: <b style="display:inline;color:#111;font-size:12px;text-transform:none">${esc(d.no)}</b><br>Date: ${date.toLocaleDateString('en-IN')} ${date.toLocaleTimeString('en-IN', { hour: '2-digit', minute: '2-digit' })}${d.place ? `<br>${esc(d.place)}` : ''}${d.user ? `<br>Billed by: ${esc(d.user)}` : ''}</div></div>
<table><thead><tr><th>#</th><th>Item</th><th class="r">Qty</th><th class="r">Rate</th><th class="r">GST</th><th class="r">Amount</th></tr></thead><tbody>${rows}</tbody></table>
<table class="tot"><tr><td>Subtotal</td><td class="r">${rs(d.subtotal)}</td></tr>${d.discount ? `<tr><td>Discount</td><td class="r">−${rs(d.discount)}</td></tr>` : ''}<tr><td>GST</td><td class="r">${rs(d.gst)}</td></tr>${d.round_off ? `<tr><td>Round off</td><td class="r">${rs(d.round_off)}</td></tr>` : ''}<tr class="grand"><td>Total</td><td class="r">₹${rs(d.total)}</td></tr></table>
<div class="words">${amountInWords(d.total)}</div>
${gstRows ? `<table style="width:60%;margin-top:14px"><thead><tr><th>GST rate</th><th class="r">Taxable</th><th class="r">CGST</th><th class="r">SGST</th><th class="r">Total tax</th></tr></thead><tbody>${gstRows}</tbody></table>` : ''}
${pay ? `<p>Payment: <b>${esc(pay)}</b></p>` : ''}
<div class="foot"><div class="muted">${esc(s.print_footer || 'Thank you for your business!')}</div><div class="sign">For ${esc(s.shop_name ?? '')}<br><br>Authorised signatory</div></div>
</body></html>`
}

/** Opens the system print dialog with an A4 invoice. */
export async function printA4(no: string) {
  const html = a4Html(await v3.billDetail(no))
  const frame = document.createElement('iframe')
  frame.style.cssText = 'position:fixed;width:0;height:0;border:0;right:0;bottom:0'
  document.body.appendChild(frame)
  await new Promise<void>((resolve) => {
    frame.onload = () => resolve()
    frame.srcdoc = html
  })
  frame.contentWindow?.focus()
  frame.contentWindow?.print()
  setTimeout(() => frame.remove(), 60_000)
}

/** Prints a bill in the format chosen in Settings → Printing. */
export function printBill(no: string, settings: Settings): Promise<void> {
  return settings.print_bill_format === 'a4' ? printA4(no) : v3.printBill(no)
}
