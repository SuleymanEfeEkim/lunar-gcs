import { useTranslation } from 'react-i18next'

export function PluginsPage() {
  const { t } = useTranslation()

  return (
    <div className="space-y-2">
      <h1 className="text-2xl font-bold tracking-tight text-fg">{t('pages.plugins.title')}</h1>
      <p className="text-fg-muted">{t('pages.comingInStage', { stage: 8 })}</p>
    </div>
  )
}
