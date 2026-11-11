import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { AlertCircle, CheckCircle2, Compass, Info, Loader2, RotateCw, XCircle } from 'lucide-react'
import { Button } from '@/components/ui/Button'
import { useSetupStore } from '@/store/setup'
import { ConfirmDialog } from '@/components/fly/ConfirmDialog'
import { cn } from '@/lib/utils'

export function CompassStep() {
  const { t } = useTranslation()
  const [showRebootConfirm, setShowRebootConfirm] = useState(false)
  const compassStatus = useSetupStore((s) => s.compassStatus)
  const compassProgress = useSetupStore((s) => s.compassProgress)
  const compassReports = useSetupStore((s) => s.compassReports)
  const compassRebootRequired = useSetupStore((s) => s.compassRebootRequired)

  const startCompass = useSetupStore((s) => s.startCompass)
  const acceptCompass = useSetupStore((s) => s.acceptCompass)
  const cancelCompass = useSetupStore((s) => s.cancelCompass)
  const rebootAutopilot = useSetupStore((s) => s.rebootAutopilot)

  const isRunning = compassStatus === 'running'
  const isWaitingAccept = compassStatus === 'waiting_accept'
  const compassIds = Object.keys(compassProgress).map(Number).sort((a, b) => a - b)

  return (
    <div className="space-y-6 max-w-3xl">
      <div>
        <h3 className="text-base font-semibold text-fg">{t('setup.steps.compass.title')}</h3>
        <p className="text-sm text-fg-muted mt-1">{t('setup.steps.compass.desc')}</p>
      </div>

      {/* Instructions Card */}
      <div className="p-4 bg-surface rounded-ctl border border-border space-y-4">
        <div className="flex items-start gap-3">
          <div className="w-8 h-8 rounded-ctl bg-info-bg text-info flex items-center justify-center shrink-0">
            <RotateCw className="w-4 h-4 animate-spin-slow" />
          </div>
          <div className="space-y-1">
            <h4 className="text-sm font-semibold text-fg">{t('setup.compass.instructionsTitle')}</h4>
            <p className="text-xs text-fg-muted leading-relaxed">
              {t('setup.compass.instructions')}
            </p>
          </div>
        </div>

        {/* SITL / Hardware notice */}
        <div className="p-3 rounded-ctl bg-surface-2 border border-border flex items-center gap-2.5 text-xs text-fg-muted">
          <Info className="w-4 h-4 text-info shrink-0" />
          <span>{t('setup.compass.sitlNote')}</span>
        </div>

        {/* Controls */}
        <div className="flex flex-wrap items-center gap-2.5 pt-1">
          {compassStatus === 'idle' || compassStatus === 'failed' ? (
            <Button
              type="button"
              kind="primary"
              onClick={() => void startCompass()}
              icon={<Compass className="w-4 h-4" />}
            >
              {t('setup.compass.startBtn')}
            </Button>
          ) : isRunning ? (
            <div className="flex items-center gap-2.5">
              <div className="flex items-center gap-2 text-xs font-semibold text-info px-3 py-1.5 rounded-ctl bg-info-bg border border-info/30">
                <Loader2 className="w-3.5 h-3.5 animate-spin" />
                <span>{t('setup.compass.statusRunning')}</span>
              </div>
              <Button
                type="button"
                kind="secondary"
                onClick={() => void cancelCompass()}
                icon={<XCircle className="w-4 h-4" />}
              >
                {t('setup.compass.cancelBtn')}
              </Button>
            </div>
          ) : isWaitingAccept ? (
            <div className="flex items-center gap-2.5">
              <Button
                type="button"
                kind="primary"
                onClick={() => void acceptCompass()}
                icon={<CheckCircle2 className="w-4 h-4" />}
              >
                {t('setup.compass.acceptBtn')}
              </Button>
              <Button
                type="button"
                kind="secondary"
                onClick={() => void cancelCompass()}
                icon={<XCircle className="w-4 h-4" />}
              >
                {t('setup.compass.cancelBtn')}
              </Button>
            </div>
          ) : null}

          {(compassStatus === 'success' || compassRebootRequired) && (
            <Button
              type="button"
              kind="risky"
              onClick={() => setShowRebootConfirm(true)}
              icon={<RotateCw className="w-4 h-4" />}
            >
              {t('setup.compass.rebootBtn')}
            </Button>
          )}
        </div>
      </div>

      {/* Success Notification */}
      {compassStatus === 'success' && (
        <div className="p-3.5 rounded-ctl bg-ok-bg border border-ok/30 text-ok space-y-1.5">
          <div className="flex items-center gap-2">
            <CheckCircle2 className="w-4 h-4 text-ok shrink-0" />
            <h4 className="text-sm font-semibold">{t('setup.compass.successTitle')}</h4>
          </div>
          <p className="text-xs opacity-90">{t('setup.compass.successDesc')}</p>
          {compassRebootRequired && (
            <p className="text-xs font-semibold text-warn pt-1">
              ⚠️ {t('setup.compass.rebootNote')}
            </p>
          )}
        </div>
      )}

      {/* Failure Notification */}
      {compassStatus === 'failed' && (
        <div className="p-3.5 rounded-ctl bg-danger-bg border border-danger/30 text-danger flex items-center gap-2.5">
          <AlertCircle className="w-4 h-4 text-danger shrink-0" />
          <div>
            <h4 className="text-sm font-semibold">{t('setup.compass.failedTitle')}</h4>
            <p className="text-xs opacity-90">{t('setup.compass.failedDesc')}</p>
          </div>
        </div>
      )}

      {/* Live Compass Progress Bars */}
      {(isRunning || isWaitingAccept || compassIds.length > 0) && (
        <div className="p-4 bg-surface rounded-ctl border border-border space-y-4">
          <h4 className="label-caps text-fg-muted">{t('setup.compass.progressTitle')}</h4>

          {compassIds.length === 0 ? (
            <div className="flex items-center gap-2 text-xs text-fg-muted py-2">
              <Loader2 className="w-4 h-4 animate-spin text-info" />
              <span>{t('setup.compass.statusWaiting')}</span>
            </div>
          ) : (
            <div className="space-y-3">
              {compassIds.map((cid) => {
                const prog = compassProgress[cid]
                const report = compassReports[cid]
                const pct = Math.min(100, Math.max(0, prog?.pct ?? 0))

                return (
                  <div key={cid} className="p-3 bg-surface-2 rounded-ctl border border-border space-y-2">
                    <div className="flex items-center justify-between text-xs">
                      <span className="font-semibold text-fg">
                        {t('setup.compass.compassLabel', { id: cid + 1 })}
                      </span>
                      <div className="flex items-center gap-3">
                        {report?.fitness != null && (
                          <span className="text-fg-muted font-medium">
                            {t('setup.compass.fitness', { value: report.fitness.toFixed(1) })}
                          </span>
                        )}
                        <span className="font-mono font-semibold tabular-nums text-info">%{pct}</span>
                      </div>
                    </div>

                    {/* Progress Track */}
                    <div className="w-full h-2 bg-surface rounded-ctl overflow-hidden border border-border">
                      <div
                        className={cn(
                          'h-full transition-all duration-300',
                          pct >= 100 ? 'bg-ok' : 'bg-info',
                        )}
                        style={{ width: `${pct}%` }}
                      />
                    </div>
                  </div>
                )
              })}
            </div>
          )}
        </div>
      )}
      {/* Reboot Autopilot Confirmation */}
      <ConfirmDialog
        open={showRebootConfirm}
        onClose={() => setShowRebootConfirm(false)}
        onConfirm={async () => {
          setShowRebootConfirm(false)
          await rebootAutopilot()
        }}
        requireSlide={false}
        title={t('setup.compass.rebootDialogTitle')}
        consequence={t('setup.compass.rebootDialogDesc')}
        confirmText={t('setup.compass.rebootConfirm')}
      />
    </div>
  )
}
