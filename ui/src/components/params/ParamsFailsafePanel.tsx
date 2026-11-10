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
import { useParamsStore } from '@/store/params'
import { cn } from '@/lib/utils'

export function ParamsFailsafePanel() {
  const { t } = useTranslation()
  const issues = useParamsStore((s) => s.failsafeIssues)
  const selectParam = useParamsStore((s) => s.selectParam)
  const setSearchQuery = useParamsStore((s) => s.setSearchQuery)
  const [collapsed, setCollapsed] = useState(false)

  const dangerCount = issues.filter((i) => i.severity === 'danger').length
  const warnCount = issues.filter((i) => i.severity === 'warn').length
  const infoCount = issues.filter((i) => i.severity === 'info').length

  if (issues.length === 0) {
    return (
      <div
        className="flex items-center gap-3 px-4 py-3 bg-green-500/10 border border-green-500/30 rounded-lg text-green-700 dark:text-green-300 text-sm"
        role="status"
      >
        <CheckCircle2 className="w-5 h-5 flex-shrink-0 text-green-600 dark:text-green-400" />
        <span className="font-medium">{t('params.failsafe.allGood')}</span>
      </div>
    )
  }

  return (
    <div
      className={cn(
        'border rounded-lg overflow-hidden transition-colors',
        dangerCount > 0
          ? 'bg-red-500/10 border-red-500/40'
          : warnCount > 0
            ? 'bg-amber-500/10 border-amber-500/40'
            : 'bg-blue-500/10 border-blue-500/40',
      )}
      role="region"
      aria-label={t('params.failsafe.title')}
    >
      <button
        type="button"
        onClick={() => setCollapsed(!collapsed)}
        className="w-full flex items-center justify-between px-4 py-3 text-left font-medium min-h-[44px] cursor-pointer hover:bg-black/5 dark:hover:bg-white/5 transition-colors"
        aria-expanded={!collapsed}
      >
        <div className="flex items-center gap-3">
          <ShieldAlert
            className={cn(
              'w-5 h-5 flex-shrink-0',
              dangerCount > 0
                ? 'text-red-600 dark:text-red-400'
                : warnCount > 0
                  ? 'text-amber-600 dark:text-amber-400'
                  : 'text-blue-600 dark:text-blue-400',
            )}
          />
          <div className="flex items-center gap-2 flex-wrap">
            <span
              className={cn(
                'font-semibold text-sm',
                dangerCount > 0
                  ? 'text-red-900 dark:text-red-200'
                  : warnCount > 0
                    ? 'text-amber-900 dark:text-amber-200'
                    : 'text-blue-900 dark:text-blue-200',
              )}
            >
              {t('params.failsafe.title')}
            </span>
            {dangerCount > 0 && (
              <span className="px-2 py-0.5 text-xs font-bold rounded-full bg-red-600 text-white">
                {dangerCount} {t('params.failsafe.dangerBadge')}
              </span>
            )}
            {warnCount > 0 && (
              <span className="px-2 py-0.5 text-xs font-bold rounded-full bg-amber-500 text-black">
                {warnCount} {t('params.failsafe.warnBadge')}
              </span>
            )}
            {infoCount > 0 && (
              <span className="px-2 py-0.5 text-xs font-bold rounded-full bg-blue-600 text-white">
                {infoCount} {t('params.failsafe.infoBadge')}
              </span>
            )}
          </div>
        </div>
        <div className="flex items-center text-fg-muted">
          {collapsed ? <ChevronRight className="w-5 h-5" /> : <ChevronDown className="w-5 h-5" />}
        </div>
      </button>

      {!collapsed && (
        <div className="px-4 pb-3 space-y-2 border-t border-black/5 dark:border-white/5 pt-2">
          {issues.map((issue) => {
            const isDanger = issue.severity === 'danger'
            const isWarn = issue.severity === 'warn'
            return (
              <div
                key={issue.param}
                className={cn(
                  'flex items-center justify-between gap-3 px-3 py-2 rounded text-sm',
                  isDanger
                    ? 'bg-red-500/15 border border-red-500/30 text-red-950 dark:text-red-100'
                    : isWarn
                      ? 'bg-amber-500/15 border border-amber-500/30 text-amber-950 dark:text-amber-100'
                      : 'bg-blue-500/15 border border-blue-500/30 text-blue-950 dark:text-blue-100',
                )}
              >
                <div className="flex items-start gap-2.5">
                  {isDanger ? (
                    <AlertCircle className="w-4 h-4 text-red-600 dark:text-red-400 flex-shrink-0 mt-0.5" />
                  ) : isWarn ? (
                    <AlertTriangle className="w-4 h-4 text-amber-600 dark:text-amber-400 flex-shrink-0 mt-0.5" />
                  ) : (
                    <Info className="w-4 h-4 text-blue-600 dark:text-blue-400 flex-shrink-0 mt-0.5" />
                  )}
                  <div>
                    <span className="font-semibold mr-2">{issue.param}:</span>
                    <span>{issue.messageTr}</span>
                    {issue.severity !== 'info' && (
                      <span className="ml-2 text-xs opacity-75">
                        ({t('params.failsafe.currentValue')}: {issue.currentValue})
                      </span>
                    )}
                  </div>
                </div>
                {issue.severity !== 'info' && (
                  <button
                    type="button"
                    onClick={() => {
                      setSearchQuery(issue.param)
                      selectParam(issue.param)
                    }}
                    className="px-2.5 py-1 text-xs font-medium rounded bg-black/10 dark:bg-white/10 hover:bg-black/20 dark:hover:bg-white/20 transition-colors whitespace-nowrap min-h-[32px] cursor-pointer"
                  >
                    {t('params.failsafe.viewParam')}
                  </button>
                )}
              </div>
            )
          })}
        </div>
      )}
    </div>
  )
}
