import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { AlertCircle, AlertTriangle, CheckCircle2, Play } from 'lucide-react'
import { Button } from '@/components/ui/Button'
import { ConfirmDialog } from '@/components/fly/ConfirmDialog'
import { useConnection } from '@/store/connection'
import { useSetupStore } from '@/store/setup'
import { cn } from '@/lib/utils'

export function MotorTestStep() {
  const { t } = useTranslation()
  const armed = useConnection((s) => s.telemetry?.armed ?? false)

  const motorTestMotor = useSetupStore((s) => s.motorTestMotor)
  const motorTestThrottlePct = useSetupStore((s) => s.motorTestThrottlePct)
  const motorTestDurationS = useSetupStore((s) => s.motorTestDurationS)
  const motorTestStatus = useSetupStore((s) => s.motorTestStatus)
  const motorTestMessage = useSetupStore((s) => s.motorTestMessage)

  const setMotorTestParams = useSetupStore((s) => s.setMotorTestParams)
  const runMotorTest = useSetupStore((s) => s.runMotorTest)

  const [confirmOpen, setConfirmOpen] = useState(false)
  const isRunning = motorTestStatus === 'running'

  // Safety caps: max 20% throttle, max 5 seconds
  const handleThrottleChange = (val: number) => {
    const capped = Math.min(20, Math.max(1, val))
    setMotorTestParams(motorTestMotor, capped, motorTestDurationS)
  }

  const handleDurationChange = (val: number) => {
    const capped = Math.min(5, Math.max(1, val))
    setMotorTestParams(motorTestMotor, motorTestThrottlePct, capped)
  }

  const handleMotorChange = (m: number) => {
    setMotorTestParams(m, motorTestThrottlePct, motorTestDurationS)
  }

  const handleStartTest = () => {
    if (armed) return
    setConfirmOpen(true)
  }

  const handleExecuteTest = async () => {
    setConfirmOpen(false)
    await runMotorTest(motorTestMotor, motorTestThrottlePct, motorTestDurationS)
  }

  return (
    <div className="space-y-6 max-w-3xl">
      <div>
        <h3 className="text-base font-semibold text-fg">{t('setup.steps.motorTest.title')}</h3>
        <p className="text-sm text-fg-muted mt-1">{t('setup.steps.motorTest.desc')}</p>
      </div>

      {/* Mandatory Propeller Warning Banner */}
      <div
        role="alert"
        className="p-3.5 rounded-ctl bg-danger-bg border border-danger/30 text-danger flex items-start gap-3"
      >
        <AlertTriangle className="w-4 h-4 text-danger shrink-0 mt-0.5" />
        <div className="space-y-1">
          <h4 className="text-sm font-bold uppercase tracking-wide">
            {t('setup.motorTest.warningPropellers')}
          </h4>
        </div>
      </div>

      {/* Armed check refusal banner */}
      {armed && (
        <div className="p-3.5 rounded-ctl bg-warn-bg border border-warn/30 text-warn flex items-center gap-2.5">
          <AlertCircle className="w-4 h-4 text-warn shrink-0" />
          <span className="text-xs font-semibold">{t('setup.motorTest.armedRefusal')}</span>
        </div>
      )}

      {/* Result feedback */}
      {motorTestStatus === 'success' && (
        <div className="p-3.5 rounded-ctl bg-ok-bg border border-ok/30 text-ok flex items-center gap-2.5">
          <CheckCircle2 className="w-4 h-4 text-ok shrink-0" />
          <span className="text-xs font-semibold">{motorTestMessage}</span>
        </div>
      )}

      {motorTestStatus === 'failed' && (
        <div className="p-3.5 rounded-ctl bg-danger-bg border border-danger/30 text-danger flex items-center gap-2.5">
          <AlertCircle className="w-4 h-4 text-danger shrink-0" />
          <span className="text-xs font-semibold">{motorTestMessage}</span>
        </div>
      )}

      {/* Motor Selection Grid */}
      <div className="p-4 bg-surface rounded-ctl border border-border space-y-3">
        <label className="label-caps text-fg-muted block">
          {t('setup.motorTest.motorLabel')}
        </label>
        <div className="grid grid-cols-4 sm:grid-cols-8 gap-2">
          {[1, 2, 3, 4, 5, 6, 7, 8].map((m) => (
            <button
              key={m}
              type="button"
              onClick={() => handleMotorChange(m)}
              className={cn(
                'min-h-touch rounded-ctl font-semibold text-sm border transition-colors flex flex-col items-center justify-center p-2 cursor-pointer',
                motorTestMotor === m
                  ? 'bg-info-bg text-info border-info ring-1 ring-info'
                  : 'bg-surface-2 border-border text-fg hover:bg-surface',
              )}
            >
              <span className="text-xs opacity-75 font-mono">M</span>
              <span className="font-mono">{m}</span>
            </button>
          ))}
        </div>
      </div>

      {/* Sliders Card */}
      <div className="p-4 bg-surface rounded-ctl border border-border space-y-5">
        {/* Throttle Slider (Capped at 20%) */}
        <div className="space-y-1.5">
          <div className="flex items-center justify-between text-sm">
            <span className="font-semibold text-fg">
              {t('setup.motorTest.throttleLabel')}
            </span>
            <span className="font-mono font-semibold tabular-nums text-info text-base">
              %{motorTestThrottlePct}
            </span>
          </div>
          <input
            type="range"
            min={1}
            max={20}
            step={1}
            value={motorTestThrottlePct}
            onChange={(e) => handleThrottleChange(Number(e.target.value))}
            className="w-full h-2 bg-surface-2 rounded-ctl border border-border cursor-pointer accent-info"
          />
          <p className="text-[11px] text-fg-muted">
            {t('setup.motorTest.throttleMaxNotice')}
          </p>
        </div>

        {/* Duration Slider (Capped at 5s) */}
        <div className="space-y-1.5">
          <div className="flex items-center justify-between text-sm">
            <span className="font-semibold text-fg">
              {t('setup.motorTest.durationLabel')}
            </span>
            <span className="font-mono font-semibold tabular-nums text-info text-base">
              {motorTestDurationS} sn
            </span>
          </div>
          <input
            type="range"
            min={1}
            max={5}
            step={1}
            value={motorTestDurationS}
            onChange={(e) => handleDurationChange(Number(e.target.value))}
            className="w-full h-2 bg-surface-2 rounded-ctl border border-border cursor-pointer accent-info"
          />
          <p className="text-[11px] text-fg-muted">
            {t('setup.motorTest.durationMaxNotice')}
          </p>
        </div>
      </div>

      {/* Test Launch Button */}
      <div className="pt-1">
        <Button
          type="button"
          kind="risky"
          onClick={handleStartTest}
          disabled={isRunning || armed}
          disabledReason={armed ? t('setup.motorTest.armedRefusal') : undefined}
          icon={<Play className="w-4 h-4 fill-current" />}
        >
          {t('setup.motorTest.testBtn')} (M{motorTestMotor} - %{motorTestThrottlePct})
        </Button>
      </div>

      {/* ConfirmDialog with Slide to Confirm and Propeller Warning */}
      <ConfirmDialog
        open={confirmOpen}
        onClose={() => setConfirmOpen(false)}
        onConfirm={handleExecuteTest}
        title={t('setup.motorTest.confirmTitle')}
        consequence={t('setup.motorTest.confirmConsequence', {
          motor: motorTestMotor,
          throttle: motorTestThrottlePct,
          duration: motorTestDurationS,
        })}
        propellerWarning={true}
        requireSlide={true}
      />
    </div>
  )
}
