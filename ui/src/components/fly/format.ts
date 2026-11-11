import type { LinkStatus } from '@/store/connection'

/**
 * Format a number to fixed decimals, or return '—' when null/undefined.
 */
export function formatNumber(
  value: number | null | undefined,
  decimals: number,
  suffix = '',
): string {
  if (value == null || Number.isNaN(value)) {
    return '—'
  }
  const formatted = value.toFixed(decimals)
  return suffix ? `${formatted} ${suffix}` : formatted
}

/**
 * Format roll/pitch/yaw degrees (1 decimal).
 */
export function formatDegrees(value: number | null | undefined, decimals = 1): string {
  if (value == null || Number.isNaN(value)) {
    return '—'
  }
  return `${value.toFixed(decimals)}°`
}

/**
 * Format heading (0 decimals).
 */
export function formatHeading(value: number | null | undefined): string {
  if (value == null || Number.isNaN(value)) {
    return '—'
  }
  return `${Math.round(value)}°`
}

/**
 * Format relative altitude (m or ft, 1 decimal).
 */
export function formatAltitude(
  value: number | null | undefined,
  unit: 'm' | 'ft' = 'm',
): string {
  if (value == null || Number.isNaN(value)) {
    return '—'
  }
  if (unit === 'ft') {
    return `${(value * 3.28084).toFixed(1)} ft`
  }
  return `${value.toFixed(1)} m`
}

/**
 * Format ground speed (m/s or km/h, 1 decimal).
 */
export function formatSpeed(
  value: number | null | undefined,
  unit: 'm/s' | 'km/h' = 'm/s',
): string {
  if (value == null || Number.isNaN(value)) {
    return '—'
  }
  if (unit === 'km/h') {
    return `${(value * 3.6).toFixed(1)} km/h`
  }
  return `${value.toFixed(1)} m/s`
}

/**
 * Format climb rate (m/s or km/h, 1 decimal).
 */
export function formatClimb(
  value: number | null | undefined,
  unit: 'm/s' | 'km/h' = 'm/s',
): string {
  if (value == null || Number.isNaN(value)) {
    return '—'
  }
  if (unit === 'km/h') {
    return `${(value * 3.6).toFixed(1)} km/h`
  }
  return `${value.toFixed(1)} m/s`
}

/**
 * Format coordinate latitude/longitude (7 decimals).
 */
export function formatCoordinate(value: number | null | undefined): string {
  if (value == null || Number.isNaN(value)) {
    return '—'
  }
  return value.toFixed(7)
}

/**
 * Format HDOP (2 decimals).
 */
export function formatHdop(value: number | null | undefined): string {
  if (value == null || Number.isNaN(value)) {
    return '—'
  }
  return value.toFixed(2)
}

/**
 * Format battery voltage (V, 2 decimals).
 */
export function formatVoltage(value: number | null | undefined): string {
  return formatNumber(value, 2, 'V')
}

/**
 * Format battery current (A, 1 decimal).
 */
export function formatCurrent(value: number | null | undefined): string {
  return formatNumber(value, 1, 'A')
}

/**
 * Format percentage (e.g. battery remaining or link loss).
 */
export function formatPercent(value: number | null | undefined, decimals = 0): string {
  if (value == null || Number.isNaN(value)) {
    return '—'
  }
  return decimals > 0 ? `${value.toFixed(decimals)}%` : `${Math.round(value)}%`
}

/**
 * Format data rate in kB/s (1 decimal).
 */
export function formatRateKb(bytesPerSec: number | null | undefined): string {
  if (bytesPerSec == null || Number.isNaN(bytesPerSec)) {
    return '—'
  }
  return `${(bytesPerSec / 1000).toFixed(1)} kB/s`
}

/**
 * Format unix timestamp (ms) as HH:MM:SS.
 */
export function formatTime(timestamp: number): string {
  const d = new Date(timestamp)
  const hh = String(d.getHours()).padStart(2, '0')
  const mm = String(d.getMinutes()).padStart(2, '0')
  const ss = String(d.getSeconds()).padStart(2, '0')
  return `${hh}:${mm}:${ss}`
}

/**
 * Get text colour token for GPS fix state.
 */
export function getGpsFixColor(fix: string | null | undefined): string {
  if (!fix) return 'text-fg-muted'
  const upper = fix.toUpperCase()
  if (upper.includes('NO_GPS') || upper.includes('NO_FIX') || upper === 'NONE') {
    return 'text-danger'
  }
  if (upper.includes('2D')) {
    return 'text-warn'
  }
  return 'text-ok'
}

/**
 * Get short form for GPS fix string.
 */
export function getGpsFixShort(fix: string | null | undefined): string {
  if (!fix) return '—'
  const upper = fix.toUpperCase()
  if (upper.includes('3D')) return '3D'
  if (upper.includes('2D')) return '2D'
  if (upper.includes('RTK_FIXED')) return 'RTK'
  if (upper.includes('RTK_FLOAT')) return 'FLOAT'
  if (upper.includes('DGPS')) return 'DGPS'
  if (upper.includes('NO_FIX')) return 'NO FIX'
  if (upper.includes('NO_GPS')) return 'NO GPS'
  return fix
}

export interface StatusBadgeInfo {
  text: string
  color: string
}

/**
 * Map link status to badge text and styling classes.
 */
export function getConnectionStatusInfo(
  status: LinkStatus,
  t: (key: string) => string,
): StatusBadgeInfo {
  switch (status) {
    case 'idle':
      return { text: t('connection.status.idle'), color: 'text-fg-muted bg-surface-2' }
    case 'connecting':
      return { text: t('connection.status.connecting'), color: 'text-warn bg-warn-bg' }
    case 'waiting':
      return { text: t('connection.status.waiting'), color: 'text-warn bg-warn-bg' }
    case 'connected':
      return { text: t('connection.status.connected'), color: 'text-ok bg-ok-bg' }
    case 'lost':
      return { text: t('connection.status.lost'), color: 'text-danger bg-danger-bg' }
  }
}
