import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useFreshTelemetry } from '@/hooks/useVehicleHealth'
import { AttitudeIndicator } from '@/components/pfd/AttitudeIndicator'
import { CompassRose } from '@/components/pfd/CompassRose'
import { cn } from '@/lib/utils'

function calculateDistanceMeters(lat1: number, lon1: number, lat2: number, lon2: number): number {
  const R = 6371000
  const dLat = ((lat2 - lat1) * Math.PI) / 180
  const dLon = ((lon2 - lon1) * Math.PI) / 180
  const a =
    Math.sin(dLat / 2) * Math.sin(dLat / 2) +
    Math.cos((lat1 * Math.PI) / 180) *
      Math.cos((lat2 * Math.PI) / 180) *
      Math.sin(dLon / 2) *
      Math.sin(dLon / 2)
  const c = 2 * Math.atan2(Math.sqrt(a), Math.sqrt(1 - a))
  return R * c
}

function calculateBearingDeg(lat1: number, lon1: number, lat2: number, lon2: number): number {
  const phi1 = (lat1 * Math.PI) / 180
  const phi2 = (lat2 * Math.PI) / 180
  const deltaLambda = ((lon2 - lon1) * Math.PI) / 180
  const y = Math.sin(deltaLambda) * Math.cos(phi2)
  const x = Math.cos(phi1) * Math.sin(phi2) - Math.sin(phi1) * Math.cos(phi2) * Math.cos(deltaLambda)
  const theta = Math.atan2(y, x)
  return ((theta * 180) / Math.PI + 360) % 360
}

let globalArmedAt: number | null = null

function useFlightTimer(armed: boolean | null | undefined): string {
  const [time, setTime] = useState<string>('—')

  useEffect(() => {
    if (armed) {
      if (globalArmedAt == null) {
        globalArmedAt = Date.now()
      }
    } else {
      globalArmedAt = null
    }

    const update = () => {
      if (!armed || globalArmedAt == null) {
        setTime('—')
        return
      }
      const elapsedSec = Math.max(0, Math.floor((Date.now() - globalArmedAt) / 1000))
      const mm = Math.floor(elapsedSec / 60)
      const ss = elapsedSec % 60
      if (mm >= 60) {
        const hh = Math.floor(mm / 60)
        const remMm = mm % 60
        setTime(`${hh}:${remMm.toString().padStart(2, '0')}:${ss.toString().padStart(2, '0')}`)
      } else {
        setTime(`${mm.toString().padStart(2, '0')}:${ss.toString().padStart(2, '0')}`)
      }
    }

    update()
    const id = window.setInterval(update, 1000)
    return () => window.clearInterval(id)
  }, [armed])

  return armed ? time : '—'
}

