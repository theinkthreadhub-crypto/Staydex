import { CornerDownLeft, Keyboard as KeyboardIcon, Search, X } from 'lucide-react'
import { useEffect, useMemo, useRef, useState } from 'react'
import { cn } from '../lib/utils'
import type { Go } from '../lib/nav'
import type { Tab } from './TopNav'
import { Kbd } from './ui'

/** One thing the "Go to" box can open. */
type Cmd = { label: string; group: string; run: () => void }

const REPORT_TABS = ['Day Book', 'Reports', 'Owner reports', 'Bill register', 'KOT register']
const SETTINGS = ['Printing', 'WhatsApp', 'Backup', 'Bulk upload', 'QR ordering', 'Users & roles', 'Business', 'Bill number & year', 'Cloud sync', 'Plan & features', 'Updates', 'Phone app', 'Printer health', 'Logs']

/** The shortcuts listed in the F1 help (billing keys are handled by the billing screen). */
const HELP: [string, [string, string][]][] = [
  ['Anywhere', [['Alt + 1 … 9', 'Open the screens in the top bar, in order'], ['Ctrl + G', 'Go to any screen, report or setting by typing its name'], ['F2 or Ctrl + K', 'New bill: search an item'], ['F1', 'This list'], ['Tab / Shift + Tab', 'Next / previous button, field or row'], ['Enter or Space', 'Open the selected row, card or button'], ['↑ ↓ in a list', 'Previous / next row'], ['← → on tabs', 'Previous / next tab'], ['Esc', 'Close a window or go back']]],
  ['Billing', [['F2', 'Search item'], ['F3', 'Customer'], ['F4', 'Send KOT'], ['F6', 'Discount'], ['F10', 'Charge (save the bill)'], ['Enter', 'Confirm'], ['Esc', 'Back']]],
]

/** Elements that look clickable but are not buttons: rows, tiles, cards. They become focusable and open with Enter. */
const CLICKABLE = 'tr.cursor-pointer, div.cursor-pointer, li.cursor-pointer, td.cursor-pointer, span.cursor-pointer'

function makeFocusable(root: ParentNode) {
  root.querySelectorAll<HTMLElement>(CLICKABLE).forEach((el) => {
    if (el.hasAttribute('tabindex') || el.closest('[aria-hidden="true"]')) return
    el.tabIndex = 0
    el.dataset.kb = '1'
    if (!el.getAttribute('role')) el.setAttribute('role', 'button')
  })
}

const typing = (t: EventTarget | null) => {
  const el = t as HTMLElement | null
  return !!el && (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA' || el.tagName === 'SELECT' || el.isContentEditable)
}

/**
 * Keyboard layer for the whole app: Alt + number for the top-bar screens, Ctrl + G "Go to", F1 shortcut list,
 * Enter / Space on rows and cards, arrow keys between rows. Mounted once in App.
 */
export function KeyboardLayer({ pages, go, onNewBill }: { pages: Tab[]; go: Go; onNewBill: () => void }) {
  const [palette, setPalette] = useState(false)
  const [help, setHelp] = useState(false)

  // rows and cards with a click become reachable with Tab
  useEffect(() => {
    makeFocusable(document)
    const mo = new MutationObserver(() => makeFocusable(document))
    mo.observe(document.body, { childList: true, subtree: true })
    return () => mo.disconnect()
  }, [])

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.defaultPrevented) return
      const k = e.key
      if (k === 'F1') { e.preventDefault(); setHelp((h) => !h); setPalette(false); return }
      if ((e.ctrlKey || e.metaKey) && !e.shiftKey && k.toLowerCase() === 'g') { e.preventDefault(); setPalette(true); setHelp(false); return }
      if (e.altKey && !e.ctrlKey && /^[1-9]$/.test(k)) {
        const p = pages[Number(k) - 1]
        if (p) { e.preventDefault(); go(p.id) }
        return
      }
      const el = document.activeElement as HTMLElement | null
      if (!el || typing(el)) return
      // Enter / Space on a focused row or card = click
      if ((k === 'Enter' || k === ' ') && el.dataset.kb === '1') { e.preventDefault(); el.click(); return }
      // ↑ ↓ between rows of the same list
      if ((k === 'ArrowDown' || k === 'ArrowUp') && el.dataset.kb === '1') {
        const sibs = Array.from(el.parentElement?.children ?? []).filter((x): x is HTMLElement => (x as HTMLElement).dataset?.kb === '1')
        const i = sibs.indexOf(el)
        const next = sibs[i + (k === 'ArrowDown' ? 1 : -1)]
        if (next) { e.preventDefault(); next.focus(); next.scrollIntoView({ block: 'nearest' }) }
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [pages, go])

  const cmds = useMemo<Cmd[]>(() => {
    const has = (id: string) => pages.some((p) => p.id === id)
    const list: Cmd[] = pages.map((p, i) => ({ label: p.label, group: i < 9 ? `Screen · Alt+${i + 1}` : 'Screen', run: () => go(p.id) }))
    list.push({ label: 'New bill', group: 'Action · F2', run: onNewBill })
    if (has('reports')) REPORT_TABS.forEach((t) => list.push({ label: t, group: 'Reports', run: () => go('reports', { tab: t }) }))
    if (has('customers')) [['Customers', 'Customer list'], ['Dues', 'Customer dues'], ['Offers', 'Offers on WhatsApp'], ['Feedback', 'Customer feedback']].forEach(([t, l]) => list.push({ label: l, group: 'Customers', run: () => go('customers', { tab: t }) }))
    if (has('accounts')) { list.push({ label: 'Add expense', group: 'Income & expenses', run: () => go('accounts', { tab: 'expense' }) }); list.push({ label: 'Add income', group: 'Income & expenses', run: () => go('accounts', { tab: 'income' }) }) }
    if (has('settings')) SETTINGS.forEach((t) => list.push({ label: t, group: 'Settings', run: () => go('settings', { tab: t }) }))
    list.push({ label: 'Keyboard shortcuts', group: 'Help · F1', run: () => setHelp(true) })
    return list
  }, [pages, go, onNewBill])

  return (
    <>
      {palette && <Palette cmds={cmds} onClose={() => setPalette(false)} />}
      {help && <ShortcutHelp onClose={() => setHelp(false)} />}
    </>
  )
}

