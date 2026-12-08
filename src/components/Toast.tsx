import { CheckCircle2 } from 'lucide-react'

export function Toast({ message }: { message: string | null }) {
  if (!message) return null
  return (
    <div role="status" className="animate-toast fixed bottom-6 left-1/2 z-50 flex -translate-x-1/2 items-center gap-3 rounded-full bg-[#1d1d1f] px-5 py-3 text-sm font-semibold text-white shadow-[0_16px_40px_rgba(0,0,0,.25)] dark:bg-[#f5f5f7] dark:text-[#1d1d1f]">
      <CheckCircle2 className="size-5 text-[#34c759]" aria-hidden />
      {message}
    </div>
  )
}
