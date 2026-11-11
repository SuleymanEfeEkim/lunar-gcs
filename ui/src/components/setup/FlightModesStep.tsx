import { useState, useEffect } from 'react'
import { useTranslation } from 'react-i18next'
import { Check, Compass, Loader2 } from 'lucide-react'
import { computeActiveSlot, useSetupStore } from '@/store/setup'
import { useParamsStore } from '@/store/params'
import { cn } from '@/lib/utils'

const COPTER_MODES = [
  { id: 0, label: 'Stabilize' },
  { id: 1, label: 'Acro' },
  { id: 2, label: 'AltHold' },
  { id: 3, label: 'Auto' },
  { id: 4, label: 'Guided' },
  { id: 5, label: 'Loiter' },
  { id: 6, label: 'RTL' },
  { id: 7, label: 'Circle' },
  { id: 9, label: 'Land' },
  { id: 11, label: 'Drift' },
  { id: 13, label: 'Sport' },
  { id: 14, label: 'Flip' },
  { id: 15, label: 'AutoTune' },
  { id: 16, label: 'PosHold' },
  { id: 17, label: 'Brake' },
  { id: 18, label: 'Throw' },
  { id: 20, label: 'Guided_NoGPS' },
  { id: 21, label: 'Smart_RTL' },
  { id: 25, label: 'Follow' },
]

const PWM_RANGES = [
  { min: 0, max: 1230 },
  { min: 1231, max: 1360 },
  { min: 1361, max: 1490 },
  { min: 1491, max: 1620 },
  { min: 1621, max: 1749 },
  { min: 1750, max: 2100 },
]

