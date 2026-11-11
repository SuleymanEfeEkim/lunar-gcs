import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { AlertCircle, AlertTriangle, CheckCircle2, Loader2, Play } from 'lucide-react'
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
        <h3 className="text-xl font-bold text-fg">{t('setup.steps.motorTest.title')}</h3>
        <p className="text-sm text-fg-muted mt-1">{t('setup.steps.motorTest.desc')}</p>
      </div>

      {/* Mandatory Propeller Warning Banner */}
      <div
        role="alert"
        className="p-4 rounded-xl bg-red-50 dark:bg-red-950/40 border-2 border-red-500 text-red-900 dark:text-red-200 flex items-start gap-3 shadow-sm"
      >
        <AlertTriangle className="w-6 h-6 text-red-600 shrink-0 mt-0.5" />
        <div className="space-y-1">
          <h4 className="text-sm font-black uppercase tracking-wide">
            {t('setup.motorTest.warningPropellers')}
          </h4>
        </div>
      </div>

      {/* Armed check refusal banner */}
      {armed && (
        <div className="p-4 rounded-xl bg-amber-50 dark:bg-amber-950/30 border border-amber-500 text-amber-900 dark:text-amber-200 flex items-center gap-3">
          <AlertCircle className="w-5 h-5 text-amber-600 shrink-0" />
          <span className="text-xs font-bold">{t('setup.motorTest.armedRefusal')}</span>
        </div>
      )}

      {/* Result feedback */}
      {motorTestStatus === 'success' && (
        <div className="p-3.5 rounded-lg bg-emerald-50 dark:bg-emerald-950/30 border border-emerald-500 text-emerald-900 dark:text-emerald-200 flex items-center gap-2.5">
          <CheckCircle2 className="w-5 h-5 text-emerald-600 shrink-0" />
          <span className="text-xs font-semibold">{motorTestMessage}</span>
        </div>
      )}

      {motorTestStatus === 'failed' && (
        <div className="p-3.5 rounded-lg bg-red-50 dark:bg-red-950/30 border border-red-500 text-red-900 dark:text-red-200 flex items-center gap-2.5">
          <AlertCircle className="w-5 h-5 text-red-600 shrink-0" />
          <span className="text-xs font-semibold">{motorTestMessage}</span>
        </div>
      )}

      {/* Motor Selection Grid */}
      <div className="p-5 bg-panel rounded-xl border border-border space-y-4">
        <label className="text-sm font-bold text-fg block">
          {t('setup.motorTest.motorLabel')}
        </label>
        <div className="grid grid-cols-4 sm:grid-cols-8 gap-2">
          {[1, 2, 3, 4, 5, 6, 7, 8].map((m) => (
            <button
              key={m}
              type="button"
              onClick={() => handleMotorChange(m)}
              className={cn(
                'min-h-[44px] rounded-lg font-bold text-sm border transition-all flex flex-col items-center justify-center p-2',
                motorTestMotor === m
                  ? 'bg-primary text-primary-fg border-primary shadow-sm ring-2 ring-primary/40'
                  : 'bg-surface border-border text-fg hover:bg-surface-hover',
              )}
            >
              <span className="text-xs opacity-75">M</span>
              <span>{m}</span>
            </button>
          ))}
        </div>
      </div>

      {/* Sliders Card */}
      <div className="p-5 bg-surface rounded-xl border border-border space-y-6">
        {/* Throttle Slider (Capped at 20%) */}
        <div className="space-y-2">
          <div className="flex items-center justify-between text-sm">
            <span className="font-semibold text-fg">
              {t('setup.motorTest.throttleLabel')}
            </span>
            <span className="font-mono font-bold text-primary text-base">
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
            className="w-full h-2 bg-surface-2 rounded-lg cursor-pointer accent-primary"
          />
          <p className="text-[11px] text-fg-muted">
            {t('setup.motorTest.throttleMaxNotice')}
          </p>
        </div>

        {/* Duration Slider (Capped at 5s) */}
        <div className="space-y-2">
          <div className="flex items-center justify-between text-sm">
            <span className="font-semibold text-fg">
              {t('setup.motorTest.durationLabel')}
            </span>
            <span className="font-mono font-bold text-primary text-base">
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
            className="w-full h-2 bg-surface-2 rounded-lg cursor-pointer accent-primary"
          />
          <p className="text-[11px] text-fg-muted">
            {t('setup.motorTest.durationMaxNotice')}
          </p>
        </div>
      </div>

      {/* Test Launch Button */}
      <div className="pt-2">
        <button
          type="button"
          onClick={handleStartTest}
          disabled={isRunning || armed}
          className="min-h-[44px] px-6 py-3 bg-red-600 text-white font-bold rounded-lg hover:bg-red-700 active:scale-[0.98] transition-all flex items-center gap-2 disabled:opacity-50 text-sm shadow-md cursor-pointer"
        >
          {isRunning ? (
            <>
              <Loader2 className="w-5 h-5 animate-spin" />
              <span>{t('setup.motorTest.running')}</span>
            </>
          ) : (
            <>
              <Play className="w-5 h-5 fill-current" />
              <span>
                {t('setup.motorTest.testBtn')} (M{motorTestMotor} - %{motorTestThrottlePct})
              </span>
            </>
          )}
        </button>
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