export function InstrumentPanel({ className }: { className?: string }) {
  const { t } = useTranslation()
  const telemetry = useFreshTelemetry()

  const armed = telemetry?.armed ?? false
  const flightTime = useFlightTimer(armed)

  const hasHomeCoords =
    telemetry?.lat != null &&
    telemetry?.lon != null &&
    telemetry?.homeLat != null &&
    telemetry?.homeLon != null &&
    (Math.abs(telemetry.homeLat) > 0.0001 || Math.abs(telemetry.homeLon) > 0.0001)

  const homeDistanceM = hasHomeCoords
    ? calculateDistanceMeters(
        telemetry!.lat!,
        telemetry!.lon!,
        telemetry!.homeLat!,
        telemetry!.homeLon!,
      )
    : null

  const homeBearingDeg = hasHomeCoords
    ? calculateBearingDeg(
        telemetry!.lat!,
        telemetry!.lon!,
        telemetry!.homeLat!,
        telemetry!.homeLon!,
      )
    : null

  const headingDeg = telemetry?.headingDeg ?? telemetry?.yawDeg ?? null

  return (
    <div
      data-testid="instrument-panel"
      aria-label="Uçuş Gösterge Paneli"
      className={cn(
        'w-[clamp(400px,30vw,520px)] p-3 rounded-ctl bg-surface border border-border shadow-float flex flex-col gap-2.5 select-none pointer-events-auto',
        className,
      )}
    >
      {/* Top row: Attitude indicator (left) + Compass rose (right) */}
      <div className="flex items-center gap-2.5 h-[115px]">
        <div className="flex-1 h-full min-w-0">
          <AttitudeIndicator
            rollDeg={telemetry?.rollDeg}
            pitchDeg={telemetry?.pitchDeg}
          />
        </div>
        <div className="flex-1 h-full min-w-0">
          <CompassRose
            headingDeg={headingDeg}
            homeBearingDeg={homeBearingDeg}
            homeDistanceM={homeDistanceM}
          />
        </div>
      </div>

      {/* 2x2 grid of large values in text-instrument (28px) */}
      <div className="grid grid-cols-2 gap-x-4 gap-y-2 pt-1 border-t border-border">
        {/* Bağıl irtifa */}
        <div className="flex flex-col" data-testid="instrument-alt">
          <span className="text-meta text-fg-muted font-medium">
            {t('instrument.altRel', 'Bağıl irtifa')}
          </span>
          <div className="flex items-baseline gap-1">
            <span className="text-instrument font-semibold tabular-nums text-fg leading-none">
              {telemetry?.altRelM != null ? telemetry.altRelM.toFixed(1) : '—'}
            </span>
            {telemetry?.altRelM != null && (
              <span className="text-meta text-fg-muted font-medium">m</span>
            )}
          </div>
        </div>

        {/* Yer hızı */}
        <div className="flex flex-col" data-testid="instrument-speed">
          <span className="text-meta text-fg-muted font-medium">
            {t('instrument.groundspeed', 'Yer hızı')}
          </span>
          <div className="flex items-baseline gap-1">
            <span className="text-instrument font-semibold tabular-nums text-fg leading-none">
              {telemetry?.groundspeedMs != null ? telemetry.groundspeedMs.toFixed(1) : '—'}
            </span>
            {telemetry?.groundspeedMs != null && (
              <span className="text-meta text-fg-muted font-medium">m/s</span>
            )}
          </div>
        </div>

        {/* Home mesafesi */}
        <div className="flex flex-col" data-testid="instrument-homedist">
          <span className="text-meta text-fg-muted font-medium">
            {t('instrument.homeDist', 'Home mesafesi')}
          </span>
          <div className="flex items-baseline gap-1">
            <span className="text-instrument font-semibold tabular-nums text-fg leading-none">
              {homeDistanceM != null ? Math.round(homeDistanceM).toString() : '—'}
            </span>
            {homeDistanceM != null && (
              <span className="text-meta text-fg-muted font-medium">m</span>
            )}
          </div>
        </div>

        {/* Uçuş süresi */}
        <div className="flex flex-col" data-testid="instrument-flighttime">
          <span className="text-meta text-fg-muted font-medium">
            {t('instrument.flightTime', 'Uçuş süresi')}
          </span>
          <div className="flex items-baseline gap-1">
            <span className="text-instrument font-semibold tabular-nums text-fg leading-none">
              {flightTime}
            </span>
          </div>
        </div>
      </div>

      {/* Bottom line: Tırmanma m/s · Mod */}
      <div className="flex items-center justify-between text-meta text-fg-muted pt-1.5 border-t border-border">
        <span data-testid="instrument-climb">
          {t('instrument.climb', 'Tırmanma')}:{' '}
          <span className="font-semibold tabular-nums text-fg">
            {telemetry?.climbMs != null
              ? `${telemetry.climbMs > 0 ? '+' : ''}${telemetry.climbMs.toFixed(1)} m/s`
              : '—'}
          </span>
        </span>
        <span data-testid="instrument-mode">
          {t('instrument.mode', 'Mod')}:{' '}
          <span className="font-semibold text-fg">
            {telemetry?.modeName ?? '—'}
          </span>
        </span>
      </div>
    </div>
  )
}
