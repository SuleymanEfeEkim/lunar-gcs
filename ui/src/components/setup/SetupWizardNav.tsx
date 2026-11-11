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
      <div className="hidden max-[1100px]:block p-3 border-b border-border bg-panel">
        <label htmlFor="setup-step-select" className="block text-xs font-semibold text-fg-muted uppercase tracking-wider mb-1">
          {t('setup.nav.selectStep')}
        </label>
        <select
          id="setup-step-select"
          value={activeStep}
          onChange={(e) => setActiveStep(e.target.value as SetupStepId)}
          className="w-full min-h-[44px] px-3 py-2 bg-surface text-fg font-medium rounded-md border border-border focus:outline-none focus:ring-2 focus:ring-primary"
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
        className="max-[1100px]:hidden w-64 shrink-0 border-r border-border bg-panel flex flex-col h-full overflow-y-auto p-3 space-y-1.5"
      >
        <div className="px-3 py-2">
          <h2 className="text-xs font-bold uppercase tracking-wider text-fg-muted">
            {t('setup.nav.title')}
          </h2>
          <p className="text-xs text-fg-muted/80 mt-0.5">
            {t('setup.nav.subtitle')}
          </p>
        </div>

        <div className="space-y-1 pt-1">
          {SETUP_STEPS.map((step, index) => {
            const isActive = activeStep === step.id
            const isCompleted = completedSteps[step.id]

            return (
              <button
                key={step.id}
                type="button"
                onClick={() => setActiveStep(step.id)}
                className={cn(
                  'w-full min-h-[44px] px-3 py-2.5 rounded-lg text-left text-sm font-medium transition-colors flex items-center gap-3',
                  isActive
                    ? 'bg-primary text-primary-fg font-semibold shadow-sm'
                    : 'text-fg hover:bg-surface-hover hover:text-fg',
                )}
              >
                <span className="shrink-0 flex items-center justify-center">
                  {isCompleted ? (
                    <CheckCircle2
                      className={cn(
                        'w-5 h-5',
                        isActive ? 'text-primary-fg' : 'text-emerald-600',
                      )}
                      aria-label={t('setup.nav.completed')}
                    />
                  ) : (
                    <Circle
                      className={cn(
                        'w-5 h-5',
                        isActive ? 'text-primary-fg/70' : 'text-fg-muted/50',
                      )}
                    />
                  )}
                </span>
                <div className="flex-1 min-w-0">
                  <div className="truncate flex items-center gap-1.5">
                    <span className="text-xs opacity-75">{index + 1}.</span>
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
