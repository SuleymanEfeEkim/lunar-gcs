import { useTranslation } from 'react-i18next'
import { PlanToolbar } from '@/components/plan/PlanToolbar'
import { PlanLeftPanel } from '@/components/plan/PlanLeftPanel'
import { PlanMap } from '@/components/plan/PlanMap'

export function PlanPage() {
  const { t } = useTranslation()

  return (
    <div
      data-testid="plan-page"
      className="w-full h-full flex flex-col overflow-hidden bg-bg text-fg select-none"
    >
      {/* Accessible page title for screen readers and tests */}
      <h1 className="sr-only">{t('pages.plan.title')}</h1>
      <PlanToolbar />
      <main className="flex-1 flex flex-col md:flex-row overflow-hidden relative" aria-label="Görev Planlama Alanı">
        <PlanLeftPanel />
        <PlanMap />
      </main>
    </div>
  )
}
