import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { AlertCircle, CheckCircle2, Compass, Info, Loader2, RotateCw, XCircle } from 'lucide-react'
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
        <h3 className="text-xl font-bold text-fg">{t('setup.steps.compass.title')}</h3>
        <p className="text-sm text-fg-muted mt-1">{t('setup.steps.compass.desc')}</p>
      </div>

      {/* Instructions Card */}
      <div className="p-5 bg-panel rounded-xl border border-border space-y-4">
        <div className="flex items-start gap-3">
          <div className="w-10 h-10 rounded-lg bg-primary/10 text-primary flex items-center justify-center shrink-0">
            <RotateCw className="w-5 h-5 animate-spin-slow" />
          </div>
          <div className="space-y-1">
            <h4 className="text-sm font-bold text-fg">{t('setup.compass.instructionsTitle')}</h4>
            <p className="text-xs text-fg-muted leading-relaxed">
              {t('setup.compass.instructions')}
            </p>
          </div>
        </div>

        {/* SITL / Hardware notice */}
        <div className="p-3 rounded-lg bg-surface border border-border/80 flex items-center gap-2.5 text-xs text-fg-muted">
          <Info className="w-4 h-4 text-blue-500 shrink-0" />
          <span>{t('setup.compass.sitlNote')}</span>
        </div>

        {/* Controls */}
        <div className="flex flex-wrap items-center gap-3 pt-2">
          {compassStatus === 'idle' || compassStatus === 'failed' ? (
            <button
              type="button"
              onClick={() => void startCompass()}
              className="min-h-[44px] px-6 py-2.5 bg-primary text-primary-fg font-semibold rounded-lg hover:bg-primary-hover active:scale-[0.98] transition-all flex items-center gap-2 shadow-sm"
            >
              <Compass className="w-4 h-4" />
              <span>{t('setup.compass.startBtn')}</span>
            </button>
          ) : isRunning ? (
            <div className="flex items-center gap-3">
              <div className="flex items-center gap-2 text-xs font-semibold text-primary px-3 py-2 rounded-lg bg-primary/10">
                <Loader2 className="w-4 h-4 animate-spin" />
                <span>{t('setup.compass.statusRunning')}</span>
              </div>
              <button
                type="button"
                onClick={() => void cancelCompass()}
                className="min-h-[44px] px-4 py-2 bg-surface text-fg-muted hover:text-red-600 font-medium rounded-lg border border-border hover:bg-red-50 dark:hover:bg-red-950/20 transition-all flex items-center gap-1.5"
              >
                <XCircle className="w-4 h-4" />
                <span>{t('setup.compass.cancelBtn')}</span>
              </button>
            </div>
          ) : isWaitingAccept ? (
            <div className="flex items-center gap-3">
              <button
                type="button"
                onClick={() => void acceptCompass()}
                className="min-h-[44px] px-6 py-2.5 bg-emerald-600 text-white font-bold rounded-lg hover:bg-emerald-700 active:scale-[0.98] transition-all flex items-center gap-2 shadow-md animate-pulse"
              >
                <CheckCircle2 className="w-5 h-5" />
                <span>{t('setup.compass.acceptBtn')}</span>
              </button>
              <button
                type="button"
                onClick={() => void cancelCompass()}
                className="min-h-[44px] px-4 py-2 bg-surface text-fg-muted hover:text-red-600 font-medium rounded-lg border border-border transition-all flex items-center gap-1.5"
              >
                <XCircle className="w-4 h-4" />
                <span>{t('setup.compass.cancelBtn')}</span>
              </button>
            </div>
          ) : null}

          {(compassStatus === 'success' || compassRebootRequired) && (
            <button
              type="button"
              onClick={() => setShowRebootConfirm(true)}
              className="min-h-[44px] px-5 py-2.5 bg-amber-600 hover:bg-amber-700 active:scale-[0.98] text-white font-semibold rounded-lg shadow-sm transition-all flex items-center gap-2 cursor-pointer"
            >
              <RotateCw className="w-4 h-4" />
              <span>{t('setup.compass.rebootBtn')}</span>
            </button>
          )}
        </div>
      </div>

      {/* Success Notification */}
      {compassStatus === 'success' && (
        <div className="p-4 rounded-xl bg-emerald-50 dark:bg-emerald-950/30 border border-emerald-500 text-emerald-900 dark:text-emerald-200 space-y-2">
          <div className="flex items-center gap-2.5">
            <CheckCircle2 className="w-5 h-5 text-emerald-600 shrink-0" />
            <h4 className="text-sm font-bold">{t('setup.compass.successTitle')}</h4>
          </div>
          <p className="text-xs opacity-90">{t('setup.compass.successDesc')}</p>
          {compassRebootRequired && (
            <p className="text-xs font-semibold text-amber-800 dark:text-amber-300 pt-1">
              ⚠️ {t('setup.compass.rebootNote')}
            </p>
          )}
        </div>
      )}

      {/* Failure Notification */}
      {compassStatus === 'failed' && (
        <div className="p-4 rounded-xl bg-red-50 dark:bg-red-950/30 border border-red-500 text-red-900 dark:text-red-200 flex items-center gap-3">
          <AlertCircle className="w-5 h-5 text-red-600 shrink-0" />
          <div>
            <h4 className="text-sm font-bold">{t('setup.compass.failedTitle')}</h4>
            <p className="text-xs opacity-90">{t('setup.compass.failedDesc')}</p>
          </div>
        </div>
      )}

      {/* Live Compass Progress Bars */}
      {(isRunning || isWaitingAccept || compassIds.length > 0) && (
        <div className="p-5 bg-surface rounded-xl border border-border space-y-4">
          <h4 className="text-sm font-bold text-fg">{t('setup.compass.progressTitle')}</h4>

          {compassIds.length === 0 ? (
            <div className="flex items-center gap-2 text-xs text-fg-muted py-3">
              <Loader2 className="w-4 h-4 animate-spin text-primary" />
              <span>{t('setup.compass.statusWaiting')}</span>
            </div>
          ) : (
            <div className="space-y-4">
              {compassIds.map((cid) => {
                const prog = compassProgress[cid]
                const report = compassReports[cid]
                const pct = Math.min(100, Math.max(0, prog?.pct ?? 0))

                return (
                  <div key={cid} className="p-3 bg-panel rounded-lg border border-border space-y-2">
                    <div className="flex items-center justify-between text-xs">
                      <span className="font-bold text-fg">
                        {t('setup.compass.compassLabel', { id: cid + 1 })}
                      </span>
                      <div className="flex items-center gap-3">
                        {report?.fitness != null && (
                          <span className="text-fg-muted font-medium">
                            {t('setup.compass.fitness', { value: report.fitness.toFixed(1) })}
                          </span>
                        )}
                        <span className="font-mono font-bold text-primary">%{pct}</span>
                      </div>
                    </div>

                    {/* Progress Track */}
                    <div className="w-full h-3 bg-surface-2 rounded-full overflow-hidden border border-border/50">
                      <div
                        className={cn(
                          'h-full transition-all duration-300 rounded-full',
                          pct >= 100 ? 'bg-emerald-600' : 'bg-primary',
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
