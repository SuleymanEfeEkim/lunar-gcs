import type { TFunction } from 'i18next'
import { useTranslation } from 'react-i18next'
import { type AlertSeverity, type SecurityAlertEntry, useConnection } from '@/store/connection'
import { Button } from '@/components/ui/Button'
import { cn } from '@/lib/utils'
import { formatTime } from './format'

export interface SecurityAlertsProps {
  hideTitle?: boolean
  framed?: boolean
}

const severityStyles: Record<AlertSeverity, { border: string; bg: string; text: string }> = {
  danger: {
    border: 'border-l-[3px] border-l-danger',
    bg: 'bg-danger-bg/20',
    text: 'text-danger font-semibold',
  },
  warn: {
    border: 'border-l-[3px] border-l-warn',
    bg: 'bg-warn-bg/20',
    text: 'text-warn font-semibold',
  },
  info: {
    border: 'border-l-[3px] border-l-info',
    bg: 'bg-info-bg/20',
    text: 'text-info font-semibold',
  },
  ok: {
    border: 'border-l-[3px] border-l-ok',
    bg: 'bg-ok-bg/20',
    text: 'text-ok font-semibold',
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
        hint: t(`security.health.${alert.kind}`, { defaultValue: alert.text ?? '' }),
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
          ? 'p-0 bg-transparent overflow-hidden'
          : 'bg-surface border border-border rounded-ctl p-2 gap-2 shadow-float overflow-auto',
      )}
    >
      {!framed && (
        <div className="flex items-center justify-between gap-3 px-2 py-1 border-b border-border shrink-0">
          <div className="flex items-center gap-2">
            {!hideTitle && (
              <h2 className="text-label label-caps font-semibold text-fg-muted">{t('security.title')}</h2>
            )}
            <span className="text-meta tabular-nums px-1.5 py-0.5 rounded-badge bg-surface-2 text-fg-muted font-medium">
              {alerts.length}
            </span>
          </div>
          <Button
            kind="ghost"
            onClick={clearAlerts}
            disabled={alerts.length === 0}
            disabledReason="Temizlenecek uyarı yok"
            className="h-7 min-h-[28px] px-2 text-meta"
          >
            {t('security.clear')}
          </Button>
        </div>
      )}

      {alerts.length === 0 ? (
        <div className="p-3 text-meta text-fg-muted select-none">
          {t('security.empty', 'Uyarı yok')}
        </div>
      ) : (
        <div className={cn('overflow-y-auto flex flex-col gap-1.5 p-2', framed ? 'flex-1 min-h-0' : 'max-h-64')}>
          {alerts.map((alert) => {
            const { severity, title, hint, meta } = renderAlertContent(alert, t)
            const style = severityStyles[severity]
            return (
              <div
                key={alert.id}
                className={cn(
                  style.border,
                  style.bg,
                  'p-2 rounded-ctl flex flex-col gap-0.5 text-meta',
                )}
              >
                <div className="flex items-center justify-between gap-2">
                  <div className="flex items-center gap-1.5 min-w-0">
                    <span className={cn(style.text, 'truncate')}>{title}</span>
                    {alert.repeatCount && alert.repeatCount > 1 ? (
                      <span className="tabular-nums text-[10px] font-bold px-1 rounded-badge bg-surface-2 text-fg border border-border shrink-0">
                        ×{alert.repeatCount}
                      </span>
                    ) : null}
                  </div>
                  <span className="tabular-nums text-[11px] text-fg-muted shrink-0">
                    {alert.repeatCount && alert.repeatCount > 1 ? `son: ${formatTime(alert.at)}` : formatTime(alert.at)}
                  </span>
                </div>
                {hint && <p className="text-fg-muted text-[11px] leading-tight">{hint}</p>}
                {meta && (
                  <div className="text-[10px] text-fg-muted font-mono mt-0.5">{meta}</div>
                )}
              </div>
            )
          })}
        </div>
      )}
    </div>
  )
}
