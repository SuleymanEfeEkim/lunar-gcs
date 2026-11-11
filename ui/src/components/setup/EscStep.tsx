import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { AlertTriangle, Check, CheckCircle2, HardDrive, Info, Play } from 'lucide-react'
import { Button } from '@/components/ui/Button'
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
        <h3 className="text-base font-semibold text-fg">{t('setup.steps.esc.title')}</h3>
        <p className="text-sm text-fg-muted mt-1">{t('setup.steps.esc.desc')}</p>
      </div>

      {/* Extreme Danger & Propeller Warning */}
      <div
        role="alert"
        className="p-3.5 rounded-ctl bg-danger-bg border border-danger/30 text-danger flex items-start gap-3"
      >
        <AlertTriangle className="w-4 h-4 text-danger shrink-0 mt-0.5" />
        <div className="space-y-1">
          <h4 className="text-sm font-bold uppercase tracking-wide">
            {t('setup.esc.dangerWarning')}
          </h4>
        </div>
      </div>

      {/* Hardware Pending Notice */}
      <div className="p-3.5 rounded-ctl bg-surface border border-border flex items-start gap-3">
        <HardDrive className="w-4 h-4 text-warn shrink-0 mt-0.5" />
        <div className="space-y-1">
          <div className="flex items-center gap-2">
            <h4 className="text-sm font-semibold text-fg">
              {t('setup.hardwarePending')}
            </h4>
            <span className="text-[10px] font-semibold px-1.5 py-0.5 rounded-badge bg-warn-bg text-warn border border-warn/30">
              SITL N/A
            </span>
          </div>
          <p className="text-xs text-fg-muted leading-relaxed">
            {t('setup.esc.hardwarePending')}
          </p>
        </div>
      </div>

      {/* Step by step instructions */}
      <div className="p-4 bg-surface rounded-ctl border border-border space-y-4">
        <h4 className="label-caps text-fg-muted flex items-center gap-1.5">
          <Info className="w-3.5 h-3.5 text-info" />
          <span>Kalibrasyon Adımları</span>
        </h4>

        <div className="space-y-2 text-xs text-fg leading-relaxed">
          <div className="p-2.5 bg-surface-2 rounded-ctl border border-border">
            {t('setup.esc.step1')}
          </div>
          <div className="p-2.5 bg-surface-2 rounded-ctl border border-border">
            {t('setup.esc.step2')}
          </div>
          <div className="p-2.5 bg-surface-2 rounded-ctl border border-border">
            {t('setup.esc.step3')}
          </div>
          <div className="p-2.5 bg-surface-2 rounded-ctl border border-border">
            {t('setup.esc.step4')}
          </div>
          <div className="p-2.5 bg-surface-2 rounded-ctl border border-border">
            {t('setup.esc.step5')}
          </div>
        </div>

        {/* Ready Notice after write */}
        {saveSuccess && (
          <div className="p-3.5 rounded-ctl bg-ok-bg border border-ok/30 text-ok flex items-center gap-2.5">
            <CheckCircle2 className="w-4 h-4 text-ok shrink-0" />
            <span className="text-xs font-semibold">{t('setup.esc.readyNotice')}</span>
          </div>
        )}

        <div className="pt-1">
          <Button
            type="button"
            kind="risky"
            onClick={handleStartEscCal}
            disabled={saving || isWriting}
            icon={saveSuccess ? <Check className="w-4 h-4 text-ok" /> : <Play className="w-4 h-4 fill-current" />}
          >
            {saveSuccess ? `${t('setup.esc.startBtn')} (Aktif)` : t('setup.esc.startBtn')}
          </Button>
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
