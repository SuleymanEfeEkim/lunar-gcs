import { useTranslation } from 'react-i18next'
import { useConnection } from '@/store/connection'
import type { ValueTileField } from '@/store/layout'
import { cn } from '@/lib/utils'
import { VALUE_TILE_FIELDS } from './fields'

export interface ValueTileProps {
  field?: ValueTileField
  isEditing?: boolean
  onFieldChange?: (field: ValueTileField) => void
}

export function ValueTile({ field = 'altRelM', isEditing, onFieldChange }: ValueTileProps) {
  const { t } = useTranslation()
  const telemetry = useConnection((s) => s.telemetry)
  const stats = useConnection((s) => s.stats)

  const getFieldInfo = () => {
    switch (field) {
      case 'altRelM': {
        const val = telemetry?.altRelM
        return {
          label: t('widgets.fields.altRelM'),
          unit: 'm',
          formatted: val != null ? String(val) : '—',
          sub: undefined,
        }
      }
      case 'groundspeedMs': {
        const val = telemetry?.groundspeedMs
        return {
          label: t('widgets.fields.groundspeedMs'),
          unit: 'm/s',
          formatted: val != null ? String(val) : '—',
          sub: val != null ? `${(val * 3.6).toFixed(1)} km/h` : undefined,
        }
      }
      case 'climbMs': {
        const val = telemetry?.climbMs
        return {
          label: t('widgets.fields.climbMs'),
          unit: 'm/s',
          formatted: val != null ? (val >= 0 ? `+${val.toFixed(1)}` : val.toFixed(1)) : '—',
          sub: undefined,
        }
      }
      case 'headingDeg': {
        const val = telemetry?.headingDeg ?? telemetry?.yawDeg
        return {
          label: t('widgets.fields.headingDeg'),
          unit: '°',
          formatted: val != null ? String(Math.round(val)).padStart(3, '0') : '—',
          sub: undefined,
        }
      }
      case 'satellites': {
        const val = telemetry?.satellites
        return {
          label: t('widgets.fields.satellites'),
          unit: telemetry?.gpsFix ? String(telemetry.gpsFix).replace('_FIX', '') : '',
          formatted: val != null ? String(val) : '—',
          sub: telemetry?.hdop != null ? `HDOP: ${telemetry.hdop.toFixed(1)}` : undefined,
        }
      }
      case 'hdop': {
        const val = telemetry?.hdop
        return {
          label: t('widgets.fields.hdop'),
          unit: '',
          formatted: val != null ? val.toFixed(2) : '—',
          sub: undefined,
        }
      }
      case 'batteryVoltageV': {
        const val = telemetry?.batteryVoltageV
        return {
          label: t('widgets.fields.batteryVoltageV'),
          unit: 'V',
          formatted: val != null ? val.toFixed(1) : '—',
          sub: undefined,
        }
      }
      case 'batteryCurrentA': {
        const val = telemetry?.batteryCurrentA
        return {
          label: t('widgets.fields.batteryCurrentA'),
          unit: 'A',
          formatted: val != null ? val.toFixed(1) : '—',
          sub: undefined,
        }
      }
      case 'batteryRemainingPct': {
        const val = telemetry?.batteryRemainingPct
        return {
          label: t('widgets.fields.batteryRemainingPct'),
          unit: '%',
          formatted: val != null ? String(Math.round(val)) : '—',
          sub:
            telemetry?.batteryVoltageV != null
              ? `${telemetry.batteryVoltageV.toFixed(1)}V`
              : undefined,
        }
      }
      case 'lossPercent': {
        const val = stats?.lossPercent
        return {
          label: t('widgets.fields.lossPercent'),
          unit: '%',
          formatted: val != null ? val.toFixed(1) : '—',
          sub: undefined,
        }
      }
      case 'rxBytesPerSec': {
        const val = stats?.rxBytesPerSec
        return {
          label: t('widgets.fields.rxBytesPerSec'),
          unit: 'kB/s',
          formatted: val != null ? (val / 1024).toFixed(1) : '—',
          sub: undefined,
        }
      }
    }
  }

  const { label, unit, formatted, sub } = getFieldInfo()

  return (
    <div className="flex flex-col justify-between h-full p-2.5 select-none overflow-hidden">
      <div className="flex items-center justify-between gap-1 min-w-0">
        <span className="text-[10px] font-bold uppercase tracking-wider text-fg-muted truncate">
          {label}
        </span>
        {isEditing && (
          <select
            value={field}
            onChange={(e) => onFieldChange?.(e.target.value as ValueTileField)}
            aria-label="Değer Kutucuğu Alanı"
            className="text-[10px] bg-surface-2 border border-border rounded px-1 py-0.5 text-fg focus:outline-none focus:ring-1 focus:ring-info cursor-pointer max-w-[90px] truncate"
          >
            {VALUE_TILE_FIELDS.map((f) => (
              <option key={f} value={f}>
                {t(`widgets.fields.${f}`)}
              </option>
            ))}
          </select>
        )}
      </div>

      <div className="flex items-baseline gap-1.5 my-0.5 min-w-0">
        <span
          className={cn(
            'font-mono text-2xl font-bold tabular-nums truncate',
            formatted === '—' ? 'text-fg-muted font-normal' : 'text-fg',
          )}
        >
          {formatted}
        </span>
        {unit && (
          <span className="text-xs font-semibold text-fg-muted shrink-0">
            {unit}
          </span>
        )}
      </div>

      {sub ? (
        <span className="text-[10px] text-fg-muted font-mono truncate">{sub}</span>
      ) : (
        <div className="h-3" />
      )}
    </div>
  )
}
