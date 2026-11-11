import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { AlertTriangle, Check, CheckCircle2, HardDrive, Info, Loader2, Play } from 'lucide-react'
import { ConfirmDialog } from '@/components/fly/ConfirmDialog'
import { useParamsStore } from '@/store/params'
import { useSetupStore } from '@/store/setup'

export function EscStep() {
  const { t } = useTranslation()
  const markStepCompleted = useSetupStore((s) => s.markStepCompleted)

  const isWriting = useParamsStore((s) => s.isWriting)
  const writeParam = useParamsStore((s) => s.writeParam)

  const [confirmOpen, setConfirmOpen] = useState(false)
  const [saveSuccess, setSaveSuccess] = useState(false)
  const [saving, setSaving] = useState(false)

  const handleStartEscCal = () => {
    setConfirmOpen(true)
  }

  const handleConfirmEscCal = async () => {
    setConfirmOpen(false)
    setSaving(true)
    setSaveSuccess(false)

    useParamsStore.getState().setDraftValue('ESC_CALIBRATION', 3)
    const ok = await writeParam('ESC_CALIBRATION', true)
    setSaving(false)

    if (ok) {
      setSaveSuccess(true)
      markStepCompleted('esc', true)
    }
  }

  return (
    <div className="space-y-6 max-w-3xl">
      <div>
        <h3 className="text-xl font-bold text-fg">{t('setup.steps.esc.title')}</h3>
        <p className="text-sm text-fg-muted mt-1">{t('setup.steps.esc.desc')}</p>
      </div>

      {/* Extreme Danger & Propeller Warning */}
      <div
        role="alert"
        className="p-4 rounded-xl bg-red-50 dark:bg-red-950/40 border-2 border-red-500 text-red-900 dark:text-red-200 flex items-start gap-3 shadow-sm"
      >
        <AlertTriangle className="w-6 h-6 text-red-600 shrink-0 mt-0.5" />
        <div className="space-y-1">
          <h4 className="text-sm font-black uppercase tracking-wide">
            {t('setup.esc.dangerWarning')}
          </h4>
        </div>
      </div>

      {/* Hardware Pending Notice */}
      <div className="p-4 rounded-xl bg-panel border border-border flex items-start gap-3">
        <HardDrive className="w-5 h-5 text-amber-500 shrink-0 mt-0.5" />
        <div className="space-y-1">
          <div className="flex items-center gap-2">
            <h4 className="text-sm font-bold text-fg">
              {t('setup.hardwarePending')}
            </h4>
            <span className="text-[10px] font-bold px-2 py-0.5 rounded-full bg-amber-100 dark:bg-amber-950/60 text-amber-800 dark:text-amber-300">
              SITL N/A
            </span>
          </div>
          <p className="text-xs text-fg-muted leading-relaxed">
            {t('setup.esc.hardwarePending')}
          </p>
        </div>
      </div>

      {/* Step by step instructions */}
      <div className="p-5 bg-surface rounded-xl border border-border space-y-4">
        <h4 className="text-sm font-bold text-fg flex items-center gap-2">
          <Info className="w-4 h-4 text-primary" />
          <span>Kalibrasyon Adımları</span>
        </h4>

        <div className="space-y-3 text-xs text-fg leading-relaxed">
          <div className="p-2.5 bg-panel rounded-lg border border-border">
            {t('setup.esc.step1')}
          </div>
          <div className="p-2.5 bg-panel rounded-lg border border-border">
            {t('setup.esc.step2')}
          </div>
          <div className="p-2.5 bg-panel rounded-lg border border-border">
            {t('setup.esc.step3')}
          </div>
          <div className="p-2.5 bg-panel rounded-lg border border-border">
            {t('setup.esc.step4')}
          </div>
          <div className="p-2.5 bg-panel rounded-lg border border-border">
            {t('setup.esc.step5')}
          </div>
        </div>

        {/* Ready Notice after write */}
        {saveSuccess && (
          <div className="p-3.5 rounded-lg bg-emerald-50 dark:bg-emerald-950/30 border border-emerald-500 text-emerald-900 dark:text-emerald-200 flex items-center gap-2.5">
            <CheckCircle2 className="w-5 h-5 text-emerald-600 shrink-0" />
            <span className="text-xs font-semibold">{t('setup.esc.readyNotice')}</span>
          </div>
        )}

        <div className="pt-2">
          <button
            type="button"
            onClick={handleStartEscCal}
            disabled={saving || isWriting}
            className="min-h-[44px] px-6 py-2.5 bg-red-600 text-white font-bold rounded-lg hover:bg-red-700 active:scale-[0.98] transition-all flex items-center gap-2 disabled:opacity-50 text-sm shadow-md cursor-pointer"
          >
            {saving || isWriting ? (
              <>
                <Loader2 className="w-4 h-4 animate-spin" />
                <span>Kaydediliyor…</span>
              </>
            ) : saveSuccess ? (
              <>
                <Check className="w-4 h-4 text-emerald-300" />
                <span>{t('setup.esc.startBtn')} (Aktif)</span>
              </>
            ) : (
              <>
                <Play className="w-4 h-4 fill-current" />
                <span>{t('setup.esc.startBtn')}</span>
              </>
            )}
          </button>
        </div>
      </div>

      {/* ConfirmDialog with Slide to Confirm & Propeller Warning */}
      <ConfirmDialog
        open={confirmOpen}
        onClose={() => setConfirmOpen(false)}
        onConfirm={handleConfirmEscCal}
        title={t('setup.esc.confirmTitle')}
        consequence={t('setup.esc.confirmConsequence')}
        propellerWarning={true}
        requireSlide={true}
      />
    </div>
  )
}
