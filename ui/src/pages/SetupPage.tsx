import { useTranslation } from 'react-i18next'
import { ChevronLeft, ChevronRight } from 'lucide-react'
import { SETUP_STEPS, useSetupStore } from '@/store/setup'
import { SetupWizardNav } from '@/components/setup/SetupWizardNav'
import { FirmwareStep } from '@/components/setup/FirmwareStep'
import { FrameStep } from '@/components/setup/FrameStep'
import { AccelStep } from '@/components/setup/AccelStep'
import { LevelStep } from '@/components/setup/LevelStep'
import { CompassStep } from '@/components/setup/CompassStep'
import { RcStep } from '@/components/setup/RcStep'
import { FlightModesStep } from '@/components/setup/FlightModesStep'
import { BatteryStep } from '@/components/setup/BatteryStep'
import { FailsafeStep } from '@/components/setup/FailsafeStep'
import { MotorTestStep } from '@/components/setup/MotorTestStep'
import { EscStep } from '@/components/setup/EscStep'
import { Button } from '@/components/ui/Button'

export function SetupPage() {
  const { t } = useTranslation()
  const activeStep = useSetupStore((s) => s.activeStep)
  const prevStep = useSetupStore((s) => s.prevStep)
  const nextStep = useSetupStore((s) => s.nextStep)

  const currentIndex = SETUP_STEPS.findIndex((s) => s.id === activeStep)
  const isFirst = currentIndex <= 0
  const isLast = currentIndex >= SETUP_STEPS.length - 1

  const renderStepContent = () => {
    switch (activeStep) {
      case 'firmware':
        return <FirmwareStep />
      case 'frame':
        return <FrameStep />
      case 'accel':
        return <AccelStep />
      case 'level':
        return <LevelStep />
      case 'compass':
        return <CompassStep />
      case 'rc':
        return <RcStep />
      case 'flightModes':
        return <FlightModesStep />
      case 'battery':
        return <BatteryStep />
      case 'failsafe':
        return <FailsafeStep />
      case 'motorTest':
        return <MotorTestStep />
      case 'esc':
        return <EscStep />
      default:
        return <FirmwareStep />
    }
  }

  return (
    <div
      data-testid="setup-page"
      className="flex flex-col h-full min-h-0 -m-6 overflow-hidden bg-bg text-fg select-none"
    >
      {/* Screen reader heading */}
      <h1 className="sr-only">{t('pages.setup.title')}</h1>

      {/* Main wizard layout: Left Nav + Content */}
      <div className="flex-1 flex flex-col min-[1100px]:flex-row min-h-0 overflow-hidden">
        <SetupWizardNav />

        {/* Right content pane */}
        <div className="flex-1 flex flex-col min-h-0 min-w-0 overflow-hidden bg-surface">
          {/* Internal scrollable content */}
          <div
            data-testid="setup-content-scroll"
            className="flex-1 overflow-y-auto p-4 sm:p-6 min-h-0"
          >
            {renderStepContent()}
          </div>

          {/* Bottom wizard navigation bar: Geri / İleri */}
          <div className="shrink-0 px-4 py-2.5 sm:px-6 bg-surface border-t border-border flex items-center justify-between gap-3">
            <Button
              kind="secondary"
              onClick={prevStep}
              disabled={isFirst}
              disabledReason="İlk adım"
              icon={<ChevronLeft className="w-4 h-4" />}
            >
              <span>{t('setup.nav.prevBtn')}</span>
            </Button>

            <span className="text-meta font-medium text-fg-muted tabular-nums">
              {t('setup.nav.stepIndicator', {
                current: currentIndex + 1,
                total: SETUP_STEPS.length,
              })}
            </span>

            <Button
              kind="primary"
              onClick={nextStep}
              disabled={isLast}
              disabledReason="Son adım"
            >
              <span>{t('setup.nav.nextBtn')}</span>
              <ChevronRight className="w-4 h-4" />
            </Button>
          </div>
        </div>
      </div>
    </div>
  )
}
