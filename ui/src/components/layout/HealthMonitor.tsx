import { useEffect, useRef } from 'react'
import { useVehicleHealth } from '@/hooks/useVehicleHealth'
import { useConnection, type HealthKind } from '@/store/connection'
import type { HealthLevel } from '@/lib/thresholds'
import { playCaution, playCritical, speak } from '@/lib/alertSound'

/** How often the critical chime repeats while any value stays critical. */
const CRITICAL_REPEAT_MS = 10_000

const ITEMS: { key: 'battery' | 'link' | 'gps' | 'ekf'; kind: HealthKind; text: string; spoken: string }[] = [
  { key: 'battery', kind: 'batteryCritical', text: 'Batarya kritik', spoken: 'Batarya kritik' },
  { key: 'link', kind: 'linkCritical', text: 'Telemetri bağlantısı kritik', spoken: 'Bağlantı kritik' },
  { key: 'gps', kind: 'gpsCritical', text: 'GPS güvenilmez', spoken: 'GPS güvenilmez' },
  { key: 'ekf', kind: 'ekfCritical', text: 'EKF güvenilmez', spoken: 'EKF güvenilmez' },
]

/**
 * Watches health levels (DESIGN.md §5) and raises the alerts: entering critical adds a security
 * alert, speaks once and starts a repeating chime; entering caution beeps once. Renders nothing.
 */
export function HealthMonitor() {
  const health = useVehicleHealth()
  const raiseHealthAlert = useConnection((s) => s.raiseHealthAlert)
  const prev = useRef<Record<string, HealthLevel>>({})

  useEffect(() => {
    for (const item of ITEMS) {
      const level = health[item.key]
      const before = prev.current[item.key] ?? 'unknown'
      if (level === 'crit' && before !== 'crit') {
        raiseHealthAlert(item.kind, item.text)
        playCritical()
        speak(item.spoken)
      } else if (level === 'warn' && before !== 'warn' && before !== 'crit') {
        playCaution()
      }
      prev.current[item.key] = level
    }
  }, [health.battery, health.link, health.gps, health.ekf, raiseHealthAlert, health])

  const anyCritical = health.overall === 'crit'
  useEffect(() => {
    if (!anyCritical) return
    const id = window.setInterval(playCritical, CRITICAL_REPEAT_MS)
    return () => window.clearInterval(id)
  }, [anyCritical])

  return null
}
