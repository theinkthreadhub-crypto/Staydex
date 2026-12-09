import type { CSSProperties, ReactNode } from 'react'
import { cn } from '../lib/utils'

/** A card that opens the screen behind its number. */
export function Clickable({ onClick, className, children, title, style }: { onClick: () => void; className?: string; children: ReactNode; title?: string; style?: CSSProperties }) {
  return (
    <button type="button" onClick={onClick} title={title} style={style} className={cn('block w-full cursor-pointer rounded-3xl bg-card text-left shadow-soft transition-transform hover:-translate-y-0.5 hover:ring-2 hover:ring-primary/30 focus-visible:ring-2 focus-visible:ring-primary focus-visible:outline-none', className)}>
      {children}
    </button>
  )
}
