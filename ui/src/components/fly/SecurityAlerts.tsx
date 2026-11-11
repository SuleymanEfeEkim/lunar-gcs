import type { TFunction } from 'i18next'
import { useTranslation } from 'react-i18next'
import { type AlertSeverity, type SecurityAlertEntry, useConnection } from '@/store/connection'
import { cn } from '@/lib/utils'
import { formatTime } from './format'

export interface SecurityAlertsProps {
  hideTitle?: boolean
  framed?: boolean
}

const severityStyles: Record<AlertSeverity, { border: string; bg: string; text: string }> = {
  danger: {
    border: 'border-l-danger',
    bg: 'bg-danger-bg/30',
    text: 'text-danger',
  },
  warn: {
    border: 'border-l-warn',
    bg: 'bg-warn-bg/30',
    text: 'text-warn',
  },
  info: {
    border: 'border-l-info',
    bg: 'bg-info-bg/30',
    text: 'text-info',
  },
  ok: {
    border: 'border-l-ok',
    bg: 'bg-ok-bg/30',
    text: 'text-ok',
  },
}

function formatCommandOrMsg(messageId?: number, command?: number): string {
  if (command != null) {
    switch (command) {
      case 176:
        return 'DO_SET_MODE'
      case 21:
        return 'COMPONENT_ARM_DISARM'
      case 22:
        return 'NAV_TAKEOFF'
      case 20:
        return 'NAV_RETURN_TO_LAUNCH'
      default:
        return `CMD_${command}`
    }
  }
  if (messageId != null) {
    switch (messageId) {
      case 11:
        return 'SET_MODE'
      case 23:
        return 'PARAM_SET'
      case 44:
        return 'MISSION_COUNT'
      case 45:
        return 'MISSION_CLEAR_ALL'
      case 69:
        return 'MANUAL_CONTROL'
      case 70:
        return 'RC_CHANNELS_OVERRIDE'
      case 73:
        return 'MISSION_ITEM_INT'
      case 75:
        return 'COMMAND_INT'
      case 76:
        return 'COMMAND_LONG'
      case 84:
        return 'SET_POSITION_TARGET_LOCAL_NED'
      case 86:
        return 'SET_POSITION_TARGET_GLOBAL_INT'
      case 256:
        return 'SETUP_SIGNING'
      default:
        return `msg ${messageId}`
    }
  }
  return 'komut'
}

function renderAlertContent(
  alert: SecurityAlertEntry,
  t: TFunction,
) {
  if (alert.kind === undefined) {
    return {
      severity: 'danger' as AlertSeverity,
      title: t(`security.reasons.${alert.reason}`),
      hint: t(`security.hints.${alert.reason}`),
      meta: t('security.meta', {
        systemId: alert.systemId,
        componentId: alert.componentId,
        messageId: alert.messageId,
        count: alert.count,
      }),
    }
  }

  const severity = alert.severity ?? 'danger'

  switch (alert.kind) {
    case 'foreignGcs':
      return {
        severity,
        title: t('security.events.foreignGcs.title'),
        hint: t('security.events.foreignGcs.hint', {
          systemId: alert.systemId,
          componentId: alert.componentId,
        }),
        meta: null,
      }
    case 'foreignCommand': {
      const name = formatCommandOrMsg(alert.messageId, alert.command)
      return {
        severity,
        title: t('security.events.foreignCommand.title'),
        hint: t('security.events.foreignCommand.hint', {
          systemId: alert.systemId,
          componentId: alert.componentId,
          name,
          count: alert.count ?? 1,
        }),
        meta: null,
      }
    }
    case 'modeChanged': {
      const fromName = alert.fromName ?? String(alert.from ?? '?')
      const toName = alert.toName ?? String(alert.to ?? '?')
      return {
        severity,
        title: t('security.events.modeChanged.title', { fromName, toName }),
        hint: alert.expected
          ? t('security.events.modeChanged.expectedHint')
          : t('security.events.modeChanged.unexpectedHint'),
        meta: null,
      }
    }
    case 'linkDegraded':
      return {
        severity,
        title: t('security.events.linkDegraded.title', {
          loss: alert.lossPercent != null ? alert.lossPercent.toFixed(1) : '?',
        }),
        hint: t('security.events.linkDegraded.hint'),
        meta: null,
      }
    case 'linkRecovered':
      return {
        severity,
        title: t('security.events.linkRecovered.title'),
        hint: t('security.events.linkRecovered.hint'),
        meta: null,
      }
    case 'radioInterference':
      return {
        severity,
        title: t('security.events.radioInterference.title'),
        hint: t('security.events.radioInterference.hint', {
          rssi: alert.rssi,
          remrssi: alert.remrssi,
          noise: alert.noise,
          remnoise: alert.remnoise,
        }),
        meta: null,
      }
    case 'batteryCritical':
    case 'linkCritical':
    case 'gpsCritical':
    case 'ekfCritical':
      return {
        severity: 'danger' as AlertSeverity,
        title: alert.text ?? alert.kind,
        hint: t(`security.health.${alert.kind}`),
        meta: null,
      }
  }
}

