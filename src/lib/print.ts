/* Bill printing from the screen: thermal (via Rust, ESC/POS) or A4 invoice (via the system print dialog). */
import { v3, type BillDetail, type BillRow, type Settings } from './api'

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

export type PageSize = 'A4' | 'A5' | 'A6'

/** Full-page invoice; A5 and A6 use smaller type and margins. */
export function a4Html(d: BillDetail, size: PageSize = 'A4'): string {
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
@page{size:${size};margin:${size === 'A4' ? 14 : size === 'A5' ? 9 : 5}mm}
*{box-sizing:border-box}body{font-family:'Segoe UI',Arial,sans-serif;color:#111;font-size:${size === 'A4' ? 12 : size === 'A5' ? 10 : 8}px;margin:0}
.logo{max-height:${size === 'A6' ? 34 : 56}px;max-width:160px;margin-bottom:6px;display:block}
h1{font-size:22px;margin:0}.muted{color:#555}.r{text-align:right}
.top{display:flex;justify-content:space-between;align-items:flex-start;border-bottom:2px solid #111;padding-bottom:10px}
.tag{font-size:15px;font-weight:700;letter-spacing:.08em;border:1.5px solid #111;padding:4px 10px;border-radius:4px}
.grid{display:grid;grid-template-columns:1fr 1fr;gap:12px;margin:12px 0}
.box{border:1px solid #ccc;border-radius:6px;padding:8px 10px}.box b{display:block;margin-bottom:3px;font-size:11px;color:#555;text-transform:uppercase;letter-spacing:.05em}
table{width:100%;border-collapse:collapse;margin-top:6px}th,td{padding:6px 8px;border-bottom:1px solid #ddd}th{background:#f2f2f2;text-align:left;font-size:11px;text-transform:uppercase}
.tot{width:300px;margin-left:auto;margin-top:8px}.tot td{border:0;padding:3px 8px}.grand td{font-size:16px;font-weight:800;border-top:2px solid #111;padding-top:6px}
.words{margin-top:10px;font-weight:600}.foot{display:flex;justify-content:space-between;margin-top:40px}.sign{text-align:center;border-top:1px solid #111;padding-top:4px;width:200px}
</style></head><body>
<div class="top"><div>${s.logo_png && s.print_logo !== '0' && /^data:image\/(png|jpeg);base64,/.test(s.logo_png) ? `<img class="logo" src="${s.logo_png}" alt="">` : ''}<h1>${esc(s.shop_name ?? '')}</h1>${s.address ? `<div class="muted">${esc(s.address)}</div>` : ''}${s.phone || s.email ? `<div class="muted">${[s.phone ? `Phone: ${esc(s.phone)}` : '', s.email ? esc(s.email) : ''].filter(Boolean).join(' · ')}</div>` : ''}${gstin ? `<div><b>GSTIN: ${esc(gstin)}</b></div>` : ''}${s.fssai ? `<div>FSSAI Lic. No: ${esc(s.fssai)}</div>` : ''}</div>
<div class="tag">${gstin ? 'TAX INVOICE' : 'INVOICE'}</div></div>
<div class="grid"><div class="box"><b>Bill to</b>${esc(d.customer)}${d.phone ? `<br>Mobile: ${esc(d.phone)}` : ''}${d.customer_address ? `<br>${esc(d.customer_address)}` : ''}${d.customer_gstin ? `<br>GSTIN: ${esc(d.customer_gstin)}` : ''}</div>
<div class="box"><b>Invoice</b>No: <b style="display:inline;color:#111;font-size:12px;text-transform:none">${esc(d.no)}</b><br>Date: ${date.toLocaleDateString('en-IN')} ${date.toLocaleTimeString('en-IN', { hour: '2-digit', minute: '2-digit' })}${d.place ? `<br>${esc(d.place)}` : ''}${d.user ? `<br>Billed by: ${esc(d.user)}` : ''}</div></div>
<table><thead><tr><th>#</th><th>Item</th><th class="r">Qty</th><th class="r">Rate</th><th class="r">GST</th><th class="r">Amount</th></tr></thead><tbody>${rows}</tbody></table>
<table class="tot"><tr><td>Subtotal</td><td class="r">${rs(d.subtotal)}</td></tr>${d.discount ? `<tr><td>Discount</td><td class="r">−${rs(d.discount)}</td></tr>` : ''}<tr><td>GST</td><td class="r">${rs(d.gst)}</td></tr>${d.round_off ? `<tr><td>Round off</td><td class="r">${rs(d.round_off)}</td></tr>` : ''}<tr class="grand"><td>Total</td><td class="r">₹${rs(d.total)}</td></tr></table>
<div class="words">${amountInWords(d.total)}</div>
${gstRows ? `<table style="width:60%;margin-top:14px"><thead><tr><th>GST rate</th><th class="r">Taxable</th><th class="r">CGST</th><th class="r">SGST</th><th class="r">Total tax</th></tr></thead><tbody>${gstRows}</tbody></table>` : ''}
${pay ? `<p>Payment: <b>${esc(pay)}</b></p>` : ''}${s.bank_details ? `<p class="muted">Bank: ${esc(s.bank_details)}</p>` : ''}${s.pan ? `<p class="muted">PAN: ${esc(s.pan)}</p>` : ''}
<div class="foot"><div class="muted">${esc(s.print_footer || 'Thank you for your business!')}</div><div class="sign">For ${esc(s.shop_name ?? '')}<br><br>Authorised signatory</div></div>
</body></html>`
}

/** Opens the system print dialog with an A4 invoice. */
export async function printA4(no: string, size: PageSize = 'A4') {
  const html = a4Html(await v3.billDetail(no), size)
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
  const f = settings.print_bill_format
  return f === 'a4' || f === 'a5' || f === 'a6' ? printA4(no, f.toUpperCase() as PageSize) : v3.printBill(no)
}

/** File-safe bill number: INV/26-27/00007 → INV-26-27-00007 */
export const fileNo = (no: string) => no.replace(/[^A-Za-z0-9-]+/g, '-')

/** Builds the A4 tax invoice as a real PDF (text, not a picture). */
export async function billPdf(d: BillDetail): Promise<Uint8Array> {
  const [{ jsPDF }, { default: autoTable }] = await Promise.all([import('jspdf'), import('jspdf-autotable')])
  const doc = new jsPDF({ unit: 'mm', format: 'a4' })
  const s = d.shop
  const gstin = s.gstin?.trim()
  const W = 210, M = 14
  const r = (p: number) => `Rs. ${rs(p)}`
  let y = M + 2
  const logo = s.logo_png && s.print_logo !== '0' && /^data:image\/(png|jpeg);base64,/.test(s.logo_png) ? s.logo_png : ''
  if (logo) {
    try {
      const p = doc.getImageProperties(logo)
      const ratio = p.width / p.height
      const w = Math.min(50, ratio * 16)
      doc.addImage(logo, M, y - 2, w, w / ratio)
      y += 17
    } catch { /* unreadable image: leave it out */ }
  }
  doc.setFont('helvetica', 'bold').setFontSize(18).text(s.shop_name ?? '', M, y + 4)
  doc.setFontSize(12).text(gstin ? 'TAX INVOICE' : 'INVOICE', W - M, y + 4, { align: 'right' })
  doc.setFont('helvetica', 'normal').setFontSize(9.5).setTextColor(80)
  y += 10
  for (const line of [s.address, [s.phone ? `Phone: ${s.phone}` : '', s.email ?? ''].filter(Boolean).join(' · '), gstin ? `GSTIN: ${gstin}` : '', s.fssai ? `FSSAI Lic. No: ${s.fssai}` : ''].filter(Boolean) as string[]) {
    doc.text(line, M, y); y += 4.6
  }
  doc.setDrawColor(20).setLineWidth(0.6).line(M, y, W - M, y)
  y += 7
  const date = new Date(d.created_at)
  doc.setTextColor(110).setFontSize(8).text('BILL TO', M, y).text('INVOICE', W / 2 + 4, y)
  doc.setTextColor(20).setFontSize(10)
  const left = [d.customer, d.phone ? `Mobile: ${d.phone}` : '', d.customer_address, d.customer_gstin ? `GSTIN: ${d.customer_gstin}` : ''].filter(Boolean)
  const right = [`No: ${d.no}`, `Date: ${date.toLocaleDateString('en-IN')} ${date.toLocaleTimeString('en-IN', { hour: '2-digit', minute: '2-digit' })}`, d.place, d.user ? `Billed by: ${d.user}` : ''].filter(Boolean)
  left.forEach((t, i) => doc.text(doc.splitTextToSize(t, W / 2 - M - 4)[0], M, y + 5 + i * 4.8))
  right.forEach((t, i) => doc.text(t, W / 2 + 4, y + 5 + i * 4.8))
  y += 6 + Math.max(left.length, right.length) * 4.8 + 3

  autoTable(doc, {
    startY: y,
    margin: { left: M, right: M },
    head: [['#', 'Item', ...['Qty', 'Rate', 'GST', 'Amount'].map((content) => ({ content, styles: { halign: 'right' as const } }))]],
    body: d.lines.map((l, i) => [String(i + 1), l.name, String(l.qty), rs(l.price), `${l.gst}%`, rs(l.amount)]),
    styles: { fontSize: 9.5, cellPadding: 2.2 },
    headStyles: { fillColor: [240, 240, 240], textColor: 20, fontStyle: 'bold' },
    columnStyles: { 0: { cellWidth: 10 }, 2: { halign: 'right', cellWidth: 16 }, 3: { halign: 'right', cellWidth: 26 }, 4: { halign: 'right', cellWidth: 16 }, 5: { halign: 'right', cellWidth: 30 } },
    theme: 'striped',
  })
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  y = (doc as any).lastAutoTable.finalY + 6
  const tot: [string, string, boolean?][] = [['Subtotal', r(d.subtotal)]]
  if (d.discount) tot.push(['Discount', `- ${r(d.discount)}`])
  tot.push(['GST', r(d.gst)])
  if (d.round_off) tot.push(['Round off', rs(d.round_off)])
  tot.push(['Total', r(d.total), true])
  for (const [a, b, big] of tot) {
    doc.setFont('helvetica', big ? 'bold' : 'normal').setFontSize(big ? 13 : 10)
    if (big) { doc.setLineWidth(0.5).line(W - M - 80, y - 4, W - M, y - 4); y += 1 }
    doc.text(a, W - M - 80, y).text(b, W - M, y, { align: 'right' })
    y += big ? 7 : 5.5
  }
  doc.setFont('helvetica', 'bold').setFontSize(9.5).text(doc.splitTextToSize(amountInWords(d.total), W - 2 * M), M, y)
  y += 7
  const gst = d.gst_rows.filter((g) => g.rate > 0)
  if (gst.length) {
    autoTable(doc, {
      startY: y,
      margin: { left: M, right: W / 2 - 10 },
      head: [['GST rate', ...['Taxable', 'CGST', 'SGST', 'Total tax'].map((content) => ({ content, styles: { halign: 'right' as const } }))]],
      body: gst.map((g) => [`${g.rate}%`, rs(g.taxable), rs(Math.floor(g.tax / 2)), rs(g.tax - Math.floor(g.tax / 2)), rs(g.tax)]),
      styles: { fontSize: 8.5, cellPadding: 1.6 },
      headStyles: { fillColor: [240, 240, 240], textColor: 20 },
      columnStyles: { 1: { halign: 'right' }, 2: { halign: 'right' }, 3: { halign: 'right' }, 4: { halign: 'right' } },
      theme: 'grid',
    })
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    y = (doc as any).lastAutoTable.finalY + 6
  }
  const pay = d.payments.map(([m, a]) => `${m === 'Credit' ? 'Due' : m} ${r(a)}`).join(' + ')
  doc.setFont('helvetica', 'normal').setFontSize(10)
  if (pay) { doc.text(`Payment: ${pay}`, M, y); y += 6 }
  y = Math.max(y + 16, 250)
  doc.setTextColor(90).setFontSize(9).text(doc.splitTextToSize(s.print_footer || 'Thank you for your business!', 100), M, y)
  doc.setTextColor(20).text(`For ${s.shop_name ?? ''}`, W - M, y, { align: 'right' })
  doc.setLineWidth(0.3).line(W - M - 60, y + 14, W - M, y + 14)
  doc.text('Authorised signatory', W - M, y + 19, { align: 'right' })
  return new Uint8Array(doc.output('arraybuffer'))
}

/** Saves the bill as a PDF in Downloads\Setu and opens it. Returns the saved path. */
export async function downloadPdf(no: string): Promise<string> {
  const bytes = await billPdf(await v3.billDetail(no))
  return v3.saveDownload(`Bill ${fileNo(no)}.pdf`, bytes, true)
}

/** Bill register as an A4 PDF: title, period, filter, totals and one row per bill. */
export async function registerPdf(o: { shop: string; title: string; period: string; filter: string; summary: string[]; rows: BillRow[] }): Promise<Uint8Array> {
  const [{ jsPDF }, { default: autoTable }] = await Promise.all([import('jspdf'), import('jspdf-autotable')])
  const doc = new jsPDF({ unit: 'mm', format: 'a4' })
  const M = 12, W = 210
  doc.setFont('helvetica', 'bold').setFontSize(15).text(o.shop, M, 16)
  doc.setFontSize(11).text(o.title, W - M, 16, { align: 'right' })
  doc.setFont('helvetica', 'normal').setFontSize(9).setTextColor(90).text(`${o.period} · ${o.filter}`, M, 22)
  doc.setTextColor(20).setFontSize(9.5)
  o.summary.forEach((t, i) => doc.text(t, M, 29 + i * 5))
  const place = (s: string) => ({ table: 'Dine-in', room: 'Room', counter: 'Counter' })[s] ?? s
  autoTable(doc, {
    startY: 31 + o.summary.length * 5,
    margin: { left: M, right: M },
    head: [['Bill', 'Date & time', 'Customer', 'Where', 'Mode', 'Cashier', ...['GST', 'Total'].map((content) => ({ content, styles: { halign: 'right' as const } }))]],
    body: o.rows.map((b) => [b.no, new Date(b.created_at).toLocaleString('en-IN', { day: '2-digit', month: 'short', hour: 'numeric', minute: '2-digit' }), [b.customer, b.phone.replace(/^91/, '')].filter(Boolean).join(' · '), place(b.source), b.mode.replace(/Credit/g, 'Due'), b.user, rs(b.gst), rs(b.total)]),
    styles: { fontSize: 8, cellPadding: 1.6 },
    headStyles: { fillColor: [240, 240, 240], textColor: 20, fontStyle: 'bold' },
    columnStyles: { 6: { halign: 'right' }, 7: { halign: 'right', fontStyle: 'bold' } },
    didParseCell: (h) => { if (h.section === 'body' && /^(Cancelled|Deleted)$/.test(String((h.row.raw as string[])[4]))) h.cell.styles.textColor = [170, 40, 40] },
    theme: 'striped',
  })
  return new Uint8Array(doc.output('arraybuffer'))
}
