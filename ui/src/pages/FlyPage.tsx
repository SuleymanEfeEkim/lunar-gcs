import { useTranslation } from 'react-i18next'

export function FlyPage() {
  const { t } = useTranslation()

  return (
    <div className="space-y-2">
      <h1 className="text-2xl font-bold tracking-tight text-fg">{t('pages.fly.title')}</h1>
      <p className="text-fg-muted">{t('pages.comingInStage', { stage: 3 })}</p>
    </div>
  )
}
