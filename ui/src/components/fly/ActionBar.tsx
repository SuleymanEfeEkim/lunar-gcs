import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import {
  AlertCircle,
  CheckCircle2,
  ChevronUp,
  Home,
  Loader2,
  PlaneLanding,
  PlaneTakeoff,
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
import { useConnection } from '@/store/connection'
import { ConfirmDialog } from './ConfirmDialog'
import { cn } from '@/lib/utils'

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
  const [toast, setToast] = useState<{ type: 'success' | 'error'; message: string } | null>(null)

  const [armDialogOpen, setArmDialogOpen] = useState(false)
  const [disarmDialogOpen, setDisarmDialogOpen] = useState(false)
  const [takeoffDialogOpen, setTakeoffDialogOpen] = useState(false)
  const [takeoffAlt, setTakeoffAlt] = useState(10)
  const [blockers, setBlockers] = useState<string[]>([])

  const showToast = (type: 'success' | 'error', message: string) => {
    setToast({ type, message })
    window.setTimeout(() => {
      setToast((cur) => (cur?.message === message ? null : cur))
    }, 5000)
  }

  const handleOpenArm = async () => {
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
    setArmDialogOpen(false)
    await executeCommand('arm', () => cmdArm(false))
  }

  const handleConfirmDisarm = async () => {
    setDisarmDialogOpen(false)
    await executeCommand('disarm', () => cmdDisarm(false))
  }

  const handleConfirmTakeoff = async () => {
    setTakeoffDialogOpen(false)
    await executeCommand('takeoff', () => cmdTakeoff(takeoffAlt))
  }

  const handleModeChange = (e: React.ChangeEvent<HTMLSelectElement>) => {
    const nextMode = Number(e.target.value)
    void executeCommand('mode', () => cmdSetMode(nextMode))
  }

  const disabledTooltip = !isConnected ? t('topbar.notConnected') : undefined
  const isBusy = activeCommand != null

  return (
    <>
      {/* Toast Notification Layer */}
      {toast && (
        <div
          role="status"
          data-testid="action-bar-toast"
          className={cn(
            'fixed bottom-24 left-1/2 -translate-x-1/2 z-40 px-4 py-2.5 rounded-xl shadow-xl border flex items-center gap-2.5 text-sm font-semibold pointer-events-auto transition-all animate-in fade-in slide-in-from-bottom-2',
            toast.type === 'success'
              ? 'bg-ok/95 border-ok text-white'
              : 'bg-danger/95 border-danger text-white',
          )}
        >
          {toast.type === 'success' ? (
            <CheckCircle2 className="w-5 h-5 shrink-0" aria-hidden="true" />
          ) : (
            <AlertCircle className="w-5 h-5 shrink-0" aria-hidden="true" />
          )}
          <span>{toast.message}</span>
          <button
            type="button"
            onClick={() => setToast(null)}
            className="w-5 h-5 ml-1 rounded flex items-center justify-center opacity-80 hover:opacity-100 transition-opacity cursor-pointer"
            aria-label={t('alerts.dismiss')}
          >
            <X className="w-4 h-4" aria-hidden="true" />
          </button>
        </div>
      )}

      {/* Main Action Bar */}
      <div
        data-testid="action-bar"
        aria-label={t('commands.barLabel')}
        className="flex items-center gap-2 p-2 rounded-2xl bg-surface/90 dark:bg-surface/95 backdrop-blur-md border border-border shadow-2xl pointer-events-auto select-none"
      >
        {/* Arm / Disarm Button */}
        {armed ? (
          <button
            type="button"
            data-testid="cmd-disarm-button"
            disabled={!isConnected || isBusy}
            title={disabledTooltip}
            onClick={handleOpenDisarm}
            className="min-h-touch min-w-[96px] px-4 py-2.5 rounded-xl font-bold text-sm bg-danger text-white hover:bg-danger/90 disabled:opacity-40 disabled:cursor-not-allowed transition-all cursor-pointer flex items-center justify-center gap-2 shadow-md"
          >
            {activeCommand === 'disarm' ? (
              <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
            ) : (
              <Power className="w-4 h-4" aria-hidden="true" />
            )}
            <span>Disarm</span>
          </button>
        ) : (
          <button
            type="button"
            data-testid="cmd-arm-button"
            disabled={!isConnected || isBusy}
            title={disabledTooltip}
            onClick={() => void handleOpenArm()}
            className="min-h-touch min-w-[96px] px-4 py-2.5 rounded-xl font-bold text-sm bg-ok text-white hover:bg-ok/90 disabled:opacity-40 disabled:cursor-not-allowed transition-all cursor-pointer flex items-center justify-center gap-2 shadow-md"
          >
            {activeCommand === 'arm' ? (
              <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
            ) : (
              <Power className="w-4 h-4" aria-hidden="true" />
            )}
            <span>Arm</span>
          </button>
        )}

        <div className="w-[1px] h-8 bg-border" aria-hidden="true" />

        {/* Flight Mode Select */}
        <div className="relative">
          <select
            data-testid="cmd-mode-select"
            value={customMode}
            disabled={!isConnected || isBusy}
            title={disabledTooltip}
            onChange={handleModeChange}
            aria-label={t('telemetry.mode')}
            className="min-h-touch h-11 px-3.5 pr-8 rounded-xl font-semibold text-xs bg-surface-2 border border-border text-fg hover:border-info disabled:opacity-40 disabled:cursor-not-allowed transition-colors cursor-pointer appearance-none outline-none focus-visible:ring-2 focus-visible:ring-info"
          >
            {COPTER_MODES.map((m) => (
              <option key={m.id} value={m.id}>
                {m.name} ({m.id})
              </option>
            ))}
          </select>
          <div className="absolute right-2.5 top-1/2 -translate-y-1/2 pointer-events-none text-fg-muted">
            <ChevronUp className="w-3.5 h-3.5 rotate-180" aria-hidden="true" />
          </div>
        </div>

        {/* Takeoff Button */}
        <button
          type="button"
          data-testid="cmd-takeoff-button"
          disabled={!isConnected || isBusy}
          title={disabledTooltip}
          onClick={handleOpenTakeoff}
          className="min-h-touch min-w-[90px] px-3.5 py-2.5 rounded-xl font-semibold text-xs bg-surface-2 border border-border text-fg hover:bg-surface-3 hover:text-info hover:border-info/40 disabled:opacity-40 disabled:cursor-not-allowed transition-all cursor-pointer flex items-center justify-center gap-2"
        >
          {activeCommand === 'takeoff' ? (
            <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
          ) : (
            <PlaneTakeoff className="w-4 h-4 text-info" aria-hidden="true" />
          )}
          <span>{t('commands.takeoff.btn')}</span>
        </button>

        {/* Land Button */}
        <button
          type="button"
          data-testid="cmd-land-button"
          disabled={!isConnected || isBusy}
          title={disabledTooltip}
          onClick={() => void executeCommand('land', cmdLand)}
          className="min-h-touch min-w-[80px] px-3.5 py-2.5 rounded-xl font-semibold text-xs bg-surface-2 border border-border text-fg hover:bg-surface-3 hover:text-warning hover:border-warning/40 disabled:opacity-40 disabled:cursor-not-allowed transition-all cursor-pointer flex items-center justify-center gap-2"
        >
          {activeCommand === 'land' ? (
            <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
          ) : (
            <PlaneLanding className="w-4 h-4 text-warning" aria-hidden="true" />
          )}
          <span>{t('commands.land.btn')}</span>
        </button>

        {/* RTL Button */}
        <button
          type="button"
          data-testid="cmd-rtl-button"
          disabled={!isConnected || isBusy}
          title={disabledTooltip}
          onClick={() => void executeCommand('rtl', cmdRtl)}
          className="min-h-touch min-w-[80px] px-3.5 py-2.5 rounded-xl font-semibold text-xs bg-surface-2 border border-border text-fg hover:bg-surface-3 hover:text-info hover:border-info/40 disabled:opacity-40 disabled:cursor-not-allowed transition-all cursor-pointer flex items-center justify-center gap-2"
        >
          {activeCommand === 'rtl' ? (
            <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
          ) : (
            <Home className="w-4 h-4 text-info" aria-hidden="true" />
          )}
          <span>RTL</span>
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
    </>
  )
}
