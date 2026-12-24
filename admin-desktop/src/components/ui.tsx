import { cva, type VariantProps } from 'class-variance-authority'
import type { ButtonHTMLAttributes, HTMLAttributes, InputHTMLAttributes, ReactNode } from 'react'
import { forwardRef } from 'react'
import { cn } from '../lib/utils'

/* shadcn/ui pattern: we own every component's code; variants via cva. */

const buttonVariants = cva(
  'inline-flex items-center justify-center gap-2 font-semibold transition-all duration-150 active:scale-[.98] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-primary disabled:pointer-events-none disabled:opacity-50 cursor-pointer',
  {
    variants: {
      variant: {
        primary: 'bg-primary text-white shadow-[0_6px_16px_-6px_var(--primary)] hover:brightness-110',
        secondary: 'bg-muted text-foreground hover:brightness-95 dark:hover:brightness-125',
        ghost: 'text-muted-foreground hover:bg-muted hover:text-foreground',
      },
      size: {
        sm: 'h-9 rounded-full px-4 text-[13px]',
        md: 'h-11 rounded-full px-5 text-sm',
        lg: 'h-14 rounded-2xl px-6 text-base',
        icon: 'size-9 rounded-full',
      },
    },
    defaultVariants: { variant: 'primary', size: 'md' },
  },
)

export interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement>, VariantProps<typeof buttonVariants> {}

export function Button({ className, variant, size, type = 'button', ...props }: ButtonProps) {
  return <button type={type} className={cn(buttonVariants({ variant, size }), className)} {...props} />
}

export function Card({ className, ...props }: HTMLAttributes<HTMLDivElement>) {
  return <div className={cn('rounded-3xl bg-card shadow-soft', className)} {...props} />
}

const badgeVariants = cva('inline-flex items-center gap-1 rounded-full px-2.5 py-0.5 text-xs font-semibold', {
  variants: {
    tone: {
      success: 'bg-success-soft text-success',
      warning: 'bg-warning-soft text-warning',
      danger: 'bg-danger-soft text-danger',
      primary: 'bg-primary-soft text-primary-soft-foreground',
      neutral: 'bg-muted text-muted-foreground',
    },
  },
  defaultVariants: { tone: 'primary' },
})

export function Badge({ className, tone, ...props }: HTMLAttributes<HTMLSpanElement> & VariantProps<typeof badgeVariants>) {
  return <span className={cn(badgeVariants({ tone }), className)} {...props} />
}

export const Input = forwardRef<HTMLInputElement, InputHTMLAttributes<HTMLInputElement>>(function Input({ className, ...props }, ref) {
  return (
    <input
      ref={ref}
      className={cn(
        'h-11 w-full rounded-xl bg-muted px-4 text-sm text-foreground placeholder:text-muted-foreground transition-shadow focus:bg-card focus:outline-none focus:ring-4 focus:ring-primary/25',
        className,
      )}
      {...props}
    />
  )
})

export function Kbd({ className, ...props }: HTMLAttributes<HTMLElement>) {
  return <kbd className={cn('rounded-md bg-muted px-1.5 py-px font-sans text-[11px] font-semibold text-muted-foreground', className)} {...props} />
}

/** Apple-style coloured icon tile */
export function IconTile({ color, children, className }: { color: string; children: ReactNode; className?: string }) {
  return (
    <span className={cn('flex size-10 shrink-0 items-center justify-center rounded-xl text-white', className)} style={{ background: color }}>
      {children}
    </span>
  )
}

/** iOS segmented control */
export function Segmented<T extends string>({ options, value, onChange, className }: { options: readonly T[]; value: T; onChange: (v: T) => void; className?: string }) {
  return (
    <div
      role="radiogroup"
      className={cn('flex rounded-full bg-muted p-1', className)}
      onKeyDown={(e) => {
        // ← → (and Home / End) move between the options, like tabs
        const i = options.indexOf(value)
        const n = e.key === 'ArrowRight' ? i + 1 : e.key === 'ArrowLeft' ? i - 1 : e.key === 'Home' ? 0 : e.key === 'End' ? options.length - 1 : -2
        if (n === -2) return
        e.preventDefault()
        const next = options[(n + options.length) % options.length]
        onChange(next)
        const btn = e.currentTarget.querySelectorAll<HTMLButtonElement>('[role=radio]')[options.indexOf(next)]
        btn?.focus()
      }}
    >
      {options.map((o) => (
        <button
          key={o}
          role="radio"
          aria-checked={o === value}
          tabIndex={o === value ? 0 : -1}
          onClick={() => onChange(o)}
          className={cn(
            'h-9 flex-1 cursor-pointer whitespace-nowrap rounded-full px-4 text-[13px] font-semibold transition-all duration-200',
            o === value ? 'bg-card text-foreground shadow-[0_1px_3px_rgba(0,0,0,.12)]' : 'text-muted-foreground hover:text-foreground',
          )}
        >
          {o}
        </button>
      ))}
    </div>
  )
}
