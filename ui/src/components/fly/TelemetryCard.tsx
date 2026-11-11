import { useTranslation } from 'react-i18next'
import { useTrack } from '@/store/track'
import { useFreshTelemetry, useVehicleHealth } from '@/hooks/useVehicleHealth'
import { batteryLevel, fresh } from '@/lib/thresholds'
import { TelemetryRow } from '@/components/ui/TelemetryRow'
import { cn } from '@/lib/utils'

export interface TelemetryCardProps {
  hideTitle?: boolean
  framed?: boolean
}

export function TelemetryCard({ hideTitle, framed }: TelemetryCardProps = {}) {
  const { t } = useTranslation()
  const telemetry = useFreshTelemetry()
  const home = useTrack((s) => s.home)
  const health = useVehicleHealth()
  // Colour each battery row by its own threshold (a healthy 12.6 V must not turn red because % is low).
  const voltLevel = fresh(batteryLevel(telemetry?.batteryVoltageV, null, health.batteryParams), health.telemetryAgeMs)
  const pctLevel = fresh(batteryLevel(null, telemetry?.batteryRemainingPct, health.batteryParams), health.telemetryAgeMs)

  const mode =
    telemetry?.modeName ?? (telemetry?.customMode != null ? String(telemetry.customMode) : null)
  const armed = telemetry?.armed ?? null

  let homeDistStr: string | null = null
  if (
    telemetry?.lat != null &&
    telemetry?.lon != null &&
    home?.lat != null &&
    home?.lon != null
  ) {
    const dLat = ((home.lat - telemetry.lat) * Math.PI) / 180
    const dLon = ((home.lon - telemetry.lon) * Math.PI) / 180
    const a =
      Math.sin(dLat / 2) ** 2 +
      Math.cos((telemetry.lat * Math.PI) / 180) *
        Math.cos((home.lat * Math.PI) / 180) *
        Math.sin(dLon / 2) ** 2
    const d = 6371000 * 2 * Math.atan2(Math.sqrt(a), Math.sqrt(1 - a))
    homeDistStr = `${Math.round(d)}`
  }

  const gpsFix = telemetry?.gpsFix ?? null
  const gpsSummary =
    gpsFix != null
      ? telemetry?.satellites != null
        ? `${gpsFix} · ${telemetry.satellites} uydu`
        : gpsFix
      : null

  const climbStr =
    telemetry?.climbMs != null
      ? telemetry.climbMs > 0
        ? `+${telemetry.climbMs.toFixed(1)}`
        : telemetry.climbMs.toFixed(1)
      : null

  return (
    <div
      className={cn(
        'w-full h-full flex flex-col text-fg overflow-y-auto',
        framed
          ? 'bg-transparent p-0'
          : 'bg-surface border border-border rounded-ctl shadow-float p-2',
      )}
    >
      {!framed && !hideTitle && (
        <div className="px-3 py-1.5 border-b border-border text-label label-caps text-fg-muted font-semibold shrink-0">
          {t('telemetry.title', 'Telemetri')}
        </div>
      )}

      <div className="flex flex-col flex-1 divide-y divide-border">
        {/* Mod & Arm */}
        <TelemetryRow
          label={t('telemetry.mode', 'Uçuş modu')}
          value={mode}
          data-testid="tel-row-mode"
        />
        <TelemetryRow
          label={t('telemetry.armed', 'Arm durumu')}
          value={armed === true ? 'ARMED' : armed === false ? 'DISARMED' : null}
          level={armed === true ? 'warn' : 'ok'}
          data-testid="tel-row-armed"
        />

        {/* Batarya (V, A, %) */}
        <TelemetryRow
          label={t('telemetry.batteryVoltage', 'Batarya gerilimi')}
          value={telemetry?.batteryVoltageV != null ? telemetry.batteryVoltageV.toFixed(1) : null}
          unit="V"
          level={voltLevel === 'unknown' ? 'ok' : voltLevel}
          data-testid="tel-row-bat-volt"
        />
        <TelemetryRow
          label={t('telemetry.batteryCurrent', 'Batarya akımı')}
          value={telemetry?.batteryCurrentA != null ? telemetry.batteryCurrentA.toFixed(1) : null}
          unit="A"
          level="ok"
          data-testid="tel-row-bat-curr"
        />
        <TelemetryRow
          label={t('telemetry.batteryRemaining', 'Batarya kalan')}
          value={
            telemetry?.batteryRemainingPct != null
              ? Math.round(telemetry.batteryRemainingPct)
              : null
          }
          unit="%"
          level={pctLevel}
          data-testid="tel-row-bat-pct"
        />

        {/* GPS (fix · uydu, HDOP) */}
        <TelemetryRow
          label={t('telemetry.gpsFix', 'GPS durumu')}
          value={gpsSummary}
          level={health.gps}
          data-testid="tel-row-gps-summary"
        />
        <TelemetryRow
          label={t('telemetry.satellites', 'Uydu sayısı')}
          value={telemetry?.satellites != null ? telemetry.satellites : null}
          level={health.gps}
          data-testid="tel-row-satellites"
        />
        <TelemetryRow
          label={t('telemetry.hdop', 'HDOP')}
          value={telemetry?.hdop != null ? telemetry.hdop.toFixed(2) : null}
          level={health.gps}
          data-testid="tel-row-hdop"
        />

        {/* EKF */}
        <TelemetryRow
          label={t('telemetry.ekfVariance', 'EKF varyansı')}
          value={telemetry?.ekfVarianceMax != null ? telemetry.ekfVarianceMax.toFixed(2) : null}
          level={health.ekf}
          data-testid="tel-row-ekf"
        />

        {/* Home mesafesi */}
        <TelemetryRow
          label={t('telemetry.homeDistance', 'Home mesafesi')}
          value={homeDistStr}
          unit="m"
          data-testid="tel-row-home-dist"
        />

        {/* Tırmanma */}
        <TelemetryRow
          label={t('telemetry.climb', 'Tırmanma')}
          value={climbStr}
          unit="m/s"
          data-testid="tel-row-climb"
        />
      </div>
    </div>
  )
}
