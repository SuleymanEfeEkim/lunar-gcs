import { useTranslation } from 'react-i18next'

export function AnalyzePage() {
  const { t } = useTranslation()

  return (
    <div className="space-y-2">
      <h1 className="text-2xl font-bold tracking-tight text-fg">{t('pages.analyze.title')}</h1>
      <p className="text-fg-muted">{t('pages.comingInStage', { stage: 12 })}</p>
    </div>
  )
}
