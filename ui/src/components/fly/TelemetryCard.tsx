import { useTranslation } from 'react-i18next'
import { useConnection } from '@/store/connection'
import { useSettingsStore } from '@/store/settings'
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

export interface TelemetryCardProps {
  hideTitle?: boolean
  framed?: boolean
}

export function TelemetryCard({ hideTitle, framed }: TelemetryCardProps = {}) {
  const { t } = useTranslation()
  const telemetry = useConnection((s) => s.telemetry)
  const altUnit = useSettingsStore((s) => s.altUnit)
  const speedUnit = useSettingsStore((s) => s.speedUnit)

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
    return (
      <span className="font-mono tabular-nums text-fg font-semibold truncate block" title={val}>
        {val}
      </span>
    )
  }

  return (
    <div
      className={cn(
        '@container w-full h-full flex flex-col gap-3 text-fg overflow-auto',
        framed ? 'p-2.5 bg-transparent' : 'bg-surface border border-border rounded-lg p-3 sm:p-4 shadow-xs',
      )}
    >
      {!framed && !hideTitle && (
        <h2 className="text-base font-semibold tracking-tight text-fg shrink-0">
          {t('telemetry.title')}
        </h2>
      )}

      <div className="grid grid-cols-2 @[280px]:grid-cols-3 @[420px]:grid-cols-4 gap-2">
        {/* Mode */}
        <div className="p-2 bg-surface-2/40 rounded border border-border/50 flex flex-col justify-between min-w-0 overflow-hidden">
          <span className="text-[10px] text-fg-muted font-medium truncate">
            {t('telemetry.mode')}
          </span>
          <div className="mt-1 min-w-0">
            {mode != null ? (
              <span className="font-mono text-xs font-semibold text-fg truncate block" title={mode}>
                {mode}
              </span>
            ) : (
              <span className="font-mono text-fg-muted" aria-label={t('common.noData')}>
                —
              </span>
            )}
          </div>
        </div>

        {/* Armed */}
        <div className="p-2 bg-surface-2/40 rounded border border-border/50 flex flex-col justify-between min-w-0 overflow-hidden">
          <span className="text-[10px] text-fg-muted font-medium truncate">
            {t('telemetry.armed')}
          </span>
          <div className="mt-1 min-w-0">
            {armed === true ? (
              <span className="font-mono text-xs font-bold text-danger bg-danger-bg px-1.5 py-0.5 rounded truncate inline-block">
                ARMED
              </span>
            ) : armed === false ? (
              <span className="font-mono text-xs font-semibold text-ok bg-ok-bg px-1.5 py-0.5 rounded truncate inline-block">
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
        <div className="p-2 bg-surface-2/40 rounded border border-border/50 flex flex-col justify-between min-w-0 overflow-hidden">
          <span className="text-[10px] text-fg-muted font-medium truncate">
            {t('telemetry.roll')}
          </span>
          <div className="mt-1 min-w-0">{renderValue(formatDegrees(telemetry?.rollDeg, 1))}</div>
        </div>

        {/* Pitch */}
        <div className="p-2 bg-surface-2/40 rounded border border-border/50 flex flex-col justify-between min-w-0 overflow-hidden">
          <span className="text-[10px] text-fg-muted font-medium truncate">
            {t('telemetry.pitch')}
          </span>
          <div className="mt-1 min-w-0">{renderValue(formatDegrees(telemetry?.pitchDeg, 1))}</div>
        </div>

        {/* Yaw */}
        <div className="p-2 bg-surface-2/40 rounded border border-border/50 flex flex-col justify-between min-w-0 overflow-hidden">
          <span className="text-[10px] text-fg-muted font-medium truncate">
            {t('telemetry.yaw')}
          </span>
          <div className="mt-1 min-w-0">{renderValue(formatDegrees(telemetry?.yawDeg, 1))}</div>
        </div>

        {/* Altitude Rel */}
        <div className="p-2 bg-surface-2/40 rounded border border-border/50 flex flex-col justify-between min-w-0 overflow-hidden">
          <span className="text-[10px] text-fg-muted font-medium truncate">
            {t('telemetry.altitudeRel')}
          </span>
          <div className="mt-1 min-w-0">{renderValue(formatAltitude(telemetry?.altRelM, altUnit))}</div>
        </div>

        {/* Heading */}
        <div className="p-2 bg-surface-2/40 rounded border border-border/50 flex flex-col justify-between min-w-0 overflow-hidden">
          <span className="text-[10px] text-fg-muted font-medium truncate">
            {t('telemetry.heading')}
          </span>
          <div className="mt-1 min-w-0">{renderValue(formatHeading(telemetry?.headingDeg))}</div>
        </div>

        {/* Ground Speed */}
        <div className="p-2 bg-surface-2/40 rounded border border-border/50 flex flex-col justify-between min-w-0 overflow-hidden">
          <span className="text-[10px] text-fg-muted font-medium truncate">
            {t('telemetry.groundspeed')}
          </span>
          <div className="mt-1 min-w-0">{renderValue(formatSpeed(telemetry?.groundspeedMs, speedUnit))}</div>
        </div>

        {/* Climb */}
        <div className="p-2 bg-surface-2/40 rounded border border-border/50 flex flex-col justify-between min-w-0 overflow-hidden">
          <span className="text-[10px] text-fg-muted font-medium truncate">
            {t('telemetry.climb')}
          </span>
          <div className="mt-1 min-w-0">{renderValue(formatClimb(telemetry?.climbMs, speedUnit))}</div>
        </div>

        {/* Latitude */}
        <div className="p-2 bg-surface-2/40 rounded border border-border/50 flex flex-col justify-between min-w-0 overflow-hidden">
          <span className="text-[10px] text-fg-muted font-medium truncate">
            {t('telemetry.lat')}
          </span>
          <div className="mt-1 min-w-0">{renderValue(formatCoordinate(telemetry?.lat))}</div>
        </div>

        {/* Longitude */}
        <div className="p-2 bg-surface-2/40 rounded border border-border/50 flex flex-col justify-between min-w-0 overflow-hidden">
          <span className="text-[10px] text-fg-muted font-medium truncate">
            {t('telemetry.lon')}
          </span>
          <div className="mt-1 min-w-0">{renderValue(formatCoordinate(telemetry?.lon))}</div>
        </div>

        {/* GPS Fix */}
        <div className="p-2 bg-surface-2/40 rounded border border-border/50 flex flex-col justify-between min-w-0 overflow-hidden">
          <span className="text-[10px] text-fg-muted font-medium truncate">
            {t('telemetry.gpsFix')}
          </span>
          <div className="mt-1 min-w-0">
            {gpsFix ? (
              <span className={cn('font-mono text-xs font-semibold truncate block', gpsColor)} title={gpsFix}>
                {gpsFix}
              </span>
            ) : (
              <span className="font-mono text-fg-muted" aria-label={t('common.noData')}>
                —
              </span>
            )}
          </div>
        </div>

        {/* Satellites */}
        <div className="p-2 bg-surface-2/40 rounded border border-border/50 flex flex-col justify-between min-w-0 overflow-hidden">
          <span className="text-[10px] text-fg-muted font-medium truncate">
            {t('telemetry.satellites')}
          </span>
          <div className="mt-1 min-w-0">
            {telemetry?.satellites != null ? (
              <span className="font-mono text-xs font-semibold tabular-nums text-fg truncate block">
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
        <div className="p-2 bg-surface-2/40 rounded border border-border/50 flex flex-col justify-between min-w-0 overflow-hidden">
          <span className="text-[10px] text-fg-muted font-medium truncate">
            {t('telemetry.hdop')}
          </span>
          <div className="mt-1 min-w-0">{renderValue(formatHdop(telemetry?.hdop))}</div>
        </div>

        {/* Battery Voltage */}
        <div className="p-2 bg-surface-2/40 rounded border border-border/50 flex flex-col justify-between min-w-0 overflow-hidden">
          <span className="text-[10px] text-fg-muted font-medium truncate">
            {t('telemetry.batteryVoltage')}
          </span>
          <div className="mt-1 min-w-0">{renderValue(formatVoltage(telemetry?.batteryVoltageV))}</div>
        </div>

        {/* Battery Current */}
        <div className="p-2 bg-surface-2/40 rounded border border-border/50 flex flex-col justify-between min-w-0 overflow-hidden">
          <span className="text-[10px] text-fg-muted font-medium truncate">
            {t('telemetry.batteryCurrent')}
          </span>
          <div className="mt-1 min-w-0">{renderValue(formatCurrent(telemetry?.batteryCurrentA))}</div>
        </div>

        {/* Battery Remaining */}
        <div className="p-2 bg-surface-2/40 rounded border border-border/50 flex flex-col justify-between min-w-0 overflow-hidden">
          <span className="text-[10px] text-fg-muted font-medium truncate">
            {t('telemetry.batteryRemaining')}
          </span>
          <div className="mt-1 min-w-0">{renderValue(formatPercent(telemetry?.batteryRemainingPct, 0))}</div>
        </div>
      </div>
    </div>
  )
}
