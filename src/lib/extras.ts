import { useEffect, useState } from 'react'
import type { Item } from '../data/sample'
import { isDesktop, v3, type Extras, type ItemOption } from './api'

/** Sizes, add-ons and combo parts of the menu, loaded once and shared by every screen. */
let cache: Extras = { options: [], parts: [] }
const subs = new Set<(x: Extras) => void>()

export function reloadExtras() {
  if (!isDesktop) return Promise.resolve(cache)
  return v3.listItemExtras().then((x) => { cache = x; subs.forEach((f) => f(x)); return x }).catch(() => cache)
}

export function setExtras(x: Extras) { cache = x; subs.forEach((f) => f(x)) }

let loaded = false
export function useExtras() {
  const [x, setX] = useState(cache)
  useEffect(() => {
    subs.add(setX)
    if (!loaded) { loaded = true; reloadExtras() }
    return () => { subs.delete(setX) }
  }, [])
  return x
}

export const optionsOf = (x: Extras, itemId: number) => x.options.filter((o) => o.item_id === itemId)
export const partsOf = (x: Extras, itemId: number) => x.parts.filter((p) => p.combo_id === itemId)
/** The item needs the size / add-on picker before it goes on the bill. */
export const needsPick = (x: Extras, itemId: number) => x.options.some((o) => o.item_id === itemId)

/** Name and price (before GST) the PC will charge — the PC works it out again from its own data. */
export function withOptions(item: Item, picked: ItemOption[]): Item {
  const size = picked.find((o) => o.kind === 'size')
  const adds = picked.filter((o) => o.kind === 'addon')
  let name = size ? `${item.name} (${size.name})` : item.name
  if (adds.length) name += ` + ${adds.map((a) => a.name).join(', ')}`
  const price = (size ? size.price : item.price) + adds.reduce((s, a) => s + a.price, 0)
  return { ...item, name, price }
}

/** "₹180" or "from ₹100" for an item with sizes (price before GST, as the menu grid shows it). */
export function fromPrice(x: Extras, item: Item, fmt: (p: number) => string) {
  const ps = x.options.filter((o) => o.item_id === item.id && o.kind === 'size').map((o) => o.price)
  return ps.length ? `from ${fmt(Math.min(...ps))}` : fmt(item.price)
}

/** "Paneer Tikka" and "Full + Extra cheese" from "Paneer Tikka (Full) + Extra cheese". */
export function splitName(full: string, base: string | undefined) {
  if (!base || full === base || !full.startsWith(base)) return [full, '']
  return [base, full.slice(base.length).trim().replace(/^\(([^)]*)\)/, '$1').replace(/^\+\s*/, '')]
}

export const optsKey = (opts: number[] | undefined) => [...(opts ?? [])].sort((a, b) => a - b).join(',')
export const parseOpts = (s: string | undefined) => (s ? s.split(',').map(Number).filter((n) => n > 0) : [])
