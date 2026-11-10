import { useTranslation } from 'react-i18next'

export function TopBar() {
  const { t } = useTranslation()

  return (
    <header className="h-12 min-h-touch border-b border-border bg-surface text-fg flex items-center px-4 gap-6 select-none shrink-0 overflow-x-auto whitespace-nowrap">
      <div className="font-bold text-sm tracking-tight text-fg shrink-0">
        {t('app.name')}
      </div>

      <div className="h-4 w-px bg-border shrink-0" aria-hidden="true" />

      <div className="flex items-center gap-5 text-xs min-w-0">
        <div className="flex items-center gap-1.5 shrink-0">
          <span className="text-fg-muted uppercase tracking-wider text-[11px] font-medium">
            {t('topbar.connection')}
          </span>
          <span className="text-danger bg-danger-bg px-2 py-0.5 rounded text-xs font-semibold">
            {t('topbar.notConnected')}
          </span>
        </div>

        <div className="flex items-center gap-1.5 shrink-0">
          <span className="text-fg-muted uppercase tracking-wider text-[11px] font-medium">
            {t('topbar.mode')}
          </span>
          <span className="text-fg-muted font-mono" aria-label={t('common.noData')}>
            —
          </span>
        </div>

        <div className="flex items-center gap-1.5 shrink-0">
          <span className="text-fg-muted uppercase tracking-wider text-[11px] font-medium">
            {t('topbar.armed')}
          </span>
          <span className="text-fg-muted font-mono" aria-label={t('common.noData')}>
            —
          </span>
        </div>

        <div className="flex items-center gap-1.5 shrink-0">
          <span className="text-fg-muted uppercase tracking-wider text-[11px] font-medium">
            {t('topbar.battery')}
          </span>
          <span className="text-fg-muted font-mono" aria-label={t('common.noData')}>
            —
          </span>
        </div>

        <div className="flex items-center gap-1.5 shrink-0">
          <span className="text-fg-muted uppercase tracking-wider text-[11px] font-medium">
            {t('topbar.gps')}
          </span>
          <span className="text-fg-muted font-mono" aria-label={t('common.noData')}>
            —
          </span>
        </div>

        <div className="flex items-center gap-1.5 shrink-0">
          <span className="text-fg-muted uppercase tracking-wider text-[11px] font-medium">
            {t('topbar.linkQuality')}
          </span>
          <span className="text-fg-muted font-mono" aria-label={t('common.noData')}>
            —
          </span>
        </div>

        <div className="flex items-center gap-1.5 shrink-0">
          <span className="text-fg-muted uppercase tracking-wider text-[11px] font-medium">
            {t('topbar.warnings')}
          </span>
          <span className="text-fg-muted font-mono" aria-label={t('common.noData')}>
            —
          </span>
        </div>
      </div>
    </header>
  )
}
