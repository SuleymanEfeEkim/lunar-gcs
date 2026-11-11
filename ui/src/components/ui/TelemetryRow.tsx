import type { ReactNode } from 'react'
import type { HealthLevel } from '@/lib/thresholds'
import { cn } from '@/lib/utils'

const BAR: Record<HealthLevel, string> = {
  unknown: 'bg-transparent',
  ok: 'bg-transparent',
  warn: 'bg-warn',
  crit: 'bg-danger-solid',
}

const VALUE: Record<HealthLevel, string> = {
  unknown: 'text-fg-muted',
  ok: 'text-fg',
  warn: 'text-warn',
  crit: 'text-danger font-semibold',
}

/**
 * DESIGN.md §8 — compact telemetry row: label … value unit. A 3px status bar on the left
 * appears only for caution/critical. Missing value renders "—" in muted text.
 */
export function TelemetryRow({
  label,
  value,
  unit,
  level = 'ok',
  hint,
  'data-testid': testId,
}: {
  label: ReactNode
  value: string | number | null | undefined
  unit?: string
  level?: HealthLevel
  hint?: string
  'data-testid'?: string
}) {
  const missing = value == null || value === ''
  const lvl: HealthLevel = missing ? 'unknown' : level
  return (
    <div
      data-testid={testId}
      data-level={lvl}
      title={hint}
      className="relative flex items-baseline justify-between gap-3 h-7 pl-3 pr-2 border-b border-border last:border-b-0"
    >
      <span className={cn('absolute left-0 top-1 bottom-1 w-[3px] rounded-r-sm', BAR[lvl])} aria-hidden="true" />
      <span className="text-meta text-fg-muted truncate">{label}</span>
      <span className="flex items-baseline gap-1 shrink-0">
        <span className={cn('text-value tabular-nums', VALUE[lvl])}>{missing ? '—' : value}</span>
        {unit && !missing && <span className="text-meta text-fg-muted">{unit}</span>}
      </span>
    </div>
  )
}
