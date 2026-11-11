import { useTranslation } from 'react-i18next'
import { AlertCircle, CheckCircle2, Compass, Gauge, Loader2, Play } from 'lucide-react'
import { useSetupStore } from '@/store/setup'
import { cn } from '@/lib/utils'

export function LevelStep() {
  const { t } = useTranslation()
  const levelStatus = useSetupStore((s) => s.levelStatus)
  const levelMessage = useSetupStore((s) => s.levelMessage)
  const gyroStatus = useSetupStore((s) => s.gyroStatus)
  const gyroMessage = useSetupStore((s) => s.gyroMessage)
  const baroStatus = useSetupStore((s) => s.baroStatus)
  const baroMessage = useSetupStore((s) => s.baroMessage)

  const startLevel = useSetupStore((s) => s.startLevel)
  const startGyro = useSetupStore((s) => s.startGyro)
  const startBaro = useSetupStore((s) => s.startBaro)

  return (
    <div className="space-y-6 max-w-3xl">
      <div>
        <h3 className="text-xl font-bold text-fg">{t('setup.steps.level.title')}</h3>
        <p className="text-sm text-fg-muted mt-1">{t('setup.steps.level.desc')}</p>
      </div>

      {/* Main Horizon / Level Calibration Card */}
      <div className="p-6 bg-panel rounded-xl border border-border space-y-5">
        <div className="flex flex-col sm:flex-row items-center gap-6">
          <div className="w-24 h-24 shrink-0 rounded-2xl bg-surface border border-border flex items-center justify-center p-3 text-primary">
            <svg viewBox="0 0 80 80" className="w-full h-full text-current">
              {/* Artificial horizon circle */}
              <circle cx="40" cy="40" r="34" fill="none" stroke="currentColor" strokeWidth="2.5" opacity="0.3" />
              {/* Level ground line */}
              <line x1="10" y1="40" x2="70" y2="40" stroke="currentColor" strokeWidth="2.5" />
              {/* Center pitch pip */}
              <circle cx="40" cy="40" r="3" fill="currentColor" />
              {/* Level drone icon */}
              <line x1="22" y1="36" x2="58" y2="36" stroke="#2563eb" strokeWidth="3" strokeLinecap="round" />
              <circle cx="40" cy="34" r="5" fill="#2563eb" />
              <line x1="16" y1="36" x2="16" y2="30" stroke="#2563eb" strokeWidth="2" />
              <line x1="64" y1="36" x2="64" y2="30" stroke="#2563eb" strokeWidth="2" />
            </svg>
          </div>

          <div className="flex-1 text-center sm:text-left space-y-1.5">
            <h4 className="text-base font-bold text-fg">{t('setup.level.levelTitle')}</h4>
            <p className="text-xs text-fg-muted leading-relaxed">
              {t('setup.level.levelInstructions')}
            </p>
          </div>
        </div>

        {/* Status display */}
        {levelStatus === 'success' && (
          <div className="p-3.5 rounded-lg bg-emerald-50 dark:bg-emerald-950/30 border border-emerald-500 text-emerald-900 dark:text-emerald-200 flex items-center gap-2.5">
            <CheckCircle2 className="w-5 h-5 text-emerald-600 shrink-0" />
            <span className="text-xs font-semibold">{levelMessage || t('setup.level.levelSuccess')}</span>
          </div>
        )}

        {levelStatus === 'failed' && (
          <div className="p-3.5 rounded-lg bg-red-50 dark:bg-red-950/30 border border-red-500 text-red-900 dark:text-red-200 flex items-center gap-2.5">
            <AlertCircle className="w-5 h-5 text-red-600 shrink-0" />
            <span className="text-xs font-semibold">{levelMessage || t('setup.level.levelFailed')}</span>
          </div>
        )}

        <div className="pt-2 flex justify-end">
          <button
            type="button"
            onClick={() => void startLevel()}
            disabled={levelStatus === 'running'}
            className="min-h-[44px] px-6 py-2.5 bg-primary text-primary-fg font-semibold rounded-lg hover:bg-primary-hover active:scale-[0.98] transition-all flex items-center gap-2 disabled:opacity-50 shadow-sm"
          >
            {levelStatus === 'running' ? (
              <>
                <Loader2 className="w-4 h-4 animate-spin" />
                <span>{t('setup.level.calibrating')}</span>
              </>
            ) : (
              <>
                <Play className="w-4 h-4 fill-current" />
                <span>{t('setup.level.calibrateLevelBtn')}</span>
              </>
            )}
          </button>
        </div>
      </div>

      {/* Auxiliary Calibrations: Gyro & Baro */}
      <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
        {/* Gyro */}
        <div className="p-5 bg-surface rounded-xl border border-border flex flex-col justify-between space-y-4">
          <div className="space-y-1.5">
            <div className="flex items-center gap-2 text-fg">
              <Compass className="w-5 h-5 text-blue-500" />
              <h4 className="text-sm font-bold">{t('setup.level.gyroTitle')}</h4>
            </div>
            <p className="text-xs text-fg-muted">
              {t('setup.level.gyroDesc')}
            </p>
          </div>

          {gyroStatus === 'success' && (
            <div className="text-xs font-semibold text-emerald-600 flex items-center gap-1.5">
              <CheckCircle2 className="w-4 h-4" />
              <span>{gyroMessage || t('setup.level.gyroSuccess')}</span>
            </div>
          )}

          {gyroStatus === 'failed' && (
            <div className="text-xs font-semibold text-red-600 flex items-center gap-1.5">
              <AlertCircle className="w-4 h-4" />
              <span>{gyroMessage || t('setup.level.gyroFailed')}</span>
            </div>
          )}

          <button
            type="button"
            onClick={() => void startGyro()}
            disabled={gyroStatus === 'running'}
            className={cn(
              'min-h-[44px] w-full px-4 py-2 font-medium rounded-lg border border-border transition-colors flex items-center justify-center gap-2',
              'hover:bg-surface-hover active:scale-[0.98] disabled:opacity-50 text-xs font-semibold text-fg',
            )}
          >
            {gyroStatus === 'running' ? (
              <>
                <Loader2 className="w-3.5 h-3.5 animate-spin" />
                <span>{t('setup.level.calibrating')}</span>
              </>
            ) : (
              <span>{t('setup.level.calibrateGyroBtn')}</span>
            )}
          </button>
        </div>

        {/* Baro */}
        <div className="p-5 bg-surface rounded-xl border border-border flex flex-col justify-between space-y-4">
          <div className="space-y-1.5">
            <div className="flex items-center gap-2 text-fg">
              <Gauge className="w-5 h-5 text-indigo-500" />
              <h4 className="text-sm font-bold">{t('setup.level.baroTitle')}</h4>
            </div>
            <p className="text-xs text-fg-muted">
              {t('setup.level.baroDesc')}
            </p>
          </div>

          {baroStatus === 'success' && (
            <div className="text-xs font-semibold text-emerald-600 flex items-center gap-1.5">
              <CheckCircle2 className="w-4 h-4" />
              <span>{baroMessage || t('setup.level.baroSuccess')}</span>
            </div>
          )}

          {baroStatus === 'failed' && (
            <div className="text-xs font-semibold text-red-600 flex items-center gap-1.5">
              <AlertCircle className="w-4 h-4" />
              <span>{baroMessage || t('setup.level.baroFailed')}</span>
            </div>
          )}

          <button
            type="button"
            onClick={() => void startBaro()}
            disabled={baroStatus === 'running'}
            className={cn(
              'min-h-[44px] w-full px-4 py-2 font-medium rounded-lg border border-border transition-colors flex items-center justify-center gap-2',
              'hover:bg-surface-hover active:scale-[0.98] disabled:opacity-50 text-xs font-semibold text-fg',
            )}
          >
            {baroStatus === 'running' ? (
              <>
                <Loader2 className="w-3.5 h-3.5 animate-spin" />
                <span>{t('setup.level.calibrating')}</span>
              </>
            ) : (
              <span>{t('setup.level.calibrateBaroBtn')}</span>
            )}
          </button>
        </div>
      </div>
    </div>
  )
}