export function FlightModesStep() {
  const { t } = useTranslation()
  const rcChannels = useSetupStore((s) => s.rcChannels)
  const setRcStreamActive = useSetupStore((s) => s.setRcStreamActive)
  const markStepCompleted = useSetupStore((s) => s.markStepCompleted)

  const params = useParamsStore((s) => s.params)
  const isWriting = useParamsStore((s) => s.isWriting)
  const writeParam = useParamsStore((s) => s.writeParam)

  // Stream RC so active mode updates dynamically
  useEffect(() => {
    void setRcStreamActive(true)
    return () => {
      void setRcStreamActive(false)
    }
  }, [setRcStreamActive])

  const fltmodeChParam = params.find((p) => p.name === 'FLTMODE_CH')
  const [fltmodeChOverride, setFltmodeChOverride] = useState<number | null>(null)
  const fltmodeCh = fltmodeChOverride ?? (fltmodeChParam?.value != null ? Math.round(fltmodeChParam.value) : 5)

  const [modeOverrides, setModeOverrides] = useState<Record<number, number>>({})
  const getSlotMode = (slot: number) => {
    if (modeOverrides[slot] !== undefined) return modeOverrides[slot]
    const p = params.find((item) => item.name === `FLTMODE${slot}`)
    if (p?.value != null) return Math.round(p.value)
    return slot === 1 ? 0 : slot === 2 ? 2 : slot === 3 ? 5 : slot === 4 ? 3 : slot === 5 ? 6 : 9
  }

  const [saving, setSaving] = useState(false)
  const [saveSuccess, setSaveSuccess] = useState(false)

  // Calculate live mode channel PWM and active slot
  const chIdx = Math.max(0, Math.min(15, fltmodeCh - 1))
  const currentPwm = rcChannels[chIdx] ?? 0
  const activeSlot = computeActiveSlot(currentPwm)

  const handleSave = async () => {
    setSaving(true)
    setSaveSuccess(false)

    useParamsStore.getState().setDraftValue('FLTMODE_CH', fltmodeCh)
    await writeParam('FLTMODE_CH', true)

    for (let slot = 1; slot <= 6; slot++) {
      const modeVal = getSlotMode(slot)
      useParamsStore.getState().setDraftValue(`FLTMODE${slot}`, modeVal)
      await writeParam(`FLTMODE${slot}`, true)
    }

    setSaving(false)
    setSaveSuccess(true)
    markStepCompleted('flightModes', true)
    setTimeout(() => setSaveSuccess(false), 3000)
  }

  return (
    <div className="space-y-6 max-w-3xl">
      <div>
        <h3 className="text-xl font-bold text-fg">{t('setup.steps.flightModes.title')}</h3>
        <p className="text-sm text-fg-muted mt-1">{t('setup.steps.flightModes.desc')}</p>
      </div>

      {/* Mode Channel Selector */}
      <div className="p-4 bg-panel rounded-xl border border-border flex flex-col sm:flex-row sm:items-center justify-between gap-4">
        <div className="space-y-1">
          <label htmlFor="fltmode-ch-select" className="text-sm font-semibold text-fg block">
            {t('setup.flightModes.channelLabel')}
          </label>
          <div className="text-xs text-fg-muted font-mono">
            {currentPwm > 0
              ? t('setup.flightModes.currentPwm', { pwm: currentPwm })
              : t('setup.rc.noSignal')}
          </div>
        </div>

        <select
          id="fltmode-ch-select"
          value={fltmodeCh}
          onChange={(e) => setFltmodeChOverride(Number(e.target.value))}
          className="min-h-[44px] px-4 py-2 bg-surface text-fg font-medium rounded-lg border border-border focus:ring-2 focus:ring-primary focus:outline-none"
        >
          {[1, 2, 3, 4, 5, 6, 7, 8].map((ch) => (
            <option key={ch} value={ch}>
              {t('setup.rc.channelOption', { num: ch })}
            </option>
          ))}
        </select>
      </div>

      {/* 6 Mode Slots List */}
      <div className="space-y-2.5">
        {[1, 2, 3, 4, 5, 6].map((slot) => {
          const isActive = activeSlot === slot
          const range = PWM_RANGES[slot - 1]
          const currentModeVal = getSlotMode(slot)

          return (
            <div
              key={slot}
              className={cn(
                'p-3.5 rounded-xl border transition-all flex flex-col sm:flex-row sm:items-center justify-between gap-3',
                isActive
                  ? 'bg-blue-50/90 dark:bg-blue-950/40 border-blue-500 ring-2 ring-blue-500 shadow-md'
                  : 'bg-surface border-border',
              )}
            >
              <div className="flex items-center gap-3">
                <div
                  className={cn(
                    'w-8 h-8 rounded-lg flex items-center justify-center text-xs font-bold shrink-0',
                    isActive
                      ? 'bg-blue-600 text-white'
                      : 'bg-panel border border-border text-fg-muted',
                  )}
                >
                  {slot}
                </div>

                <div>
                  <div className="flex items-center gap-2">
                    <span className="text-sm font-bold text-fg">
                      {t('setup.flightModes.slot', { num: slot })}
                    </span>
                    {isActive && (
                      <span className="text-[10px] font-bold px-2 py-0.5 rounded-full bg-blue-600 text-white animate-pulse">
                        {t('setup.flightModes.activeSlot')}
                      </span>
                    )}
                  </div>
                  <span className="text-xs text-fg-muted font-mono">
                    {t('setup.flightModes.pwmRange', { min: range.min, max: range.max })}
                  </span>
                </div>
              </div>

              <select
                aria-label={t('setup.flightModes.slot', { num: slot })}
                value={currentModeVal}
                onChange={(e) => {
                  const val = Number(e.target.value)
                  setModeOverrides((prev) => ({ ...prev, [slot]: val }))
                }}
                className={cn(
                  'min-h-[44px] min-w-[200px] px-3 py-2 rounded-lg border font-semibold text-sm focus:ring-2 focus:ring-primary focus:outline-none',
                  isActive
                    ? 'bg-surface text-blue-900 dark:text-blue-100 border-blue-400'
                    : 'bg-panel text-fg border-border',
                )}
              >
                {COPTER_MODES.map((mode) => (
                  <option key={mode.id} value={mode.id}>
                    {mode.label}
                  </option>
                ))}
              </select>
            </div>
          )
        })}
      </div>

      {/* Save Button */}
      <div className="flex items-center gap-3 pt-2">
        <button
          type="button"
          onClick={() => void handleSave()}
          disabled={saving || isWriting}
          className="min-h-[44px] px-6 py-2.5 bg-primary text-primary-fg font-semibold rounded-lg hover:bg-primary-hover active:scale-[0.98] transition-all flex items-center gap-2 disabled:opacity-50 text-sm shadow-sm"
        >
          {saving || isWriting ? (
            <>
              <Loader2 className="w-4 h-4 animate-spin" />
              <span>{t('setup.flightModes.saving')}</span>
            </>
          ) : saveSuccess ? (
            <>
              <Check className="w-4 h-4 text-emerald-300" />
              <span>{t('setup.flightModes.saved')}</span>
            </>
          ) : (
            <>
              <Compass className="w-4 h-4" />
              <span>{t('setup.flightModes.saveBtn')}</span>
            </>
          )}
        </button>

        {saveSuccess && (
          <span className="text-xs font-semibold text-emerald-600 flex items-center gap-1.5">
            <Check className="w-4 h-4" />
            <span>{t('setup.flightModes.savedMessage')}</span>
          </span>
        )}
      </div>
    </div>
  )
}
