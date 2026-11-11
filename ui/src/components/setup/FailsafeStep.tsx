import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { AlertTriangle, Check, CheckCircle2, Loader2, ShieldAlert } from 'lucide-react'
import { useParamsStore } from '@/store/params'
import { useSetupStore } from '@/store/setup'
import { cn } from '@/lib/utils'

export function FailsafeStep() {
  const { t } = useTranslation()
  const markStepCompleted = useSetupStore((s) => s.markStepCompleted)

  const params = useParamsStore((s) => s.params)
  const failsafeIssues = useParamsStore((s) => s.failsafeIssues)
  const isWriting = useParamsStore((s) => s.isWriting)
  const writeParam = useParamsStore((s) => s.writeParam)

  const fsThrEnable = params.find((p) => p.name === 'FS_THR_ENABLE')
  const fsThrValue = params.find((p) => p.name === 'FS_THR_VALUE')
  const fsGcsEnable = params.find((p) => p.name === 'FS_GCS_ENABLE')
  const battLowAct = params.find((p) => p.name === 'BATT_FS_LOW_ACT')
  const battLowVolt = params.find((p) => p.name === 'BATT_LOW_VOLT')
  const battCrtAct = params.find((p) => p.name === 'BATT_FS_CRT_ACT')
  const battCrtVolt = params.find((p) => p.name === 'BATT_CRT_VOLT')
  const fenceEnable = params.find((p) => p.name === 'FENCE_ENABLE')
  const fenceAction = params.find((p) => p.name === 'FENCE_ACTION')
  const fenceAltMax = params.find((p) => p.name === 'FENCE_ALT_MAX')

  const [thrEnableOverride, setThrEnableOverride] = useState<number | null>(null)
  const [thrValOverride, setThrValOverride] = useState<number | null>(null)
  const [gcsEnableOverride, setGcsEnableOverride] = useState<number | null>(null)
  const [bLowActOverride, setBLowActOverride] = useState<number | null>(null)
  const [bLowVoltOverride, setBLowVoltOverride] = useState<number | null>(null)
  const [bCrtActOverride, setBCrtActOverride] = useState<number | null>(null)
  const [bCrtVoltOverride, setBCrtVoltOverride] = useState<number | null>(null)
  const [fEnableOverride, setFEnableOverride] = useState<number | null>(null)
  const [fActionOverride, setFActionOverride] = useState<number | null>(null)
  const [fAltMaxOverride, setFAltMaxOverride] = useState<number | null>(null)

  const thrEnable = thrEnableOverride ?? (fsThrEnable?.value != null ? Math.round(fsThrEnable.value) : 1)
  const thrVal = thrValOverride ?? (fsThrValue?.value != null ? Math.round(fsThrValue.value) : 975)
  const gcsEnable = gcsEnableOverride ?? (fsGcsEnable?.value != null ? Math.round(fsGcsEnable.value) : 1)
  const bLowAct = bLowActOverride ?? (battLowAct?.value != null ? Math.round(battLowAct.value) : 1)
  const bLowVolt = bLowVoltOverride ?? (battLowVolt?.value != null ? Number(battLowVolt.value.toFixed(2)) : 14.0)
  const bCrtAct = bCrtActOverride ?? (battCrtAct?.value != null ? Math.round(battCrtAct.value) : 2)
  const bCrtVolt = bCrtVoltOverride ?? (battCrtVolt?.value != null ? Number(battCrtVolt.value.toFixed(2)) : 13.2)
  const fEnable = fEnableOverride ?? (fenceEnable?.value != null ? Math.round(fenceEnable.value) : 1)
  const fAction = fActionOverride ?? (fenceAction?.value != null ? Math.round(fenceAction.value) : 1)
  const fAltMax = fAltMaxOverride ?? (fenceAltMax?.value != null ? Math.round(fenceAltMax.value) : 120)

  const [saving, setSaving] = useState(false)
  const [saveSuccess, setSaveSuccess] = useState(false)

  const handleSave = async () => {
    setSaving(true)
    setSaveSuccess(false)

    useParamsStore.getState().setDraftValue('FS_THR_ENABLE', thrEnable)
    useParamsStore.getState().setDraftValue('FS_THR_VALUE', thrVal)
    useParamsStore.getState().setDraftValue('FS_GCS_ENABLE', gcsEnable)
    useParamsStore.getState().setDraftValue('BATT_FS_LOW_ACT', bLowAct)
    useParamsStore.getState().setDraftValue('BATT_LOW_VOLT', bLowVolt)
    useParamsStore.getState().setDraftValue('BATT_FS_CRT_ACT', bCrtAct)
    useParamsStore.getState().setDraftValue('BATT_CRT_VOLT', bCrtVolt)
    useParamsStore.getState().setDraftValue('FENCE_ENABLE', fEnable)
    useParamsStore.getState().setDraftValue('FENCE_ACTION', fAction)
    useParamsStore.getState().setDraftValue('FENCE_ALT_MAX', fAltMax)

    await writeParam('FS_THR_ENABLE', true)
    await writeParam('FS_THR_VALUE', true)
    await writeParam('FS_GCS_ENABLE', true)
    await writeParam('BATT_FS_LOW_ACT', true)
    await writeParam('BATT_LOW_VOLT', true)
    await writeParam('BATT_FS_CRT_ACT', true)
    await writeParam('BATT_CRT_VOLT', true)
    await writeParam('FENCE_ENABLE', true)
    await writeParam('FENCE_ACTION', true)
    await writeParam('FENCE_ALT_MAX', true)

    setSaving(false)
    setSaveSuccess(true)
    markStepCompleted('failsafe', true)
    setTimeout(() => setSaveSuccess(false), 3000)
  }

  return (
    <div className="space-y-6 max-w-4xl">
      <div>
        <h3 className="text-xl font-bold text-fg">{t('setup.steps.failsafe.title')}</h3>
        <p className="text-sm text-fg-muted mt-1">{t('setup.steps.failsafe.desc')}</p>
      </div>

      {/* Issues Banner */}
      {failsafeIssues.length > 0 ? (
        <div className="p-4 rounded-xl bg-amber-50 dark:bg-amber-950/30 border border-amber-500 space-y-2">
          <div className="flex items-center gap-2 text-amber-900 dark:text-amber-200">
            <AlertTriangle className="w-5 h-5 text-amber-600 shrink-0" />
            <h4 className="text-sm font-bold">{t('setup.failsafe.issuesTitle')}</h4>
          </div>
          <ul className="list-disc list-inside text-xs text-amber-800 dark:text-amber-300 space-y-1">
            {failsafeIssues.map((issue, idx) => (
              <li key={idx}>
                <span className="font-bold">{issue.param}:</span> {issue.messageTr}
              </li>
            ))}
          </ul>
        </div>
      ) : (
        <div className="p-3.5 rounded-xl bg-emerald-50 dark:bg-emerald-950/30 border border-emerald-500 text-emerald-900 dark:text-emerald-200 flex items-center gap-2.5">
          <CheckCircle2 className="w-5 h-5 text-emerald-600 shrink-0" />
          <span className="text-xs font-semibold">{t('setup.failsafe.noIssues')}</span>
        </div>
      )}

      <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
        {/* RC Loss Failsafe Card */}
        <div className="p-4 bg-panel rounded-xl border border-border space-y-3">
          <h4 className="text-sm font-bold text-fg flex items-center gap-2">
            <ShieldAlert className="w-4 h-4 text-primary" />
            <span>{t('setup.failsafe.throttleTitle')}</span>
          </h4>

          <div className="space-y-2">
            <label htmlFor="fs-thr-enable-select" className="text-xs font-semibold text-fg-muted block">
              {t('setup.failsafe.throttleEnable')}
            </label>
            <select
              id="fs-thr-enable-select"
              value={thrEnable}
              onChange={(e) => setThrEnableOverride(Number(e.target.value))}
              className="w-full min-h-[44px] px-3 py-2 bg-surface text-fg rounded-lg border border-border text-xs font-medium"
            >
              <option value={0}>0: Devre Dışı (Disabled)</option>
              <option value={1}>1: Her Zaman RTL (Always RTL)</option>
              <option value={2}>2: Auto Modunda Devam Et (Continue in Auto)</option>
              <option value={3}>3: SmartRTL veya RTL</option>
              <option value={4}>4: SmartRTL veya Land</option>
              <option value={5}>5: İniş (Land)</option>
            </select>
          </div>

          <div className="space-y-1 pt-1">
            <label htmlFor="fs-thr-value-input" className="text-xs font-semibold text-fg-muted block">
              {t('setup.failsafe.throttleValue')}
            </label>
            <input
              id="fs-thr-value-input"
              type="number"
              value={thrVal}
              onChange={(e) => setThrValOverride(Number(e.target.value))}
              className="w-full min-h-[44px] px-3 py-2 bg-surface text-fg rounded-lg border border-border text-xs font-mono"
            />
          </div>
        </div>

        {/* GCS Telemetry Failsafe Card */}
        <div className="p-4 bg-panel rounded-xl border border-border space-y-3">
          <h4 className="text-sm font-bold text-fg flex items-center gap-2">
            <ShieldAlert className="w-4 h-4 text-primary" />
            <span>{t('setup.failsafe.gcsTitle')}</span>
          </h4>

          <div className="space-y-2">
            <label htmlFor="fs-gcs-enable-select" className="text-xs font-semibold text-fg-muted block">
              {t('setup.failsafe.gcsEnable')}
            </label>
            <select
              id="fs-gcs-enable-select"
              value={gcsEnable}
              onChange={(e) => setGcsEnableOverride(Number(e.target.value))}
              className="w-full min-h-[44px] px-3 py-2 bg-surface text-fg rounded-lg border border-border text-xs font-medium"
            >
              <option value={0}>0: Devre Dışı (Disabled)</option>
              <option value={1}>1: Her Zaman RTL (Always RTL)</option>
              <option value={2}>2: Auto Modunda Devam Et (Continue in Auto)</option>
              <option value={3}>3: SmartRTL veya RTL</option>
            </select>
          </div>
        </div>

        {/* Battery Failsafe Card */}
        <div className="p-4 bg-panel rounded-xl border border-border space-y-3">
          <h4 className="text-sm font-bold text-fg flex items-center gap-2">
            <ShieldAlert className="w-4 h-4 text-amber-500" />
            <span>{t('setup.failsafe.batteryTitle')}</span>
          </h4>

          <div className="grid grid-cols-2 gap-2">
            <div>
              <label htmlFor="batt-low-act-select" className="text-[11px] font-semibold text-fg-muted block mb-1">
                {t('setup.failsafe.lowAction')}
              </label>
              <select
                id="batt-low-act-select"
                value={bLowAct}
                onChange={(e) => setBLowActOverride(Number(e.target.value))}
                className="w-full min-h-[44px] px-2 py-1 bg-surface text-fg rounded border border-border text-xs"
              >
                <option value={0}>0: Yok</option>
                <option value={1}>1: RTL</option>
                <option value={2}>2: İniş (Land)</option>
                <option value={3}>3: SmartRTL</option>
              </select>
            </div>

            <div>
              <label htmlFor="batt-low-volt-input" className="text-[11px] font-semibold text-fg-muted block mb-1">
                {t('setup.failsafe.lowVolt')}
              </label>
              <input
                id="batt-low-volt-input"
                type="number"
                step="0.1"
                value={bLowVolt}
                onChange={(e) => setBLowVoltOverride(parseFloat(e.target.value) || 0)}
                className="w-full min-h-[44px] px-2 py-1 bg-surface text-fg rounded border border-border text-xs font-mono"
              />
            </div>

            <div>
              <label htmlFor="batt-crt-act-select" className="text-[11px] font-semibold text-fg-muted block mb-1">
                {t('setup.failsafe.crtAction')}
              </label>
              <select
                id="batt-crt-act-select"
                value={bCrtAct}
                onChange={(e) => setBCrtActOverride(Number(e.target.value))}
                className="w-full min-h-[44px] px-2 py-1 bg-surface text-fg rounded border border-border text-xs"
              >
                <option value={0}>0: Yok</option>
                <option value={1}>1: RTL</option>
                <option value={2}>2: İniş (Land)</option>
              </select>
            </div>

            <div>
              <label htmlFor="batt-crt-volt-input" className="text-[11px] font-semibold text-fg-muted block mb-1">
                {t('setup.failsafe.crtVolt')}
              </label>
              <input
                id="batt-crt-volt-input"
                type="number"
                step="0.1"
                value={bCrtVolt}
                onChange={(e) => setBCrtVoltOverride(parseFloat(e.target.value) || 0)}
                className="w-full min-h-[44px] px-2 py-1 bg-surface text-fg rounded border border-border text-xs font-mono"
              />
            </div>
          </div>
        </div>

        {/* Geofence Card */}
        <div className="p-4 bg-panel rounded-xl border border-border space-y-3">
          <h4 className="text-sm font-bold text-fg flex items-center gap-2">
            <ShieldAlert className="w-4 h-4 text-indigo-500" />
            <span>{t('setup.failsafe.fenceTitle')}</span>
          </h4>

          <div className="space-y-2">
            <div className="flex items-center justify-between">
              <span className="text-xs font-semibold text-fg-muted">{t('setup.failsafe.fenceEnable')}</span>
              <button
                type="button"
                onClick={() => setFEnableOverride(fEnable === 1 ? 0 : 1)}
                className={cn(
                  'min-h-[44px] px-4 py-1.5 rounded-lg border text-xs font-bold transition-colors',
                  fEnable === 1
                    ? 'bg-primary text-primary-fg border-primary'
                    : 'bg-surface text-fg-muted border-border',
                )}
              >
                {fEnable === 1 ? 'Etkin (1)' : 'Devre Dışı (0)'}
              </button>
            </div>

            <div>
              <label htmlFor="fence-action-select" className="text-[11px] font-semibold text-fg-muted block mb-1">
                {t('setup.failsafe.fenceAction')}
              </label>
              <select
                id="fence-action-select"
                value={fAction}
                onChange={(e) => setFActionOverride(Number(e.target.value))}
                className="w-full min-h-[44px] px-3 py-2 bg-surface text-fg rounded-lg border border-border text-xs"
              >
                <option value={0}>0: Yalnızca Raporla (Report Only)</option>
                <option value={1}>1: RTL veya Land</option>
                <option value={4}>4: Fren veya Land (Brake/Land)</option>
              </select>
            </div>

            <div>
              <label htmlFor="fence-alt-max-input" className="text-[11px] font-semibold text-fg-muted block mb-1">
                {t('setup.failsafe.fenceAltMax')}
              </label>
              <input
                id="fence-alt-max-input"
                type="number"
                value={fAltMax}
                onChange={(e) => setFAltMaxOverride(Number(e.target.value))}
                className="w-full min-h-[44px] px-3 py-2 bg-surface text-fg rounded-lg border border-border text-xs font-mono"
              />
            </div>
          </div>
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
              <span>{t('setup.failsafe.saving')}</span>
            </>
          ) : saveSuccess ? (
            <>
              <Check className="w-4 h-4 text-emerald-300" />
              <span>{t('setup.failsafe.saved')}</span>
            </>
          ) : (
            <span>{t('setup.failsafe.saveBtn')}</span>
          )}
        </button>

        {saveSuccess && (
          <span className="text-xs font-semibold text-emerald-600 flex items-center gap-1.5">
            <Check className="w-4 h-4" />
            <span>{t('setup.failsafe.saved')}</span>
          </span>
        )}
      </div>
    </div>
  )
}
