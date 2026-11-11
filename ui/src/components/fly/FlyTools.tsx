import { useState } from 'react'
import { createPortal } from 'react-dom'
import { useTranslation } from 'react-i18next'
import {
  AlertCircle,
  AlertTriangle,
  CheckCircle2,
  Compass,
  Home,
  Loader2,
  Pause,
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
import { Button } from '@/components/ui/Button'
import { cn } from '@/lib/utils'

interface ToastItem {
  id: string
  type: 'success' | 'error'
  message: string
}

export function FlyTools({ className }: { className?: string }) {
  const { t } = useTranslation()
  const status = useConnection((s) => s.status)
  const telemetry = useConnection((s) => s.telemetry)
  const allowBlockedArm = useConnection((s) => s.allowBlockedArm)

  const isConnected = status === 'connected'
  const armed = telemetry?.armed ?? false
  const customMode = telemetry?.customMode ?? 0
  const altRelM = telemetry?.altRelM ?? 0

  const currentModeName =
    telemetry?.modeName ||
    COPTER_MODES.find((m) => m.id === customMode)?.name ||
    'STABILIZE'

  const [activeCommand, setActiveCommand] = useState<string | null>(null)
  const [toasts, setToasts] = useState<ToastItem[]>([])

  const [armDialogOpen, setArmDialogOpen] = useState(false)
  const [disarmDialogOpen, setDisarmDialogOpen] = useState(false)
  const [takeoffDialogOpen, setTakeoffDialogOpen] = useState(false)
  const [takeoffAlt, setTakeoffAlt] = useState(10)
  const [pauseDialogOpen, setPauseDialogOpen] = useState(false)
  const [startMissionDialogOpen, setStartMissionDialogOpen] = useState(false)
  const [diffDialogOpen, setDiffDialogOpen] = useState(false)
  const [vehicleMissionCount, setVehicleMissionCount] = useState<number>(0)
  const [draftMissionCount, setDraftMissionCount] = useState<number>(0)
  const [isCheckingMission, setIsCheckingMission] = useState(false)
  const [blockers, setBlockers] = useState<string[]>([])
  const [armRejectionReasons, setArmRejectionReasons] = useState<string[]>([])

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

  const handleOpenPause = () => {
    setPauseDialogOpen(true)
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
    await executeCommand('takeoff', async () => {
      if (!armed) await cmdArm(false)
      await cmdTakeoff(takeoffAlt)
    })
  }

  const handleConfirmPause = async () => {
    setPauseDialogOpen(false)
    await executeCommand('pause', () => cmdSetMode(17))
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

  const disabledTooltip = !isConnected ? 'Önce araca bağlanın' : undefined
  const isBusy = activeCommand != null

  return (
    <>
      {/* Toast Notification Layer */}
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
                  'px-4 py-2 rounded-ctl shadow-float border flex items-center gap-2.5 text-control font-semibold pointer-events-auto transition-[opacity,transform,background-color,border-color,color] animate-in fade-in slide-in-from-top-2 select-none',
                  toast.type === 'success'
                    ? 'bg-ok border-ok text-white'
                    : 'bg-danger border-danger text-white',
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

      {/* Fly Tools Vertical Action Strip (QGC layout, 56x56 buttons) */}
      <div
        data-testid="fly-tools"
        aria-label={t('commands.barLabel')}
        className={cn(
          'flex flex-col items-center gap-1 p-1 rounded-ctl bg-surface border border-border shadow-float select-none pointer-events-auto',
          className,
        )}
      >
        {/* 1. Arm / Disarm */}
        {armed ? (
          <Button
            kind="risky"
            data-testid="cmd-disarm-button"
            disabled={!isConnected || isBusy}
            disabledReason={disabledTooltip ?? 'Komut gönderiliyor'}
            title={disabledTooltip ?? 'Disarm'}
            aria-label="Disarm"
            onClick={handleOpenDisarm}
            className="w-14 h-14 min-h-0 min-w-0 p-0 flex flex-col items-center justify-center gap-0.5"
            icon={
              activeCommand === 'disarm' ? (
                <Loader2 className="w-[22px] h-[22px] animate-spin" aria-hidden="true" />
              ) : (
                <Power className="w-[22px] h-[22px] text-danger" aria-hidden="true" />
              )
            }
          >
            <span className="text-[12px] leading-tight font-medium text-center truncate max-w-[50px]">
              Disarm
            </span>
          </Button>
        ) : (
          <Button
            kind="risky"
            data-testid="cmd-arm-button"
            disabled={!isConnected || isBusy}
            disabledReason={disabledTooltip ?? 'Komut gönderiliyor'}
            title={disabledTooltip ?? 'Arm'}
            aria-label="Arm"
            onClick={() => void handleOpenArm()}
            className="w-14 h-14 min-h-0 min-w-0 p-0 flex flex-col items-center justify-center gap-0.5"
            icon={
              activeCommand === 'arm' ? (
                <Loader2 className="w-[22px] h-[22px] animate-spin" aria-hidden="true" />
              ) : (
                <Power className="w-[22px] h-[22px] text-warn" aria-hidden="true" />
              )
            }
          >
            <span className="text-[12px] leading-tight font-medium text-center truncate max-w-[50px]">
              Arm
            </span>
          </Button>
        )}

        {/* 2. Kalkış (Takeoff) */}
        <Button
          kind="secondary"
          data-testid="cmd-takeoff-button"
          disabled={!isConnected || isBusy}
          disabledReason={disabledTooltip ?? (isBusy ? 'Komut gönderiliyor' : undefined)}
          title={disabledTooltip ?? t('commands.takeoff.btn')}
          aria-label={t('commands.takeoff.btn')}
          onClick={handleOpenTakeoff}
          className="w-14 h-14 min-h-0 min-w-0 p-0 flex flex-col items-center justify-center gap-0.5"
          icon={
            activeCommand === 'takeoff' ? (
              <Loader2 className="w-[22px] h-[22px] animate-spin" aria-hidden="true" />
            ) : (
              <PlaneTakeoff className="w-[22px] h-[22px] text-info" aria-hidden="true" />
            )
          }
        >
          <span className="text-[12px] leading-tight font-medium text-center truncate max-w-[50px]">
            {t('commands.takeoff.btn')}
          </span>
        </Button>

        {/* 3. İniş (Land) */}
        <Button
          kind="secondary"
          data-testid="cmd-land-button"
          disabled={!isConnected || isBusy}
          disabledReason={disabledTooltip ?? (isBusy ? 'Komut gönderiliyor' : undefined)}
          title={disabledTooltip ?? t('commands.land.btn')}
          aria-label={t('commands.land.btn')}
          onClick={() => void executeCommand('land', cmdLand)}
          className="w-14 h-14 min-h-0 min-w-0 p-0 flex flex-col items-center justify-center gap-0.5"
          icon={
            activeCommand === 'land' ? (
              <Loader2 className="w-[22px] h-[22px] animate-spin" aria-hidden="true" />
            ) : (
              <PlaneLanding className="w-[22px] h-[22px] text-warn" aria-hidden="true" />
            )
          }
        >
          <span className="text-[12px] leading-tight font-medium text-center truncate max-w-[50px]">
            {t('commands.land.btn')}
          </span>
        </Button>

        {/* 4. RTL */}
        <Button
          kind="secondary"
          data-testid="cmd-rtl-button"
          disabled={!isConnected || isBusy}
          disabledReason={disabledTooltip ?? (isBusy ? 'Komut gönderiliyor' : undefined)}
          title={disabledTooltip ?? 'RTL'}
          aria-label="RTL"
          onClick={() => void executeCommand('rtl', cmdRtl)}
          className="w-14 h-14 min-h-0 min-w-0 p-0 flex flex-col items-center justify-center gap-0.5"
          icon={
            activeCommand === 'rtl' ? (
              <Loader2 className="w-[22px] h-[22px] animate-spin" aria-hidden="true" />
            ) : (
              <Home className="w-[22px] h-[22px] text-info" aria-hidden="true" />
            )
          }
        >
          <span className="text-[12px] leading-tight font-medium text-center truncate max-w-[50px]">
            RTL
          </span>
        </Button>

        {/* 5. Görev başlat (Start Mission) */}
        <Button
          kind="secondary"
          data-testid="cmd-start-mission-button"
          disabled={!isConnected || !armed || isBusy || isCheckingMission}
          disabledReason={
            !isConnected
              ? disabledTooltip
              : !armed
                ? t('commands.disarmedReason', 'Araç arm değil')
                : isBusy
                  ? 'Komut gönderiliyor'
                  : undefined
          }
          title={
            !isConnected
              ? disabledTooltip
              : !armed
                ? t('commands.disarmedReason', 'Araç arm değil')
                : t('commands.startMission.btn')
          }
          aria-label={t('commands.startMission.btn')}
          onClick={() => void handleStartMissionClick()}
          className="w-14 h-14 min-h-0 min-w-0 p-0 flex flex-col items-center justify-center gap-0.5"
          icon={
            activeCommand === 'startMission' || isCheckingMission ? (
              <Loader2 className="w-[22px] h-[22px] animate-spin" aria-hidden="true" />
            ) : (
              <Play className="w-[22px] h-[22px] text-ok" aria-hidden="true" />
            )
          }
        >
          <span className="text-[12px] leading-tight font-medium text-center truncate max-w-[50px]">
            {t('commands.startMission.btn')}
          </span>
        </Button>

        {/* 6. Duraklat (Pause / BRAKE mode 17) */}
        <Button
          kind="secondary"
          data-testid="cmd-pause-button"
          disabled={!isConnected || !armed || isBusy}
          disabledReason={
            !isConnected
              ? disabledTooltip
              : !armed
                ? t('commands.disarmedReason', 'Araç arm değil')
                : isBusy
                  ? 'Komut gönderiliyor'
                  : undefined
          }
          title={
            !isConnected
              ? disabledTooltip
              : !armed
                ? t('commands.disarmedReason', 'Araç arm değil')
                : t('commands.pause.btn', 'Duraklat')
          }
          aria-label={t('commands.pause.btn', 'Duraklat')}
          onClick={handleOpenPause}
          className="w-14 h-14 min-h-0 min-w-0 p-0 flex flex-col items-center justify-center gap-0.5"
          icon={
            activeCommand === 'pause' ? (
              <Loader2 className="w-[22px] h-[22px] animate-spin" aria-hidden="true" />
            ) : (
              <Pause className="w-[22px] h-[22px] text-warn" aria-hidden="true" />
            )
          }
        >
          <span className="text-[12px] leading-tight font-medium text-center truncate max-w-[50px]">
            {t('commands.pause.btn', 'Duraklat')}
          </span>
        </Button>

        {/* Separator */}
        <div className="w-8 h-[1px] bg-border my-0.5" aria-hidden="true" />

        {/* 7. Mode Selector Button */}
        <div className="relative w-14 h-14">
          <Button
            kind="secondary"
            data-testid="cmd-mode-button"
            disabled={!isConnected || isBusy}
            disabledReason={disabledTooltip}
            title={disabledTooltip ?? currentModeName}
            aria-label={t('telemetry.mode', 'Uçuş modu')}
            className="w-14 h-14 min-h-0 min-w-0 p-0 flex flex-col items-center justify-center gap-0.5 pointer-events-none"
          >
            <Compass className="w-[22px] h-[22px] text-info" aria-hidden="true" />
            <span className="text-[11px] leading-tight font-semibold text-center truncate max-w-[50px] px-0.5">
              {currentModeName}
            </span>
          </Button>
          <select
            data-testid="cmd-mode-select"
            value={customMode}
            disabled={!isConnected || isBusy}
            title={disabledTooltip}
            onChange={handleModeChange}
            aria-label={t('telemetry.mode', 'Uçuş modu')}
            className="absolute inset-0 opacity-0 cursor-pointer w-full h-full disabled:cursor-not-allowed disabled:pointer-events-auto"
          >
            {COPTER_MODES.map((m) => (
              <option key={m.id} value={m.id}>
                {m.name} ({m.id})
              </option>
            ))}
          </select>
        </div>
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
              className="min-h-touch w-28 px-3 py-2 rounded-ctl bg-surface-2 border border-border text-sm font-bold text-fg outline-none focus-visible:border-info focus-visible:ring-2 focus-visible:ring-info"
            />
            <span className="text-sm font-semibold text-fg-muted">{t('commands.takeoff.meterRange')}</span>
          </div>
        </div>
      </ConfirmDialog>

      {/* Confirm Dialog: Pause (BRAKE mode 17 - non-slide confirm) */}
      <ConfirmDialog
        open={pauseDialogOpen}
        onClose={() => setPauseDialogOpen(false)}
        onConfirm={handleConfirmPause}
        title={t('commands.pause.title', 'Aracı Duraklat (BRAKE)')}
        consequence={t(
          'commands.pause.consequence',
          'Araç olduğu yerde duracak ve pozisyonunu koruyacak (BRAKE modu).',
        )}
        requireSlide={false}
        loading={activeCommand === 'pause'}
      />

      {/* Confirm Dialog: Start Mission */}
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
            className="fixed inset-0 z-50 flex items-center justify-center p-4 bg-scrim pointer-events-auto select-none"
          >
            <div className="w-full max-w-md max-h-[calc(100vh-2rem)] overflow-y-auto overscroll-contain bg-surface border border-warn rounded-ctl shadow-float p-4 space-y-4 animate-in fade-in duration-150">
              <div className="flex items-start justify-between gap-3">
                <div className="flex items-center gap-2 text-warn">
                  <AlertTriangle className="w-5 h-5 shrink-0" aria-hidden="true" />
                  <h2 id="mission-diff-title" className="text-title font-semibold text-fg">
                    Araçtaki görev farklı
                  </h2>
                </div>
                <button
                  type="button"
                  onClick={handleCancelDiff}
                  className="w-8 h-8 rounded-ctl flex items-center justify-center text-fg-muted hover:text-fg hover:bg-surface-2 transition-colors cursor-pointer"
                  aria-label={t('common.close')}
                >
                  <X className="w-4 h-4" aria-hidden="true" />
                </button>
              </div>

              <div className="space-y-2 text-body text-fg">
                <p>
                  Araçtaki görev ile plan sayfasındaki taslağınız birbirinden farklı:
                </p>
                <div className="p-3 rounded-ctl bg-surface-2 border border-border space-y-1.5 font-mono text-meta">
                  <div className="flex justify-between">
                    <span className="text-fg-muted">Araçta:</span>
                    <span className="font-bold text-fg">{vehicleMissionCount} nokta</span>
                  </div>
                  <div className="flex justify-between">
                    <span className="text-fg-muted">Taslakta:</span>
                    <span className="font-bold text-warn">{draftMissionCount} nokta</span>
                  </div>
                </div>
                <p className="text-meta text-fg-muted">
                  Hangi görevi başlatmak istersiniz?
                </p>
              </div>

              <div className="flex flex-col gap-2 pt-1">
                {/* 1. Taslağı yükle ve başlat */}
                <Button
                  kind="primary"
                  data-testid="start-mission-upload-and-start"
                  onClick={() => void handleUploadAndStart()}
                  className="w-full font-bold"
                  icon={<Play className="w-4 h-4 fill-white" aria-hidden="true" />}
                >
                  Taslağı yükle ve başlat
                </Button>

                {/* 2. Araçtakini başlat */}
                <Button
                  kind="secondary"
                  data-testid="start-mission-start-vehicle"
                  onClick={() => void handleStartVehicleOnly()}
                  className="w-full font-bold"
                  icon={<Play className="w-4 h-4 text-info" aria-hidden="true" />}
                >
                  Araçtakini başlat
                </Button>

                {/* 3. İptal */}
                <Button
                  kind="ghost"
                  data-testid="start-mission-cancel"
                  onClick={handleCancelDiff}
                  className="w-full"
                >
                  İptal
                </Button>
              </div>
            </div>
          </div>,
          document.body,
        )}
    </>
  )
}
