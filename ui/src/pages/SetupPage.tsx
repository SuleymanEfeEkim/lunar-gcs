import { useTranslation } from 'react-i18next'

export function SetupPage() {
  const { t } = useTranslation()

  return (
    <div className="space-y-2">
      <h1 className="text-2xl font-bold tracking-tight text-fg">{t('pages.setup.title')}</h1>
      <p className="text-fg-muted">{t('pages.comingInStage', { stage: 6 })}</p>
    </div>
  )
}
