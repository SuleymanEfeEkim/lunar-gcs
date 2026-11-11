import { useTranslation } from 'react-i18next'
import { AlertCircle, CheckCircle2, ChevronRight, Loader2, XCircle } from 'lucide-react'
import { useSetupStore } from '@/store/setup'
import { cn } from '@/lib/utils'

interface PositionCardProps {
  pos: number
  title: string
  subtitle: string
  isActive: boolean
  isDone: boolean
  svg: React.ReactNode
}

function PositionCard({ pos, title, subtitle, isActive, isDone, svg }: PositionCardProps) {
  return (
    <div
      className={cn(
        'p-4 rounded-xl border transition-all flex flex-col items-center justify-between min-h-[160px] relative',
        isActive
          ? 'bg-blue-50/80 dark:bg-blue-950/30 border-blue-500 ring-2 ring-blue-500 shadow-md'
          : isDone
            ? 'bg-panel border-emerald-500/50 opacity-90'
            : 'bg-panel border-border opacity-70',
      )}
    >
      <div className="absolute top-2 left-2 text-xs font-bold px-2 py-0.5 rounded-full bg-surface text-fg-muted border border-border">
        #{pos}
      </div>

      {isDone && (
        <div className="absolute top-2 right-2 text-emerald-600">
          <CheckCircle2 className="w-5 h-5" />
        </div>
      )}

      {isActive && (
        <div className="absolute top-2 right-2 flex items-center gap-1 text-blue-600 dark:text-blue-400 text-xs font-bold animate-pulse">
          <span className="w-2 h-2 rounded-full bg-blue-600 dark:bg-blue-400" />
          BEKLENİYOR
        </div>
      )}

      <div className="w-20 h-20 my-2 flex items-center justify-center text-fg">
        {svg}
      </div>

      <div className="text-center w-full mt-1">
        <h5 className={cn('text-sm font-bold', isActive ? 'text-blue-600 dark:text-blue-400' : 'text-fg')}>
          {title}
        </h5>
        <p className="text-xs text-fg-muted truncate">{subtitle}</p>
      </div>
    </div>
  )
}

