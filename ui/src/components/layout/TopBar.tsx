import { useEffect, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import {
  AlertTriangle,
  Battery,
  Compass,
  Loader2,
  MoreHorizontal,
  Satellite,
  Shield,
  Wifi,
} from 'lucide-react'
import { useConnection } from '@/store/connection'
import { useParamsStore } from '@/store/params'
import { getGpsFixShort } from '@/components/fly/format'
import { cn } from '@/lib/utils'
import type { TabId } from './TabNav'
import { ConnectionMenu } from './ConnectionMenu'
import { LayoutMenu } from './LayoutMenu'
import { ConnectionBar } from '@/components/connection/ConnectionBar'

export interface TopBarProps {
  activeTab?: TabId
}

export function TopBar({ activeTab }: TopBarProps = {}) {
  const { t } = useTranslation()
  const telemetry = useConnection((s) => s.telemetry)
  const stats = useConnection((s) => s.stats)
  const alertCount = useConnection((s) => s.alerts.length)
  const isPulling = useParamsStore((s) => s.isPulling)
  const pullStatus = useParamsStore((s) => s.pullStatus)

  const [windowWidth, setWindowWidth] = useState(() =>
    typeof window !== 'undefined' ? window.innerWidth : 1280,
  )
  const [popoverOpen, setPopoverOpen] = useState(false)
  const popoverRef = useRef<HTMLDivElement | null>(null)

  useEffect(() => {
    const handleResize = () => setWindowWidth(window.innerWidth)
    window.addEventListener('resize', handleResize)
    return () => window.removeEventListener('resize', handleResize)
  }, [])

  useEffect(() => {
    if (!popoverOpen) return
    const handleClickOutside = (e: MouseEvent) => {
      if (popoverRef.current && !popoverRef.current.contains(e.target as Node)) {
        setPopoverOpen(false)
      }
    }
    window.addEventListener('mousedown', handleClickOutside)
    return () => window.removeEventListener('mousedown', handleClickOutside)
  }, [popoverOpen])

  const hideLabels = windowWidth < 1280
  const hideLinkQuality = windowWidth < 1100
  const hideLogoText = windowWidth < 1100

  const mode =
    telemetry?.modeName ?? (telemetry?.customMode != null ? String(telemetry.customMode) : null)
  const armed = telemetry?.armed ?? null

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
    <header className="h-11 min-h-touch border-b border-border bg-surface text-fg flex items-center px-3 sm:px-4 gap-3 sm:gap-5 select-none shrink-0 overflow-hidden whitespace-nowrap justify-between">
      <div className="flex items-center gap-3 sm:gap-5 min-w-0">
        {/* Logo */}
        <div
          className="flex items-center gap-2 font-bold text-sm tracking-tight text-fg shrink-0"
          title="LunarUAV"
        >
          <svg
            className="w-5 h-5 text-[#4f709c] dark:text-[#88c0d0] shrink-0"
            viewBox="0 0 24 24"
            fill="currentColor"
            aria-hidden="true"
          >
            <path d="M12 3a9 9 0 1 0 9 9c0-.46-.04-.92-.1-1.36a5.389 5.389 0 0 1-4.4 2.26 5.403 5.403 0 0 1-3.14-9.79c.43-.3.9-.55 1.4-.73A8.932 8.932 0 0 0 12 3z" />
          </svg>
          {!hideLogoText && <span>LunarUAV</span>}
        </div>

        <div className="h-4 w-px bg-border shrink-0" aria-hidden="true" />

        {/* Status Elements in Priority Order */}
        <div className="flex items-center gap-3 sm:gap-5 text-xs min-w-0">
          {/* 1. Connection + Lock (Highest Priority - Never Hidden) */}
          <div
            className="flex items-center gap-1.5 shrink-0"
            title={hideLabels ? t('topbar.connection') : undefined}
          >
            {!hideLabels && (
              <span className="text-fg-muted uppercase tracking-wider text-[11px] font-medium">
                {t('topbar.connection')}
              </span>
            )}
            <ConnectionMenu />
          </div>

          {/* 2. Mode */}
          <div
            className="flex items-center gap-1.5 shrink-0"
            title={hideLabels ? t('topbar.mode') : undefined}
          >
            {!hideLabels ? (
              <span className="text-fg-muted uppercase tracking-wider text-[11px] font-medium">
                {t('topbar.mode')}
              </span>
            ) : (
              <Compass className="w-3.5 h-3.5 text-fg-muted shrink-0" aria-hidden="true" />
            )}
            {mode != null ? (
              <span className="font-mono font-semibold text-fg">{mode}</span>
            ) : (
              <span className="text-fg-muted font-mono" aria-label={t('common.noData')}>
                —
              </span>
            )}
          </div>

          {/* 3. Armed */}
          <div
            className="flex items-center gap-1.5 shrink-0"
            title={hideLabels ? t('topbar.armed') : undefined}
          >
            {!hideLabels ? (
              <span className="text-fg-muted uppercase tracking-wider text-[11px] font-medium">
                {t('topbar.armed')}
              </span>
            ) : (
              <Shield className="w-3.5 h-3.5 text-fg-muted shrink-0" aria-hidden="true" />
            )}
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

          {/* 4. Battery */}
          <div
            className="flex items-center gap-1.5 shrink-0"
            title={hideLabels ? t('topbar.battery') : undefined}
          >
            {!hideLabels ? (
              <span className="text-fg-muted uppercase tracking-wider text-[11px] font-medium">
                {t('topbar.battery')}
              </span>
            ) : (
              <Battery className="w-3.5 h-3.5 text-fg-muted shrink-0" aria-hidden="true" />
            )}
            {renderBattery()}
          </div>

          {/* 5. GPS */}
          <div
            className="flex items-center gap-1.5 shrink-0"
            title={hideLabels ? t('topbar.gps') : undefined}
          >
            {!hideLabels ? (
              <span className="text-fg-muted uppercase tracking-wider text-[11px] font-medium">
                {t('topbar.gps')}
              </span>
            ) : (
              <Satellite className="w-3.5 h-3.5 text-fg-muted shrink-0" aria-hidden="true" />
            )}
            {renderGps()}
          </div>

          {/* 6. Link Quality (visible when >= 1100 px) */}
          {!hideLinkQuality && (
            <div
              className="flex items-center gap-1.5 shrink-0"
              title={hideLabels ? t('topbar.linkQuality') : undefined}
            >
              {!hideLabels ? (
                <span className="text-fg-muted uppercase tracking-wider text-[11px] font-medium">
                  {t('topbar.linkQuality')}
                </span>
              ) : (
                <Wifi className="w-3.5 h-3.5 text-fg-muted shrink-0" aria-hidden="true" />
              )}
              {renderLinkQuality()}
            </div>
          )}

          {/* 7. Parameter Pull Progress Pill */}
          {(isPulling || pullStatus.status === 'pulling') && (
            <div
              data-testid="topbar-param-progress"
              className="flex items-center gap-1.5 px-2.5 py-1 rounded-full bg-info/15 text-info text-xs font-mono font-medium border border-info/30 shrink-0"
              title="Parametreler indiriliyor"
            >
              <Loader2 className="w-3.5 h-3.5 animate-spin shrink-0" />
              <span>
                {pullStatus.status === 'pulling' && pullStatus.total > 0
                  ? `Parametreler ${pullStatus.received}/${pullStatus.total} (${Math.round(
                      (pullStatus.received / pullStatus.total) * 100,
                    )}%)`
                  : pullStatus.status === 'pulling' && pullStatus.received > 0
                    ? `Parametreler ${pullStatus.received}`
                    : 'Parametreler indiriliyor…'}
              </span>
            </div>
          )}

          {/* 8. Warnings (count always visible; label hidden when < 1280 px) */}
          <div
            className="flex items-center gap-1.5 shrink-0"
            title={t('topbar.warnings')}
            aria-label={t('topbar.warnings')}
          >
            {!hideLabels ? (
              <span className="text-fg-muted uppercase tracking-wider text-[11px] font-medium">
                {t('topbar.warnings')}
              </span>
            ) : (
              <AlertTriangle className="w-3.5 h-3.5 text-fg-muted shrink-0" aria-hidden="true" />
            )}
            {alertCount > 0 ? (
              <span className="text-danger bg-danger-bg px-2 py-0.5 rounded text-xs font-semibold font-mono">
                {alertCount}
              </span>
            ) : (
              <span className="text-fg-muted font-mono">0</span>
            )}
          </div>
        </div>
      </div>

      {/* Right side controls: ConnectionBar (always visible) + LayoutMenu (only on Fly tab) + Overflow '…' popover button when width < 1100 px */}
      <div className="flex items-center gap-1.5 sm:gap-2.5 shrink-0">
        {activeTab === 'fly' && <LayoutMenu />}

        {hideLinkQuality && (
          <div className="relative shrink-0" ref={popoverRef}>
            <button
              type="button"
              data-testid="topbar-more-button"
              onClick={() => setPopoverOpen((v) => !v)}
              title={t('topbar.more', 'Daha fazla')}
              aria-label={t('topbar.more', 'Daha fazla')}
              className="relative p-1.5 rounded hover:bg-surface-2 text-fg-muted hover:text-fg transition-colors flex items-center justify-center cursor-pointer min-h-touch min-w-[36px]"
            >
              <MoreHorizontal className="w-4 h-4" aria-hidden="true" />
              {alertCount > 0 && (
                <span className="absolute top-1 right-1 w-2 h-2 rounded-full bg-danger ring-2 ring-surface" />
              )}
            </button>
            {popoverOpen && (
              <div
                data-testid="topbar-popover"
                className="absolute right-0 top-full mt-1.5 z-50 bg-surface border border-border rounded-lg shadow-xl p-3 flex flex-col gap-2.5 min-w-[200px] text-xs"
              >
                <div className="flex items-center justify-between gap-3">
                  <span className="text-fg-muted uppercase tracking-wider text-[11px] font-medium flex items-center gap-1.5">
                    <Wifi className="w-3.5 h-3.5 shrink-0" />
                    {t('topbar.linkQuality')}
                  </span>
                  {renderLinkQuality()}
                </div>
                <div className="h-px bg-border/60" />
                <div className="flex items-center justify-between gap-3">
                  <span className="text-fg-muted uppercase tracking-wider text-[11px] font-medium flex items-center gap-1.5">
                    <AlertTriangle className="w-3.5 h-3.5 shrink-0" />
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
            )}
          </div>
        )}

        <div className="h-4 w-px bg-border shrink-0" aria-hidden="true" />

        <ConnectionBar />
      </div>
    </header>
  )
}
