import { Activity, BatteryFull, BatteryLow, BatteryWarning, Loader2, Plane, Power, Radio, Satellite } from 'lucide-react'
import { useConnection } from '@/store/connection'
import { useParamsStore } from '@/store/params'
import { useVehicleHealth, useFreshTelemetry } from '@/hooks/useVehicleHealth'
import { getGpsFixShort } from '@/components/fly/format'
import { TelemetryRow } from '@/components/ui/TelemetryRow'
import { LinkCard } from '@/components/fly/LinkCard'
import type { TabId } from './TabNav'
import { ConnectionMenu } from './ConnectionMenu'
import { LayoutMenu } from './LayoutMenu'
import { MessagesMenu } from './MessagesMenu'
import { ToolbarItem } from './ToolbarItem'
import type { HealthLevel } from '@/lib/thresholds'
import { ConnectionBar } from '@/components/connection/ConnectionBar'

const SUMMARY: Record<string, Record<HealthLevel, string>> = {
  battery: {
    ok: 'Normal',
    warn: 'Düşük — dönüşü planlayın',
    crit: 'Kritik — hemen inin veya RTL yapın',
    unknown: 'Veri yok',
  },
  gps: {
    ok: 'İyi — konum güvenilir',
    warn: 'Zayıf — dikkatli uçun',
    crit: 'Güvenilmez — konum modlarında (LOITER, AUTO, RTL) uçmayın',
    unknown: 'Veri yok',
  },
  ekf: {
    ok: 'Normal — konum kestirimi sağlıklı',
    warn: 'Dikkat — kestirim zayıflıyor',
    crit: 'Güvenilmez — konum modlarında uçmayın, gerekirse elle inin',
    unknown: 'Veri yok',
  },
  link: {
    ok: 'İyi',
    warn: 'Zayıf — paket kaybı var, menzile dikkat',
    crit: 'Kritik — bağlantı kopuyor veya koptu',
    unknown: 'Bağlı değil',
  },
}

const SUMMARY_TONE: Record<HealthLevel, string> = {
  ok: 'text-ok',
  warn: 'text-warn',
  crit: 'text-danger',
  unknown: 'text-fg-muted',
}

/** Plain-language status line at the top of a toolbar popover (details stay below it). */
function Summary({ kind, level }: { kind: keyof typeof SUMMARY; level: HealthLevel }) {
  return (
    <p data-testid={`summary-${kind}`} className={`px-3 py-2.5 text-body font-semibold border-b border-border ${SUMMARY_TONE[level]}`}>
      {SUMMARY[kind][level]}
    </p>
  )
}
export interface TopBarProps {
  activeTab?: TabId
}

/**
 * QGC-style status toolbar (DESIGN.md §8 rev 2), fixed on every screen:
 * [connection] [mode] [arm] [battery] [GPS] [EKF] [link] … [messages] [layout] [connection bar]
 * Icon + large value; colour only when a threshold is crossed; click for details.
 * A critical indicator moves next to the connection badge.
 */
