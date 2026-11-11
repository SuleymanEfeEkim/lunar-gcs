import { useEffect, useMemo, useState } from 'react'
import { useConnection } from '@/store/connection'
import { useParamsStore } from '@/store/params'
import {
  batteryLevel,
  ekfLevel,
  fresh,
  gpsLevel,
  linkLevel,
  STALE_MS,
  worst,
  type BatteryParams,
  type HealthLevel,
} from '@/lib/thresholds'

/** Re-render every `ms` so staleness is re-evaluated even when no new data arrives. */
export function useNow(ms = 1000): number {
  const [now, setNow] = useState(() => Date.now())
  useEffect(() => {
    const id = window.setInterval(() => setNow(Date.now()), ms)
    return () => window.clearInterval(id)
  }, [ms])
  return now
}

/**
 * Telemetry snapshot, or null when it must not be shown as current: link lost, not connected,
 * or older than STALE_MS (DESIGN.md §5 — stale values never stay on screen as if live).
 */
export function useFreshTelemetry() {
  const now = useNow(1000)
  const status = useConnection((s) => s.status)
  const telemetry = useConnection((s) => s.telemetry)
  const telemetryAt = useConnection((s) => s.telemetryAt)
  if (status !== 'connected' || telemetry == null || telemetryAt == null) return null
  return now - telemetryAt > STALE_MS ? null : telemetry
}

const PARAM_NAMES = ['BATT_LOW_VOLT', 'BATT_CRT_VOLT', 'BATT_LOW_MAH', 'BATT_CRT_MAH', 'BATT_CAPACITY'] as const

export interface VehicleHealth {
  battery: HealthLevel
  link: HealthLevel
  gps: HealthLevel
  ekf: HealthLevel
  overall: HealthLevel
  /** ms since the last telemetry snapshot, null if none. */
  telemetryAgeMs: number | null
  batteryParams: BatteryParams
}

/** Health levels (DESIGN.md §5) for the connected vehicle, from real telemetry only. */
export function useVehicleHealth(): VehicleHealth {
  const now = useNow(1000)
  const status = useConnection((s) => s.status)
  const telemetry = useConnection((s) => s.telemetry)
  const telemetryAt = useConnection((s) => s.telemetryAt)
  const lossPercent = useConnection((s) => s.stats?.lossPercent ?? null)
  const params = useParamsStore((s) => s.params)

  const batteryParams = useMemo<BatteryParams>(() => {
    const get = (n: (typeof PARAM_NAMES)[number]) => params.find((p) => p.name === n)?.value ?? null
    return {
      lowVolt: get('BATT_LOW_VOLT'),
      crtVolt: get('BATT_CRT_VOLT'),
      lowMah: get('BATT_LOW_MAH'),
      crtMah: get('BATT_CRT_MAH'),
      capacityMah: get('BATT_CAPACITY'),
    }
  }, [params])

  const age = telemetryAt != null ? Math.max(0, now - telemetryAt) : null
  const connected = status === 'connected' || status === 'lost'

  const battery = connected
    ? fresh(batteryLevel(telemetry?.batteryVoltageV, telemetry?.batteryRemainingPct, batteryParams), age)
    : 'unknown'
  const gps = connected ? fresh(gpsLevel(telemetry?.gpsFix, telemetry?.satellites, telemetry?.hdop), age) : 'unknown'
  const ekf = connected ? fresh(ekfLevel(telemetry?.ekfVarianceMax, telemetry?.ekfFlags), age) : 'unknown'
  const link = linkLevel(status, lossPercent, age)

  return {
    battery,
    link,
    gps,
    ekf,
    overall: worst(battery, link, gps, ekf),
    telemetryAgeMs: age,
    batteryParams,
  }
}
