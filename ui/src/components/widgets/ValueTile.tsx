import { useTranslation } from 'react-i18next'
import { useConnection } from '@/store/connection'
import { useSettingsStore } from '@/store/settings'
import type { ValueTileField } from '@/store/layout'
import { cn } from '@/lib/utils'
import { VALUE_TILE_FIELDS } from './fields'

function getGpsFixShort(fix: string | null | undefined): string {
  if (!fix) return 'YOK'
  const upper = fix.toUpperCase()
  if (upper.includes('RTK')) return 'RTK'
  if (upper.includes('3D') || upper.includes('DGPS')) return '3D'
  if (upper.includes('2D')) return '2D'
  return 'YOK'
}

export interface ValueTileProps {
  field?: ValueTileField
  isEditing?: boolean
  framed?: boolean
  onFieldChange?: (field: ValueTileField) => void
}

export function ValueTile({
  field = 'altRelM',
  isEditing,
  framed = false,
  onFieldChange,
}: ValueTileProps) {
  const { t } = useTranslation()
  const telemetry = useConnection((s) => s.telemetry)
  const stats = useConnection((s) => s.stats)
  const altUnit = useSettingsStore((s) => s.altUnit)
  const speedUnit = useSettingsStore((s) => s.speedUnit)

  const getFieldInfo = () => {
    switch (field) {
      case 'altRelM': {
        const val = telemetry?.altRelM
        const isFt = altUnit === 'ft'
        const displayVal = val != null ? (isFt ? val * 3.28084 : val) : null
        return {
          label: t('widgets.fields.altRelM'),
          unit: isFt ? 'ft' : 'm',
          formatted: displayVal != null ? displayVal.toFixed(1) : '—',
          sub: isFt && val != null ? `${val.toFixed(1)} m` : undefined,
        }
      }
      case 'groundspeedMs': {
        const val = telemetry?.groundspeedMs
        const isKmh = speedUnit === 'km/h'
        const displayVal = val != null ? (isKmh ? val * 3.6 : val) : null
        return {
          label: t('widgets.fields.groundspeedMs'),
          unit: isKmh ? 'km/h' : 'm/s',
          formatted: displayVal != null ? displayVal.toFixed(1) : '—',
          sub: !isKmh && val != null ? `${(val * 3.6).toFixed(1)} km/h` : undefined,
        }
      }
      case 'climbMs': {
        const val = telemetry?.climbMs
        const isKmh = speedUnit === 'km/h'
        const displayVal = val != null ? (isKmh ? val * 3.6 : val) : null
        return {
          label: t('widgets.fields.climbMs'),
          unit: isKmh ? 'km/h' : 'm/s',
          formatted:
            displayVal != null
              ? displayVal >= 0
                ? `+${displayVal.toFixed(1)}`
                : displayVal.toFixed(1)
              : '—',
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
        const fixShort = getGpsFixShort(telemetry?.gpsFix)
        const hdopStr = telemetry?.hdop != null ? `HDOP: ${telemetry.hdop.toFixed(2)}` : null
        const sub = [fixShort, hdopStr].filter(Boolean).join(' · ')
        return {
          label: t('widgets.fields.satellites'),
          unit: fixShort !== 'YOK' ? fixShort : '',
          formatted: val != null ? String(Math.round(val)) : '—',
          sub: sub || undefined,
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
          formatted: val != null ? val.toFixed(2) : '—',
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
              ? `${telemetry.batteryVoltageV.toFixed(2)}V`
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
    <div className="@container flex flex-col justify-between h-full p-2.5 select-none overflow-hidden">
      {/* If not framed, show field label header */}
      {!framed && (
        <div className="flex items-center justify-between gap-1 min-w-0">
          <span className="text-[10px] font-bold uppercase tracking-wider text-fg-muted truncate">
            {label}
          </span>
        </div>
      )}

      {/* Field selector dropdown in edit mode */}
      {isEditing && (
        <div className="flex justify-end pb-0.5">
          <select
            value={field}
            onChange={(e) => onFieldChange?.(e.target.value as ValueTileField)}
            aria-label="Değer Kutucuğu Alanı"
            className="text-[10px] bg-surface-2 border border-border rounded px-1.5 py-0.5 text-fg focus:outline-none focus:ring-1 focus:ring-info cursor-pointer max-w-[120px] truncate"
          >
            {VALUE_TILE_FIELDS.map((f) => (
              <option key={f} value={f}>
                {t(`widgets.fields.${f}`)}
              </option>
            ))}
          </select>
        </div>
      )}

      {/* Big Value Display: never ellipsize numbers, shrink font clamped 20-40px */}
      <div className="flex items-baseline gap-1.5 my-auto min-w-0 overflow-visible">
        <span
          style={{ fontSize: 'clamp(20px, min(36cqh, 24cqi), 40px)' }}
          className={cn(
            'font-mono font-bold tabular-nums whitespace-nowrap leading-none shrink-0',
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

      {/* Sublabel */}
      {sub ? (
        <span className="text-[10px] text-fg-muted font-mono truncate">{sub}</span>
      ) : (
        <div className="h-2.5" />
      )}
    </div>
  )
}