export function TopBar({ activeTab }: TopBarProps = {}) {
  const status = useConnection((s) => s.status)
  const stats = useConnection((s) => s.stats)
  const isPulling = useParamsStore((s) => s.isPulling)
  const pullStatus = useParamsStore((s) => s.pullStatus)
  const health = useVehicleHealth()
  const tel = useFreshTelemetry()
  const p = health.batteryParams

  const mode = tel?.modeName ?? (tel?.customMode != null ? String(tel.customMode) : null)
  const armed = tel?.armed ?? null
  const pct = tel?.batteryRemainingPct
  const volt = tel?.batteryVoltageV
  const fix = tel?.gpsFix ? getGpsFixShort(tel.gpsFix) : null
  const BatteryIcon = health.battery === 'crit' ? BatteryWarning : health.battery === 'warn' ? BatteryLow : BatteryFull

  const items = [
    {
      key: 'battery',
      level: health.battery,
      node: (
        <ToolbarItem
          key="battery"
          data-testid="topbar-battery"
          icon={<BatteryIcon />}
          title="Batarya"
          level={health.battery}
          value={pct != null ? `${pct} %` : volt != null ? `${volt.toFixed(1)} V` : null}
          sub={pct != null && volt != null ? `${volt.toFixed(1)} V` : null}
        >
          <Summary kind="battery" level={health.battery} />
          <TelemetryRow label="Gerilim" value={volt?.toFixed(2)} unit="V" />
          <TelemetryRow label="Akım" value={tel?.batteryCurrentA?.toFixed(1)} unit="A" />
          <TelemetryRow label="Kalan" value={pct} unit="%" level={health.battery} />
          <TelemetryRow label="Dikkat eşiği (BATT_LOW_VOLT)" value={p.lowVolt ? p.lowVolt.toFixed(1) : 'kapalı'} unit={p.lowVolt ? 'V' : undefined} />
          <TelemetryRow label="Kritik eşik (BATT_CRT_VOLT)" value={p.crtVolt ? p.crtVolt.toFixed(1) : 'kapalı'} unit={p.crtVolt ? 'V' : undefined} />
          <p className="px-3 py-2 text-meta text-fg-muted">
            Kalan %, harcanan enerjiden (mAh) hesaplanır; gerilim normal görünse de batarya boş olabilir. Yedek
            eşik: %30 dikkat, %15 kritik.
          </p>
        </ToolbarItem>
      ),
    },
    {
      key: 'gps',
      level: health.gps,
      node: (
        <ToolbarItem
          key="gps"
          data-testid="topbar-gps"
          icon={<Satellite />}
          title="GPS"
          level={health.gps}
          value={tel?.satellites != null ? String(tel.satellites) : fix}
          sub={fix}
        >
          <Summary kind="gps" level={health.gps} />
          <TelemetryRow label="Fix" value={tel?.gpsFix} level={health.gps} />
          <TelemetryRow label="Uydu" value={tel?.satellites} />
          <TelemetryRow label="HDOP" value={tel?.hdop?.toFixed(2)} />
          <p className="px-3 py-2 text-meta text-fg-muted">İyi: 3D fix, en az 8 uydu, HDOP ≤ 1,4.</p>
        </ToolbarItem>
      ),
    },
    {
      key: 'ekf',
      level: health.ekf,
      node: (
        <ToolbarItem
          key="ekf"
          data-testid="topbar-ekf"
          icon={<Activity />}
          title="EKF (konum kestirimi)"
          level={health.ekf}
          value={tel?.ekfVarianceMax != null ? tel.ekfVarianceMax.toFixed(2) : null}
        >
          <Summary kind="ekf" level={health.ekf} />
          <TelemetryRow label="En kötü varyans" value={tel?.ekfVarianceMax?.toFixed(2)} level={health.ekf} />
          <p className="px-3 py-2 text-meta text-fg-muted">0,5 üstü dikkat, 0,8 üstü kritik.</p>
        </ToolbarItem>
      ),
    },
    {
      key: 'link',
      level: health.link,
      node: (
        <ToolbarItem
          key="link"
          data-testid="topbar-link"
          icon={<Radio />}
          title="Telemetri bağlantısı"
          level={health.link}
          value={
            status === 'lost'
              ? 'yok'
              : (status === 'connected' && stats ? `${Math.max(0, 100 - stats.lossPercent).toFixed(0)} %` : null)
          }
        >
          <Summary kind="link" level={health.link} />
          <LinkCard framed hideTitle />
        </ToolbarItem>
      ),
    },
  ]
  const ordered = [...items.filter((i) => i.level === 'crit'), ...items.filter((i) => i.level !== 'crit')]

  return (
    <header className="h-14 border-b border-border bg-surface text-fg flex items-center px-2 gap-1 select-none shrink-0 overflow-hidden whitespace-nowrap">
      <div className="flex items-center gap-2 px-2 shrink-0" title="LunarUAV GCS">
        <svg className="w-6 h-6 text-fg" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
          <path d="M12 3a9 9 0 1 0 9 9c0-.46-.04-.92-.1-1.36a5.389 5.389 0 0 1-4.4 2.26 5.403 5.403 0 0 1-3.14-9.79c.43-.3.9-.55 1.4-.73A8.932 8.932 0 0 0 12 3z" />
        </svg>
      </div>

      <ConnectionMenu />
      <div className="h-7 w-px bg-border mx-1 shrink-0" aria-hidden="true" />

      <div className="flex items-center gap-1 min-w-0 overflow-hidden" data-testid="topbar-cells">
        {ordered.filter((i) => i.level === 'crit').map((i) => i.node)}
        <ToolbarItem data-testid="topbar-mode" icon={<Plane />} title="Uçuş modu" value={mode} />
        <ToolbarItem
          data-testid="topbar-arm"
          icon={<Power />}
          title={armed ? 'Motorlar arm: pervaneler dönebilir' : 'Arm durumu'}
          level={armed ? 'warn' : 'ok'}
          value={armed == null ? null : armed ? 'Armed' : 'Disarmed'}
        />
        {ordered.filter((i) => i.level !== 'crit').map((i) => i.node)}
      </div>

      <div className="flex-1" />

      {(isPulling || pullStatus.status === 'pulling') && (
        <span
          data-testid="topbar-param-progress"
          className="flex items-center gap-1.5 text-meta text-info shrink-0 px-2"
          title="Parametreler araçtan indiriliyor"
        >
          <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
          {pullStatus.status === 'pulling' && pullStatus.total > 0
            ? `Parametreler ${Math.round((pullStatus.received / pullStatus.total) * 100)} %`
            : 'Parametreler…'}
        </span>
      )}

      <MessagesMenu />
      {activeTab === 'fly' && <LayoutMenu />}
      <div className="h-7 w-px bg-border mx-1 shrink-0" aria-hidden="true" />
      <ConnectionBar />
    </header>
  )
}
