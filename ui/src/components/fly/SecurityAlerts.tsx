import { useTranslation } from 'react-i18next'
import { useConnection } from '@/store/connection'
import { formatTime } from './format'

export function SecurityAlerts() {
  const { t } = useTranslation()
  const alerts = useConnection((s) => s.alerts)
  const clearAlerts = useConnection((s) => s.clearAlerts)

  return (
    <div className="bg-surface border border-border rounded-lg p-5 flex flex-col gap-3 text-fg shadow-xs">
      <div className="flex items-center justify-between gap-3">
        <div className="flex items-center gap-2">
          <h2 className="text-base font-semibold tracking-tight text-fg">{t('security.title')}</h2>
          <span className="text-xs font-mono px-2 py-0.5 rounded bg-surface-2 text-fg-muted font-medium">
            {alerts.length}
          </span>
        </div>
        <button
          type="button"
          onClick={clearAlerts}
          disabled={alerts.length === 0}
          className="min-h-touch px-3 py-1.5 rounded text-xs font-medium bg-surface-2 hover:bg-border text-fg border border-border transition-colors disabled:opacity-50 disabled:cursor-not-allowed focus-visible:ring-2 focus-visible:ring-info"
        >
          {t('security.clear')}
        </button>
      </div>

      {alerts.length === 0 ? (
        <div className="py-6 text-center text-xs text-fg-muted bg-surface-2/20 rounded border border-dashed border-border/60">
          {t('security.empty')}
        </div>
      ) : (
        <div className="max-h-64 overflow-y-auto flex flex-col gap-2 pr-1">
          {alerts.map((alert) => (
            <div
              key={alert.id}
              className="border-l-4 border-l-danger bg-danger-bg/30 p-2.5 rounded-r flex flex-col gap-1 text-xs"
            >
              <div className="flex items-center justify-between gap-2">
                <span className="font-semibold text-danger">
                  {t(`security.reasons.${alert.reason}`)}
                </span>
                <span className="font-mono text-[11px] text-fg-muted shrink-0">
                  {formatTime(alert.at)}
                </span>
              </div>
              <p className="text-[11px] text-fg-muted leading-tight">
                {t(`security.hints.${alert.reason}`)}
              </p>
              <div className="font-mono text-[10px] text-fg-muted mt-0.5">
                {t('security.meta', {
                  systemId: alert.systemId,
                  componentId: alert.componentId,
                  messageId: alert.messageId,
                  count: alert.count,
                })}
              </div>
            </div>
          ))}
        </div>
      )}
    </div>
  )
}
