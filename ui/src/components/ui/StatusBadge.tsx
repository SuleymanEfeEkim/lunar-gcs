import type { ReactNode } from 'react'
import { cn } from '@/lib/utils'

export type Tone = 'ok' | 'warn' | 'danger' | 'info' | 'neutral' | 'critical'

const TONE: Record<Tone, string> = {
  ok: 'bg-ok-bg text-ok',
  warn: 'bg-warn-bg text-warn',
  danger: 'bg-danger-bg text-danger',
  info: 'bg-info-bg text-info',
  neutral: 'bg-surface-2 text-fg-muted',
  critical: 'bg-danger-solid text-white pulse-critical',
}

/** DESIGN.md §8 — status badge: 2px radius, small text, role colour only. */
export function StatusBadge({
  tone,
  children,
  className,
  title,
  dot = false,
  'data-testid': testId,
}: {
  tone: Tone
  children: ReactNode
  className?: string
  title?: string
  dot?: boolean
  'data-testid'?: string
}) {
  return (
    <span
      data-testid={testId}
      data-tone={tone}
      title={title}
      className={cn(
        'inline-flex items-center gap-1.5 px-1.5 h-5 rounded-badge text-meta font-semibold whitespace-nowrap',
        TONE[tone],
        className,
      )}
    >
      {dot && <span className="w-1.5 h-1.5 rounded-full bg-current shrink-0" aria-hidden="true" />}
      {children}
    </span>
  )
}
