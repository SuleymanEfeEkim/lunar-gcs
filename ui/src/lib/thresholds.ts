/**
 * Vehicle health levels from real telemetry — DESIGN.md §5 / SPEC §6.1.
 *
 * Pure functions (no store access) so every threshold is unit-tested. A value that is missing or
 * older than STALE_MS is `unknown` (shown grey as "—"); it never stays green.
 */

export type HealthLevel = 'unknown' | 'ok' | 'warn' | 'crit'

/** Telemetry older than this is treated as unknown. */
export const STALE_MS = 3000

/** Battery fallbacks when the vehicle has no BATT_LOW_* / BATT_CRT_* configured (0 = disabled). */
export const BATT_PCT_WARN = 30
export const BATT_PCT_CRIT = 15

export const LINK_LOSS_WARN_PCT = 5
export const LINK_LOSS_CRIT_PCT = 20

export const GPS_MIN_SATS = 8
/** ArduPilot GPS_HDOP_GOOD default (140 cm → 1.4). */
export const GPS_HDOP_GOOD = 1.4
export const GPS_HDOP_CRIT = 2.0

export const EKF_VAR_WARN = 0.5
export const EKF_VAR_CRIT = 0.8

const RANK: Record<HealthLevel, number> = { unknown: 0, ok: 1, warn: 2, crit: 3 }

/** Worst of several levels; `unknown` only if every input is unknown. */
export function worst(...levels: HealthLevel[]): HealthLevel {
  return levels.reduce<HealthLevel>((a, b) => (RANK[b] > RANK[a] ? b : a), 'unknown')
}

export interface BatteryParams {
  /** BATT_LOW_VOLT (V), 0 = disabled */
  lowVolt?: number | null
  /** BATT_CRT_VOLT (V), 0 = disabled */
  crtVolt?: number | null
  /** BATT_LOW_MAH, 0 = disabled */
  lowMah?: number | null
  /** BATT_CRT_MAH, 0 = disabled */
  crtMah?: number | null
  /** BATT_CAPACITY (mAh) */
  capacityMah?: number | null
}

const enabled = (v: number | null | undefined): v is number => v != null && Number.isFinite(v) && v > 0

export function batteryLevel(
  voltage: number | null | undefined,
  remainingPct: number | null | undefined,
  p: BatteryParams,
): HealthLevel {
  const levels: HealthLevel[] = []

  if (voltage != null && Number.isFinite(voltage) && voltage > 0) {
    if (enabled(p.crtVolt) && voltage <= p.crtVolt) levels.push('crit')
    else if (enabled(p.lowVolt) && voltage <= p.lowVolt) levels.push('warn')
    else if (enabled(p.lowVolt) || enabled(p.crtVolt)) levels.push('ok')
  }

  if (remainingPct != null && Number.isFinite(remainingPct) && remainingPct >= 0) {
    // Percentage fallback is always applied as an extra check.
    if (remainingPct <= BATT_PCT_CRIT) levels.push('crit')
    else if (remainingPct <= BATT_PCT_WARN) levels.push('warn')
    else levels.push('ok')

    if (enabled(p.capacityMah)) {
      const remainingMah = (p.capacityMah * remainingPct) / 100
      if (enabled(p.crtMah) && remainingMah <= p.crtMah) levels.push('crit')
      else if (enabled(p.lowMah) && remainingMah <= p.lowMah) levels.push('warn')
    }
  }

  return worst(...levels)
}

export function linkLevel(
  status: 'idle' | 'connecting' | 'waiting' | 'connected' | 'lost',
  lossPercent: number | null | undefined,
  telemetryAgeMs: number | null,
): HealthLevel {
  if (status === 'lost') return 'crit'
  if (status !== 'connected') return 'unknown'
  const levels: HealthLevel[] = []
  if (lossPercent != null && Number.isFinite(lossPercent)) {
    if (lossPercent > LINK_LOSS_CRIT_PCT) levels.push('crit')
    else if (lossPercent >= LINK_LOSS_WARN_PCT) levels.push('warn')
    else levels.push('ok')
  }
  if (telemetryAgeMs != null && telemetryAgeMs > 1500) levels.push('warn')
  return worst(...levels)
}

/** Fix names as sent by the bridge ("NO_FIX", "2D_FIX", "3D_FIX", "DGPS", "RTK_FLOAT", "RTK_FIXED"…). */
export function gpsFix3d(fix: string | null | undefined): boolean | null {
  if (!fix) return null
  return /3D|DGPS|RTK|PPP|STATIC/i.test(fix)
}

export function gpsLevel(
  fix: string | null | undefined,
  satellites: number | null | undefined,
  hdop: number | null | undefined,
): HealthLevel {
  const has3d = gpsFix3d(fix)
  if (has3d === null) return 'unknown'
  if (!has3d) return 'crit'
  if (hdop != null && Number.isFinite(hdop) && hdop > GPS_HDOP_CRIT) return 'crit'
  if (
    (satellites != null && satellites < GPS_MIN_SATS) ||
    (hdop != null && Number.isFinite(hdop) && hdop > GPS_HDOP_GOOD)
  ) {
    return 'warn'
  }
  return 'ok'
}

/** ESTIMATOR_STATUS_FLAGS bits needed for a usable solution. */
const EKF_ATTITUDE = 1
const EKF_VELOCITY_HORIZ = 2
const EKF_POS_HORIZ_ABS = 16
const EKF_UNINITIALIZED = 1024

export function ekfLevel(
  varianceMax: number | null | undefined,
  flags: number | null | undefined,
): HealthLevel {
  if (varianceMax == null || !Number.isFinite(varianceMax)) return 'unknown'
  const levels: HealthLevel[] = []
  if (varianceMax >= EKF_VAR_CRIT) levels.push('crit')
  else if (varianceMax >= EKF_VAR_WARN) levels.push('warn')
  else levels.push('ok')
  if (flags != null) {
    const required = EKF_ATTITUDE | EKF_VELOCITY_HORIZ | EKF_POS_HORIZ_ABS
    if ((flags & EKF_UNINITIALIZED) !== 0 || (flags & required) !== required) levels.push('crit')
  }
  return worst(...levels)
}

/** Apply staleness: a level computed from data older than STALE_MS becomes unknown. */
export function fresh(level: HealthLevel, telemetryAgeMs: number | null): HealthLevel {
  if (telemetryAgeMs == null || telemetryAgeMs > STALE_MS) return 'unknown'
  return level
}