export function SecurityAlerts({ hideTitle, framed }: SecurityAlertsProps = {}) {
  const { t } = useTranslation()
  const alerts = useConnection((s) => s.alerts)
  const clearAlerts = useConnection((s) => s.clearAlerts)

  return (
    <div
      className={cn(
        'flex flex-col text-fg h-full w-full',
        framed
          ? 'p-2.5 bg-transparent overflow-hidden'
          : 'bg-surface border border-border rounded-lg p-5 gap-3 shadow-xs overflow-auto',
      )}
    >
      {!framed && (
        <div className="flex items-center justify-between gap-3 shrink-0">
          <div className="flex items-center gap-2">
            {!hideTitle && (
              <h2 className="text-base font-semibold tracking-tight text-fg">{t('security.title')}</h2>
            )}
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
      )}

      {alerts.length === 0 ? (
        <div
          className={cn(
            'text-center text-xs text-fg-muted bg-surface-2/20 rounded border border-dashed border-border/60',
            framed ? 'flex-1 flex items-center justify-center p-4' : 'py-6',
          )}
        >
          {t('security.empty')}
        </div>
      ) : (
        <div className={cn('overflow-y-auto flex flex-col gap-2 pr-1', framed ? 'flex-1 min-h-0' : 'max-h-64')}>
          {alerts.map((alert) => {
            const { severity, title, hint, meta } = renderAlertContent(alert, t)
            const style = severityStyles[severity]
            return (
              <div
                key={alert.id}
                className={`border-l-4 ${style.border} ${style.bg} p-2.5 rounded-r flex flex-col gap-1 text-xs`}
              >
                <div className="flex items-center justify-between gap-2">
                  <div className="flex items-center gap-1.5 min-w-0">
                    <span className={`font-semibold ${style.text} truncate`}>{title}</span>
                    {alert.repeatCount && alert.repeatCount > 1 ? (
                      <span className="font-mono text-[10px] font-bold px-1.5 py-0.2 rounded bg-surface-2 text-fg border border-border shrink-0">
                        ×{alert.repeatCount}
                      </span>
                    ) : null}
                  </div>
                  <span className="font-mono text-[11px] text-fg-muted shrink-0">
                    {alert.repeatCount && alert.repeatCount > 1 ? `son: ${formatTime(alert.at)}` : formatTime(alert.at)}
                  </span>
                </div>
                <p className="text-[11px] text-fg-muted leading-tight">{hint}</p>
                {meta && (
                  <div className="font-mono text-[10px] text-fg-muted mt-0.5">{meta}</div>
                )}
              </div>
            )
          })}
        </div>
      )}
    </div>
  )
}
