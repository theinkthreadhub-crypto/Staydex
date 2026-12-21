import { BookOpen, ChevronRight, Search, Sparkles } from 'lucide-react'
import { useMemo, useState } from 'react'
import { HelpBlock } from '../components/HelpDialog'
import { RemoteSupportCard } from '../components/RemoteSupport'
import { Card, Input } from '../components/ui'
import type { Go } from '../lib/nav'
import { cn } from '../lib/utils'

type Topic = { id: string; title: string; area: string; words: string; steps: string[]; open?: [Parameters<Go>[0], string] }

/** The user guide. `words` holds extra search words (including common Hindi/Hinglish ones) for the assistant. */
const GUIDE: Topic[] = [
  { id: 'counter', area: 'Billing', title: 'Make a counter bill', words: 'bill banana new bill counter charge billing invoice kaise', open: ['billing', 'Counter'], steps: ['Press New Bill on Overview, or F2 anywhere.', 'Click items or type the name and press Enter.', 'Type the mobile number for a WhatsApp bill (optional).', 'Choose Cash, UPI, Card, Due or Split, then press Charge (F10).', 'Choose WhatsApp / KOT / Print in the finish box.'] },
  { id: 'running', area: 'Billing', title: 'Keep a counter bill running (customer will order more)', words: 'running hold baad me add more later counter customer khana khaya fir', open: ['billing', 'Counter'], steps: ['Add the first items on the Counter screen and type the customer name.', 'Press Keep running (F8). The bill moves to the Running strip.', 'Later, click the name in the Running strip, add items, press Send KOT.', 'When the customer leaves, press Settle and take payment.'] },
  { id: 'table', area: 'Restaurant', title: 'Table order, KOT and bill', words: 'table order kot kitchen settle running table bill', open: ['tables', 'Tables'], steps: ['Open Tables and click a table.', 'Add items, then press Send KOT (F4). Only new items go to the kitchen.', 'Add more any time; each send makes a new KOT.', 'Press Settle, choose payment and confirm. Print pre-bill shows the guest the amount first.'] },
  { id: 'kot', area: 'Restaurant', title: 'KOT pop-up and KOT register', words: 'kot popup kitchen print register reprint', open: ['kitchen', 'KOT'], steps: ['Every new KOT pops up on any screen with a Print button and a chime.', 'Open KOT to see all KOTs of the day and reprint any of them.', 'Turn the pop-up or sounds off in Settings → Printing.'] },
  { id: 'qr', area: 'QR ordering', title: 'QR ordering for guests', words: 'qr scan menu guest order phone accept reject waiter water', open: ['settings', 'QR ordering'], steps: ['Settings → QR ordering: print the QR of each table.', 'Guests scan it with their own phone: with Cloud sync connected it works on their mobile data, otherwise on the shop Wi-Fi.', 'A pop-up asks you to Accept (goes to the kitchen) or Reject.', 'Guests see what they ordered until the bill is made, and can tap Call waiter, Water or Bill please.', 'Switch QR ordering off with the toggle on the same page.'] },
  { id: 'edit', area: 'Bills', title: 'Edit, cancel or delete a bill', words: 'edit cancel delete galat bill wrong bill change mistake', open: ['reports', 'Bill register'], steps: ['Reports → Bill register, click the bill.', 'Edit bill: change items, customer or payment and write the reason.', 'Cancel bill (owner or manager only): the bill stays in the register as Cancelled; stock and due go back; it is not in sales.', 'Delete (owner only, for a wrong bill): it leaves the normal register and all totals but stays as a record under Cancelled & deleted.', 'Day Book shows Billed, Cancelled & deleted and the net sale separately.', 'Bill register: All bills shows everything; Sale bills only hides cancelled and deleted bills. PDF, Excel and WhatsApp send what is on screen.'] },
  { id: 'date', area: 'Bills', title: 'Bill on an earlier or later date', words: 'date back date purani date kal ki date aage ki date backdate', open: ['billing', 'Counter'], steps: ['On the Counter screen click the date next to the bill number.', 'Pick the day (up to 1 year back or 30 days ahead).', 'The bill takes that day and that session\'s number. Back to today resets it.', 'Owner and manager can do this; give other roles the "Bill on an earlier or later date" permission in Users & roles.'] },
  { id: 'reprint', area: 'Bills', title: 'Reprint a bill or save it as PDF', words: 'reprint print again pdf download share', open: ['reports', 'Bill register'], steps: ['Reports → Bill register, click the bill.', 'Print, A4 or PDF. The PDF is saved in Downloads\\HoReCa One.'] },
  { id: 'due', area: 'Customers', title: 'Give due (credit) and receive it later', words: 'due udhar credit baki receive payment customer dues', open: ['customers', 'Dues'], steps: ['Choose Due as the payment and enter the customer\'s mobile.', 'More → Customers → Dues lists everyone who owes money.', 'Press Receive when they pay; it goes into the Day Book.'] },
  { id: 'offers', area: 'Customers', title: 'Send offers to customers (CRM)', words: 'offer discount crm message customer birthday whatsapp promotion', open: ['customers', 'Offers'], steps: ['More → Customers → Offers.', 'Pick a template or write your own message ({name} becomes the customer\'s name).', 'Choose who gets it: all, birthday this month, not seen for 30 days or top customers.', 'Press Send on WhatsApp (WhatsApp must be linked) or Copy list.'] },
  { id: 'menu', area: 'Menu & stock', title: 'Add or change menu items and prices', words: 'menu item price add dish rate change gst', open: ['menu', 'Menu'], steps: ['More → Menu, press Add item or click an item to edit.', 'Set the price, GST and whether the price includes GST.', 'Use Settings → Bulk upload to add many items from Excel.'] },
  { id: 'stock', area: 'Menu & stock', title: 'Stock, purchase and recipes', words: 'stock inventory purchase supplier recipe raw material maal', open: ['inventory', 'Stock'], steps: ['More → Stock & purchase.', 'Purchase: enter the supplier bill; stock goes up and the supplier due is kept.', 'Recipes: set how much raw material one dish uses; stock goes down on every bill.'] },
  { id: 'staff', area: 'Staff', title: 'Staff attendance by QR (IN / OUT)', words: 'attendance hazri present qr scan staff in out worker salary', open: ['staff', 'QR attendance'], steps: ['More → Staff & salary → Staff: add each person with their mobile number.', 'QR attendance tab: press PIN next to each name and set a 4-digit PIN.', 'Staff scan today\'s QR on the screen with their phone (shop Wi-Fi), enter mobile + PIN and press IN or OUT.', 'The QR changes every day. IN marks them present; Salary uses it.'] },
  { id: 'salary', area: 'Staff', title: 'Salary and advances', words: 'salary tankhwah advance pay staff month', open: ['staff', 'Salary'], steps: ['More → Staff & salary → Salary, pick the month.', 'Check days, add bonus or deduction, press Pay. Advances are subtracted.'] },
  { id: 'reports', area: 'Reports', title: 'Sales reports and Day Book', words: 'report sale day book hisab total today month gst', open: ['reports', 'Reports'], steps: ['Reports shows the Day Book for any date range.', 'Click any number to see the bills behind it.', 'Export to Excel or send the Day Book on WhatsApp.'] },
  { id: 'session', area: 'Bills', title: 'Session (financial year) and bill numbers', words: 'session year 2026-27 2027-28 financial year new session bill number series', open: ['settings', 'Bill number & year'], steps: ['The running session shows under the business name (e.g. Session 2026-27).', 'A new session starts by itself on 1 April with bill no. 00001; nothing to do.', 'Settings → Bill number & year: change the prefix or see totals per session.'] },
  { id: 'printer', area: 'Settings', title: 'Set up the printer and paper size', words: 'printer print setting thermal 58mm 80mm a4 a5 a6 paper', open: ['settings', 'Printing'], steps: ['Settings → Printing → Auto-detect finds a thermal printer.', 'Choose bill paper: Thermal (58 / 80 mm), A4, A5 or A6.', 'Press Test print. Turn on Print bill / KOT automatically if you like.'] },
  { id: 'logo', area: 'Settings', title: 'Logo, FSSAI and business details', words: 'logo fssai gstin pan address business details license document', open: ['settings', 'Business'], steps: ['Settings → Business: fill the details you have (only the name is required).', 'Upload logo: it shows on top and prints on bills.', 'Documents: keep FSSAI, GST and other licences here for inspections.'] },
  { id: 'phoneapp', area: 'Settings', title: 'Phone app for owner and staff', words: 'mobile app apk phone waiter owner android download login staff app order from phone', open: ['settings', 'Phone app'], steps: ['Settings → Phone app: scan the QR with the phone camera, download and install the app.', 'Connect the phone to the shop Wi-Fi and open the app: it finds this PC.', 'Sign in with the mobile number and PIN from Settings → Users. Waiters need a user with the Waiter role.', 'Owner and manager see sales and bills; everyone takes table orders, sends KOT (prints on this PC) and marks attendance.', 'Settle a table bill from the phone (Cash, UPI, Card, Due or split); it prints at the counter.', 'Menu tab: change a price or mark an item sold out (hidden from guest QR menus).', 'Outside the shop the app works over the internet (mobile data) through the cloud, while this PC is on and online. Settings → Phone app shows the shop code; attendance only on the Wi-Fi.', 'Me → Open from anywhere: a read-only page of today\'s numbers for the browser. Signing the phone out closes that link.', 'When this PC is off, the owner and managers still see the last numbers and can make bills in the app (APP/26-27/… series). They are added here, with stock and dues, as soon as this PC is on and online.'] },
  { id: 'printerhealth', area: 'Settings', title: 'Printer health: stuck or broken printer', words: 'printer kharab error paper jam queue stuck stop printing printer health band', open: ['settings', 'Printer health'], steps: ['Settings → Printer health shows each printer: Ready, Offline, Paper out, jobs waiting.', 'Remove all clears a stuck queue.', 'Stop printing: bills and KOTs are still saved, just not printed; reprint later from the bill.', 'Last prints lists every print and why one failed.'] },
  { id: 'logs', area: 'Settings', title: 'Audit log and error log', words: 'audit log error log kisne kya kiya record developer copy', open: ['settings', 'Logs'], steps: ['Settings → Logs → Audit log: every cancel, delete, edit and setting change with who and when.', 'Error log: printing, cloud, WhatsApp and screen failures. Press Copy all and send it to the helpdesk on WhatsApp.'] },
  { id: 'whatsapp', area: 'Settings', title: 'Link WhatsApp', words: 'whatsapp link connect qr bill message disconnect', open: ['settings', 'WhatsApp'], steps: ['The WhatsApp button in the top bar is green when linked, red when not.', 'Settings → WhatsApp → Start, then scan the QR from WhatsApp → Linked devices on the shop phone.', 'Bills, KOTs and reports then go out by themselves.'] },
  { id: 'users', area: 'Settings', title: 'Users, roles and permissions', words: 'user staff login pin role permission cashier manager waiter access', open: ['settings', 'Users & roles'], steps: ['Settings → Users & roles → Add user with mobile, role and PIN.', 'Tick what each role may do (discount, cancel, delete, reports…).'] },
  { id: 'backup', area: 'Data', title: 'Backup and restore', words: 'backup restore data safe pc kharab new pc format file', open: ['settings', 'Backup'], steps: ['A backup is made by itself every day on this PC (a compressed copy of the database).', 'Settings → Backup → Back up now, or choose a pen drive / Google Drive folder.', 'New PC: install HoReCa One, then Settings → Backup → Restore and pick the backup file.'] },
  { id: 'cloud', area: 'Data', title: 'Cloud sync', words: 'cloud sync online hotel id password internet', open: ['settings', 'Cloud sync'], steps: ['Settings → Cloud sync: enter the Hotel ID and owner password once.', 'Bills go to the cloud every few minutes when the internet is on. Billing never waits for it.'] },
  { id: 'update', area: 'Data', title: 'Update the software', words: 'update new version install upgrade setup exe', open: ['settings', 'Updates'], steps: ['The owner sees a message when a new version is ready.', 'Settings → Updates → Install. Or choose a setup file you received.', 'Bills, menu and settings stay.'] },
  { id: 'remote', area: 'Plan', title: 'Remote support from HoReCa One', words: 'remote support anydesk teamviewer rustdesk help screen share code connect', steps: ['Help → Remote support → Allow remote support, and read the 6-digit code to the helpdesk.', 'Support can check errors, settings, printer, sync and backup, and send you messages. They cannot see passwords or change bills.', 'A blue band shows on every screen while they are connected. Press Stop any time; it ends by itself after 30 minutes.', 'For Windows or printer drivers: Full-screen help opens screen sharing (comes with HoReCa One). Read its ID and one-time password to support, and close its window to end.'] },
  { id: 'plan', area: 'Plan', title: 'Plan, renewal and helpdesk', words: 'plan licence expire renew payment help support number', open: ['settings', 'Plan & features'], steps: ['Settings → Plan & features shows what your plan includes.', 'To renew, scan the payment QR there and send the screenshot to the helpdesk on WhatsApp: 92772 08955.'] },
]

