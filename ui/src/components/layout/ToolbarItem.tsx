import { useEffect, useRef, useState, type ReactNode } from 'react'
import { createPortal } from 'react-dom'
import type { HealthLevel } from '@/lib/thresholds'
import { cn } from '@/lib/utils'

const TONE: Record<HealthLevel, string> = {
  unknown: 'text-fg-muted',
  ok: 'text-fg',
  warn: 'text-warn bg-warn-bg',
  crit: 'text-white bg-danger-solid pulse-critical',
}

/**
 * QGC-style toolbar indicator (DESIGN.md §8 rev 2): icon + large value, no text label.
 * Clicking opens a details popover (portal, fixed under the item). Colour only on thresholds.
 */
export function ToolbarItem({
  icon,
  value,
  sub,
  level = 'ok',
  title,
  children,
  'data-testid': testId,
}: {
  icon: ReactNode
  value: string | null
  sub?: string | null
  level?: HealthLevel
  title: string
  children?: ReactNode
  'data-testid'?: string
}) {
  const [open, setOpen] = useState(false)
  const [pos, setPos] = useState({ top: 0, left: 0 })
  const btn = useRef<HTMLButtonElement | null>(null)
  const pop = useRef<HTMLDivElement | null>(null)
  const lvl: HealthLevel = value == null ? 'unknown' : level

  useEffect(() => {
    if (!open) return
    const close = (e: MouseEvent) => {
      const t = e.target as Node
      if (!pop.current?.contains(t) && !btn.current?.contains(t)) setOpen(false)
    }
    const esc = (e: KeyboardEvent) => e.key === 'Escape' && setOpen(false)
    window.addEventListener('mousedown', close)
    window.addEventListener('keydown', esc)
    return () => {
      window.removeEventListener('mousedown', close)
      window.removeEventListener('keydown', esc)
    }
  }, [open])

  const toggle = () => {
    const r = btn.current?.getBoundingClientRect()
    if (r) setPos({ top: r.bottom + 6, left: Math.max(8, Math.min(r.left, window.innerWidth - 328)) })
    setOpen((v) => !v)
  }

  return (
    <>
      <button
        ref={btn}
        type="button"
        data-testid={testId}
        data-level={lvl}
        title={title}
        aria-label={`${title}: ${value ?? 'veri yok'}`}
        aria-haspopup={children ? 'dialog' : undefined}
        aria-expanded={children ? open : undefined}
        onClick={children ? toggle : undefined}
        className={cn(
          'flex items-center gap-2 h-10 px-2.5 rounded-ctl shrink-0 transition-colors',
          'focus:outline-none focus-visible:ring-2 focus-visible:ring-info',
          children ? 'cursor-pointer hover:bg-surface-2' : 'cursor-default',
          TONE[lvl],
        )}
      >
        <span className="shrink-0 [&>svg]:w-5 [&>svg]:h-5" aria-hidden="true">
          {icon}
        </span>
        <span className="flex flex-col items-start leading-none">
          <span className="text-value font-semibold tabular-nums leading-none">{value ?? '—'}</span>
          {sub && <span className="text-meta opacity-80 tabular-nums mt-0.5">{sub}</span>}
        </span>
      </button>
      {open &&
        children &&
        createPortal(
          <div
            ref={pop}
            role="dialog"
            aria-label={title}
            style={{ position: 'fixed', top: pos.top, left: pos.left, width: 320, zIndex: 60 }}
            className="bg-surface text-fg border border-border rounded-ctl shadow-float max-h-[70vh] overflow-y-auto"
          >
            <div className="px-3 py-2 border-b border-border text-body font-semibold">{title}</div>
            {children}
          </div>,
          document.body,
        )}
    </>
  )
}
