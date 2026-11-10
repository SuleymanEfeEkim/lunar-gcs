import { useTranslation } from 'react-i18next'
import { Lock, LockOpen } from 'lucide-react'
import { useConnection } from '@/store/connection'
import { getGpsFixShort } from '@/components/fly/format'
import { cn } from '@/lib/utils'

export function TopBar() {
  const { t } = useTranslation()
  const status = useConnection((s) => s.status)
  const signing = useConnection((s) => s.signing)
  const telemetry = useConnection((s) => s.telemetry)
  const stats = useConnection((s) => s.stats)
  const alertCount = useConnection((s) => s.alerts.length)

  const mode =
    telemetry?.modeName ?? (telemetry?.customMode != null ? String(telemetry.customMode) : null)
  const armed = telemetry?.armed ?? null

  const renderConnectionBadge = () => {
    switch (status) {
      case 'idle':
        return (
          <span className="text-fg-muted bg-surface-2 px-2 py-0.5 rounded text-xs font-semibold">
            {t('topbar.notConnected')}
          </span>
        )
      case 'connecting':
        return (
          <span className="text-warn bg-warn-bg px-2 py-0.5 rounded text-xs font-semibold">
            {t('connection.status.connecting')}
          </span>
        )
      case 'waiting':
        return (
          <span className="text-warn bg-warn-bg px-2 py-0.5 rounded text-xs font-semibold">
            {t('connection.status.waiting')}
          </span>
        )
      case 'connected':
        return (
          <span className="text-ok bg-ok-bg px-2 py-0.5 rounded text-xs font-semibold">
            {t('connection.status.connected')}
          </span>
        )
      case 'lost':
        return (
          <span className="text-danger bg-danger-bg px-2 py-0.5 rounded text-xs font-semibold">
            {t('connection.status.lost')}
          </span>
        )
    }
  }

  const renderSigningIcon = () => {
    if (status === 'idle') return null
    if (signing) {
      return (
        <Lock
          className="w-3.5 h-3.5 text-ok shrink-0"
          aria-label={t('link.signing.signed', { fingerprint: '' })}
        />
      )
    }
    return (
      <LockOpen
        className="w-3.5 h-3.5 text-warn shrink-0"
        aria-label={t('link.signing.unsigned')}
      />
    )
  }

  const renderBattery = () => {
    const v = telemetry?.batteryVoltageV
    const pct = telemetry?.batteryRemainingPct
    if (v != null && pct != null) {
      return (
        <span className="font-mono font-semibold text-fg">
          {v.toFixed(1)}V ({pct}%)
        </span>
      )
    }
    if (v != null) {
      return <span className="font-mono font-semibold text-fg">{v.toFixed(2)}V</span>
    }
    if (pct != null) {
      return <span className="font-mono font-semibold text-fg">{pct}%</span>
    }
    return (
      <span className="text-fg-muted font-mono" aria-label={t('common.noData')}>
        —
      </span>
    )
  }

  const renderGps = () => {
    const fix = telemetry?.gpsFix
    const sats = telemetry?.satellites
    const fixShort = fix ? getGpsFixShort(fix) : null

    if (fixShort && sats != null) {
      return (
        <span className="font-mono font-semibold text-fg">
          {fixShort} · {sats} sat
        </span>
      )
    }
    if (sats != null) {
      return <span className="font-mono font-semibold text-fg">{sats} sat</span>
    }
    if (fixShort) {
      return <span className="font-mono font-semibold text-fg">{fixShort}</span>
    }
    return (
      <span className="text-fg-muted font-mono" aria-label={t('common.noData')}>
        —
      </span>
    )
  }

  const renderLinkQuality = () => {
    if (!stats) {
      return (
        <span className="text-fg-muted font-mono" aria-label={t('common.noData')}>
          —
        </span>
      )
    }
    const quality = Math.max(0, Math.min(100, Math.round(100 - stats.lossPercent)))
    let qualityColor = 'text-danger'
    if (quality >= 95) {
      qualityColor = 'text-ok'
    } else if (quality >= 80) {
      qualityColor = 'text-warn'
    }
    return <span className={cn('font-mono font-semibold', qualityColor)}>{quality}%</span>
  }

  return (
    <header className="h-11 min-h-touch border-b border-border bg-surface text-fg flex items-center px-4 gap-5 select-none shrink-0 overflow-x-auto whitespace-nowrap">
      <div className="flex items-center gap-2 font-bold text-sm tracking-tight text-fg shrink-0">
        <svg
          className="w-5 h-5 text-[#4f709c] dark:text-[#88c0d0] shrink-0"
          viewBox="0 0 24 24"
          fill="currentColor"
          aria-hidden="true"
        >
          <path d="M12 3a9 9 0 1 0 9 9c0-.46-.04-.92-.1-1.36a5.389 5.389 0 0 1-4.4 2.26 5.403 5.403 0 0 1-3.14-9.79c.43-.3.9-.55 1.4-.73A8.932 8.932 0 0 0 12 3z" />
        </svg>
        <span>LunarUAV</span>
      </div>

      <div className="h-4 w-px bg-border shrink-0" aria-hidden="true" />

      <div className="flex items-center gap-5 text-xs min-w-0">
        <div className="flex items-center gap-1.5 shrink-0">
          <span className="text-fg-muted uppercase tracking-wider text-[11px] font-medium">
            {t('topbar.connection')}
          </span>
          {renderConnectionBadge()}
          {renderSigningIcon()}
        </div>

        <div className="flex items-center gap-1.5 shrink-0">
          <span className="text-fg-muted uppercase tracking-wider text-[11px] font-medium">
            {t('topbar.mode')}
          </span>
          {mode != null ? (
            <span className="font-mono font-semibold text-fg">{mode}</span>
          ) : (
            <span className="text-fg-muted font-mono" aria-label={t('common.noData')}>
              —
            </span>
          )}
        </div>

        <div className="flex items-center gap-1.5 shrink-0">
          <span className="text-fg-muted uppercase tracking-wider text-[11px] font-medium">
            {t('topbar.armed')}
          </span>
          {armed === true ? (
            <span className="text-danger bg-danger-bg px-1.5 py-0.5 rounded text-xs font-semibold">
              ARMED
            </span>
          ) : armed === false ? (
            <span className="text-ok bg-ok-bg px-1.5 py-0.5 rounded text-xs font-semibold">
              DISARMED
            </span>
          ) : (
            <span className="text-fg-muted font-mono" aria-label={t('common.noData')}>
              —
            </span>
          )}
        </div>

        <div className="flex items-center gap-1.5 shrink-0">
          <span className="text-fg-muted uppercase tracking-wider text-[11px] font-medium">
            {t('topbar.battery')}
          </span>
          {renderBattery()}
        </div>

        <div className="flex items-center gap-1.5 shrink-0">
          <span className="text-fg-muted uppercase tracking-wider text-[11px] font-medium">
            {t('topbar.gps')}
          </span>
          {renderGps()}
        </div>

        <div className="flex items-center gap-1.5 shrink-0">
          <span className="text-fg-muted uppercase tracking-wider text-[11px] font-medium">
            {t('topbar.linkQuality')}
          </span>
          {renderLinkQuality()}
        </div>

        <div className="flex items-center gap-1.5 shrink-0">
          <span className="text-fg-muted uppercase tracking-wider text-[11px] font-medium">
            {t('topbar.warnings')}
          </span>
          {alertCount > 0 ? (
            <span className="text-danger bg-danger-bg px-2 py-0.5 rounded text-xs font-semibold font-mono">
              {alertCount}
            </span>
          ) : (
            <span className="text-fg-muted font-mono">0</span>
          )}
        </div>
      </div>
    </header>
  )
}
