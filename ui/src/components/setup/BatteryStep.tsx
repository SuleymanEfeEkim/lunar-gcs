import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { BatteryCharging, Check, Loader2, Zap } from 'lucide-react'
import { useConnection } from '@/store/connection'
import { useParamsStore } from '@/store/params'
import { useSetupStore } from '@/store/setup'

export function BatteryStep() {
  const { t } = useTranslation()
  const telemetry = useConnection((s) => s.telemetry)
  const markStepCompleted = useSetupStore((s) => s.markStepCompleted)

  const params = useParamsStore((s) => s.params)
  const isWriting = useParamsStore((s) => s.isWriting)
  const writeParam = useParamsStore((s) => s.writeParam)

  const battMonitorParam = params.find((p) => p.name === 'BATT_MONITOR')
  const battCapacityParam = params.find((p) => p.name === 'BATT_CAPACITY')
  const battVoltMultParam = params.find((p) => p.name === 'BATT_VOLT_MULT')
  const battAmpPerVltParam = params.find((p) => p.name === 'BATT_AMP_PERVLT')

  const [monitorOverride, setMonitorOverride] = useState<number | null>(null)
  const [capacityOverride, setCapacityOverride] = useState<number | null>(null)
  const [voltMultOverride, setVoltMultOverride] = useState<number | null>(null)
  const [ampPerVltOverride, setAmpPerVltOverride] = useState<number | null>(null)

  const monitor = monitorOverride ?? (battMonitorParam?.value != null ? Math.round(battMonitorParam.value) : 4)
  const capacity = capacityOverride ?? (battCapacityParam?.value != null ? Math.round(battCapacityParam.value) : 5000)
  const voltMult = voltMultOverride ?? (battVoltMultParam?.value != null ? Number(battVoltMultParam.value.toFixed(4)) : 10.1)
  const ampPerVlt = ampPerVltOverride ?? (battAmpPerVltParam?.value != null ? Number(battAmpPerVltParam.value.toFixed(4)) : 18.0)

  const [measuredInput, setMeasuredInput] = useState<string>('')
  const [saving, setSaving] = useState(false)
  const [saveSuccess, setSaveSuccess] = useState(false)

  // Calibration calculator helper
  const handleCalculateMult = () => {
    const measured = parseFloat(measuredInput)
    const currentV = telemetry?.batteryVoltageV
    if (!isNaN(measured) && measured > 0 && currentV && currentV > 0 && voltMult > 0) {
      const newMult = (voltMult * measured) / currentV
      setVoltMultOverride(Number(newMult.toFixed(4)))
    }
  }

  const handleSave = async () => {
    setSaving(true)
    setSaveSuccess(false)

    useParamsStore.getState().setDraftValue('BATT_MONITOR', monitor)
    useParamsStore.getState().setDraftValue('BATT_CAPACITY', capacity)
    useParamsStore.getState().setDraftValue('BATT_VOLT_MULT', voltMult)
    useParamsStore.getState().setDraftValue('BATT_AMP_PERVLT', ampPerVlt)

    await writeParam('BATT_MONITOR', true)
    await writeParam('BATT_CAPACITY', true)
    await writeParam('BATT_VOLT_MULT', true)
    await writeParam('BATT_AMP_PERVLT', true)

    setSaving(false)
    setSaveSuccess(true)
    markStepCompleted('battery', true)
    setTimeout(() => setSaveSuccess(false), 3000)
  }

  return (
    <div className="space-y-6 max-w-3xl">
      <div>
        <h3 className="text-xl font-bold text-fg">{t('setup.steps.battery.title')}</h3>
        <p className="text-sm text-fg-muted mt-1">{t('setup.steps.battery.desc')}</p>
      </div>

      {/* Live Readout Card */}
      <div className="p-5 bg-panel rounded-xl border border-border space-y-4">
        <h4 className="text-sm font-bold text-fg flex items-center gap-2">
          <Zap className="w-4 h-4 text-amber-500" />
          <span>{t('setup.battery.liveReadings')}</span>
        </h4>

        <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
          <div className="p-3 bg-surface rounded-lg border border-border">
            <span className="text-xs text-fg-muted block">Gerilim (Voltage)</span>
            <span className="text-lg font-mono font-bold text-fg">
              {telemetry?.batteryVoltageV != null
                ? `${telemetry.batteryVoltageV.toFixed(2)} V`
                : t('common.noData')}
            </span>
          </div>

          <div className="p-3 bg-surface rounded-lg border border-border">
            <span className="text-xs text-fg-muted block">Akım (Current)</span>
            <span className="text-lg font-mono font-bold text-fg">
              {telemetry?.batteryCurrentA != null
                ? `${telemetry.batteryCurrentA.toFixed(2)} A`
                : t('common.noData')}
            </span>
          </div>

          <div className="p-3 bg-surface rounded-lg border border-border">
            <span className="text-xs text-fg-muted block">Kalan (Remaining)</span>
            <span className="text-lg font-mono font-bold text-fg">
              {telemetry?.batteryRemainingPct != null
                ? `%${telemetry.batteryRemainingPct}`
                : t('common.noData')}
            </span>
          </div>
        </div>
      </div>

      {/* Configuration Inputs */}
      <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
        {/* BATT_MONITOR */}
        <div className="p-4 bg-surface rounded-xl border border-border space-y-2">
          <label htmlFor="batt-monitor-select" className="text-xs font-semibold text-fg block">
            {t('setup.battery.monitorLabel')}
          </label>
          <select
            id="batt-monitor-select"
            value={monitor}
            onChange={(e) => setMonitorOverride(Number(e.target.value))}
            className="w-full min-h-[44px] px-3 py-2 bg-panel text-fg rounded-lg border border-border text-sm"
          >
            <option value={0}>0: Devre Dışı (Disabled)</option>
            <option value={3}>3: Yalnızca Gerilim (Voltage Only)</option>
            <option value={4}>4: Gerilim ve Akım (Voltage & Current)</option>
          </select>
        </div>

        {/* BATT_CAPACITY */}
        <div className="p-4 bg-surface rounded-xl border border-border space-y-2">
          <label htmlFor="batt-capacity-input" className="text-xs font-semibold text-fg block">
            {t('setup.battery.capacityLabel')}
          </label>
          <input
            id="batt-capacity-input"
            type="number"
            min={100}
            max={100000}
            step={100}
            value={capacity}
            onChange={(e) => setCapacityOverride(Number(e.target.value))}
            className="w-full min-h-[44px] px-3 py-2 bg-panel text-fg rounded-lg border border-border text-sm font-mono"
          />
        </div>

        {/* BATT_VOLT_MULT */}
        <div className="p-4 bg-surface rounded-xl border border-border space-y-2">
          <label htmlFor="batt-volt-mult-input" className="text-xs font-semibold text-fg block">
            {t('setup.battery.voltMultLabel')}
          </label>
          <input
            id="batt-volt-mult-input"
            type="number"
            step="0.01"
            value={voltMult}
            onChange={(e) => setVoltMultOverride(parseFloat(e.target.value) || 0)}
            className="w-full min-h-[44px] px-3 py-2 bg-panel text-fg rounded-lg border border-border text-sm font-mono"
          />
        </div>

        {/* BATT_AMP_PERVLT */}
        <div className="p-4 bg-surface rounded-xl border border-border space-y-2">
          <label htmlFor="batt-amp-pervlt-input" className="text-xs font-semibold text-fg block">
            {t('setup.battery.ampPerVoltLabel')}
          </label>
          <input
            id="batt-amp-pervlt-input"
            type="number"
            step="0.01"
            value={ampPerVlt}
            onChange={(e) => setAmpPerVltOverride(parseFloat(e.target.value) || 0)}
            className="w-full min-h-[44px] px-3 py-2 bg-panel text-fg rounded-lg border border-border text-sm font-mono"
          />
        </div>
      </div>

      {/* Voltage Calibration Calculator */}
      <div className="p-4 bg-panel rounded-xl border border-border space-y-3">
        <h4 className="text-sm font-bold text-fg flex items-center gap-2">
          <BatteryCharging className="w-4 h-4 text-primary" />
          <span>{t('setup.battery.calibHelperTitle')}</span>
        </h4>
        <div className="flex flex-col sm:flex-row items-center gap-3">
          <input
            type="number"
            step="0.01"
            placeholder={t('setup.battery.actualVoltInput')}
            value={measuredInput}
            onChange={(e) => setMeasuredInput(e.target.value)}
            className="w-full sm:flex-1 min-h-[44px] px-3 py-2 bg-surface text-fg rounded-lg border border-border text-sm font-mono"
          />
          <button
            type="button"
            onClick={handleCalculateMult}
            disabled={!measuredInput || !telemetry?.batteryVoltageV}
            className="w-full sm:w-auto min-h-[44px] px-4 py-2 bg-surface hover:bg-surface-hover text-fg font-medium rounded-lg border border-border transition-colors text-xs font-semibold disabled:opacity-50"
          >
            {t('setup.battery.calcBtn')}
          </button>
        </div>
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
              <span>{t('setup.battery.saving')}</span>
            </>
          ) : saveSuccess ? (
            <>
              <Check className="w-4 h-4 text-emerald-300" />
              <span>{t('setup.battery.saved')}</span>
            </>
          ) : (
            <span>{t('setup.battery.saveBtn')}</span>
          )}
        </button>

        {saveSuccess && (
          <span className="text-xs font-semibold text-emerald-600 flex items-center gap-1.5">
            <Check className="w-4 h-4" />
            <span>{t('setup.battery.saved')}</span>
          </span>
        )}
      </div>
    </div>
  )
}
