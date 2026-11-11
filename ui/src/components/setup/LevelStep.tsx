import { useTranslation } from 'react-i18next'
import { AlertCircle, CheckCircle2, Compass, Gauge, Play } from 'lucide-react'
import { Button } from '@/components/ui/Button'
import { useSetupStore } from '@/store/setup'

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
        <h3 className="text-base font-semibold text-fg">{t('setup.steps.level.title')}</h3>
        <p className="text-sm text-fg-muted mt-1">{t('setup.steps.level.desc')}</p>
      </div>

      {/* Main Horizon / Level Calibration Card */}
      <div className="p-5 bg-surface rounded-ctl border border-border space-y-4">
        <div className="flex flex-col sm:flex-row items-center gap-5">
          <div className="w-20 h-20 shrink-0 rounded-ctl bg-surface-2 border border-border flex items-center justify-center p-2.5 text-info">
            <svg viewBox="0 0 80 80" className="w-full h-full text-current">
              {/* Artificial horizon circle */}
              <circle cx="40" cy="40" r="34" fill="none" stroke="currentColor" strokeWidth="2.5" opacity="0.3" />
              {/* Level ground line */}
              <line x1="10" y1="40" x2="70" y2="40" stroke="currentColor" strokeWidth="2.5" />
              {/* Center pitch pip */}
              <circle cx="40" cy="40" r="3" fill="currentColor" />
              {/* Level drone icon */}
              <line x1="22" y1="36" x2="58" y2="36" stroke="currentColor" strokeWidth="3" strokeLinecap="round" />
              <circle cx="40" cy="34" r="5" fill="currentColor" />
              <line x1="16" y1="36" x2="16" y2="30" stroke="currentColor" strokeWidth="2" />
              <line x1="64" y1="36" x2="64" y2="30" stroke="currentColor" strokeWidth="2" />
            </svg>
          </div>

          <div className="flex-1 text-center sm:text-left space-y-1.5">
            <h4 className="text-base font-semibold text-fg">{t('setup.level.levelTitle')}</h4>
            <p className="text-xs text-fg-muted leading-relaxed">
              {t('setup.level.levelInstructions')}
            </p>
          </div>
        </div>

        {/* Status display */}
        {levelStatus === 'success' && (
          <div className="p-3.5 rounded-ctl bg-ok-bg border border-ok/30 text-ok flex items-center gap-2.5">
            <CheckCircle2 className="w-4 h-4 text-ok shrink-0" />
            <span className="text-xs font-semibold">{levelMessage || t('setup.level.levelSuccess')}</span>
          </div>
        )}

        {levelStatus === 'failed' && (
          <div className="p-3.5 rounded-ctl bg-danger-bg border border-danger/30 text-danger flex items-center gap-2.5">
            <AlertCircle className="w-4 h-4 text-danger shrink-0" />
            <span className="text-xs font-semibold">{levelMessage || t('setup.level.levelFailed')}</span>
          </div>
        )}

        <div className="pt-1 flex justify-end">
          <Button
            type="button"
            kind="primary"
            onClick={() => void startLevel()}
            disabled={levelStatus === 'running'}
            icon={<Play className="w-4 h-4 fill-current" />}
          >
            {t('setup.level.calibrateLevelBtn')}
          </Button>
        </div>
      </div>

      {/* Auxiliary Calibrations: Gyro & Baro */}
      <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
        {/* Gyro */}
        <div className="p-4 bg-surface rounded-ctl border border-border flex flex-col justify-between space-y-4">
          <div className="space-y-1.5">
            <div className="flex items-center gap-2 text-fg">
              <Compass className="w-4 h-4 text-info" />
              <h4 className="text-sm font-semibold">{t('setup.level.gyroTitle')}</h4>
            </div>
            <p className="text-xs text-fg-muted">
              {t('setup.level.gyroDesc')}
            </p>
          </div>

          {gyroStatus === 'success' && (
            <div className="text-xs font-semibold text-ok flex items-center gap-1.5">
              <CheckCircle2 className="w-4 h-4" />
              <span>{gyroMessage || t('setup.level.gyroSuccess')}</span>
            </div>
          )}

          {gyroStatus === 'failed' && (
            <div className="text-xs font-semibold text-danger flex items-center gap-1.5">
              <AlertCircle className="w-4 h-4" />
              <span>{gyroMessage || t('setup.level.gyroFailed')}</span>
            </div>
          )}

          <Button
            type="button"
            kind="secondary"
            onClick={() => void startGyro()}
            disabled={gyroStatus === 'running'}
          >
            {t('setup.level.calibrateGyroBtn')}
          </Button>
        </div>

        {/* Baro */}
        <div className="p-4 bg-surface rounded-ctl border border-border flex flex-col justify-between space-y-4">
          <div className="space-y-1.5">
            <div className="flex items-center gap-2 text-fg">
              <Gauge className="w-4 h-4 text-info" />
              <h4 className="text-sm font-semibold">{t('setup.level.baroTitle')}</h4>
            </div>
            <p className="text-xs text-fg-muted">
              {t('setup.level.baroDesc')}
            </p>
          </div>

          {baroStatus === 'success' && (
            <div className="text-xs font-semibold text-ok flex items-center gap-1.5">
              <CheckCircle2 className="w-4 h-4" />
              <span>{baroMessage || t('setup.level.baroSuccess')}</span>
            </div>
          )}

          {baroStatus === 'failed' && (
            <div className="text-xs font-semibold text-danger flex items-center gap-1.5">
              <AlertCircle className="w-4 h-4" />
              <span>{baroMessage || t('setup.level.baroFailed')}</span>
            </div>
          )}

          <Button
            type="button"
            kind="secondary"
            onClick={() => void startBaro()}
            disabled={baroStatus === 'running'}
          >
            {t('setup.level.calibrateBaroBtn')}
          </Button>
        </div>
      </div>
    </div>
  )
}