const norm = (s: string) => s.toLowerCase().replace(/[^a-z0-9ऀ-ॿ ]+/g, ' ').split(/\s+/).filter((w) => w.length > 1)

/** Finds the guide topics that best match a question (works offline). */
function answer(q: string): Topic[] {
  const words = norm(q)
  if (!words.length) return []
  const scored = GUIDE.map((t) => {
    const hay = norm(`${t.title} ${t.words} ${t.area}`)
    let s = 0
    for (const w of words) {
      if (hay.includes(w)) s += 3
      else if (hay.some((h) => h.startsWith(w) || (w.length > 3 && h.includes(w)))) s += 1
    }
    return { t, s }
  })
  return scored.filter((x) => x.s > 0).sort((a, b) => b.s - a.s).slice(0, 3).map((x) => x.t)
}

export function Help({ go }: { go: Go }) {
  const [q, setQ] = useState('')
  const [asked, setAsked] = useState('')
  const [open, setOpen] = useState<string | null>(null)
  const hits = useMemo(() => answer(asked), [asked])
  const areas = Array.from(new Set(GUIDE.map((t) => t.area)))
  const show = (t: Topic) => (
    <div key={t.id} className="rounded-2xl bg-muted p-4">
      <p className="text-[15px] font-extrabold">{t.title}</p>
      <ol className="mt-2 flex list-decimal flex-col gap-1 pl-5 text-sm">{t.steps.map((s, i) => <li key={i}>{s}</li>)}</ol>
      {t.open && <button onClick={() => go(t.open![0], { tab: t.open![1] })} className="mt-3 flex cursor-pointer items-center gap-1 text-sm font-bold text-primary">Open {t.open[1]} <ChevronRight className="size-4" aria-hidden /></button>}
    </div>
  )
  return (
    <div className="flex flex-col gap-5">
      <header className="animate-pop">
        <p className="text-sm font-semibold text-muted-foreground">Everything about using HoReCa One</p>
        <h1 className="mt-1 text-[34px] leading-tight font-extrabold tracking-[-0.035em]">Help & user guide</h1>
      </header>
      <Card className="animate-pop flex flex-col gap-3 p-6">
        <h2 className="flex items-center gap-2 text-lg font-extrabold"><Sparkles className="size-5 text-primary" aria-hidden /> Ask a question</h2>
        <form className="relative" onSubmit={(e) => { e.preventDefault(); setAsked(q) }}>
          <Search className="pointer-events-none absolute top-1/2 left-4 size-5 -translate-y-1/2 text-muted-foreground" aria-hidden />
          <Input value={q} onChange={(e) => { setQ(e.target.value); setAsked(e.target.value) }} placeholder="e.g. How do I delete a wrong bill?  /  attendance kaise lagaye" className="h-12 pl-12 text-base" />
        </form>
        {asked && (hits.length
          ? <div className="flex flex-col gap-3">{hits.map(show)}</div>
          : <p className="text-sm text-muted-foreground">No answer found. Try other words, or call the helpdesk below.</p>)}
      </Card>
      <div className="flex flex-wrap items-start gap-5">
        <Card className="flex min-w-0 flex-[2_1_520px] flex-col gap-1 p-6">
          <h2 className="mb-2 flex items-center gap-2 text-lg font-extrabold"><BookOpen className="size-5 text-primary" aria-hidden /> User guide</h2>
          {areas.map((a) => (
            <div key={a} className="flex flex-col">
              <p className="mt-3 mb-1 text-xs font-bold tracking-wide text-muted-foreground uppercase">{a}</p>
              {GUIDE.filter((t) => t.area === a).map((t) => (
                <div key={t.id} className="border-b last:border-0">
                  <button onClick={() => setOpen(open === t.id ? null : t.id)} className={cn('flex w-full cursor-pointer items-center py-2.5 text-left text-sm font-semibold', open === t.id && 'text-primary')}>
                    {t.title} <ChevronRight className={cn('ml-auto size-4 transition-transform', open === t.id && 'rotate-90')} aria-hidden />
                  </button>
                  {open === t.id && <div className="pb-3">{show(t)}</div>}
                </div>
              ))}
            </div>
          ))}
        </Card>
        <Card className="flex min-w-0 flex-[1_1_340px] flex-col gap-3 p-6">
          <h2 className="text-lg font-extrabold">Helpdesk</h2>
          <HelpBlock />
          <div className="mt-2 border-t pt-4"><RemoteSupportCard /></div>
        </Card>
      </div>
    </div>
  )
}