export function AccelStep() {
  const { t } = useTranslation()
  const accelPos = useSetupStore((s) => s.accelPos)
  const accelStatus = useSetupStore((s) => s.accelStatus)
  const accelMessage = useSetupStore((s) => s.accelMessage)

  const startAccel = useSetupStore((s) => s.startAccel)
  const sendAccelPosition = useSetupStore((s) => s.sendAccelPosition)
  const cancelAccel = useSetupStore((s) => s.cancelAccel)

  const isRunning = accelStatus === 'running'

  return (
    <div className="space-y-6 max-w-4xl">
      <div>
        <h3 className="text-xl font-bold text-fg">{t('setup.steps.accel.title')}</h3>
        <p className="text-sm text-fg-muted mt-1">{t('setup.steps.accel.desc')}</p>
      </div>

      {/* Status banner */}
      {accelStatus === 'success' && (
        <div className="p-4 rounded-xl bg-emerald-50 dark:bg-emerald-950/30 border border-emerald-500 text-emerald-900 dark:text-emerald-200 flex items-center gap-3">
          <CheckCircle2 className="w-6 h-6 text-emerald-600 shrink-0" />
          <div>
            <h4 className="text-sm font-bold">{t('setup.accel.successTitle')}</h4>
            <p className="text-xs opacity-90">{accelMessage || t('setup.accel.successDesc')}</p>
          </div>
        </div>
      )}

      {accelStatus === 'failed' && (
        <div className="p-4 rounded-xl bg-red-50 dark:bg-red-950/30 border border-red-500 text-red-900 dark:text-red-200 flex items-center gap-3">
          <AlertCircle className="w-6 h-6 text-red-600 shrink-0" />
          <div>
            <h4 className="text-sm font-bold">{t('setup.accel.failedTitle')}</h4>
            <p className="text-xs opacity-90">{accelMessage || t('setup.accel.failedDesc')}</p>
          </div>
        </div>
      )}

      {/* Action Controls */}
      <div className="p-4 bg-surface rounded-xl border border-border flex flex-wrap items-center justify-between gap-4">
        <div className="space-y-1">
          <h4 className="text-sm font-bold text-fg">
            {isRunning
              ? accelPos
                ? t('setup.accel.placeVehicleAtPos', { pos: accelPos })
                : t('setup.accel.waitingVehicle')
              : t('setup.accel.readyToStart')}
          </h4>
          <p className="text-xs text-fg-muted">
            {isRunning
              ? t('setup.accel.holdingPrompt')
              : t('setup.accel.startHint')}
          </p>
        </div>

        <div className="flex items-center gap-3">
          {!isRunning ? (
            <button
              type="button"
              onClick={() => void startAccel()}
              className="min-h-[44px] px-6 py-2.5 bg-primary text-primary-fg font-semibold rounded-lg hover:bg-primary-hover active:scale-[0.98] transition-all flex items-center gap-2 shadow-sm"
            >
              <span>{t('setup.accel.startBtn')}</span>
              <ChevronRight className="w-4 h-4" />
            </button>
          ) : (
            <>
              {accelPos != null && (
                <button
                  type="button"
                  onClick={() => void sendAccelPosition(accelPos)}
                  className="min-h-[44px] px-6 py-2.5 bg-emerald-600 text-white font-bold rounded-lg hover:bg-emerald-700 active:scale-[0.98] transition-all flex items-center gap-2 shadow-md animate-bounce"
                >
                  <CheckCircle2 className="w-5 h-5" />
                  <span>{t('setup.accel.readyBtn')}</span>
                </button>
              )}
              <button
                type="button"
                onClick={() => void cancelAccel()}
                className="min-h-[44px] px-4 py-2.5 bg-surface text-fg-muted hover:text-red-600 font-medium rounded-lg border border-border hover:bg-red-50 dark:hover:bg-red-950/20 transition-all flex items-center gap-1.5"
              >
                <XCircle className="w-4 h-4" />
                <span>{t('common.cancel')}</span>
              </button>
            </>
          )}
        </div>
      </div>

      {/* 6 Position Cards Grid */}
      <div className="grid grid-cols-2 sm:grid-cols-3 gap-3">
        {/* 1: Level */}
        <PositionCard
          pos={1}
          title={t('setup.accel.pos1Title')}
          subtitle={t('setup.accel.pos1Desc')}
          isActive={accelPos === 1}
          isDone={accelPos != null && accelPos > 1}
          svg={
            <svg viewBox="0 0 80 80" className="w-16 h-16">
              {/* Drone flat */}
              <line x1="15" y1="50" x2="65" y2="50" stroke="currentColor" strokeWidth="4" strokeLinecap="round" />
              <circle cx="40" cy="45" r="10" fill="currentColor" opacity="0.3" />
              <circle cx="20" cy="50" r="4" fill="currentColor" />
              <circle cx="60" cy="50" r="4" fill="currentColor" />
              <line x1="25" y1="50" x2="20" y2="62" stroke="currentColor" strokeWidth="2.5" />
              <line x1="55" y1="50" x2="60" y2="62" stroke="currentColor" strokeWidth="2.5" />
              <line x1="10" y1="65" x2="70" y2="65" stroke="currentColor" strokeWidth="2" strokeDasharray="3 3" opacity="0.5" />
            </svg>
          }
        />

        {/* 2: Left */}
        <PositionCard
          pos={2}
          title={t('setup.accel.pos2Title')}
          subtitle={t('setup.accel.pos2Desc')}
          isActive={accelPos === 2}
          isDone={accelPos != null && accelPos > 2}
          svg={
            <svg viewBox="0 0 80 80" className="w-16 h-16">
              {/* Drone tilted on its left side (vertical) */}
              <line x1="30" y1="15" x2="30" y2="65" stroke="currentColor" strokeWidth="4" strokeLinecap="round" />
              <circle cx="35" cy="40" r="10" fill="currentColor" opacity="0.3" />
              <circle cx="30" cy="20" r="4" fill="currentColor" />
              <circle cx="30" cy="60" r="4" fill="currentColor" />
              <line x1="15" y1="10" x2="15" y2="70" stroke="currentColor" strokeWidth="2" strokeDasharray="3 3" opacity="0.5" />
            </svg>
          }
        />

        {/* 3: Right */}
        <PositionCard
          pos={3}
          title={t('setup.accel.pos3Title')}
          subtitle={t('setup.accel.pos3Desc')}
          isActive={accelPos === 3}
          isDone={accelPos != null && accelPos > 3}
          svg={
            <svg viewBox="0 0 80 80" className="w-16 h-16">
              {/* Drone tilted on its right side */}
              <line x1="50" y1="15" x2="50" y2="65" stroke="currentColor" strokeWidth="4" strokeLinecap="round" />
              <circle cx="45" cy="40" r="10" fill="currentColor" opacity="0.3" />
              <circle cx="50" cy="20" r="4" fill="currentColor" />
              <circle cx="50" cy="60" r="4" fill="currentColor" />
              <line x1="65" y1="10" x2="65" y2="70" stroke="currentColor" strokeWidth="2" strokeDasharray="3 3" opacity="0.5" />
            </svg>
          }
        />

        {/* 4: Nose Down */}
        <PositionCard
          pos={4}
          title={t('setup.accel.pos4Title')}
          subtitle={t('setup.accel.pos4Desc')}
          isActive={accelPos === 4}
          isDone={accelPos != null && accelPos > 4}
          svg={
            <svg viewBox="0 0 80 80" className="w-16 h-16">
              {/* Nose pointing down */}
              <line x1="20" y1="35" x2="60" y2="35" stroke="currentColor" strokeWidth="4" strokeLinecap="round" />
              <polygon points="40,65 32,50 48,50" fill="currentColor" />
              <circle cx="40" cy="35" r="8" fill="currentColor" opacity="0.3" />
              <line x1="10" y1="68" x2="70" y2="68" stroke="currentColor" strokeWidth="2" strokeDasharray="3 3" opacity="0.5" />
            </svg>
          }
        />

        {/* 5: Nose Up */}
        <PositionCard
          pos={5}
          title={t('setup.accel.pos5Title')}
          subtitle={t('setup.accel.pos5Desc')}
          isActive={accelPos === 5}
          isDone={accelPos != null && accelPos > 5}
          svg={
            <svg viewBox="0 0 80 80" className="w-16 h-16">
              {/* Nose pointing up */}
              <line x1="20" y1="50" x2="60" y2="50" stroke="currentColor" strokeWidth="4" strokeLinecap="round" />
              <polygon points="40,20 32,35 48,35" fill="currentColor" />
              <circle cx="40" cy="50" r="8" fill="currentColor" opacity="0.3" />
              <line x1="10" y1="68" x2="70" y2="68" stroke="currentColor" strokeWidth="2" strokeDasharray="3 3" opacity="0.5" />
            </svg>
          }
        />

        {/* 6: Back */}
        <PositionCard
          pos={6}
          title={t('setup.accel.pos6Title')}
          subtitle={t('setup.accel.pos6Desc')}
          isActive={accelPos === 6}
          isDone={accelPos != null && accelPos > 6}
          svg={
            <svg viewBox="0 0 80 80" className="w-16 h-16">
              {/* Drone upside down */}
              <line x1="15" y1="35" x2="65" y2="35" stroke="currentColor" strokeWidth="4" strokeLinecap="round" />
              <circle cx="40" cy="40" r="10" fill="currentColor" opacity="0.3" />
              <circle cx="20" cy="35" r="4" fill="currentColor" />
              <circle cx="60" cy="35" r="4" fill="currentColor" />
              <line x1="25" y1="35" x2="20" y2="23" stroke="currentColor" strokeWidth="2.5" />
              <line x1="55" y1="35" x2="60" y2="23" stroke="currentColor" strokeWidth="2.5" />
            </svg>
          }
        />
      </div>
    </div>
  )
}
