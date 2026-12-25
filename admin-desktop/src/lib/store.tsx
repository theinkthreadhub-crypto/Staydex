import { createContext, useContext } from 'react'
import type { Hotel, Meta } from './api'

export type Page = 'dashboard' | 'clients' | 'client' | 'new' | 'keys' | 'tickets' | 'backups' | 'updates' | 'activity' | 'blocked' | 'security' | 'ai' | 'drive' | 'appupdate'

export type Admin = {
  meta: Meta
  hotels: Hotel[]
  unread: number
  reload: () => Promise<void>
  notify: (msg: string, bad?: boolean) => void
  /** Runs an action: one at a time per button, errors shown as a toast; OTP asked when needed */
  run: <T>(fn: () => Promise<T>) => Promise<T | undefined>
  go: (page: Page, opts?: { code?: string; tab?: string; search?: string }) => void
  hotel: (code: string) => Hotel
}

export const AdminCtx = createContext<Admin | null>(null)

export function useAdmin() {
  const a = useContext(AdminCtx)
  if (!a) throw new Error('No admin context')
  return a
}
