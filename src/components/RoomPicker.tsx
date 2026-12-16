import { BedDouble } from 'lucide-react'
import { useEffect, useState } from 'react'
import { v2, type RoomView } from '../lib/api'
import { Button } from './ui'

/** Choose an in-house guest's room to post a restaurant bill to (paid at check-out). */
export function RoomPicker({ total, onPick, onCancel }: { total: string; onPick: (r: RoomView) => void; onCancel: () => void }) {
  const [rooms, setRooms] = useState<RoomView[] | null>(null)
  useEffect(() => { v2.listRooms().then((r) => setRooms(r.filter((x) => x.status === 'occupied' && x.stay_id))).catch(() => setRooms([])) }, [])
  useEffect(() => {
    const k = (e: KeyboardEvent) => { if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); onCancel() } }
    window.addEventListener('keydown', k, true)
    return () => window.removeEventListener('keydown', k, true)
  })
  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 p-4 backdrop-blur-sm" role="dialog" aria-modal="true" aria-label="Post to room" onMouseDown={(e) => e.target === e.currentTarget && onCancel()}>
      <div className="animate-pop flex max-h-[90vh] w-full max-w-[460px] flex-col rounded-3xl bg-card p-6 shadow-[0_24px_80px_-12px_rgba(0,0,0,.45)]">
        <p className="text-sm font-semibold text-muted-foreground">Post {total} to a room</p>
        <h2 className="text-2xl font-extrabold tracking-tight">Which room?</h2>
        <p className="mt-1 text-xs text-muted-foreground">It goes on the guest's folio and is paid at check-out.</p>
        <div className="mt-4 grid min-h-0 grid-cols-2 gap-2 overflow-y-auto">
          {rooms?.map((r) => (
            <button key={r.id} onClick={() => onPick(r)} className="flex cursor-pointer flex-col items-start gap-0.5 rounded-2xl bg-muted p-3.5 text-left hover:bg-primary-soft">
              <b className="flex items-center gap-1.5 text-lg"><BedDouble className="size-4 text-primary" aria-hidden /> {r.no}</b>
              <span className="w-full truncate text-sm">{r.guest}</span>
            </button>
          ))}
          {rooms && !rooms.length && <p className="col-span-2 py-6 text-center text-sm text-muted-foreground">No guest is checked in right now.</p>}
        </div>
        <Button variant="secondary" size="lg" className="mt-5" onClick={onCancel}>Back</Button>
      </div>
    </div>
  )
}
