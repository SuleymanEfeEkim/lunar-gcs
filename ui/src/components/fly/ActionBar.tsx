import { useEffect, useState } from 'react'
import { createPortal } from 'react-dom'
import { useTranslation } from 'react-i18next'
import {
  AlertCircle,
  CheckCircle2,
  ChevronUp,
  Home,
  Loader2,
  PlaneLanding,
  PlaneTakeoff,
  Play,
  Power,
  X,
} from 'lucide-react'
import {
  COPTER_MODES,
  cmdArm,
  cmdDisarm,
  cmdLand,
  cmdRtl,
  cmdSetMode,
  cmdTakeoff,
  getArmBlockers,
  isUiError,
} from '@/lib/commands'
import { startMission } from '@/lib/mission'
import { useConnection } from '@/store/connection'
import { ConfirmDialog } from './ConfirmDialog'
import { cn } from '@/lib/utils'

interface ToastItem {
  id: string
  type: 'success' | 'error'
  message: string
}

export function ActionBar() {
  const { t } = useTranslation()
  const status = useConnection((s) => s.status)
  const telemetry = useConnection((s) => s.telemetry)
  const allowBlockedArm = useConnection((s) => s.allowBlockedArm)

  const isConnected = status === 'connected'
  const armed = telemetry?.armed ?? false
  const customMode = telemetry?.customMode ?? 0
  const altRelM = telemetry?.altRelM ?? 0

  const [activeCommand, setActiveCommand] = useState<string | null>(null)
  const [toasts, setToasts] = useState<ToastItem[]>([])

  const [armDialogOpen, setArmDialogOpen] = useState(false)
  const [disarmDialogOpen, setDisarmDialogOpen] = useState(false)
  const [takeoffDialogOpen, setTakeoffDialogOpen] = useState(false)
  const [takeoffAlt, setTakeoffAlt] = useState(10)
  const [startMissionDialogOpen, setStartMissionDialogOpen] = useState(false)
  const [blockers, setBlockers] = useState<string[]>([])
  const [armRejectionReasons, setArmRejectionReasons] = useState<string[]>([])
  const [isCompact, setIsCompact] = useState(false)

  useEffect(() => {
    const handleResize = () => {
      if (typeof window === 'undefined') return
      const pfdW =
        window.innerHeight < 680
          ? 290
          : Math.round(Math.min(240, Math.max(150, window.innerHeight * 0.26)) * (16 / 11))
      // Same geometry as FlyPage's bottom row: icon rail 64, left inset 20, PFD, gap 12,
      // widget column clamp(280px, 26vw, 380px) + 28.
      const colW = Math.min(380, Math.max(280, window.innerWidth * 0.26))
      const availableW = window.innerWidth - 64 - 20 - pfdW - 12 - colW - 28
      setIsCompact(availableW < 640) // full bar needs ~620 px (measured)
    }

    handleResize()
    window.addEventListener('resize', handleResize)
    return () => window.removeEventListener('resize', handleResize)
  }, [])

  const showToast = (type: 'success' | 'error', message: string) => {
    const id = `${Date.now()}-${Math.random().toString(36).slice(2, 6)}`
    const duration = type === 'error' ? 10000 : 6000

    setToasts((prev) => {
      const next = [...prev, { id, type, message }]
      return next.slice(-2)
    })

    window.setTimeout(() => {
      setToasts((cur) => cur.filter((item) => item.id !== id))
    }, duration)
  }

  const handleOpenArm = async () => {
    setArmRejectionReasons([])
    try {
      const b = await getArmBlockers()
      setBlockers(b)
    } catch {
      setBlockers([])
    }
    setArmDialogOpen(true)
  }

  const handleOpenDisarm = () => {
    if (altRelM > 1.0) {
      setDisarmDialogOpen(true)
    } else {
      void executeCommand('disarm', () => cmdDisarm(false))
    }
  }

  const handleOpenTakeoff = () => {
    setTakeoffDialogOpen(true)
  }

  const executeCommand = async (name: string, fn: () => Promise<void>) => {
    setActiveCommand(name)
    try {
      await fn()
      showToast('success', t('commands.toast.accepted'))
    } catch (err) {
      const msg = isUiError(err) ? err.messageTr : String(err)
      showToast('error', msg || t('commands.toast.rejected'))
    } finally {
      setActiveCommand(null)
    }
  }

  const handleConfirmArm = async () => {
    setActiveCommand('arm')
    try {
      await cmdArm(false)
      setArmRejectionReasons([])
      setArmDialogOpen(false)
      showToast('success', t('commands.toast.accepted'))
    } catch (err) {
      const msg = isUiError(err) ? err.messageTr : String(err)
      showToast('error', msg || t('commands.toast.rejected'))
      if (isUiError(err)) {
        const reasonsPart = err.messageTr.startsWith('Araç reddetti: ')
          ? err.messageTr.replace('Araç reddetti: ', '').split(', ')
          : [err.messageTr]
        setArmRejectionReasons(reasonsPart)
        setArmDialogOpen(true)
      } else {
        setArmDialogOpen(false)
      }
    } finally {
      setActiveCommand(null)
    }
  }

  const handleConfirmDisarm = async () => {
    setDisarmDialogOpen(false)
    await executeCommand('disarm', () => cmdDisarm(false))
  }

  const handleConfirmTakeoff = async () => {
    setTakeoffDialogOpen(false)
    // ArduPilot auto-disarms ~10 s after arming without takeoff, so arm + takeoff go together.
    await executeCommand('takeoff', async () => {
      if (!armed) await cmdArm(false)
      await cmdTakeoff(takeoffAlt)
    })
  }

  const handleConfirmStartMission = async () => {
    setStartMissionDialogOpen(false)
    await executeCommand('startMission', () => startMission())
  }

  const handleModeChange = (e: React.ChangeEvent<HTMLSelectElement>) => {
    const nextMode = Number(e.target.value)
    void executeCommand('mode', () => cmdSetMode(nextMode))
  }

  const disabledTooltip = !isConnected ? t('topbar.notConnected') : undefined
  const isBusy = activeCommand != null

  return (
    <>
      {/* Toast Notification Layer (top-centre under critical strip, max 2 visible, solid semantic colors) */}
      {toasts.length > 0 &&
        createPortal(
        <div
          aria-live="polite"
          className="fixed top-14 left-1/2 -translate-x-1/2 z-40 flex flex-col items-center gap-2 pointer-events-none max-w-[90vw]"
        >
          {toasts.map((toast) => (
            <div
              key={toast.id}
              role="status"
              data-testid="action-bar-toast"
              className={cn(
                'px-4 py-2.5 rounded-xl shadow-2xl border flex items-center gap-2.5 text-sm font-semibold pointer-events-auto transition-all animate-in fade-in slide-in-from-top-2 select-none',
                toast.type === 'success'
                  ? 'bg-ok border-ok text-white shadow-ok/20'
                  : 'bg-danger border-danger text-white shadow-danger/20',
              )}
            >
              {toast.type === 'success' ? (
                <CheckCircle2 className="w-5 h-5 shrink-0 text-white" aria-hidden="true" />
              ) : (
                <AlertCircle className="w-5 h-5 shrink-0 text-white" aria-hidden="true" />
              )}
              <span className="truncate">{toast.message}</span>
              <button
                type="button"
                onClick={() => setToasts((prev) => prev.filter((item) => item.id !== toast.id))}
                className="w-5 h-5 ml-1 rounded flex items-center justify-center opacity-80 hover:opacity-100 transition-opacity cursor-pointer text-white"
                aria-label={t('alerts.dismiss')}
              >
                <X className="w-4 h-4 text-white" aria-hidden="true" />
              </button>
            </div>
          ))}
        </div>,
          document.body,
        )}


      {/* Main Action Bar */}
      <div
        data-testid="action-bar"
        aria-label={t('commands.barLabel')}
        className="flex items-center gap-1.5 sm:gap-2 p-1.5 sm:p-2 rounded-2xl bg-surface/90 dark:bg-surface/95 backdrop-blur-md border border-border shadow-2xl pointer-events-auto select-none"
      >
        {/* Arm / Disarm Button */}
        {armed ? (
          <button
            type="button"
            data-testid="cmd-disarm-button"
            disabled={!isConnected || isBusy}
            title={disabledTooltip ?? (isCompact ? 'Disarm' : undefined)}
            aria-label="Disarm"
            onClick={handleOpenDisarm}
            className={cn(
              'min-h-touch py-2.5 rounded-xl font-bold text-sm bg-danger text-white hover:bg-danger/90 disabled:opacity-40 disabled:cursor-not-allowed transition-all cursor-pointer flex items-center justify-center gap-2 shadow-md shrink-0',
              isCompact ? 'w-11 min-w-11 max-w-11 px-0 justify-center' : 'min-w-[96px] px-4',
            )}
          >
            {activeCommand === 'disarm' ? (
              <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
            ) : (
              <Power className="w-4 h-4" aria-hidden="true" />
            )}
            {!isCompact && <span>Disarm</span>}
          </button>
        ) : (
          <button
            type="button"
            data-testid="cmd-arm-button"
            disabled={!isConnected || isBusy}
            title={disabledTooltip ?? (isCompact ? 'Arm' : undefined)}
            aria-label="Arm"
            onClick={() => void handleOpenArm()}
            className={cn(
              'min-h-touch py-2.5 rounded-xl font-bold text-sm bg-ok text-white hover:bg-ok/90 disabled:opacity-40 disabled:cursor-not-allowed transition-all cursor-pointer flex items-center justify-center gap-2 shadow-md shrink-0',
              isCompact ? 'w-11 min-w-11 max-w-11 px-0 justify-center' : 'min-w-[96px] px-4',
            )}
          >
            {activeCommand === 'arm' ? (
              <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
            ) : (
              <Power className="w-4 h-4" aria-hidden="true" />
            )}
            {!isCompact && <span>Arm</span>}
          </button>
        )}

        <div className="w-[1px] h-8 bg-border shrink-0" aria-hidden="true" />

        {/* Flight Mode Select */}
        <div className="relative shrink-0">
          <select
            data-testid="cmd-mode-select"
            value={customMode}
            disabled={!isConnected || isBusy}
            title={disabledTooltip}
            onChange={handleModeChange}
            aria-label={t('telemetry.mode')}
            className={cn(
              'min-h-touch h-11 px-3 pr-7 rounded-xl font-semibold text-xs bg-surface-2 border border-border text-fg hover:border-info disabled:opacity-40 disabled:cursor-not-allowed transition-colors cursor-pointer appearance-none outline-none focus-visible:ring-2 focus-visible:ring-info',
              isCompact ? 'w-[92px] max-w-[92px] px-2 pr-6 text-[11px]' : 'px-3.5 pr-8',
            )}
          >
            {COPTER_MODES.map((m) => (
              <option key={m.id} value={m.id}>
                {m.name} ({m.id})
              </option>
            ))}
          </select>
          <div className="absolute right-2 top-1/2 -translate-y-1/2 pointer-events-none text-fg-muted">
            <ChevronUp className="w-3.5 h-3.5 rotate-180" aria-hidden="true" />
          </div>
        </div>

        {/* Takeoff Button */}
        <button
          type="button"
          data-testid="cmd-takeoff-button"
          disabled={!isConnected || isBusy}
          title={disabledTooltip ?? (isCompact ? t('commands.takeoff.btn') : undefined)}
          aria-label={t('commands.takeoff.btn')}
          onClick={handleOpenTakeoff}
          className={cn(
            'min-h-touch py-2.5 rounded-xl font-semibold text-xs bg-surface-2 border border-border text-fg hover:bg-surface-3 hover:text-info hover:border-info/40 disabled:opacity-40 disabled:cursor-not-allowed transition-all cursor-pointer flex items-center justify-center gap-2 shrink-0',
            isCompact ? 'w-11 min-w-11 max-w-11 px-0 justify-center' : 'min-w-[90px] px-3.5',
          )}
        >
          {activeCommand === 'takeoff' ? (
            <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
          ) : (
            <PlaneTakeoff className="w-4 h-4 text-info" aria-hidden="true" />
          )}
          {!isCompact && <span>{t('commands.takeoff.btn')}</span>}
        </button>

        {/* Land Button */}
        <button
          type="button"
          data-testid="cmd-land-button"
          disabled={!isConnected || isBusy}
          title={disabledTooltip ?? (isCompact ? t('commands.land.btn') : undefined)}
          aria-label={t('commands.land.btn')}
          onClick={() => void executeCommand('land', cmdLand)}
          className={cn(
            'min-h-touch py-2.5 rounded-xl font-semibold text-xs bg-surface-2 border border-border text-fg hover:bg-surface-3 hover:text-warning hover:border-warning/40 disabled:opacity-40 disabled:cursor-not-allowed transition-all cursor-pointer flex items-center justify-center gap-2 shrink-0',
            isCompact ? 'w-11 min-w-11 max-w-11 px-0 justify-center' : 'min-w-[80px] px-3.5',
          )}
        >
          {activeCommand === 'land' ? (
            <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
          ) : (
            <PlaneLanding className="w-4 h-4 text-warning" aria-hidden="true" />
          )}
          {!isCompact && <span>{t('commands.land.btn')}</span>}
        </button>

        {/* RTL Button */}
        <button
          type="button"
          data-testid="cmd-rtl-button"
          disabled={!isConnected || isBusy}
          title={disabledTooltip ?? (isCompact ? 'RTL' : undefined)}
          aria-label="RTL"
          onClick={() => void executeCommand('rtl', cmdRtl)}
          className={cn(
            'min-h-touch py-2.5 rounded-xl font-semibold text-xs bg-surface-2 border border-border text-fg hover:bg-surface-3 hover:text-info hover:border-info/40 disabled:opacity-40 disabled:cursor-not-allowed transition-all cursor-pointer flex items-center justify-center gap-2 shrink-0',
            isCompact ? 'w-11 min-w-11 max-w-11 px-0 justify-center' : 'min-w-[80px] px-3.5',
          )}
        >
          {activeCommand === 'rtl' ? (
            <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
          ) : (
            <Home className="w-4 h-4 text-info" aria-hidden="true" />
          )}
          {!isCompact && <span>RTL</span>}
        </button>

        {/* Start Mission Button */}
        <button
          type="button"
          data-testid="cmd-start-mission-button"
          disabled={!isConnected || !armed || isBusy}
          title={
            !isConnected
              ? t('topbar.notConnected')
              : !armed
                ? 'Aracı önce Arm edin'
                : (isCompact ? t('commands.startMission.btn') : undefined)
          }
          aria-label={t('commands.startMission.btn')}
          onClick={() => setStartMissionDialogOpen(true)}
          className={cn(
            'min-h-touch py-2.5 rounded-xl font-semibold text-xs bg-surface-2 border border-border text-fg hover:bg-surface-3 hover:text-ok hover:border-ok/40 disabled:opacity-40 disabled:cursor-not-allowed transition-all cursor-pointer flex items-center justify-center gap-2 shrink-0',
            isCompact ? 'w-11 min-w-11 max-w-11 px-0 justify-center' : 'min-w-[90px] px-3.5',
          )}
        >
          {activeCommand === 'startMission' ? (
            <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
          ) : (
            <Play className="w-4 h-4 text-ok" aria-hidden="true" />
          )}
          {!isCompact && <span>{t('commands.startMission.btn')}</span>}
        </button>
      </div>

      {/* Confirm Dialog: Arm */}
      <ConfirmDialog
        open={armDialogOpen}
        onClose={() => setArmDialogOpen(false)}
        onConfirm={handleConfirmArm}
        title={t('commands.arm.title')}
        consequence={t('commands.arm.consequence')}
        propellerWarning={true}
        blockers={blockers}
        allowBlockedOverride={allowBlockedArm}
        requireSlide={true}
        loading={activeCommand === 'arm'}
        rejectionReasons={armRejectionReasons}
      />

      {/* Confirm Dialog: Disarm In-Flight */}
      <ConfirmDialog
        open={disarmDialogOpen}
        onClose={() => setDisarmDialogOpen(false)}
        onConfirm={handleConfirmDisarm}
        title={t('commands.disarm.flightTitle')}
        consequence={t('commands.disarm.flightConsequence')}
        requireSlide={true}
        loading={activeCommand === 'disarm'}
      />

      {/* Confirm Dialog: Takeoff */}
      <ConfirmDialog
        open={takeoffDialogOpen}
        onClose={() => setTakeoffDialogOpen(false)}
        onConfirm={handleConfirmTakeoff}
        title={t('commands.takeoff.title')}
        consequence={t('commands.takeoff.consequence', { alt: takeoffAlt })}
        requireSlide={true}
        loading={activeCommand === 'takeoff'}
      >
        <div className="space-y-2 pt-1">
          <label htmlFor="takeoff-alt-input" className="text-xs font-semibold text-fg">
            {t('commands.takeoff.altLabel')}
          </label>
          <div className="flex items-center gap-3">
            <input
              id="takeoff-alt-input"
              type="number"
              min={1}
              max={120}
              value={takeoffAlt}
              onChange={(e) => setTakeoffAlt(Number(e.target.value))}
              className="min-h-touch w-28 px-3 py-2 rounded-lg bg-surface-2 border border-border text-sm font-bold text-fg outline-none focus:border-info"
            />
            <span className="text-sm font-semibold text-fg-muted">{t('commands.takeoff.meterRange')}</span>
          </div>
        </div>
      </ConfirmDialog>

      {/* Confirm Dialog: Start Mission */}
      <ConfirmDialog
        open={startMissionDialogOpen}
        onClose={() => setStartMissionDialogOpen(false)}
        onConfirm={handleConfirmStartMission}
        title={t('commands.startMission.title')}
        consequence={t('commands.startMission.consequence')}
        requireSlide={true}
        loading={activeCommand === 'startMission'}
      />
    </>
  )
}
