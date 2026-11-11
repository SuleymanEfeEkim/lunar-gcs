import { useTranslation } from 'react-i18next'
import { CheckCircle2, Circle } from 'lucide-react'
import { SETUP_STEPS, useSetupStore, type SetupStepId } from '@/store/setup'
import { cn } from '@/lib/utils'

export function SetupWizardNav() {
  const { t } = useTranslation()
  const activeStep = useSetupStore((s) => s.activeStep)
  const completedSteps = useSetupStore((s) => s.completedSteps)
  const setActiveStep = useSetupStore((s) => s.setActiveStep)

  return (
    <>
      {/* Mobile / Narrow view (< 1100px): Dropdown Select */}
      <div className="hidden max-[1100px]:block p-3 border-b border-border bg-surface">
        <label htmlFor="setup-step-select" className="block text-label label-caps text-fg-muted mb-1 font-semibold">
          {t('setup.nav.selectStep')}
        </label>
        <select
          id="setup-step-select"
          value={activeStep}
          onChange={(e) => setActiveStep(e.target.value as SetupStepId)}
          className="w-full min-h-touch px-3 py-2 bg-surface text-fg font-medium rounded-ctl border border-border focus:outline-none focus:border-info cursor-pointer text-control"
        >
          {SETUP_STEPS.map((step, idx) => (
            <option key={step.id} value={step.id}>
              {idx + 1}. {t(step.titleKey)} {completedSteps[step.id] ? '✓' : ''}
            </option>
          ))}
        </select>
      </div>

      {/* Desktop view (>= 1100px): Left Sidebar Step List */}
      <nav
        aria-label={t('setup.nav.ariaLabel')}
        className="max-[1100px]:hidden w-60 shrink-0 border-r border-border bg-surface flex flex-col h-full overflow-y-auto p-2 space-y-1"
      >
        <div className="px-3 py-2 border-b border-border mb-1">
          <h2 className="text-label label-caps text-fg-muted font-semibold">
            {t('setup.nav.title')}
          </h2>
          <p className="text-meta text-fg-muted mt-0.5">
            {t('setup.nav.subtitle')}
          </p>
        </div>

        <div className="space-y-0.5">
          {SETUP_STEPS.map((step, index) => {
            const isActive = activeStep === step.id
            const isCompleted = completedSteps[step.id]

            return (
              <button
                key={step.id}
                type="button"
                onClick={() => setActiveStep(step.id)}
                className={cn(
                  'w-full min-h-touch px-3 py-2 rounded-ctl text-left text-control font-medium transition-colors flex items-center gap-2.5 cursor-pointer',
                  isActive
                    ? 'bg-info-bg text-info font-semibold border-l-2 border-l-info'
                    : 'text-fg-muted hover:text-fg hover:bg-surface-2',
                )}
              >
                <span className="shrink-0 flex items-center justify-center">
                  {isCompleted ? (
                    <CheckCircle2
                      className={cn(
                        'w-4 h-4 text-ok',
                      )}
                      aria-label={t('setup.nav.completed')}
                    />
                  ) : (
                    <Circle
                      className={cn(
                        'w-4 h-4',
                        isActive ? 'text-info/70' : 'text-fg-muted/40',
                      )}
                    />
                  )}
                </span>
                <div className="flex-1 min-w-0">
                  <div className="truncate flex items-center gap-1.5">
                    <span className="text-meta tabular-nums opacity-75">{index + 1}.</span>
                    <span>{t(step.titleKey)}</span>
                  </div>
                </div>
              </button>
            )
          })}
        </div>
      </nav>
    </>
  )
}
