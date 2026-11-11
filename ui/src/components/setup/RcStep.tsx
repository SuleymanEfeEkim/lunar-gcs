import { useState, useEffect } from 'react'
import { useTranslation } from 'react-i18next'
import { Check, Loader2, Radio, Sliders } from 'lucide-react'
import { useSetupStore } from '@/store/setup'
import { useParamsStore } from '@/store/params'
import { cn } from '@/lib/utils'

export function RcStep() {
  const { t } = useTranslation()

  const rcChannels = useSetupStore((s) => s.rcChannels)
  const rcRssi = useSetupStore((s) => s.rcRssi)
  const rcIsCalibrating = useSetupStore((s) => s.rcIsCalibrating)
  const rcMin = useSetupStore((s) => s.rcMin)
  const rcMax = useSetupStore((s) => s.rcMax)
  const rcTrim = useSetupStore((s) => s.rcTrim)

  const setRcStreamActive = useSetupStore((s) => s.setRcStreamActive)
  const startRcCalibration = useSetupStore((s) => s.startRcCalibration)
  const saveRcTrimSticks = useSetupStore((s) => s.saveRcTrimSticks)
  const stopRcCalibration = useSetupStore((s) => s.stopRcCalibration)
  const markStepCompleted = useSetupStore((s) => s.markStepCompleted)

  const params = useParamsStore((s) => s.params)
  const isWriting = useParamsStore((s) => s.isWriting)
  const writeParam = useParamsStore((s) => s.writeParam)

  const [savingParams, setSavingParams] = useState(false)
  const [saveSuccess, setSaveSuccess] = useState(false)

  // Stream RC channels when active on this screen
  useEffect(() => {
    void setRcStreamActive(true)
    return () => {
      void setRcStreamActive(false)
    }
  }, [setRcStreamActive])

  // RCMAP parameter reading
  const rcmapRoll = Math.round(params.find((p) => p.name === 'RCMAP_ROLL')?.value ?? 1)
  const rcmapPitch = Math.round(params.find((p) => p.name === 'RCMAP_PITCH')?.value ?? 2)
  const rcmapThrottle = Math.round(params.find((p) => p.name === 'RCMAP_THROTTLE')?.value ?? 3)
  const rcmapYaw = Math.round(params.find((p) => p.name === 'RCMAP_YAW')?.value ?? 4)

  const [mapRollOverride, setMapRollOverride] = useState<number | null>(null)
  const [mapPitchOverride, setMapPitchOverride] = useState<number | null>(null)
  const [mapThrottleOverride, setMapThrottleOverride] = useState<number | null>(null)
  const [mapYawOverride, setMapYawOverride] = useState<number | null>(null)

  const mapRoll = mapRollOverride ?? rcmapRoll
  const mapPitch = mapPitchOverride ?? rcmapPitch
  const mapThrottle = mapThrottleOverride ?? rcmapThrottle
  const mapYaw = mapYawOverride ?? rcmapYaw

  // Reversed states for ch 1..8
  const [reversedOverrides, setReversedOverrides] = useState<Record<number, boolean>>({})

  const isChannelReversed = (ch: number) => {
    if (reversedOverrides[ch] !== undefined) return reversedOverrides[ch]
    const val = params.find((p) => p.name === `RC${ch}_REVERSED`)?.value
    return val != null ? Math.round(val) === 1 : false
  }

  const toggleReverse = (ch: number) => {
    setReversedOverrides((prev) => ({ ...prev, [ch]: !isChannelReversed(ch) }))
  }

  // Save all RC parameters
  const handleSaveRcParams = async () => {
    setSavingParams(true)
    setSaveSuccess(false)

    // Draft RCMAP
    useParamsStore.getState().setDraftValue('RCMAP_ROLL', mapRoll)
    useParamsStore.getState().setDraftValue('RCMAP_PITCH', mapPitch)
    useParamsStore.getState().setDraftValue('RCMAP_THROTTLE', mapThrottle)
    useParamsStore.getState().setDraftValue('RCMAP_YAW', mapYaw)

    await writeParam('RCMAP_ROLL', true)
    await writeParam('RCMAP_PITCH', true)
    await writeParam('RCMAP_THROTTLE', true)
    await writeParam('RCMAP_YAW', true)

    // Draft reversed
    for (let ch = 1; ch <= 8; ch++) {
      const isRev = isChannelReversed(ch) ? 1 : 0
      useParamsStore.getState().setDraftValue(`RC${ch}_REVERSED`, isRev)
      await writeParam(`RC${ch}_REVERSED`, true)
    }

    // Draft MIN / MAX / TRIM for channels 1..8
    for (let ch = 1; ch <= 8; ch++) {
      const i = ch - 1
      if (rcMin[i] && rcMin[i] !== 1500) {
        useParamsStore.getState().setDraftValue(`RC${ch}_MIN`, rcMin[i])
        await writeParam(`RC${ch}_MIN`, true)
      }
      if (rcMax[i] && rcMax[i] !== 1500) {
        useParamsStore.getState().setDraftValue(`RC${ch}_MAX`, rcMax[i])
        await writeParam(`RC${ch}_MAX`, true)
      }
      if (rcTrim[i] && rcTrim[i] !== 1500) {
        useParamsStore.getState().setDraftValue(`RC${ch}_TRIM`, rcTrim[i])
        await writeParam(`RC${ch}_TRIM`, true)
      }
    }

    setSavingParams(false)
    setSaveSuccess(true)
    markStepCompleted('rc', true)
    setTimeout(() => setSaveSuccess(false), 3000)
  }

  // Channels to display: 1 to 8
  const displayChannels = [0, 1, 2, 3, 4, 5, 6, 7]
  const hasLiveSignal = rcChannels.some((pwm) => pwm > 0 && pwm !== 1500) || rcRssi > 0

  return (
    <div className="space-y-6 max-w-4xl">
      <div>
        <h3 className="text-xl font-bold text-fg">{t('setup.steps.rc.title')}</h3>
        <p className="text-sm text-fg-muted mt-1">{t('setup.steps.rc.desc')}</p>
      </div>

      {/* Stick Calibration Controls Bar */}
      <div className="p-5 bg-panel rounded-xl border border-border space-y-4">
        <div className="flex flex-col sm:flex-row items-start sm:items-center justify-between gap-4">
          <div className="space-y-1">
            <h4 className="text-sm font-bold text-fg flex items-center gap-2">
              <Radio className="w-4 h-4 text-primary" />
              <span>{t('setup.rc.calTitle')}</span>
            </h4>
            <p className="text-xs text-fg-muted max-w-xl">
              {t('setup.rc.calDesc')}
            </p>
          </div>

          <div className="flex flex-wrap items-center gap-2.5">
            {!rcIsCalibrating ? (
              <button
                type="button"
                onClick={() => void startRcCalibration()}
                className="min-h-[44px] px-5 py-2.5 bg-primary text-primary-fg font-semibold rounded-lg hover:bg-primary-hover active:scale-[0.98] transition-all flex items-center gap-2 shadow-sm text-sm"
              >
                <Sliders className="w-4 h-4" />
                <span>{t('setup.rc.startCalBtn')}</span>
              </button>
            ) : (
              <>
                <button
                  type="button"
                  onClick={() => void saveRcTrimSticks()}
                  className="min-h-[44px] px-4 py-2 bg-blue-600 text-white font-semibold rounded-lg hover:bg-blue-700 active:scale-[0.98] transition-all text-xs"
                >
                  {t('setup.rc.saveTrimBtn')}
                </button>
                <button
                  type="button"
                  onClick={() => void stopRcCalibration()}
                  className="min-h-[44px] px-5 py-2.5 bg-emerald-600 text-white font-bold rounded-lg hover:bg-emerald-700 active:scale-[0.98] transition-all flex items-center gap-2 shadow-sm text-sm"
                >
                  <Check className="w-4 h-4" />
                  <span>{t('setup.rc.stopCalBtn')}</span>
                </button>
              </>
            )}
          </div>
        </div>

        {!hasLiveSignal && (
          <div className="p-3 rounded-lg bg-surface border border-border/80 text-xs text-amber-700 dark:text-amber-300 flex items-center gap-2">
            <span>⚠️</span>
            <span>{t('setup.rc.noSignal')}</span>
          </div>
        )}
      </div>

      {/* Live Channel Bars */}
      <div className="p-5 bg-surface rounded-xl border border-border space-y-4">
        <div className="flex items-center justify-between">
          <h4 className="text-sm font-bold text-fg">{t('setup.rc.channelsTitle')}</h4>
          {rcRssi > 0 && (
            <span className="text-xs font-semibold text-fg-muted">
              RSSI: %{rcRssi}
            </span>
          )}
        </div>

        <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
          {displayChannels.map((i) => {
            const chNum = i + 1
            const pwm = rcChannels[i] ?? 0
            const min = rcMin[i] ?? 1000
            const max = rcMax[i] ?? 2000
            const trim = rcTrim[i] ?? 1500
            const reversed = isChannelReversed(chNum)

            // Normalize pwm between 900 and 2100 for display percentage
            const pct = Math.min(100, Math.max(0, ((pwm - 900) / (2100 - 900)) * 100))
            const trimPct = Math.min(100, Math.max(0, ((trim - 900) / (2100 - 900)) * 100))

            return (
              <div
                key={chNum}
                className="p-3 bg-panel rounded-lg border border-border space-y-1.5"
              >
                <div className="flex items-center justify-between text-xs">
                  <div className="flex items-center gap-2">
                    <span className="font-bold text-fg">CH{chNum}</span>
                    {reversed && (
                      <span className="text-[10px] font-bold px-1.5 py-0.5 rounded bg-red-100 dark:bg-red-950/40 text-red-700 dark:text-red-300">
                        REV
                      </span>
                    )}
                  </div>
                  <div className="font-mono text-xs font-semibold text-fg">
                    {pwm > 0 ? `${pwm} µs` : t('common.noData')}
                  </div>
                </div>

                {/* Bar representation */}
                <div className="relative w-full h-5 bg-surface-2 rounded overflow-hidden border border-border/60">
                  {/* Trim marker pip */}
                  <div
                    className="absolute top-0 bottom-0 w-0.5 bg-fg-muted/60 z-10"
                    style={{ left: `${trimPct}%` }}
                    title={`Trim: ${trim}`}
                  />
                  {/* Live PWM bar fill */}
                  <div
                    className={cn(
                      'h-full transition-all duration-75',
                      rcIsCalibrating ? 'bg-amber-500' : 'bg-primary',
                    )}
                    style={{ width: `${pct}%` }}
                  />
                </div>

                {/* Min / Max / Trim info */}
                <div className="flex items-center justify-between text-[11px] text-fg-muted font-mono pt-0.5">
                  <span>
                    {t('setup.rc.min')}: {min}
                  </span>
                  <span>
                    {t('setup.rc.trim')}: {trim}
                  </span>
                  <span>
                    {t('setup.rc.max')}: {max}
                  </span>
                </div>
              </div>
            )
          })}
        </div>
      </div>

      {/* RCMAP & Reversing Configuration */}
      <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
        {/* RCMAP Selection */}
        <div className="p-5 bg-surface rounded-xl border border-border space-y-3">
          <h4 className="text-sm font-bold text-fg">{t('setup.rc.mappingTitle')}</h4>
          <div className="space-y-2 text-xs">
            {/* Roll */}
            <div className="flex items-center justify-between gap-3">
              <span className="font-medium text-fg">{t('setup.rc.roll')}</span>
              <select
                value={mapRoll}
                onChange={(e) => setMapRollOverride(Number(e.target.value))}
                className="min-h-[44px] px-3 py-1.5 bg-panel text-fg rounded-md border border-border"
              >
                {[1, 2, 3, 4, 5, 6, 7, 8].map((c) => (
                  <option key={c} value={c}>
                    {t('setup.rc.channelOption', { num: c })}
                  </option>
                ))}
              </select>
            </div>

            {/* Pitch */}
            <div className="flex items-center justify-between gap-3">
              <span className="font-medium text-fg">{t('setup.rc.pitch')}</span>
              <select
                value={mapPitch}
                onChange={(e) => setMapPitchOverride(Number(e.target.value))}
                className="min-h-[44px] px-3 py-1.5 bg-panel text-fg rounded-md border border-border"
              >
                {[1, 2, 3, 4, 5, 6, 7, 8].map((c) => (
                  <option key={c} value={c}>
                    {t('setup.rc.channelOption', { num: c })}
                  </option>
                ))}
              </select>
            </div>

            {/* Throttle */}
            <div className="flex items-center justify-between gap-3">
              <span className="font-medium text-fg">{t('setup.rc.throttle')}</span>
              <select
                value={mapThrottle}
                onChange={(e) => setMapThrottleOverride(Number(e.target.value))}
                className="min-h-[44px] px-3 py-1.5 bg-panel text-fg rounded-md border border-border"
              >
                {[1, 2, 3, 4, 5, 6, 7, 8].map((c) => (
                  <option key={c} value={c}>
                    {t('setup.rc.channelOption', { num: c })}
                  </option>
                ))}
              </select>
            </div>

            {/* Yaw */}
            <div className="flex items-center justify-between gap-3">
              <span className="font-medium text-fg">{t('setup.rc.yaw')}</span>
              <select
                value={mapYaw}
                onChange={(e) => setMapYawOverride(Number(e.target.value))}
                className="min-h-[44px] px-3 py-1.5 bg-panel text-fg rounded-md border border-border"
              >
                {[1, 2, 3, 4, 5, 6, 7, 8].map((c) => (
                  <option key={c} value={c}>
                    {t('setup.rc.channelOption', { num: c })}
                  </option>
                ))}
              </select>
            </div>
          </div>
        </div>

        {/* RCx_REVERSED Toggles */}
        <div className="p-5 bg-surface rounded-xl border border-border space-y-3">
          <h4 className="text-sm font-bold text-fg">{t('setup.rc.reverseTitle')}</h4>
          <div className="grid grid-cols-2 gap-2 text-xs">
            {[1, 2, 3, 4, 5, 6, 7, 8].map((ch) => {
              const isRev = isChannelReversed(ch)
              return (
                <button
                  key={ch}
                  type="button"
                  onClick={() => toggleReverse(ch)}
                  className={cn(
                    'min-h-[44px] px-3 py-2 rounded-lg border font-medium flex items-center justify-between transition-colors',
                    isRev
                      ? 'bg-red-50 dark:bg-red-950/30 border-red-500 text-red-700 dark:text-red-300 font-bold'
                      : 'bg-panel border-border text-fg hover:bg-surface-hover',
                  )}
                >
                  <span>{t('setup.rc.channel', { num: ch })}</span>
                  <span className="text-[11px] opacity-80">
                    {isRev ? t('setup.rc.reversed') : t('setup.rc.normal')}
                  </span>
                </button>
              )
            })}
          </div>
        </div>
      </div>

      {/* Save Button */}
      <div className="flex items-center gap-3">
        <button
          type="button"
          onClick={() => void handleSaveRcParams()}
          disabled={savingParams || isWriting}
          className="min-h-[44px] px-6 py-2.5 bg-primary text-primary-fg font-semibold rounded-lg hover:bg-primary-hover active:scale-[0.98] transition-all flex items-center gap-2 disabled:opacity-50 text-sm shadow-sm"
        >
          {savingParams || isWriting ? (
            <>
              <Loader2 className="w-4 h-4 animate-spin" />
              <span>{t('setup.rc.saving')}</span>
            </>
          ) : saveSuccess ? (
            <>
              <Check className="w-4 h-4 text-emerald-300" />
              <span>{t('setup.rc.saved')}</span>
            </>
          ) : (
            <span>{t('setup.rc.saveParamsBtn')}</span>
          )}
        </button>

        {saveSuccess && (
          <span className="text-xs font-semibold text-emerald-600 flex items-center gap-1.5">
            <Check className="w-4 h-4" />
            <span>{t('setup.rc.saved')}</span>
          </span>
        )}
      </div>
    </div>
  )
}
