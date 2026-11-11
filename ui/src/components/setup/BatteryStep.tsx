import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { BatteryCharging, Check, Zap } from 'lucide-react'
import { Button } from '@/components/ui/Button'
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
        <h3 className="text-base font-semibold text-fg">{t('setup.steps.battery.title')}</h3>
        <p className="text-sm text-fg-muted mt-1">{t('setup.steps.battery.desc')}</p>
      </div>

      {/* Live Readout Card */}
      <div className="p-4 bg-surface rounded-ctl border border-border space-y-3">
        <h4 className="label-caps text-fg-muted flex items-center gap-1.5">
          <Zap className="w-3.5 h-3.5 text-info" />
          <span>{t('setup.battery.liveReadings')}</span>
        </h4>

        <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
          <div className="p-3 bg-surface-2 rounded-ctl border border-border">
            <span className="text-xs text-fg-muted block">Gerilim (Voltage)</span>
            <span className="text-base font-mono font-semibold tabular-nums text-fg">
              {telemetry?.batteryVoltageV != null
                ? `${telemetry.batteryVoltageV.toFixed(2)} V`
                : t('common.noData')}
            </span>
          </div>

          <div className="p-3 bg-surface-2 rounded-ctl border border-border">
            <span className="text-xs text-fg-muted block">Akım (Current)</span>
            <span className="text-base font-mono font-semibold tabular-nums text-fg">
              {telemetry?.batteryCurrentA != null
                ? `${telemetry.batteryCurrentA.toFixed(2)} A`
                : t('common.noData')}
            </span>
          </div>

          <div className="p-3 bg-surface-2 rounded-ctl border border-border">
            <span className="text-xs text-fg-muted block">Kalan (Remaining)</span>
            <span className="text-base font-mono font-semibold tabular-nums text-fg">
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
        <div className="p-4 bg-surface rounded-ctl border border-border space-y-2">
          <label htmlFor="batt-monitor-select" className="text-xs font-semibold text-fg block">
            {t('setup.battery.monitorLabel')}
          </label>
          <select
            id="batt-monitor-select"
            value={monitor}
            onChange={(e) => setMonitorOverride(Number(e.target.value))}
            className="w-full min-h-[44px] px-3 py-2 bg-surface text-fg rounded-ctl border border-border text-control focus:border-info focus:outline-hidden"
          >
            <option value={0}>0: Devre Dışı (Disabled)</option>
            <option value={3}>3: Yalnızca Gerilim (Voltage Only)</option>
            <option value={4}>4: Gerilim ve Akım (Voltage & Current)</option>
          </select>
        </div>

        {/* BATT_CAPACITY */}
        <div className="p-4 bg-surface rounded-ctl border border-border space-y-2">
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
            className="w-full min-h-[44px] px-3 py-2 bg-surface text-fg rounded-ctl border border-border text-control font-mono focus:border-info focus:outline-hidden"
          />
        </div>

        {/* BATT_VOLT_MULT */}
        <div className="p-4 bg-surface rounded-ctl border border-border space-y-2">
          <label htmlFor="batt-volt-mult-input" className="text-xs font-semibold text-fg block">
            {t('setup.battery.voltMultLabel')}
          </label>
          <input
            id="batt-volt-mult-input"
            type="number"
            step="0.01"
            value={voltMult}
            onChange={(e) => setVoltMultOverride(parseFloat(e.target.value) || 0)}
            className="w-full min-h-[44px] px-3 py-2 bg-surface text-fg rounded-ctl border border-border text-control font-mono focus:border-info focus:outline-hidden"
          />
        </div>

        {/* BATT_AMP_PERVLT */}
        <div className="p-4 bg-surface rounded-ctl border border-border space-y-2">
          <label htmlFor="batt-amp-pervlt-input" className="text-xs font-semibold text-fg block">
            {t('setup.battery.ampPerVoltLabel')}
          </label>
          <input
            id="batt-amp-pervlt-input"
            type="number"
            step="0.01"
            value={ampPerVlt}
            onChange={(e) => setAmpPerVltOverride(parseFloat(e.target.value) || 0)}
            className="w-full min-h-[44px] px-3 py-2 bg-surface text-fg rounded-ctl border border-border text-control font-mono focus:border-info focus:outline-hidden"
          />
        </div>
      </div>

      {/* Voltage Calibration Calculator */}
      <div className="p-4 bg-surface rounded-ctl border border-border space-y-3">
        <h4 className="label-caps text-fg-muted flex items-center gap-1.5">
          <BatteryCharging className="w-3.5 h-3.5 text-info" />
          <span>{t('setup.battery.calibHelperTitle')}</span>
        </h4>
        <div className="flex flex-col sm:flex-row items-center gap-3">
          <input
            type="number"
            step="0.01"
            placeholder={t('setup.battery.actualVoltInput')}
            value={measuredInput}
            onChange={(e) => setMeasuredInput(e.target.value)}
            className="w-full sm:flex-1 min-h-[44px] px-3 py-2 bg-surface text-fg rounded-ctl border border-border text-control font-mono focus:border-info focus:outline-hidden"
          />
          <Button
            type="button"
            kind="secondary"
            onClick={handleCalculateMult}
            disabled={!measuredInput || !telemetry?.batteryVoltageV}
          >
            {t('setup.battery.calcBtn')}
          </Button>
        </div>
      </div>

      {/* Save Button */}
      <div className="flex items-center gap-3 pt-1">
        <Button
          type="button"
          kind="primary"
          onClick={() => void handleSave()}
          disabled={saving || isWriting}
          icon={saveSuccess ? <Check className="w-4 h-4 text-ok" /> : undefined}
        >
          {saveSuccess ? t('setup.battery.saved') : t('setup.battery.saveBtn')}
        </Button>

        {saveSuccess && (
          <span className="text-xs font-semibold text-ok flex items-center gap-1.5">
            <Check className="w-4 h-4" />
            <span>{t('setup.battery.saved')}</span>
          </span>
        )}
      </div>
    </div>
  )
}
