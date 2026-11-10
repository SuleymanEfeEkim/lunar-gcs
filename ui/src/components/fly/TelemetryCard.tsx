import { useTranslation } from 'react-i18next'
import { useConnection } from '@/store/connection'
import {
  formatAltitude,
  formatClimb,
  formatCoordinate,
  formatCurrent,
  formatDegrees,
  formatHdop,
  formatHeading,
  formatPercent,
  formatSpeed,
  formatVoltage,
  getGpsFixColor,
} from './format'
import { cn } from '@/lib/utils'

export function TelemetryCard() {
  const { t } = useTranslation()
  const telemetry = useConnection((s) => s.telemetry)

  const mode =
    telemetry?.modeName ?? (telemetry?.customMode != null ? String(telemetry.customMode) : null)
  const armed = telemetry?.armed ?? null
  const gpsFix = telemetry?.gpsFix ?? null
  const gpsColor = getGpsFixColor(gpsFix)

  const renderValue = (val: string | null | undefined) => {
    if (val == null || val === '—') {
      return (
        <span className="font-mono text-fg-muted" aria-label={t('common.noData')}>
          —
        </span>
      )
    }
    return <span className="font-mono tabular-nums text-fg font-semibold">{val}</span>
  }

  return (
    <div className="bg-surface border border-border rounded-lg p-5 flex flex-col gap-4 text-fg shadow-xs">
      <h2 className="text-base font-semibold tracking-tight text-fg">{t('telemetry.title')}</h2>

      <div className="grid grid-cols-2 sm:grid-cols-3 lg:grid-cols-4 gap-2.5">
        {/* Mode */}
        <div className="p-2.5 bg-surface-2/40 rounded border border-border/50 flex flex-col justify-between">
          <span className="text-[11px] text-fg-muted font-medium">{t('telemetry.mode')}</span>
          <div className="mt-1">
            {mode != null ? (
              <span className="font-mono text-sm font-semibold text-fg">{mode}</span>
            ) : (
              <span className="font-mono text-fg-muted" aria-label={t('common.noData')}>
                —
              </span>
            )}
          </div>
        </div>

        {/* Armed */}
        <div className="p-2.5 bg-surface-2/40 rounded border border-border/50 flex flex-col justify-between">
          <span className="text-[11px] text-fg-muted font-medium">{t('telemetry.armed')}</span>
          <div className="mt-1">
            {armed === true ? (
              <span className="font-mono text-sm font-bold text-danger bg-danger-bg px-2 py-0.5 rounded">
                ARMED
              </span>
            ) : armed === false ? (
              <span className="font-mono text-sm font-semibold text-ok bg-ok-bg px-2 py-0.5 rounded">
                DISARMED
              </span>
            ) : (
              <span className="font-mono text-fg-muted" aria-label={t('common.noData')}>
                —
              </span>
            )}
          </div>
        </div>

        {/* Roll */}
        <div className="p-2.5 bg-surface-2/40 rounded border border-border/50 flex flex-col justify-between">
          <span className="text-[11px] text-fg-muted font-medium">{t('telemetry.roll')}</span>
          <div className="mt-1">{renderValue(formatDegrees(telemetry?.rollDeg, 1))}</div>
        </div>

        {/* Pitch */}
        <div className="p-2.5 bg-surface-2/40 rounded border border-border/50 flex flex-col justify-between">
          <span className="text-[11px] text-fg-muted font-medium">{t('telemetry.pitch')}</span>
          <div className="mt-1">{renderValue(formatDegrees(telemetry?.pitchDeg, 1))}</div>
        </div>

        {/* Yaw */}
        <div className="p-2.5 bg-surface-2/40 rounded border border-border/50 flex flex-col justify-between">
          <span className="text-[11px] text-fg-muted font-medium">{t('telemetry.yaw')}</span>
          <div className="mt-1">{renderValue(formatDegrees(telemetry?.yawDeg, 1))}</div>
        </div>

        {/* Altitude Rel */}
        <div className="p-2.5 bg-surface-2/40 rounded border border-border/50 flex flex-col justify-between">
          <span className="text-[11px] text-fg-muted font-medium">{t('telemetry.altitudeRel')}</span>
          <div className="mt-1">{renderValue(formatAltitude(telemetry?.altRelM))}</div>
        </div>

        {/* Heading */}
        <div className="p-2.5 bg-surface-2/40 rounded border border-border/50 flex flex-col justify-between">
          <span className="text-[11px] text-fg-muted font-medium">{t('telemetry.heading')}</span>
          <div className="mt-1">{renderValue(formatHeading(telemetry?.headingDeg))}</div>
        </div>

        {/* Ground Speed */}
        <div className="p-2.5 bg-surface-2/40 rounded border border-border/50 flex flex-col justify-between">
          <span className="text-[11px] text-fg-muted font-medium">{t('telemetry.groundspeed')}</span>
          <div className="mt-1">{renderValue(formatSpeed(telemetry?.groundspeedMs))}</div>
        </div>

        {/* Climb */}
        <div className="p-2.5 bg-surface-2/40 rounded border border-border/50 flex flex-col justify-between">
          <span className="text-[11px] text-fg-muted font-medium">{t('telemetry.climb')}</span>
          <div className="mt-1">{renderValue(formatClimb(telemetry?.climbMs))}</div>
        </div>

        {/* Latitude */}
        <div className="p-2.5 bg-surface-2/40 rounded border border-border/50 flex flex-col justify-between">
          <span className="text-[11px] text-fg-muted font-medium">{t('telemetry.lat')}</span>
          <div className="mt-1">{renderValue(formatCoordinate(telemetry?.lat))}</div>
        </div>

        {/* Longitude */}
        <div className="p-2.5 bg-surface-2/40 rounded border border-border/50 flex flex-col justify-between">
          <span className="text-[11px] text-fg-muted font-medium">{t('telemetry.lon')}</span>
          <div className="mt-1">{renderValue(formatCoordinate(telemetry?.lon))}</div>
        </div>

        {/* GPS Fix */}
        <div className="p-2.5 bg-surface-2/40 rounded border border-border/50 flex flex-col justify-between">
          <span className="text-[11px] text-fg-muted font-medium">{t('telemetry.gpsFix')}</span>
          <div className="mt-1">
            {gpsFix ? (
              <span className={cn('font-mono text-sm font-semibold', gpsColor)}>{gpsFix}</span>
            ) : (
              <span className="font-mono text-fg-muted" aria-label={t('common.noData')}>
                —
              </span>
            )}
          </div>
        </div>

        {/* Satellites */}
        <div className="p-2.5 bg-surface-2/40 rounded border border-border/50 flex flex-col justify-between">
          <span className="text-[11px] text-fg-muted font-medium">{t('telemetry.satellites')}</span>
          <div className="mt-1">
            {telemetry?.satellites != null ? (
              <span className="font-mono text-sm font-semibold tabular-nums text-fg">
                {telemetry.satellites}
              </span>
            ) : (
              <span className="font-mono text-fg-muted" aria-label={t('common.noData')}>
                —
              </span>
            )}
          </div>
        </div>

        {/* HDOP */}
        <div className="p-2.5 bg-surface-2/40 rounded border border-border/50 flex flex-col justify-between">
          <span className="text-[11px] text-fg-muted font-medium">{t('telemetry.hdop')}</span>
          <div className="mt-1">{renderValue(formatHdop(telemetry?.hdop))}</div>
        </div>

        {/* Battery Voltage */}
        <div className="p-2.5 bg-surface-2/40 rounded border border-border/50 flex flex-col justify-between">
          <span className="text-[11px] text-fg-muted font-medium">{t('telemetry.batteryVoltage')}</span>
          <div className="mt-1">{renderValue(formatVoltage(telemetry?.batteryVoltageV))}</div>
        </div>

        {/* Battery Current */}
        <div className="p-2.5 bg-surface-2/40 rounded border border-border/50 flex flex-col justify-between">
          <span className="text-[11px] text-fg-muted font-medium">{t('telemetry.batteryCurrent')}</span>
          <div className="mt-1">{renderValue(formatCurrent(telemetry?.batteryCurrentA))}</div>
        </div>

        {/* Battery Remaining */}
        <div className="p-2.5 bg-surface-2/40 rounded border border-border/50 flex flex-col justify-between">
          <span className="text-[11px] text-fg-muted font-medium">{t('telemetry.batteryRemaining')}</span>
          <div className="mt-1">{renderValue(formatPercent(telemetry?.batteryRemainingPct, 0))}</div>
        </div>
      </div>
    </div>
  )
}
