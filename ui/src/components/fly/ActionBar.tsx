import { useEffect, useState } from 'react'
import { createPortal } from 'react-dom'
import { useTranslation } from 'react-i18next'
import {
  AlertCircle,
  AlertTriangle,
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
import {
  areMissionsEqual,
  downloadMission,
  parsePlanJson,
  startMission,
} from '@/lib/mission'
import { useMissionStore } from '@/store/mission'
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
  const [diffDialogOpen, setDiffDialogOpen] = useState(false)
  const [vehicleMissionCount, setVehicleMissionCount] = useState<number>(0)
  const [draftMissionCount, setDraftMissionCount] = useState<number>(0)
  const [isCheckingMission, setIsCheckingMission] = useState(false)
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

  const handleStartMissionClick = async () => {
    setIsCheckingMission(true)
    try {
      let json: string
      try {
        json = await downloadMission()
      } catch {
        showToast('error', 'Araçtaki görev okunamadı, başlatılmadı')
        return
      }

      const { items: freshVehicleItems } = parsePlanJson(json)
      useMissionStore.setState({ onVehicle: freshVehicleItems })

      const validVehicleItems = freshVehicleItems.filter((it) => it.seq !== 0)
      if (validVehicleItems.length === 0) {
        showToast('error', 'Araçta görev yok. Önce Plan sayfasından yükleyin.')
        return
      }

      const draft = useMissionStore.getState().draft
      const validDraft = draft.filter((it) => it.seq !== 0)

      setVehicleMissionCount(validVehicleItems.length)
      setDraftMissionCount(validDraft.length)

      if (validDraft.length > 0 && !areMissionsEqual(validDraft, validVehicleItems)) {
        setDiffDialogOpen(true)
      } else {
        setStartMissionDialogOpen(true)
      }
    } finally {
      setIsCheckingMission(false)
    }
  }

  const handleUploadAndStart = async () => {
    setDiffDialogOpen(false)
    await executeCommand('startMission', async () => {
      const res = await useMissionStore.getState().upload(false, false)
      if (!res.success) {
        throw new Error(res.error || (res.issues?.[0]?.messageTr ?? 'Yükleme başarısız'))
      }
      await startMission()
    })
  }

  const handleStartVehicleOnly = async () => {
    setDiffDialogOpen(false)
    await executeCommand('startMission', () => startMission())
  }

  const handleCancelDiff = () => {
    setDiffDialogOpen(false)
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
          disabled={!isConnected || !armed || isBusy || isCheckingMission}
          title={
            !isConnected
              ? t('topbar.notConnected')
              : !armed
                ? 'Aracı önce Arm edin'
                : (isCompact ? t('commands.startMission.btn') : undefined)
          }
          aria-label={t('commands.startMission.btn')}
          onClick={() => void handleStartMissionClick()}
          className={cn(
            'min-h-touch py-2.5 rounded-xl font-semibold text-xs bg-surface-2 border border-border text-fg hover:bg-surface-3 hover:text-ok hover:border-ok/40 disabled:opacity-40 disabled:cursor-not-allowed transition-all cursor-pointer flex items-center justify-center gap-2 shrink-0',
            isCompact ? 'w-11 min-w-11 max-w-11 px-0 justify-center' : 'min-w-[90px] px-3.5',
          )}
        >
          {activeCommand === 'startMission' || isCheckingMission ? (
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

      {/* Confirm Dialog: Start Mission (when draft is same or empty) */}
      <ConfirmDialog
        open={startMissionDialogOpen}
        onClose={() => setStartMissionDialogOpen(false)}
        onConfirm={handleConfirmStartMission}
        title={t('commands.startMission.title')}
        consequence={`Araçtaki ${vehicleMissionCount || (useMissionStore.getState().onVehicle?.filter((it) => it.seq !== 0).length ?? 0)} noktadan oluşan görev başlatılacak. Araç otonom olarak rotayı takip edecek.`}
        requireSlide={true}
        loading={activeCommand === 'startMission'}
      />

      {/* Diff Dialog: Araçtaki görev farklı */}
      {diffDialogOpen &&
        createPortal(
          <div
            role="dialog"
            aria-modal="true"
            aria-labelledby="mission-diff-title"
            className="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/60 pointer-events-auto select-none"
          >
            <div className="w-full max-w-md max-h-[calc(100vh-2rem)] overflow-y-auto overscroll-contain bg-surface border border-warning/40 rounded-xl shadow-2xl p-5 space-y-4 animate-in fade-in zoom-in-95 duration-150">
              <div className="flex items-start justify-between gap-3">
                <div className="flex items-center gap-2.5 text-warning">
                  <AlertTriangle className="w-6 h-6 shrink-0" aria-hidden="true" />
                  <h2 id="mission-diff-title" className="text-lg font-bold text-fg">
                    Araçtaki görev farklı
                  </h2>
                </div>
                <button
                  type="button"
                  onClick={handleCancelDiff}
                  className="w-8 h-8 rounded-lg flex items-center justify-center text-fg-muted hover:text-fg hover:bg-surface-2 transition-colors cursor-pointer"
                  aria-label={t('common.close')}
                >
                  <X className="w-5 h-5" aria-hidden="true" />
                </button>
              </div>

              <div className="space-y-2 text-sm text-fg">
                <p>
                  Araçtaki görev ile plan sayfasındaki taslağınız birbirinden farklı:
                </p>
                <div className="p-3 rounded-lg bg-surface-2 border border-border space-y-1.5 font-mono text-xs">
                  <div className="flex justify-between">
                    <span className="text-fg-muted">Araçta:</span>
                    <span className="font-bold text-fg">{vehicleMissionCount} nokta</span>
                  </div>
                  <div className="flex justify-between">
                    <span className="text-fg-muted">Taslakta:</span>
                    <span className="font-bold text-warning">{draftMissionCount} nokta</span>
                  </div>
                </div>
                <p className="text-xs text-fg-muted">
                  Hangi görevi başlatmak istersiniz?
                </p>
              </div>

              <div className="flex flex-col gap-2 pt-2">
                {/* 1. Taslağı yükle ve başlat */}
                <button
                  type="button"
                  data-testid="start-mission-upload-and-start"
                  onClick={() => void handleUploadAndStart()}
                  className="min-h-touch w-full px-4 py-2.5 rounded-xl bg-ok text-white font-bold text-sm hover:bg-ok/90 transition-colors shadow-md cursor-pointer flex items-center justify-center gap-2"
                >
                  <Play className="w-4 h-4 fill-white" aria-hidden="true" />
                  <span>Taslağı yükle ve başlat</span>
                </button>

                {/* 2. Araçtakini başlat */}
                <button
                  type="button"
                  data-testid="start-mission-start-vehicle"
                  onClick={() => void handleStartVehicleOnly()}
                  className="min-h-touch w-full px-4 py-2.5 rounded-xl bg-surface-2 hover:bg-surface-3 border border-border text-fg font-bold text-sm transition-colors cursor-pointer flex items-center justify-center gap-2"
                >
                  <Play className="w-4 h-4 text-info" aria-hidden="true" />
                  <span>Araçtakini başlat</span>
                </button>

                {/* 3. İptal */}
                <button
                  type="button"
                  data-testid="start-mission-cancel"
                  onClick={handleCancelDiff}
                  className="min-h-touch w-full px-4 py-2 rounded-xl bg-transparent hover:bg-surface-2 text-fg-muted hover:text-fg font-semibold text-sm transition-colors cursor-pointer"
                >
                  <span>İptal</span>
                </button>
              </div>
            </div>
          </div>,
          document.body,
        )}
    </>
  )
}
