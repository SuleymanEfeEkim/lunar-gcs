import { useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { useTranslation } from 'react-i18next'
import {
  AlertCircle,
  AlertTriangle,
  ArrowDownToLine,
  ArrowUpFromLine,
  CheckCircle2,
  Flag,
  FolderOpen,
  Loader2,
  MapPin,
  RotateCw,
  Save,
  Shield,
  Trash2,
  X,
} from 'lucide-react'
import { useMissionStore } from '@/store/mission'
import { useConnection } from '@/store/connection'
import { ConfirmDialog } from '@/components/fly/ConfirmDialog'
import { cn } from '@/lib/utils'
import { areMissionsEqual, type ValidationIssue } from '@/lib/mission'

export function PlanToolbar() {
  const { t } = useTranslation()
  const fileInputRef = useRef<HTMLInputElement | null>(null)

  const draft = useMissionStore((s) => s.draft)
  const onVehicle = useMissionStore((s) => s.onVehicle)
  const isReadingVehicle = useMissionStore((s) => s.isReadingVehicle)
  const vehicleMissionError = useMissionStore((s) => s.vehicleMissionError)
  const readVehicleMission = useMissionStore((s) => s.readVehicleMission)
  const copyVehicleToDraft = useMissionStore((s) => s.copyVehicleToDraft)

  const activeTab = useMissionStore((s) => s.activeTab)
  const setActiveTab = useMissionStore((s) => s.setActiveTab)
  const defaultAltitude = useMissionStore((s) => s.defaultAltitude)
  const setDefaultAltitude = useMissionStore((s) => s.setDefaultAltitude)
  const progress = useMissionStore((s) => s.progress)
  const isTransferring = useMissionStore((s) => s.isTransferring)
  const lastToast = useMissionStore((s) => s.lastToast)
  const dismissToast = useMissionStore((s) => s.dismissToast)
  const showToast = useMissionStore((s) => s.showToast)

  const validate = useMissionStore((s) => s.validate)
  const upload = useMissionStore((s) => s.upload)
  const download = useMissionStore((s) => s.download)
  const clear = useMissionStore((s) => s.clear)
  const loadPlan = useMissionStore((s) => s.loadPlan)
  const exportPlan = useMissionStore((s) => s.exportPlan)

  const connectionStatus = useConnection((s) => s.status)
  const isConnected = connectionStatus === 'connected'

  const validDraftItems = draft.filter((it) => it.seq !== 0)
  const draftCount = validDraftItems.length
  const vehicleCount = onVehicle ? onVehicle.filter((it) => it.seq !== 0).length : null
  const isSameAsVehicle = onVehicle != null && areMissionsEqual(draft, onVehicle)

  const [clearDialogOpen, setClearDialogOpen] = useState(false)
  const [validationIssues, setValidationIssues] = useState<ValidationIssue[]>([])
  const [dangerDialogOpen, setDangerDialogOpen] = useState(false)
  const [warnDialogOpen, setWarnDialogOpen] = useState(false)

  const handleFileOpen = (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0]
    if (!file) return

    const reader = new FileReader()
    reader.onload = (event) => {
      try {
        const text = event.target?.result as string
        loadPlan(text)
        showToast('success', t('plan.toast.loaded'))
      } catch (err) {
        showToast('error', String(err))
      } finally {
        if (fileInputRef.current) {
          fileInputRef.current.value = ''
        }
      }
    }
    reader.onerror = () => {
      showToast('error', 'Dosya okunamadı')
      if (fileInputRef.current) fileInputRef.current.value = ''
    }
    reader.readAsText(file)
  }

  const handleSavePlan = () => {
    try {
      const json = exportPlan()
      const blob = new Blob([json], { type: 'application/json' })
      const url = URL.createObjectURL(blob)
      const a = document.createElement('a')
      a.href = url
      a.download = 'mission.plan'
      document.body.appendChild(a)
      a.click()
      document.body.removeChild(a)
      URL.revokeObjectURL(url)
      showToast('success', t('plan.toast.saved'))
    } catch (err) {
      showToast('error', String(err))
    }
  }

  const handleStartUpload = async () => {
    try {
      const issues = await validate(false)
      const dangers = issues.filter((i) => i.severity === 'danger')
      const warns = issues.filter((i) => i.severity === 'warn')

      if (dangers.length > 0) {
        setValidationIssues(dangers)
        setDangerDialogOpen(true)
        return
      }

      if (warns.length > 0) {
        setValidationIssues(warns)
        setWarnDialogOpen(true)
        return
      }

      // No issues -> upload directly
      await performUpload(false)
    } catch (err) {
      showToast('error', String(err))
    }
  }

  const performUpload = async (confirmedWarn: boolean) => {
    setWarnDialogOpen(false)
    const result = await upload(confirmedWarn, false)
    if (result.success) {
      showToast('success', t('plan.toast.uploadOk'))
    } else if (result.error) {
      showToast('error', result.error)
    }
  }

  const handleDownload = async () => {
    const success = await download()
    if (success) {
      showToast('success', t('plan.toast.downloadOk'))
    }
  }

  const handleClear = async () => {
    setClearDialogOpen(false)
    const success = await clear()
    if (success) {
      showToast('success', t('plan.toast.clearOk'))
    }
  }

  const disabledTooltip = !isConnected ? t('topbar.notConnected') : undefined

  return (
    <>
      <header
        data-testid="plan-toolbar"
        className="flex flex-wrap items-center justify-between gap-2 p-2 bg-surface border-b border-border select-none shrink-0"
      >
        {/* Left: Mode / Category Tabs */}
        <div className="flex items-center gap-1 bg-surface-2 p-1 rounded-xl border border-border">
          <button
            type="button"
            data-testid="plan-tab-mission"
            onClick={() => setActiveTab('mission')}
            className={cn(
              'min-h-touch px-3 py-1.5 rounded-lg text-xs font-bold flex items-center gap-1.5 transition-all cursor-pointer',
              activeTab === 'mission'
                ? 'bg-primary text-primary-fg shadow-sm'
                : 'text-fg-muted hover:text-fg hover:bg-surface-3',
            )}
          >
            <MapPin className="w-4 h-4" aria-hidden="true" />
            <span>{t('plan.tabs.mission')}</span>
          </button>

          <button
            type="button"
            data-testid="plan-tab-fence"
            onClick={() => setActiveTab('fence')}
            className={cn(
              'min-h-touch px-3 py-1.5 rounded-lg text-xs font-bold flex items-center gap-1.5 transition-all cursor-pointer',
              activeTab === 'fence'
                ? 'bg-primary text-primary-fg shadow-sm'
                : 'text-fg-muted hover:text-fg hover:bg-surface-3',
            )}
          >
            <Shield className="w-4 h-4" aria-hidden="true" />
            <span>{t('plan.tabs.fence')}</span>
          </button>

          <button
            type="button"
            data-testid="plan-tab-rally"
            onClick={() => setActiveTab('rally')}
            className={cn(
              'min-h-touch px-3 py-1.5 rounded-lg text-xs font-bold flex items-center gap-1.5 transition-all cursor-pointer',
              activeTab === 'rally'
                ? 'bg-primary text-primary-fg shadow-sm'
                : 'text-fg-muted hover:text-fg hover:bg-surface-3',
            )}
          >
            <Flag className="w-4 h-4" aria-hidden="true" />
            <span>{t('plan.tabs.rally')}</span>
          </button>
        </div>

        {/* Center / Right: Default Alt & Actions */}
        <div className="flex items-center flex-wrap gap-2">
          {/* Default Altitude */}
          <div className="flex items-center gap-1.5 bg-surface-2 px-2.5 py-1 rounded-xl border border-border text-xs">
            <span className="font-semibold text-fg-muted whitespace-nowrap">
              {t('plan.toolbar.defaultAlt')}:
            </span>
            <input
              type="number"
              min={1}
              max={120}
              value={defaultAltitude}
              onChange={(e) => setDefaultAltitude(Math.max(1, Math.min(120, Number(e.target.value))))}
              className="w-14 px-1.5 py-0.5 rounded bg-surface border border-border text-fg font-bold text-center outline-none focus:border-info"
              aria-label={t('plan.toolbar.defaultAlt')}
            />
            <span className="text-fg-muted font-bold">m</span>
          </div>

          <div className="w-[1px] h-7 bg-border hidden sm:block" aria-hidden="true" />

          {/* Open / Save Plan File */}
          <input
            ref={fileInputRef}
            type="file"
            accept=".plan,application/json"
            onChange={handleFileOpen}
            className="hidden"
            aria-hidden="true"
          />
          <button
            type="button"
            data-testid="plan-open-button"
            onClick={() => fileInputRef.current?.click()}
            title={t('plan.toolbar.open')}
            className="min-h-touch px-3 py-1.5 rounded-xl bg-surface-2 hover:bg-surface-3 border border-border text-fg font-semibold text-xs flex items-center gap-1.5 transition-colors cursor-pointer"
          >
            <FolderOpen className="w-4 h-4 text-info" aria-hidden="true" />
            <span>{t('plan.toolbar.open')}</span>
          </button>

          <button
            type="button"
            data-testid="plan-save-button"
            onClick={handleSavePlan}
            title={t('plan.toolbar.save')}
            className="min-h-touch px-3 py-1.5 rounded-xl bg-surface-2 hover:bg-surface-3 border border-border text-fg font-semibold text-xs flex items-center gap-1.5 transition-colors cursor-pointer"
          >
            <Save className="w-4 h-4 text-info" aria-hidden="true" />
            <span>{t('plan.toolbar.save')}</span>
          </button>

          <div className="w-[1px] h-7 bg-border hidden sm:block" aria-hidden="true" />

          {/* Download from Vehicle */}
          <button
            type="button"
            data-testid="plan-download-button"
            disabled={!isConnected || isTransferring}
            title={disabledTooltip ?? t('plan.toolbar.download')}
            onClick={() => void handleDownload()}
            className="min-h-touch px-3 py-1.5 rounded-xl bg-surface-2 hover:bg-surface-3 border border-border text-fg disabled:opacity-40 disabled:cursor-not-allowed font-semibold text-xs flex items-center gap-1.5 transition-colors cursor-pointer"
          >
            {isTransferring && progress && !progress.isUpload ? (
              <Loader2 className="w-4 h-4 animate-spin text-info" aria-hidden="true" />
            ) : (
              <ArrowDownToLine className="w-4 h-4 text-info" aria-hidden="true" />
            )}
            <span>{t('plan.toolbar.download')}</span>
          </button>

          {/* Upload to Vehicle */}
          <button
            type="button"
            data-testid="plan-upload-button"
            disabled={!isConnected || isTransferring}
            title={disabledTooltip ?? t('plan.toolbar.upload')}
            onClick={() => void handleStartUpload()}
            className="min-h-touch px-3.5 py-1.5 rounded-xl bg-ok text-white hover:bg-ok/90 disabled:opacity-40 disabled:cursor-not-allowed font-bold text-xs flex items-center gap-1.5 transition-colors shadow-sm cursor-pointer"
          >
            {isTransferring && progress && progress.isUpload ? (
              <Loader2 className="w-4 h-4 animate-spin text-white" aria-hidden="true" />
            ) : (
              <ArrowUpFromLine className="w-4 h-4 text-white" aria-hidden="true" />
            )}
            <span>{t('plan.toolbar.upload')}</span>
          </button>

          {/* Clear Vehicle Mission */}
          <button
            type="button"
            data-testid="plan-clear-button"
            disabled={!isConnected || isTransferring}
            title={disabledTooltip ?? t('plan.toolbar.clear')}
            onClick={() => setClearDialogOpen(true)}
            className="min-h-touch px-3 py-1.5 rounded-xl bg-surface-2 hover:bg-danger/10 hover:text-danger hover:border-danger/40 border border-border text-fg disabled:opacity-40 disabled:cursor-not-allowed font-semibold text-xs flex items-center gap-1.5 transition-colors cursor-pointer"
          >
            <Trash2 className="w-4 h-4 text-danger" aria-hidden="true" />
            <span>{t('plan.toolbar.clear')}</span>
          </button>
        </div>

        {/* Status Line: Vehicle vs Draft Truth */}
        <div
          data-testid="plan-status-line"
          className="w-full flex flex-wrap items-center justify-between gap-2 pt-2 border-t border-border/60 text-xs"
        >
          {/* Left: Reading / Error / Status counts */}
          <div className="flex items-center flex-wrap gap-2.5">
            {isReadingVehicle ? (
              <div
                data-testid="plan-status-reading"
                className="flex items-center gap-1.5 text-info font-semibold"
              >
                <Loader2 className="w-3.5 h-3.5 animate-spin" aria-hidden="true" />
                <span>{t('plan.status.reading', 'Araçtaki görev okunuyor…')}</span>
              </div>
            ) : vehicleMissionError ? (
              <div
                data-testid="plan-status-error"
                className="flex items-center flex-wrap gap-2 text-danger font-semibold"
              >
                <AlertCircle className="w-4 h-4 shrink-0" aria-hidden="true" />
                <span>{t('plan.status.readFailed', 'Araçtaki görev okunamadı')}: {vehicleMissionError}</span>
                <button
                  type="button"
                  data-testid="plan-retry-read-button"
                  onClick={() => void readVehicleMission()}
                  className="min-h-touch px-2.5 py-1 rounded-lg bg-surface-2 hover:bg-surface-3 border border-border text-fg font-bold text-xs flex items-center gap-1 cursor-pointer transition-colors"
                >
                  <RotateCw className="w-3.5 h-3.5" aria-hidden="true" />
                  <span>{t('plan.status.retryRead', 'Tekrar oku')}</span>
                </button>
              </div>
            ) : (
              <div className="flex items-center flex-wrap gap-2.5 font-medium">
                {/* Vehicle Mission Status */}
                <span className="flex items-center gap-1 text-fg">
                  <span className="text-fg-muted font-normal">Araçta:</span>
                  <span className="font-bold font-mono">
                    {!isConnected
                      ? 'Bağlı değil'
                      : onVehicle === null
                        ? 'Bilinmiyor'
                        : `${vehicleCount} nokta`}
                  </span>
                </span>

                <span className="text-border" aria-hidden="true">vs</span>

                {/* Draft Status */}
                <span className="flex items-center gap-1.5">
                  <span className="text-fg-muted font-normal">Taslak:</span>
                  <span className="font-bold font-mono text-fg">{draftCount} nokta</span>
                  <span className="text-fg-muted">—</span>
                  {onVehicle !== null && isSameAsVehicle ? (
                    <span className="inline-flex items-center gap-1 font-bold text-ok">
                      <CheckCircle2 className="w-3.5 h-3.5" aria-hidden="true" />
                      <span>{t('plan.status.sameAsVehicle', 'araçtakiyle aynı')}</span>
                    </span>
                  ) : (
                    <span className="inline-flex items-center gap-1 font-bold text-warning">
                      <AlertTriangle className="w-3.5 h-3.5" aria-hidden="true" />
                      <span>{t('plan.status.notUploaded', 'yüklenmedi')}</span>
                    </span>
                  )}
                </span>
              </div>
            )}
          </div>

          {/* Right: Offer to open vehicle mission into draft when draft is empty */}
          {draftCount === 0 && vehicleCount !== null && vehicleCount > 0 && (
            <button
              type="button"
              data-testid="plan-open-vehicle-mission-button"
              onClick={copyVehicleToDraft}
              className="min-h-touch px-3 py-1 rounded-lg bg-info/10 hover:bg-info/20 border border-info/40 text-info font-bold text-xs flex items-center gap-1.5 transition-colors cursor-pointer"
            >
              <span>{t('plan.status.openVehicleMission', 'Araçtaki görevi düzenlemek için aç')}</span>
            </button>
          )}
        </div>
      </header>

      {/* Transfer Progress Bar */}
      {progress && (
        <div
          data-testid="plan-transfer-progress"
          className="w-full bg-surface-2 border-b border-border px-4 py-1.5 flex items-center gap-3 text-xs"
        >
          <Loader2 className="w-3.5 h-3.5 animate-spin text-info shrink-0" aria-hidden="true" />
          <span className="font-semibold text-fg">
            {progress.isUpload
              ? `${t('plan.toolbar.uploading')} (${progress.done} / ${progress.total})`
              : `${t('plan.toolbar.downloading')} (${progress.done} / ${progress.total})`}
          </span>
          <div className="flex-1 bg-surface-3 h-2 rounded-full overflow-hidden border border-border">
            <div
              className="bg-info h-full transition-all duration-150"
              style={{
                width: `${Math.round((progress.done / Math.max(1, progress.total)) * 100)}%`,
              }}
            />
          </div>
          <span className="font-bold text-fg-muted font-mono">
            {Math.round((progress.done / Math.max(1, progress.total)) * 100)}%
          </span>
        </div>
      )}

      {/* Floating Result Toast */}
      {lastToast &&
        createPortal(
          <div
            aria-live="polite"
            className="fixed top-14 left-1/2 -translate-x-1/2 z-50 flex flex-col items-center gap-2 pointer-events-none max-w-[90vw]"
          >
            <div
              role="status"
              data-testid="plan-toast"
              className={cn(
                'px-4 py-2.5 rounded-xl shadow-2xl border flex items-center gap-2.5 text-sm font-semibold pointer-events-auto transition-all animate-in fade-in slide-in-from-top-2 select-none',
                lastToast.type === 'success'
                  ? 'bg-ok border-ok text-white shadow-ok/20'
                  : 'bg-danger border-danger text-white shadow-danger/20',
              )}
            >
              {lastToast.type === 'success' ? (
                <CheckCircle2 className="w-5 h-5 shrink-0 text-white" aria-hidden="true" />
              ) : (
                <AlertCircle className="w-5 h-5 shrink-0 text-white" aria-hidden="true" />
              )}
              <span className="truncate">{lastToast.message}</span>
              <button
                type="button"
                onClick={dismissToast}
                className="w-5 h-5 ml-1 rounded flex items-center justify-center opacity-80 hover:opacity-100 transition-opacity cursor-pointer text-white"
                aria-label={t('alerts.dismiss')}
              >
                <X className="w-4 h-4 text-white" aria-hidden="true" />
              </button>
            </div>
          </div>,
          document.body,
        )}

      {/* Confirm Dialog: Clear Vehicle Mission */}
      <ConfirmDialog
        open={clearDialogOpen}
        onClose={() => setClearDialogOpen(false)}
        onConfirm={handleClear}
        title={t('plan.toolbar.clearTitle')}
        consequence={t('plan.toolbar.clearConsequence')}
        requireSlide={true}
        loading={isTransferring}
      />

      {/* Danger Validation Dialog (Blocks upload completely) */}
      {dangerDialogOpen &&
        createPortal(
          <div
            role="dialog"
            aria-modal="true"
            aria-labelledby="danger-validation-title"
            className="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/60 pointer-events-auto"
          >
            <div className="w-full max-w-md max-h-[calc(100vh-2rem)] overflow-y-auto overscroll-contain bg-surface border border-danger/40 rounded-xl shadow-2xl p-5 space-y-4 animate-in fade-in zoom-in-95 duration-150">
              <div className="flex items-start justify-between gap-3">
                <div className="flex items-center gap-2.5 text-danger">
                  <AlertCircle className="w-6 h-6 shrink-0" aria-hidden="true" />
                  <h2 id="danger-validation-title" className="text-lg font-bold">
                    {t('plan.toolbar.validationTitle')}
                  </h2>
                </div>
                <button
                  type="button"
                  onClick={() => setDangerDialogOpen(false)}
                  className="w-8 h-8 rounded-lg flex items-center justify-center text-fg-muted hover:text-fg hover:bg-surface-2 transition-colors cursor-pointer"
                  aria-label={t('common.close')}
                >
                  <X className="w-5 h-5" aria-hidden="true" />
                </button>
              </div>

              <p className="text-sm text-fg-muted">
                {t('plan.toolbar.validationErrors')}
              </p>

              <div className="space-y-2 p-3 rounded-lg bg-danger/10 border border-danger/20 text-xs">
                {validationIssues.map((issue, idx) => (
                  <div key={idx} className="flex items-start gap-2 text-danger">
                    <span className="font-bold">•</span>
                    <span>{issue.messageTr}</span>
                  </div>
                ))}
              </div>

              <div className="flex justify-end pt-2">
                <button
                  type="button"
                  onClick={() => setDangerDialogOpen(false)}
                  className="min-h-touch px-4 py-2 rounded-xl bg-surface-2 hover:bg-surface-3 border border-border text-fg font-bold text-sm cursor-pointer"
                >
                  {t('common.close')}
                </button>
              </div>
            </div>
          </div>,
          document.body,
        )}

      {/* Warning Validation Confirm Dialog */}
      <ConfirmDialog
        open={warnDialogOpen}
        onClose={() => setWarnDialogOpen(false)}
        onConfirm={() => void performUpload(true)}
        title={t('plan.toolbar.validationTitle')}
        consequence={t('plan.toolbar.validationWarnings')}
        requireSlide={false}
        confirmText={t('plan.toolbar.upload')}
        loading={isTransferring}
      >
        <div className="space-y-2 p-3 rounded-lg bg-warning/10 border border-warning/20 text-xs mt-2">
          {validationIssues.map((issue, idx) => (
            <div key={idx} className="flex items-start gap-2 text-fg">
              <AlertTriangle className="w-4 h-4 text-warning shrink-0 mt-0.5" aria-hidden="true" />
              <span>{issue.messageTr}</span>
            </div>
          ))}
        </div>
      </ConfirmDialog>
    </>
  )
}
