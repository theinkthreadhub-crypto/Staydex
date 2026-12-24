import { useCallback, useEffect, useState } from 'react'
import { api, type Ticket } from '../lib/api'
import { useAdmin } from '../lib/store'
import { PageHead } from '../components/kit'
import { Segmented } from '../components/ui'
import { TicketList } from './Client'

export function Tickets({ code }: { code?: string }) {
  const { run, reload } = useAdmin()
  const [list, setList] = useState<Ticket[] | null>(null)
  const [show, setShow] = useState<'Open' | 'All'>('Open')
  const load = useCallback(() => run(() => api<{ tickets: Ticket[] }>('/api/admin/tickets', { code: code || '', read: true })).then((r) => { if (r) setList(r.tickets); reload() }), [code, run, reload])
  useEffect(() => { load() }, [load])
  const shown = list && (show === 'Open' ? list.filter((t) => t.status !== 'resolved') : list)
  return (
    <>
      <PageHead context="Clients write from HoReCa One → Help & Support" title="Tickets" actions={<Segmented options={['Open', 'All'] as const} value={show} onChange={setShow} className="w-56" />} />
      <TicketList list={shown} reload={load} showClient />
    </>
  )
}
