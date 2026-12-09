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

/** Re-renders when permissions change; returns `can`. */
export function usePerms(): (perm: string) => boolean {
  useSyncExternalStore((f) => { subs.add(f); return () => subs.delete(f) }, () => info)
  return can
}
