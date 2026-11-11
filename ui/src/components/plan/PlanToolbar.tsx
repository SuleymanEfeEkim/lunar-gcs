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
import { Button } from '@/components/ui/Button'
import { StatusBadge } from '@/components/ui/StatusBadge'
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
        <div className="flex items-center gap-1 bg-surface-2 p-0.5 rounded-ctl border border-border">
          <button
            type="button"
            data-testid="plan-tab-mission"
            onClick={() => setActiveTab('mission')}
            className={cn(
              'min-h-touch px-3 py-1.5 rounded-ctl text-control font-medium flex items-center gap-1.5 transition-colors cursor-pointer',
              activeTab === 'mission'
                ? 'bg-info-bg text-info font-semibold'
                : 'text-fg-muted hover:text-fg hover:bg-surface-2',
            )}
          >
            <MapPin className="w-4 h-4 shrink-0" aria-hidden="true" />
            <span>{t('plan.tabs.mission')}</span>
          </button>

          <button
            type="button"
            data-testid="plan-tab-fence"
            onClick={() => setActiveTab('fence')}
            className={cn(
              'min-h-touch px-3 py-1.5 rounded-ctl text-control font-medium flex items-center gap-1.5 transition-colors cursor-pointer',
              activeTab === 'fence'
                ? 'bg-info-bg text-info font-semibold'
                : 'text-fg-muted hover:text-fg hover:bg-surface-2',
            )}
          >
            <Shield className="w-4 h-4 shrink-0" aria-hidden="true" />
            <span>{t('plan.tabs.fence')}</span>
          </button>

          <button
            type="button"
            data-testid="plan-tab-rally"
            onClick={() => setActiveTab('rally')}
            className={cn(
              'min-h-touch px-3 py-1.5 rounded-ctl text-control font-medium flex items-center gap-1.5 transition-colors cursor-pointer',
              activeTab === 'rally'
                ? 'bg-info-bg text-info font-semibold'
                : 'text-fg-muted hover:text-fg hover:bg-surface-2',
            )}
          >
            <Flag className="w-4 h-4 shrink-0" aria-hidden="true" />
            <span>{t('plan.tabs.rally')}</span>
          </button>
        </div>

        {/* Center / Right: Default Alt & Actions */}
        <div className="flex items-center flex-wrap gap-2">
          {/* Default Altitude */}
          <div className="flex items-center gap-1.5 bg-surface-2 px-2.5 py-1 rounded-ctl border border-border text-meta">
            <span className="text-fg-muted whitespace-nowrap">
              {t('plan.toolbar.defaultAlt')}:
            </span>
            <input
              type="number"
              min={1}
              max={120}
              value={defaultAltitude}
              onChange={(e) => setDefaultAltitude(Math.max(1, Math.min(120, Number(e.target.value))))}
              className="w-14 px-1.5 py-0.5 rounded-ctl bg-surface border border-border text-fg font-semibold tabular-nums text-center outline-none focus:border-info"
              aria-label={t('plan.toolbar.defaultAlt')}
            />
            <span className="text-fg-muted">m</span>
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
          <Button
            kind="secondary"
            data-testid="plan-open-button"
            onClick={() => fileInputRef.current?.click()}
            title={t('plan.toolbar.open')}
            icon={<FolderOpen className="w-4 h-4 text-fg-muted" aria-hidden="true" />}
          >
            {t('plan.toolbar.open')}
          </Button>

          <Button
            kind="secondary"
            data-testid="plan-save-button"
            onClick={handleSavePlan}
            title={t('plan.toolbar.save')}
            icon={<Save className="w-4 h-4 text-fg-muted" aria-hidden="true" />}
          >
            {t('plan.toolbar.save')}
          </Button>

          <div className="w-[1px] h-7 bg-border hidden sm:block" aria-hidden="true" />

          {/* Download from Vehicle */}
          <Button
            kind="secondary"
            data-testid="plan-download-button"
            disabled={!isConnected || isTransferring}
            disabledReason={disabledTooltip ?? t('plan.toolbar.download')}
            onClick={() => void handleDownload()}
            icon={
              isTransferring && progress && !progress.isUpload ? (
                <Loader2 className="w-4 h-4 animate-spin text-info" aria-hidden="true" />
              ) : (
                <ArrowDownToLine className="w-4 h-4 text-fg-muted" aria-hidden="true" />
              )
            }
          >
            {t('plan.toolbar.download')}
          </Button>

          {/* Upload to Vehicle: Primary action */}
          <Button
            kind="primary"
            data-testid="plan-upload-button"
            disabled={!isConnected || isTransferring}
            disabledReason={disabledTooltip ?? t('plan.toolbar.upload')}
            onClick={() => void handleStartUpload()}
            icon={
              isTransferring && progress && progress.isUpload ? (
                <Loader2 className="w-4 h-4 animate-spin text-white" aria-hidden="true" />
              ) : (
                <ArrowUpFromLine className="w-4 h-4 text-white" aria-hidden="true" />
              )
            }
          >
            {t('plan.toolbar.upload')}
          </Button>

          {/* Clear Vehicle Mission */}
          <Button
            kind="ghost"
            data-testid="plan-clear-button"
            disabled={!isConnected || isTransferring}
            disabledReason={disabledTooltip ?? t('plan.toolbar.clear')}
            onClick={() => setClearDialogOpen(true)}
            icon={<Trash2 className="w-4 h-4 text-fg-muted" aria-hidden="true" />}
          >
            {t('plan.toolbar.clear')}
          </Button>
        </div>

        {/* Status Line: Vehicle vs Draft Truth */}
        <div
          data-testid="plan-status-line"
          className="w-full flex flex-wrap items-center justify-between gap-2 pt-2 border-t border-border text-meta"
        >
          {/* Left: Reading / Error / Status counts */}
          <div className="flex items-center flex-wrap gap-2.5">
            {isReadingVehicle ? (
              <div
                data-testid="plan-status-reading"
                className="flex items-center gap-1.5 text-info font-medium"
              >
                <Loader2 className="w-3.5 h-3.5 animate-spin" aria-hidden="true" />
                <span>{t('plan.status.reading', 'Araçtaki görev okunuyor…')}</span>
              </div>
            ) : vehicleMissionError ? (
              <div
                data-testid="plan-status-error"
                className="flex items-center flex-wrap gap-2 text-danger font-medium"
              >
                <AlertCircle className="w-4 h-4 shrink-0" aria-hidden="true" />
                <span>{t('plan.status.readFailed', 'Araçtaki görev okunamadı')}: {vehicleMissionError}</span>
                <button
                  type="button"
                  data-testid="plan-retry-read-button"
                  onClick={() => void readVehicleMission()}
                  className="min-h-touch px-2.5 py-1 rounded-ctl bg-surface border border-border text-fg font-medium text-meta flex items-center gap-1 cursor-pointer hover:bg-surface-2 transition-colors"
                >
                  <RotateCw className="w-3.5 h-3.5" aria-hidden="true" />
                  <span>{t('plan.status.retryRead', 'Tekrar oku')}</span>
                </button>
              </div>
            ) : (
              <div className="flex items-center flex-wrap gap-2.5">
                {/* Vehicle Mission Status */}
                <span className="flex items-center gap-1 text-fg">
                  <span className="text-fg-muted">Araçta:</span>
                  <span className="font-semibold tabular-nums">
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
                  <span className="text-fg-muted">Taslak:</span>
                  <span className="font-semibold tabular-nums text-fg">{draftCount} nokta</span>
                  <span className="text-fg-muted">—</span>
                  {draftCount === 0 ? (
                    <StatusBadge tone="neutral">{t('plan.status.emptyDraft', 'taslak boş')}</StatusBadge>
                  ) : onVehicle !== null && isSameAsVehicle ? (
                    <StatusBadge tone="ok" dot>
                      {t('plan.status.sameAsVehicle', 'araçtakiyle aynı')}
                    </StatusBadge>
                  ) : (
                    <StatusBadge tone="warn" dot>
                      {t('plan.status.notUploaded', 'yüklenmedi')}
                    </StatusBadge>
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
              className="min-h-touch px-3 py-1 rounded-ctl bg-info-bg border border-info/40 text-info font-medium text-meta flex items-center gap-1.5 transition-colors cursor-pointer hover:bg-info/20"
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
          className="w-full bg-surface-2 border-b border-border px-4 py-1.5 flex items-center gap-3 text-meta"
        >
          <Loader2 className="w-3.5 h-3.5 animate-spin text-info shrink-0" aria-hidden="true" />
          <span className="font-medium text-fg">
            {progress.isUpload
              ? `${t('plan.toolbar.uploading')} (${progress.done} / ${progress.total})`
              : `${t('plan.toolbar.downloading')} (${progress.done} / ${progress.total})`}
          </span>
          <div className="flex-1 bg-surface h-1.5 rounded-full overflow-hidden border border-border">
            <div
              className="bg-info h-full transition-all duration-150"
              style={{
                width: `${Math.round((progress.done / Math.max(1, progress.total)) * 100)}%`,
              }}
            />
          </div>
          <span className="text-fg-muted tabular-nums">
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
                'px-4 py-2 rounded-ctl shadow-float border flex items-center gap-2.5 text-meta font-medium pointer-events-auto transition-all animate-in fade-in select-none',
                lastToast.type === 'success'
                  ? 'bg-surface border-ok text-ok'
                  : 'bg-surface border-danger text-danger',
              )}
            >
              {lastToast.type === 'success' ? (
                <CheckCircle2 className="w-4 h-4 shrink-0 text-ok" aria-hidden="true" />
              ) : (
                <AlertCircle className="w-4 h-4 shrink-0 text-danger" aria-hidden="true" />
              )}
              <span className="truncate">{lastToast.message}</span>
              <button
                type="button"
                onClick={dismissToast}
                className="w-5 h-5 ml-1 rounded-ctl flex items-center justify-center text-fg-muted hover:text-fg hover:bg-surface-2 transition-colors cursor-pointer"
                aria-label={t('alerts.dismiss')}
              >
                <X className="w-4 h-4" aria-hidden="true" />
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
            className="fixed inset-0 z-50 flex items-center justify-center p-4 bg-scrim pointer-events-auto"
          >
            <div className="w-full max-w-md max-h-[calc(100vh-2rem)] overflow-y-auto overscroll-contain bg-surface border border-border rounded-ctl shadow-float p-5 space-y-4 animate-in fade-in duration-150">
              <div className="flex items-start justify-between gap-3">
                <div className="flex items-center gap-2.5 text-danger">
                  <AlertCircle className="w-5 h-5 shrink-0" aria-hidden="true" />
                  <h2 id="danger-validation-title" className="text-base font-semibold">
                    {t('plan.toolbar.validationTitle')}
                  </h2>
                </div>
                <button
                  type="button"
                  onClick={() => setDangerDialogOpen(false)}
                  className="w-8 h-8 rounded-ctl flex items-center justify-center text-fg-muted hover:text-fg hover:bg-surface-2 transition-colors cursor-pointer"
                  aria-label={t('common.close')}
                >
                  <X className="w-5 h-5" aria-hidden="true" />
                </button>
              </div>

              <p className="text-body text-fg-muted">
                {t('plan.toolbar.validationErrors')}
              </p>

              <div className="space-y-1.5 p-3 rounded-ctl bg-danger-bg border border-danger/30 text-meta">
                {validationIssues.map((issue, idx) => (
                  <div key={idx} className="flex items-start gap-2 text-danger">
                    <span className="font-bold">•</span>
                    <span>{issue.messageTr}</span>
                  </div>
                ))}
              </div>

              <div className="flex justify-end pt-2">
                <Button
                  kind="secondary"
                  onClick={() => setDangerDialogOpen(false)}
                >
                  {t('common.close')}
                </Button>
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
        <div className="space-y-1.5 p-3 rounded-ctl bg-warn-bg border border-warn/30 text-meta mt-2">
          {validationIssues.map((issue, idx) => (
            <div key={idx} className="flex items-start gap-2 text-warn">
              <AlertTriangle className="w-4 h-4 shrink-0 mt-0.5" aria-hidden="true" />
              <span>{issue.messageTr}</span>
            </div>
          ))}
        </div>
      </ConfirmDialog>
    </>
  )
}
