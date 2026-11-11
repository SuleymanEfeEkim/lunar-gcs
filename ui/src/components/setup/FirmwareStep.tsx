import { useCallback, useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import {
  AlertTriangle,
  CheckCircle2,
  Cpu,
  FileCode,
  HardDrive,
  Loader2,
  RefreshCw,
  Sparkles,
  Usb,
  XCircle,
} from 'lucide-react'
import { Button } from '@/components/ui/Button'
import { StatusBadge } from '@/components/ui/StatusBadge'
import { ConfirmDialog } from '@/components/fly/ConfirmDialog'
import {
  firmwareDetectBoard,
  firmwareFlash,
  firmwareList,
  type DetectedBoardInfo,
  type FirmwareProgress,
  type ManifestFirmware,
} from '@/lib/firmware'
import { useConnection } from '@/store/connection'

type SelectedOption = 'official' | 'beta' | 'dev' | 'custom'

export function FirmwareStep() {
  const { t } = useTranslation()
  const linkStatus = useConnection((s) => s.status)
  const linkStr = useConnection((s) => s.link)

  // Detected board state
  const [board, setBoard] = useState<DetectedBoardInfo | null>(null)
  const [isDetecting, setIsDetecting] = useState(true)
  const [detectError, setDetectError] = useState<string | null>(null)

  // Manifest firmware entries
  const [manifestList, setManifestList] = useState<ManifestFirmware[]>([])
  const [loadingManifest, setLoadingManifest] = useState(true)

  // Selection
  const [selectedOption, setSelectedOption] = useState<SelectedOption>('official')
  const [customPath, setCustomPath] = useState('')

  // Flashing lifecycle & dialog
  const [showConfirm, setShowConfirm] = useState(false)
  const [isFlashing, setIsFlashing] = useState(false)
  const [flashProgress, setFlashProgress] = useState<FirmwareProgress | null>(null)
  const [flashError, setFlashError] = useState<string | null>(null)

  // Non-USB check: if link is active and starts with udp: or tcp:
  const isConnected = linkStatus === 'connected' || linkStatus === 'waiting'
  const isNonUsb =
    isConnected &&
    linkStr != null &&
    (linkStr.toLowerCase().startsWith('udp:') ||
      linkStr.toLowerCase().startsWith('tcp:') ||
      linkStr.toLowerCase().includes('57600'))

  const refreshBoardAndManifest = useCallback(async () => {
    setIsDetecting(true)
    setLoadingManifest(true)
    setDetectError(null)
    try {
      const detected = await firmwareDetectBoard()
      setBoard(detected)
      const list = await firmwareList(
        detected?.boardId && detected.boardId > 0 ? detected.boardId : undefined
      )
      setManifestList(Array.isArray(list) ? list : [])
    } catch (err) {
      setDetectError(err instanceof Error ? err.message : String(err))
    } finally {
      setIsDetecting(false)
      setLoadingManifest(false)
    }
  }, [])

  useEffect(() => {
    let cancelled = false
    const init = async () => {
      try {
        const detected = await firmwareDetectBoard()
        if (cancelled) return
        setBoard(detected)
        const list = await firmwareList(
          detected?.boardId && detected.boardId > 0 ? detected.boardId : undefined
        )
        if (cancelled) return
        setManifestList(Array.isArray(list) ? list : [])
      } catch (err) {
        if (cancelled) return
        setDetectError(err instanceof Error ? err.message : String(err))
      } finally {
        if (!cancelled) {
          setIsDetecting(false)
          setLoadingManifest(false)
        }
      }
    }
    void init()
    return () => {
      cancelled = true
    }
  }, [])

  const officialItem = Array.isArray(manifestList)
    ? manifestList.find((m) => m.releaseType === 'official')
    : undefined
  const betaItem = Array.isArray(manifestList)
    ? manifestList.find((m) => m.releaseType === 'beta')
    : undefined
  const devItem = Array.isArray(manifestList)
    ? manifestList.find((m) => m.releaseType === 'dev')
    : undefined

  const handleStartFlash = () => {
    setShowConfirm(true)
  }

  const handleConfirmFlash = async () => {
    setShowConfirm(false)
    setIsFlashing(true)
    setFlashError(null)
    setFlashProgress({ stage: 'detecting' })

    let sourceType: 'url' | 'file' = 'url'
    let source = ''

    if (selectedOption === 'custom') {
      sourceType = 'file'
      source = customPath.trim()
    } else if (selectedOption === 'official' && officialItem) {
      source = officialItem.url
    } else if (selectedOption === 'beta' && betaItem) {
      source = betaItem.url
    } else if (selectedOption === 'dev' && devItem) {
      source = devItem.url
    }

    if (!source) {
      setIsFlashing(false)
      setFlashError('Seçilen sürüm için geçerli bir URL veya dosya yolu bulunamadı.')
      return
    }

    try {
      await firmwareFlash(
        {
          sourceType,
          source,
          targetBoardId: board?.boardId && board.boardId > 0 ? board.boardId : undefined,
        },
        (progress) => {
          setFlashProgress(progress)
          if (progress.stage === 'failed') {
            setFlashError(progress.reason)
          }
        }
      )
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err)
      setFlashError(msg)
      setFlashProgress({ stage: 'failed', reason: msg })
    } finally {
      setIsFlashing(false)
    }
  }

  const canFlash =
    !isFlashing &&
    !isNonUsb &&
    ((selectedOption === 'custom' && customPath.trim().length > 0) ||
      (selectedOption === 'official' && officialItem != null) ||
      (selectedOption === 'beta' && betaItem != null) ||
      (selectedOption === 'dev' && devItem != null))

  // Compute progress percentage for bar
  let barPct = 0
  let phaseText = ''

  if (flashProgress) {
    switch (flashProgress.stage) {
      case 'detecting':
        barPct = 10
        phaseText = t('setup.firmware.phases.detecting')
        break
      case 'erasing':
        barPct = 25
        phaseText = t('setup.firmware.phases.erasing')
        break
      case 'programming':
        barPct = 25 + Math.round((flashProgress.pct / 100) * 55)
        phaseText = t('setup.firmware.phases.programming', { pct: flashProgress.pct })
        break
      case 'verifying':
        barPct = 90
        phaseText = t('setup.firmware.phases.verifying')
        break
      case 'rebooting':
        barPct = 98
        phaseText = t('setup.firmware.phases.rebooting')
        break
      case 'done':
        barPct = 100
        phaseText = t('setup.firmware.phases.done')
        break
      case 'failed':
        barPct = 100
        phaseText = t('setup.firmware.phases.failed', { reason: flashProgress.reason })
        break
    }
  }

  return (
    <div className="space-y-6 max-w-4xl" data-testid="firmware-step">
      {/* Step Header */}
      <div>
        <h3 className="text-base font-semibold text-fg flex items-center gap-2">
          <Cpu className="w-5 h-5 text-fg-muted" />
          {t('setup.firmware.title')}
        </h3>
        <p className="text-sm text-fg-muted mt-1">{t('setup.firmware.desc')}</p>
      </div>

      {/* Propeller & Power Warning Banner */}
      <div className="p-3.5 rounded-ctl bg-warn-bg border border-warn/30 flex items-start gap-3">
        <AlertTriangle className="w-4 h-4 text-warn shrink-0 mt-0.5" />
        <div className="text-sm text-warn">
          <p className="font-semibold">
            {t('setup.firmware.propellerWarning')}
          </p>
        </div>
      </div>

      {/* USB Requirement Banner if connected over radio/network */}
      {isNonUsb && (
        <div className="p-3.5 rounded-ctl bg-danger-bg border border-danger/30 flex items-start gap-3">
          <Usb className="w-4 h-4 text-danger shrink-0 mt-0.5" />
          <div className="text-sm text-danger">
            <p className="font-bold">
              {t('setup.firmware.usbRequired')}
            </p>
            <p className="text-xs text-danger/80 mt-0.5">
              Kablosuz telemetri radyosu (SiK/RFD) veya ağ bağlantısı (UDP/TCP) üzerinden firmware yüklenemez.
            </p>
          </div>
        </div>
      )}

      {/* Detected Board Card */}
      <div className="p-4 rounded-ctl bg-surface border border-border space-y-3">
        <div className="flex items-center justify-between">
          <span className="label-caps flex items-center gap-1.5 text-fg-muted">
            <HardDrive className="w-3.5 h-3.5 text-fg-muted" />
            {t('setup.firmware.detectedBoard')}
          </span>
          <Button
            type="button"
            kind="secondary"
            onClick={() => void refreshBoardAndManifest()}
            disabled={isDetecting || isFlashing}
            icon={<RefreshCw className={`w-3.5 h-3.5 ${isDetecting ? 'animate-spin' : ''}`} />}
          >
            Yenile
          </Button>
        </div>

        {detectError && (
          <p className="text-xs text-danger font-medium">{detectError}</p>
        )}

        {board ? (
          <div className="flex flex-wrap items-center gap-2.5 pt-1">
            <div className="px-3 py-1.5 rounded-ctl bg-surface-2 border border-border flex items-center gap-2">
              <span className="text-sm font-semibold text-fg">{board.name}</span>
              {board.boardId > 0 && (
                <span className="text-xs px-1.5 py-0.5 rounded-badge bg-info-bg text-info font-mono font-medium">
                  ID: {board.boardId}
                </span>
              )}
            </div>

            {board.port && (
              <span className="text-xs px-2.5 py-1.5 rounded-ctl bg-surface-2 border border-border text-fg-muted font-mono">
                Port: {board.port}
              </span>
            )}

            <StatusBadge tone={board.isBootloader ? 'warn' : 'ok'}>
              {board.isBootloader
                ? t('setup.firmware.statusBootloader')
                : t('setup.firmware.statusOperational')}
            </StatusBadge>
          </div>
        ) : (
          <div className="py-2 text-sm text-fg-muted italic">
            {t('setup.firmware.noBoardDetected')}
          </div>
        )}
      </div>

      {/* Available Releases Selection */}
      <div className="space-y-3">
        <h4 className="label-caps text-fg-muted">
          {t('setup.firmware.releasesTitle')}
        </h4>

        {loadingManifest ? (
          <div className="p-8 rounded-ctl bg-surface border border-border flex items-center justify-center gap-2 text-sm text-fg-muted">
            <Loader2 className="w-4 h-4 animate-spin text-info" />
            <span>Sürüm listesi yükleniyor...</span>
          </div>
        ) : (
          <div className="grid grid-cols-1 md:grid-cols-3 gap-3">
            {/* Stable / Official */}
            <button
              type="button"
              disabled={isFlashing}
              onClick={() => setSelectedOption('official')}
              className={`min-h-[44px] p-3.5 rounded-ctl border text-left transition-colors cursor-pointer flex flex-col justify-between ${
                selectedOption === 'official'
                  ? 'bg-info-bg/40 border-info ring-1 ring-info'
                  : 'bg-surface border-border hover:bg-surface-2'
              }`}
            >
              <div>
                <div className="flex items-center justify-between">
                  <span className="font-semibold text-sm text-fg flex items-center gap-1.5">
                    <Sparkles className="w-3.5 h-3.5 text-ok" />
                    {t('setup.firmware.releaseOfficial')}
                  </span>
                  {officialItem && (
                    <span className="text-xs px-1.5 py-0.5 rounded-badge bg-ok-bg text-ok font-mono font-semibold">
                      v{officialItem.version}
                    </span>
                  )}
                </div>
                <p className="text-xs text-fg-muted mt-2">
                  {t('setup.firmware.releaseOfficialDesc')}
                </p>
              </div>
              {!officialItem && (
                <span className="text-xs text-fg-muted mt-3 italic">Mevcut değil</span>
              )}
            </button>

            {/* Beta */}
            <button
              type="button"
              disabled={isFlashing}
              onClick={() => setSelectedOption('beta')}
              className={`min-h-[44px] p-3.5 rounded-ctl border text-left transition-colors cursor-pointer flex flex-col justify-between ${
                selectedOption === 'beta'
                  ? 'bg-info-bg/40 border-info ring-1 ring-info'
                  : 'bg-surface border-border hover:bg-surface-2'
              }`}
            >
              <div>
                <div className="flex items-center justify-between">
                  <span className="font-semibold text-sm text-fg">
                    {t('setup.firmware.releaseBeta')}
                  </span>
                  {betaItem && (
                    <span className="text-xs px-1.5 py-0.5 rounded-badge bg-info-bg text-info font-mono font-semibold">
                      v{betaItem.version}
                    </span>
                  )}
                </div>
                <p className="text-xs text-fg-muted mt-2">
                  {t('setup.firmware.releaseBetaDesc')}
                </p>
              </div>
              {!betaItem && (
                <span className="text-xs text-fg-muted mt-3 italic">Mevcut değil</span>
              )}
            </button>

            {/* Dev / Latest */}
            <button
              type="button"
              disabled={isFlashing}
              onClick={() => setSelectedOption('dev')}
              className={`min-h-[44px] p-3.5 rounded-ctl border text-left transition-colors cursor-pointer flex flex-col justify-between ${
                selectedOption === 'dev'
                  ? 'bg-info-bg/40 border-info ring-1 ring-info'
                  : 'bg-surface border-border hover:bg-surface-2'
              }`}
            >
              <div>
                <div className="flex items-center justify-between">
                  <span className="font-semibold text-sm text-fg">
                    {t('setup.firmware.releaseDev')}
                  </span>
                  {devItem && (
                    <span className="text-xs px-1.5 py-0.5 rounded-badge bg-warn-bg text-warn font-mono font-semibold">
                      v{devItem.version}
                    </span>
                  )}
                </div>
                <p className="text-xs text-fg-muted mt-2">
                  {t('setup.firmware.releaseDevDesc')}
                </p>
              </div>
              {!devItem && (
                <span className="text-xs text-fg-muted mt-3 italic">Mevcut değil</span>
              )}
            </button>
          </div>
        )}
      </div>

      {/* Custom File Upload Option */}
      <div
        className={`p-3.5 rounded-ctl border transition-colors ${
          selectedOption === 'custom'
            ? 'bg-info-bg/40 border-info ring-1 ring-info'
            : 'bg-surface border-border'
        }`}
      >
        <button
          type="button"
          onClick={() => setSelectedOption('custom')}
          className="w-full text-left flex items-center justify-between cursor-pointer"
        >
          <span className="font-semibold text-sm text-fg flex items-center gap-2">
            <FileCode className="w-4 h-4 text-fg-muted" />
            {t('setup.firmware.customFileTitle')}
          </span>
          <span className="text-xs text-fg-muted">{t('setup.firmware.customFileDesc')}</span>
        </button>

        {selectedOption === 'custom' && (
          <div className="mt-3 pt-3 border-t border-border">
            <input
              type="text"
              value={customPath}
              onChange={(e) => setCustomPath(e.target.value)}
              placeholder={t('setup.firmware.customFilePlaceholder')}
              className="w-full min-h-[44px] px-3 py-2 rounded-ctl border border-border bg-surface text-fg text-sm font-mono placeholder:text-fg-muted/60 focus:outline-hidden focus:border-info"
            />
          </div>
        )}
      </div>

      {/* Real Progress Box */}
      {flashProgress && (
        <div className="p-4 rounded-ctl bg-surface border border-border space-y-3">
          <div className="flex items-center justify-between">
            <span className="text-sm font-semibold text-fg flex items-center gap-2">
              {flashProgress.stage === 'done' ? (
                <CheckCircle2 className="w-4 h-4 text-ok" />
              ) : flashProgress.stage === 'failed' ? (
                <XCircle className="w-4 h-4 text-danger" />
              ) : (
                <Loader2 className="w-4 h-4 animate-spin text-info" />
              )}
              {phaseText}
            </span>
            <span className="text-xs font-mono font-semibold tabular-nums text-fg-muted">{barPct}%</span>
          </div>

          {/* Progress bar */}
          <div className="w-full h-2 rounded-ctl bg-surface-2 border border-border overflow-hidden">
            <div
              className={`h-full transition-all duration-300 ${
                flashProgress.stage === 'failed'
                  ? 'bg-danger'
                  : flashProgress.stage === 'done'
                    ? 'bg-ok'
                    : 'bg-info'
              }`}
              style={{ width: `${barPct}%` }}
            />
          </div>

          {/* Post-erase recovery notice if failed */}
          {flashError && flashError.includes("Kart bootloader'da kaldı") && (
            <div className="p-3 rounded-ctl bg-warn-bg border border-warn/30 text-xs text-warn">
              <span className="font-bold">Not:</span> Kartınız silinmiş durumda ancak bootloader aktiftir. Tekrar yükleme deneyebilirsiniz.
            </div>
          )}
        </div>
      )}

      {/* Action Button & Note */}
      <div className="pt-2 flex flex-col items-start gap-2">
        <Button
          type="button"
          kind="primary"
          onClick={handleStartFlash}
          disabled={!canFlash}
          disabledReason={isNonUsb ? t('setup.firmware.usbRequired') : undefined}
          icon={isFlashing ? <Loader2 className="w-4 h-4 animate-spin" /> : undefined}
        >
          {t('setup.firmware.flashBtn')}
        </Button>

        {/* Mandatory requirement note */}
        <p className="text-xs text-fg-muted italic">
          {t('setup.firmware.hardwarePending')}
        </p>
      </div>

      {/* Slide-to-confirm Modal */}
      <ConfirmDialog
        open={showConfirm}
        onClose={() => setShowConfirm(false)}
        onConfirm={handleConfirmFlash}
        title={t('setup.firmware.confirmTitle')}
        consequence={t('setup.firmware.confirmDesc')}
        propellerWarning={true}
        requireSlide={true}
        loading={isFlashing}
      />
    </div>
  )
}
