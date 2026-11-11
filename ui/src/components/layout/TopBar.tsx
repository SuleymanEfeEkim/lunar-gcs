import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Loader2 } from 'lucide-react'
import { useConnection } from '@/store/connection'
import { useParamsStore } from '@/store/params'
import { useVehicleHealth } from '@/hooks/useVehicleHealth'
import { getGpsFixShort } from '@/components/fly/format'
import { InstrumentCell } from '@/components/ui/InstrumentCell'
import { StatusBadge } from '@/components/ui/StatusBadge'
import type { HealthLevel } from '@/lib/thresholds'
import type { TabId } from './TabNav'
import { ConnectionMenu } from './ConnectionMenu'
import { LayoutMenu } from './LayoutMenu'
import { ConnectionBar } from '@/components/connection/ConnectionBar'

export interface TopBarProps {
  activeTab?: TabId
}

interface Cell {
  key: string
  label: string
  value: string | null
  level: HealthLevel
  title?: string
  minWidth: number
}

/**
 * DESIGN.md §8 — fixed top bar on every screen:
 * [connection state] [mode] [arm] [battery] [GPS] [EKF] [link] [alerts] … [layout] [connection bar]
 * A cell that turns critical moves next to the connection badge.
 */
export function TopBar({ activeTab }: TopBarProps = {}) {
  const { t } = useTranslation()
  const telemetry = useConnection((s) => s.telemetry)
  const status = useConnection((s) => s.status)
  const stats = useConnection((s) => s.stats)
  const alertCount = useConnection((s) => s.alerts.length)
  const isPulling = useParamsStore((s) => s.isPulling)
  const pullStatus = useParamsStore((s) => s.pullStatus)
  const health = useVehicleHealth()

  const [width, setWidth] = useState(() => (typeof window !== 'undefined' ? window.innerWidth : 1280))
  useEffect(() => {
    const onResize = () => setWidth(window.innerWidth)
    window.addEventListener('resize', onResize)
    return () => window.removeEventListener('resize', onResize)
  }, [])

  const live = status === 'connected' || status === 'lost'
  const stale = health.telemetryAgeMs == null || health.telemetryAgeMs > 3000
  const v = (x: string | null) => (live && !stale ? x : null)

  const mode = telemetry?.modeName ?? (telemetry?.customMode != null ? String(telemetry.customMode) : null)
  const armed = telemetry?.armed ?? null

  const volt = telemetry?.batteryVoltageV
  const pct = telemetry?.batteryRemainingPct
  const battery =
    volt != null && pct != null
      ? `${volt.toFixed(1)} V · ${pct} %`
      : volt != null
        ? `${volt.toFixed(1)} V`
        : pct != null
          ? `${pct} %`
          : null

  const fix = telemetry?.gpsFix ? getGpsFixShort(telemetry.gpsFix) : null
  const gps = fix != null ? `${fix}${telemetry?.satellites != null ? ` · ${telemetry.satellites}` : ''}` : null

  const ekfVar = telemetry?.ekfVarianceMax
  const ekf = ekfVar != null ? ekfVar.toFixed(2) : null

  // While the link is lost the loss counter is meaningless: say so instead of "0.0 %".
  const link = status === 'lost' ? 'veri yok' : live && stats ? `${stats.lossPercent.toFixed(1)} % kayıp` : null

  const cells: Cell[] = [
    { key: 'mode', label: t('topbar.mode'), value: v(mode), level: 'ok', minWidth: 72 },
    {
      key: 'arm',
      label: t('topbar.armed'),
      value: v(armed == null ? null : armed ? 'ARMED' : 'DISARMED'),
      level: armed ? 'warn' : 'ok',
      title: armed ? 'Motorlar arm: pervaneler dönebilir' : undefined,
      minWidth: 80,
    },
    {
      key: 'battery',
      label: t('topbar.battery'),
      value: v(battery),
      level: health.battery,
      title: batteryTitle(health.batteryParams.lowVolt, health.batteryParams.crtVolt),
      minWidth: 104,
    },
    { key: 'gps', label: 'GPS', value: v(gps), level: health.gps, title: gpsTitle(telemetry?.hdop), minWidth: 70 },
    { key: 'ekf', label: 'EKF', value: v(ekf), level: health.ekf, title: 'En kötü EKF varyansı (0.5 dikkat, 0.8 kritik)', minWidth: 52 },
    { key: 'link', label: 'Link', value: link, level: health.link, title: 'Son 5 s paket kaybı', minWidth: 84 },
  ]
  // Critical cells move to the front, next to the connection badge (stable order otherwise).
  const ordered = [...cells.filter((c) => c.level === 'crit'), ...cells.filter((c) => c.level !== 'crit')]

  const compact = width < 1440

  return (
    <header className="h-12 border-b border-border bg-surface text-fg flex items-center px-3 gap-3 select-none shrink-0 overflow-hidden whitespace-nowrap">
      <div className="flex items-center gap-2 shrink-0" title="LunarUAV GCS">
        <svg className="w-5 h-5 text-fg" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
          <path d="M12 3a9 9 0 1 0 9 9c0-.46-.04-.92-.1-1.36a5.389 5.389 0 0 1-4.4 2.26 5.403 5.403 0 0 1-3.14-9.79c.43-.3.9-.55 1.4-.73A8.932 8.932 0 0 0 12 3z" />
        </svg>
        {!compact && <span className="text-body font-semibold">LunarUAV</span>}
      </div>

      <div className="h-6 w-px bg-border shrink-0" aria-hidden="true" />

      <ConnectionMenu />

      <div className="flex items-center gap-1 min-w-0 overflow-hidden" data-testid="topbar-cells">
        {ordered.map((c) => (
          <InstrumentCell
            key={c.key}
            data-testid={`topbar-${c.key}`}
            label={c.label}
            value={c.value}
            level={c.level}
            title={c.title}
            minWidth={c.minWidth}
          />
        ))}
        <div className="flex flex-col justify-center h-9 px-2 shrink-0" title={t('topbar.warnings')}>
          <span className="label-caps leading-none text-fg-muted">{t('topbar.warnings')}</span>
          {alertCount > 0 ? (
            <StatusBadge tone="danger" className="mt-0.5 self-start" data-testid="topbar-alert-count">
              {alertCount}
            </StatusBadge>
          ) : (
            <span className="text-body font-semibold tabular-nums leading-tight mt-0.5 text-fg-muted">0</span>
          )}
        </div>
      </div>

      <div className="flex-1" />

      {(isPulling || pullStatus.status === 'pulling') && (
        <span
          data-testid="topbar-param-progress"
          className="flex items-center gap-1.5 text-meta text-info shrink-0"
          title="Parametreler araçtan indiriliyor"
        >
          <Loader2 className="w-3.5 h-3.5 animate-spin" aria-hidden="true" />
          {pullStatus.status === 'pulling' && pullStatus.total > 0
            ? `Parametreler ${Math.round((pullStatus.received / pullStatus.total) * 100)} %`
            : 'Parametreler…'}
        </span>
      )}

      {activeTab === 'fly' && <LayoutMenu />}
      <div className="h-6 w-px bg-border shrink-0" aria-hidden="true" />
      <ConnectionBar />
    </header>
  )
}

function batteryTitle(low?: number | null, crt?: number | null): string {
  const parts = ['Batarya']
  if (low && low > 0) parts.push(`dikkat ≤ ${low} V (BATT_LOW_VOLT)`)
  if (crt && crt > 0) parts.push(`kritik ≤ ${crt} V (BATT_CRT_VOLT)`)
  parts.push('yedek: %30 dikkat, %15 kritik')
  return parts.join(' · ')
}

function gpsTitle(hdop?: number | null): string {
  return `GPS fix · uydu sayısı${hdop != null ? ` · HDOP ${hdop.toFixed(2)}` : ''} (≥8 uydu, HDOP ≤1.4)`
}
