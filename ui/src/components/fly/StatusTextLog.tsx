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

  const getEntryBadge = (severity: number, source?: 'vehicle' | 'gcs') => {
    if (source === 'gcs') {
      return (
        <span
          data-testid="gcs-tag"
          className="px-1.5 py-0.5 rounded-badge text-[10px] font-semibold bg-info-bg text-info shrink-0 select-none"
        >
          GCS
        </span>
      )
    }

    let color = 'bg-surface-2 text-fg-muted'
    if (severity <= 3) {
      color = 'bg-danger-bg text-danger font-semibold'
    } else if (severity === 4) {
      color = 'bg-warn-bg text-warn font-semibold'
    }

    const safeKey = String(Math.min(7, Math.max(0, severity)))
    const label = t(`statustext.severity.${safeKey}`)

    return (
      <span
        className={cn(
          'px-1.5 py-0.5 rounded-badge text-[10px] tabular-nums shrink-0 select-none',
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
          ? 'p-0 bg-transparent overflow-hidden'
          : 'bg-surface border border-border rounded-ctl p-2 gap-2 shadow-float overflow-auto',
      )}
    >
      {!framed && (
        <div className="flex items-center justify-between gap-2 px-2 py-1 border-b border-border shrink-0">
          {!hideTitle && (
            <h2 className="text-label label-caps font-semibold text-fg-muted">{t('statustext.title', 'Olay günlüğü')}</h2>
          )}
          <span className="text-meta tabular-nums px-1.5 py-0.5 rounded-badge bg-surface-2 text-fg-muted font-medium">
            {statusTexts.length}
          </span>
        </div>
      )}

      {statusTexts.length === 0 ? (
        <div className="p-3 text-meta text-fg-muted select-none">
          {t('statustext.empty', 'Olay yok')}
        </div>
      ) : (
        <div
          className={cn(
            'overflow-y-auto flex flex-col font-mono text-meta',
            framed ? 'flex-1 min-h-0' : 'max-h-64',
          )}
        >
          {statusTexts.map((item) => (
            <div
              key={item.id}
              className="flex items-start gap-2 py-1 px-2 border-b border-border/40 last:border-b-0 hover:bg-surface-2/40 transition-colors"
            >
              <span className="text-fg-muted text-[11px] tabular-nums shrink-0 pt-0.5">
                {formatTime(item.at)}
              </span>
              {getEntryBadge(item.severity, item.source)}
              <span className="text-fg break-all leading-snug">{item.text}</span>
            </div>
          ))}
        </div>
      )}
    </div>
  )
}
