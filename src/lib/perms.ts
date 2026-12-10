import { useSyncExternalStore } from 'react'
import { isDesktop, invokeRaw } from './api'

export type PermInfo = { role: string; perms: string[]; all: [string, string][]; roles: [string, string[]][] }

let info: PermInfo | null = null
const subs = new Set<() => void>()

/** Loads what the signed-in user may do. Call after login and after the owner changes permissions. */
export async function loadPerms(): Promise<PermInfo | null> {
  if (!isDesktop) return null
  try {
    info = await invokeRaw<PermInfo>('permissions')
  } catch {
    info = null
  }
  subs.forEach((f) => f())
  return info
}

/** True when the signed-in role has this permission (the owner always does; browser demo allows all). */
export const can = (perm: string) => !isDesktop || info === null || info.role === 'owner' || info.perms.includes(perm)

/** Signed-in role ('' in the browser demo). */
export const myRole = () => (isDesktop ? info?.role ?? '' : 'owner')

/** Re-renders when permissions change; returns `can`. */
export function usePerms(): (perm: string) => boolean {
  useSyncExternalStore((f) => { subs.add(f); return () => subs.delete(f) }, () => info)
  return can
}

// ---------------------------------------------------------------- plan features (vendor feature key)

let features: Set<string> | null = null

/** Loads which features this client's plan includes. */
export async function loadFeatures(): Promise<void> {
  if (!isDesktop) return
  try {
    const i = await invokeRaw<{ features: [string, string, boolean][] }>('licence_info')
    features = new Set(i.features.filter((f) => f[2]).map((f) => f[0]))
  } catch {
    features = null
  }
  subs.forEach((f) => f())
}

/** True when the plan includes the feature (all features before a key is applied). */
export const has = (feature: string) => features === null || features.has(feature)

export function useFeatures(): (feature: string) => boolean {
  useSyncExternalStore((f) => { subs.add(f); return () => subs.delete(f) }, () => features)
  return has
}
