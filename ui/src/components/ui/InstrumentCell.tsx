import type { HealthLevel } from '@/lib/thresholds'
import { cn } from '@/lib/utils'

const CELL: Record<HealthLevel, string> = {
  unknown: '',
  ok: '',
  warn: 'bg-warn-bg',
  crit: 'bg-danger-solid pulse-critical',
}
const VALUE: Record<HealthLevel, string> = {
  unknown: 'text-fg-muted',
  ok: 'text-fg',
  warn: 'text-warn',
  crit: 'text-white',
}
const LABEL: Record<HealthLevel, string> = {
  unknown: 'text-fg-muted',
  ok: 'text-fg-muted',
  warn: 'text-warn',
  crit: 'text-white/85',
}

/**
 * Top-bar instrument cell (DESIGN.md §8): small caps label above a tabular value.
 * Colour appears only when a threshold is crossed; critical fills red and pulses.
 */
export function InstrumentCell({
  label,
  value,
  level = 'ok',
  title,
  minWidth,
  'data-testid': testId,
}: {
  label: string
  value: string | null
  level?: HealthLevel
  title?: string
  minWidth?: number
  'data-testid'?: string
}) {
  const lvl: HealthLevel = value == null ? 'unknown' : level
  return (
    <div
      data-testid={testId}
      data-level={lvl}
      title={title}
      role="status"
      aria-label={`${label}: ${value ?? 'veri yok'}`}
      style={minWidth ? { minWidth } : undefined}
      className={cn('flex flex-col justify-center h-9 px-2 rounded-ctl shrink-0', CELL[lvl])}
    >
      <span className={cn('label-caps leading-none', LABEL[lvl])}>{label}</span>
      <span className={cn('text-body font-semibold tabular-nums leading-tight mt-0.5', VALUE[lvl])}>
        {value ?? '—'}
      </span>
    </div>
  )
}
