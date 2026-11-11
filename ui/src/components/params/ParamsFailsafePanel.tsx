import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import {
  AlertCircle,
  AlertTriangle,
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  Info,
  ShieldAlert,
} from 'lucide-react'
import { Button } from '@/components/ui/Button'
import { useParamsStore } from '@/store/params'
import { cn } from '@/lib/utils'

export function ParamsFailsafePanel() {
  const { t } = useTranslation()
  const issues = useParamsStore((s) => s.failsafeIssues)
  const selectParam = useParamsStore((s) => s.selectParam)
  const setSearchQuery = useParamsStore((s) => s.setSearchQuery)
  const paramCount = useParamsStore((s) => s.params.length)
  const pullStatus = useParamsStore((s) => s.pullStatus)
  const [collapsed, setCollapsed] = useState(false)

  const dangerCount = issues.filter((i) => i.severity === 'danger').length
  const warnCount = issues.filter((i) => i.severity === 'warn').length
  const infoCount = issues.filter((i) => i.severity === 'info').length

  // "All good" is a confirmation: only show it when the full parameter set was really read
  // from the vehicle. With no parameters there is nothing to judge (no fake confirmation).
  if (paramCount === 0 || pullStatus.status === 'pulling' || pullStatus.status === 'incomplete') {
    return (
      <div
        className="flex items-center gap-2.5 px-3.5 py-2.5 bg-surface-2 border border-border rounded-ctl text-fg-muted"
        role="status"
        data-testid="failsafe-unknown"
      >
        <Info className="w-4 h-4 shrink-0" aria-hidden="true" />
        <span className="text-meta">
          Failsafe durumu bilinmiyor — parametreler araçtan tam indirilince kontrol edilir.
        </span>
      </div>
    )
  }

  if (issues.length === 0) {
    return (
      <div
        className="flex items-center gap-2.5 px-3.5 py-2.5 bg-ok-bg border border-ok/30 rounded-ctl text-ok text-sm"
        role="status"
      >
        <CheckCircle2 className="w-4 h-4 shrink-0 text-ok" />
        <span className="font-medium text-xs">{t('params.failsafe.allGood')}</span>
      </div>
    )
  }

  return (
    <div
      className={cn(
        'border rounded-ctl overflow-hidden transition-colors',
        dangerCount > 0
          ? 'bg-danger-bg border-danger/30'
          : warnCount > 0
            ? 'bg-warn-bg border-warn/30'
            : 'bg-info-bg border-info/30',
      )}
      role="region"
      aria-label={t('params.failsafe.title')}
    >
      <button
        type="button"
        onClick={() => setCollapsed(!collapsed)}
        className="w-full flex items-center justify-between px-3.5 py-2.5 text-left font-medium min-h-[44px] cursor-pointer hover:bg-surface/30 transition-colors"
        aria-expanded={!collapsed}
      >
        <div className="flex items-center gap-2.5">
          <ShieldAlert
            className={cn(
              'w-4 h-4 shrink-0',
              dangerCount > 0
                ? 'text-danger'
                : warnCount > 0
                  ? 'text-warn'
                  : 'text-info',
            )}
          />
          <div className="flex items-center gap-2 flex-wrap">
            <span
              className={cn(
                'font-semibold text-sm',
                dangerCount > 0
                  ? 'text-danger'
                  : warnCount > 0
                    ? 'text-warn'
                    : 'text-info',
              )}
            >
              {t('params.failsafe.title')}
            </span>
            {dangerCount > 0 && (
              <span className="px-1.5 py-0.5 text-xs font-semibold rounded-badge bg-danger text-white">
                {dangerCount} {t('params.failsafe.dangerBadge')}
              </span>
            )}
            {warnCount > 0 && (
              <span className="px-1.5 py-0.5 text-xs font-semibold rounded-badge bg-warn text-white">
                {warnCount} {t('params.failsafe.warnBadge')}
              </span>
            )}
            {infoCount > 0 && (
              <span className="px-1.5 py-0.5 text-xs font-semibold rounded-badge bg-info text-white">
                {infoCount} {t('params.failsafe.infoBadge')}
              </span>
            )}
          </div>
        </div>
        <div className="flex items-center text-fg-muted">
          {collapsed ? <ChevronRight className="w-4 h-4" /> : <ChevronDown className="w-4 h-4" />}
        </div>
      </button>

      {!collapsed && (
        <div className="px-3.5 pb-3 space-y-2 border-t border-border/50 pt-2">
          {issues.map((issue) => {
            const isDanger = issue.severity === 'danger'
            const isWarn = issue.severity === 'warn'
            return (
              <div
                key={issue.param}
                className={cn(
                  'flex items-center justify-between gap-3 px-3 py-2 rounded-ctl text-xs border',
                  isDanger
                    ? 'bg-surface border-danger/30 text-danger'
                    : isWarn
                      ? 'bg-surface border-warn/30 text-warn'
                      : 'bg-surface border-info/30 text-info',
                )}
              >
                <div className="flex items-start gap-2">
                  {isDanger ? (
                    <AlertCircle className="w-3.5 h-3.5 text-danger shrink-0 mt-0.5" />
                  ) : isWarn ? (
                    <AlertTriangle className="w-3.5 h-3.5 text-warn shrink-0 mt-0.5" />
                  ) : (
                    <Info className="w-3.5 h-3.5 text-info shrink-0 mt-0.5" />
                  )}
                  <div>
                    <span className="font-semibold mr-1.5">{issue.param}:</span>
                    <span>{issue.messageTr}</span>
                    {issue.severity !== 'info' && (
                      <span className="ml-1.5 text-xs opacity-75 font-mono">
                        ({t('params.failsafe.currentValue')}: {issue.currentValue})
                      </span>
                    )}
                  </div>
                </div>
                {issue.severity !== 'info' && (
                  <Button
                    type="button"
                    kind="secondary"
                    onClick={() => {
                      setSearchQuery(issue.param)
                      selectParam(issue.param)
                    }}
                  >
                    {t('params.failsafe.viewParam')}
                  </Button>
                )}
              </div>
            )
          })}
        </div>
      )}
    </div>
  )
}
