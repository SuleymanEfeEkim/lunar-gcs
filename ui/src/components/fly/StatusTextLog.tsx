import { useTranslation } from 'react-i18next'
import { useConnection } from '@/store/connection'
import { formatTime } from './format'
import { cn } from '@/lib/utils'

export interface StatusTextLogProps {
  hideTitle?: boolean
  framed?: boolean
}

export function StatusTextLog({ hideTitle, framed }: StatusTextLogProps = {}) {
  const { t } = useTranslation()
  const statusTexts = useConnection((s) => s.statusTexts)

  const getSeverityBadge = (severity: number) => {
    let color = 'bg-surface-2 text-fg-muted'
    if (severity <= 3) {
      color = 'bg-danger-bg text-danger font-bold'
    } else if (severity === 4) {
      color = 'bg-warn-bg text-warn font-semibold'
    } else if (severity <= 6) {
      color = 'bg-info-bg text-info font-semibold'
    }
    const safeKey = String(Math.min(7, Math.max(0, severity)))
    const label = t(`statustext.severity.${safeKey}`)

    return (
      <span
        className={cn(
          'px-1.5 py-0.5 rounded text-[10px] uppercase font-mono tracking-wide shrink-0',
          color,
        )}
      >
        {label}
      </span>
    )
  }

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
        <div className="flex items-center justify-between gap-2 shrink-0">
          {!hideTitle && (
            <h2 className="text-base font-semibold tracking-tight text-fg">{t('statustext.title')}</h2>
          )}
          <span className="text-xs font-mono px-2 py-0.5 rounded bg-surface-2 text-fg-muted font-medium">
            {statusTexts.length}
          </span>
        </div>
      )}

      {statusTexts.length === 0 ? (
        <div
          className={cn(
            'text-center text-xs text-fg-muted bg-surface-2/20 rounded border border-dashed border-border/60',
            framed ? 'flex-1 flex items-center justify-center p-4' : 'py-6',
          )}
        >
          {t('statustext.empty')}
        </div>
      ) : (
        <div
          className={cn(
            'overflow-y-auto flex flex-col gap-1 pr-1 font-mono text-xs',
            framed ? 'flex-1 min-h-0' : 'max-h-64',
          )}
        >
          {statusTexts.map((item) => (
            <div
              key={item.id}
              className="flex items-start gap-2 p-1.5 rounded hover:bg-surface-2/60 transition-colors"
            >
              <span className="text-fg-muted text-[11px] shrink-0 pt-0.5">
                {formatTime(item.at)}
              </span>
              {getSeverityBadge(item.severity)}
              <span className="text-fg break-all leading-snug">{item.text}</span>
            </div>
          ))}
        </div>
      )}
    </div>
  )
}
