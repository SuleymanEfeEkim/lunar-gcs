import { useTranslation } from 'react-i18next'

export function PlanPage() {
  const { t } = useTranslation()

  return (
    <div className="space-y-2">
      <h1 className="text-2xl font-bold tracking-tight text-fg">{t('pages.plan.title')}</h1>
      <p className="text-fg-muted">{t('pages.comingInStage', { stage: 7 })}</p>
    </div>
  )
}