function Palette({ cmds, onClose }: { cmds: Cmd[]; onClose: () => void }) {
  const [q, setQ] = useState('')
  const [i, setI] = useState(0)
  const listRef = useRef<HTMLDivElement>(null)
  const shown = useMemo(() => {
    const words = q.toLowerCase().split(/\s+/).filter(Boolean)
    return cmds.filter((c) => words.every((w) => `${c.label} ${c.group}`.toLowerCase().includes(w))).slice(0, 40)
  }, [q, cmds])
  useEffect(() => setI(0), [q])
  useEffect(() => { listRef.current?.querySelector<HTMLElement>(`[data-i="${i}"]`)?.scrollIntoView({ block: 'nearest' }) }, [i])
  const run = (c?: Cmd) => { if (!c) return; onClose(); c.run() }
  return (
    <div className="fixed inset-0 z-[60] flex items-start justify-center bg-black/40 p-4 pt-[12vh] backdrop-blur-sm" role="dialog" aria-modal="true" aria-label="Go to" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="animate-pop w-full max-w-[560px] overflow-hidden rounded-3xl bg-card shadow-[0_24px_80px_-12px_rgba(0,0,0,.45)]">
        <div className="flex items-center gap-3 border-b px-5">
          <Search className="size-5 text-muted-foreground" aria-hidden />
          <input
            autoFocus
            value={q}
            onChange={(e) => setQ(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'ArrowDown') { e.preventDefault(); setI((x) => Math.min(x + 1, shown.length - 1)) }
              else if (e.key === 'ArrowUp') { e.preventDefault(); setI((x) => Math.max(x - 1, 0)) }
              else if (e.key === 'Enter') { e.preventDefault(); run(shown[i]) }
              else if (e.key === 'Escape') { e.preventDefault(); onClose() }
            }}
            placeholder="Go to… type a screen, report or setting"
            aria-label="Go to"
            className="h-14 flex-1 bg-transparent text-[15px] outline-none placeholder:text-muted-foreground"
          />
          <Kbd>Esc</Kbd>
        </div>
        <div ref={listRef} className="max-h-[52vh] overflow-y-auto p-2" role="listbox">
          {shown.map((c, n) => (
            <button
              key={`${c.group}|${c.label}`}
              data-i={n}
              role="option"
              aria-selected={n === i}
              onMouseMove={() => setI(n)}
              onClick={() => run(c)}
              className={cn('flex w-full cursor-pointer items-center gap-3 rounded-xl px-3 py-2.5 text-left text-sm', n === i && 'bg-muted')}
            >
              <span className="font-semibold">{c.label}</span>
              <span className="ml-auto text-xs text-muted-foreground">{c.group}</span>
              {n === i && <CornerDownLeft className="size-4 text-muted-foreground" aria-hidden />}
            </button>
          ))}
          {!shown.length && <p className="p-6 text-center text-sm text-muted-foreground">Nothing found</p>}
        </div>
        <p className="border-t px-5 py-2.5 text-xs text-muted-foreground"><Kbd>↑</Kbd> <Kbd>↓</Kbd> choose · <Kbd>Enter</Kbd> open · <Kbd>F1</Kbd> all shortcuts</p>
      </div>
    </div>
  )
}

function ShortcutHelp({ onClose }: { onClose: () => void }) {
  useEffect(() => {
    const k = (e: KeyboardEvent) => { if (e.key === 'Escape') onClose() }
    window.addEventListener('keydown', k)
    return () => window.removeEventListener('keydown', k)
  }, [onClose])
  return (
    <div className="fixed inset-0 z-[60] flex items-center justify-center bg-black/40 p-4 backdrop-blur-sm" role="dialog" aria-modal="true" aria-label="Keyboard shortcuts" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="animate-pop w-full max-w-[640px] rounded-3xl bg-card p-6 shadow-[0_24px_80px_-12px_rgba(0,0,0,.45)]">
        <div className="flex items-center gap-2">
          <KeyboardIcon className="size-5 text-primary" aria-hidden />
          <h2 className="text-xl font-extrabold tracking-tight">Keyboard shortcuts</h2>
          <button aria-label="Close" autoFocus onClick={onClose} className="ml-auto flex size-8 cursor-pointer items-center justify-center rounded-full bg-muted text-muted-foreground hover:text-foreground"><X className="size-4" /></button>
        </div>
        <div className="mt-4 grid gap-5 sm:grid-cols-2">
          {HELP.map(([title, keys]) => (
            <div key={title}>
              <p className="mb-2 text-[13px] font-semibold text-muted-foreground">{title}</p>
              {keys.map(([key, what]) => (
                <div key={key + what} className="flex items-baseline gap-3 border-t py-1.5 text-sm first:border-0">
                  <span className="min-w-0 flex-1">{what}</span>
                  <Kbd className="shrink-0">{key}</Kbd>
                </div>
              ))}
            </div>
          ))}
        </div>
      </div>
    </div>
  )
}
