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
        <h3 className="text-xl font-bold text-fg flex items-center gap-2">
          <Cpu className="w-5 h-5 text-primary" />
          {t('setup.firmware.title')}
        </h3>
        <p className="text-sm text-fg-muted mt-1">{t('setup.firmware.desc')}</p>
      </div>

      {/* Propeller & Power Warning Banner */}
      <div className="p-4 rounded-xl bg-amber-50 dark:bg-amber-950/30 border border-amber-300 dark:border-amber-700/50 flex items-start gap-3">
        <AlertTriangle className="w-5 h-5 text-amber-600 dark:text-amber-400 shrink-0 mt-0.5" />
        <div className="text-sm">
          <p className="font-semibold text-amber-900 dark:text-amber-200">
            {t('setup.firmware.propellerWarning')}
          </p>
        </div>
      </div>

      {/* USB Requirement Banner if connected over radio/network */}
      {isNonUsb && (
        <div className="p-4 rounded-xl bg-red-50 dark:bg-red-950/30 border border-red-300 dark:border-red-700/50 flex items-start gap-3">
          <Usb className="w-5 h-5 text-red-600 dark:text-red-400 shrink-0 mt-0.5" />
          <div className="text-sm">
            <p className="font-bold text-red-900 dark:text-red-200">
              {t('setup.firmware.usbRequired')}
            </p>
            <p className="text-xs text-red-700 dark:text-red-300 mt-0.5">
              Kablosuz telemetri radyosu (SiK/RFD) veya ağ bağlantısı (UDP/TCP) üzerinden firmware yüklenemez.
            </p>
          </div>
        </div>
      )}

      {/* Detected Board Card */}
      <div className="p-5 rounded-xl bg-panel border border-border shadow-xs space-y-3">
        <div className="flex items-center justify-between">
          <span className="text-sm font-semibold text-fg-muted uppercase tracking-wider flex items-center gap-1.5">
            <HardDrive className="w-4 h-4 text-primary" />
            {t('setup.firmware.detectedBoard')}
          </span>
          <button
            type="button"
            onClick={() => void refreshBoardAndManifest()}
            disabled={isDetecting || isFlashing}
            className="min-h-[44px] px-3 py-1.5 rounded-lg border border-border bg-surface hover:bg-surface-hover text-fg text-xs font-medium flex items-center gap-1.5 cursor-pointer disabled:opacity-50"
          >
            <RefreshCw className={`w-3.5 h-3.5 ${isDetecting ? 'animate-spin' : ''}`} />
            <span>Yenile</span>
          </button>
        </div>

        {detectError && (
          <p className="text-xs text-red-600 dark:text-red-400 font-medium">{detectError}</p>
        )}

        {board ? (
          <div className="flex flex-wrap items-center gap-3 pt-1">
            <div className="px-3 py-2 rounded-lg bg-surface border border-border flex items-center gap-2">
              <span className="text-sm font-bold text-fg">{board.name}</span>
              {board.boardId > 0 && (
                <span className="text-xs px-2 py-0.5 rounded bg-primary/10 text-primary font-mono font-semibold">
                  ID: {board.boardId}
                </span>
              )}
            </div>

            {board.port && (
              <span className="text-xs px-2.5 py-1.5 rounded-lg bg-surface border border-border text-fg-muted font-mono">
                Port: {board.port}
              </span>
            )}

            <span
              className={`text-xs px-2.5 py-1.5 rounded-lg font-semibold flex items-center gap-1 ${
                board.isBootloader
                  ? 'bg-amber-100 text-amber-800 dark:bg-amber-900/40 dark:text-amber-300'
                  : 'bg-emerald-100 text-emerald-800 dark:bg-emerald-900/40 dark:text-emerald-300'
              }`}
            >
              <span className="w-1.5 h-1.5 rounded-full bg-current" />
              {board.isBootloader
                ? t('setup.firmware.statusBootloader')
                : t('setup.firmware.statusOperational')}
            </span>
          </div>
        ) : (
          <div className="py-2 text-sm text-fg-muted italic">
            {t('setup.firmware.noBoardDetected')}
          </div>
        )}
      </div>

      {/* Available Releases Selection */}
      <div className="space-y-3">
        <h3 className="text-sm font-semibold text-fg-muted uppercase tracking-wider">
          {t('setup.firmware.releasesTitle')}
        </h3>

        {loadingManifest ? (
          <div className="p-8 rounded-xl bg-panel border border-border flex items-center justify-center gap-2 text-sm text-fg-muted">
            <Loader2 className="w-4 h-4 animate-spin text-primary" />
            <span>Sürüm listesi yükleniyor...</span>
          </div>
        ) : (
          <div className="grid grid-cols-1 md:grid-cols-3 gap-3">
            {/* Stable / Official */}
            <button
              type="button"
              disabled={isFlashing}
              onClick={() => setSelectedOption('official')}
              className={`min-h-[44px] p-4 rounded-xl border text-left transition-all cursor-pointer flex flex-col justify-between ${
                selectedOption === 'official'
                  ? 'bg-primary/5 border-primary shadow-xs ring-1 ring-primary'
                  : 'bg-panel border-border hover:bg-surface'
              }`}
            >
              <div>
                <div className="flex items-center justify-between">
                  <span className="font-bold text-sm text-fg flex items-center gap-1.5">
                    <Sparkles className="w-4 h-4 text-emerald-600 dark:text-emerald-400" />
                    {t('setup.firmware.releaseOfficial')}
                  </span>
                  {officialItem && (
                    <span className="text-xs px-2 py-0.5 rounded bg-emerald-100 dark:bg-emerald-950 text-emerald-800 dark:text-emerald-300 font-mono font-bold">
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
              className={`min-h-[44px] p-4 rounded-xl border text-left transition-all cursor-pointer flex flex-col justify-between ${
                selectedOption === 'beta'
                  ? 'bg-primary/5 border-primary shadow-xs ring-1 ring-primary'
                  : 'bg-panel border-border hover:bg-surface'
              }`}
            >
              <div>
                <div className="flex items-center justify-between">
                  <span className="font-bold text-sm text-fg">
                    {t('setup.firmware.releaseBeta')}
                  </span>
                  {betaItem && (
                    <span className="text-xs px-2 py-0.5 rounded bg-blue-100 dark:bg-blue-950 text-blue-800 dark:text-blue-300 font-mono font-bold">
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
              className={`min-h-[44px] p-4 rounded-xl border text-left transition-all cursor-pointer flex flex-col justify-between ${
                selectedOption === 'dev'
                  ? 'bg-primary/5 border-primary shadow-xs ring-1 ring-primary'
                  : 'bg-panel border-border hover:bg-surface'
              }`}
            >
              <div>
                <div className="flex items-center justify-between">
                  <span className="font-bold text-sm text-fg">
                    {t('setup.firmware.releaseDev')}
                  </span>
                  {devItem && (
                    <span className="text-xs px-2 py-0.5 rounded bg-amber-100 dark:bg-amber-950 text-amber-800 dark:text-amber-300 font-mono font-bold">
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
        className={`p-4 rounded-xl border transition-all ${
          selectedOption === 'custom'
            ? 'bg-primary/5 border-primary shadow-xs ring-1 ring-primary'
            : 'bg-panel border-border'
        }`}
      >
        <button
          type="button"
          onClick={() => setSelectedOption('custom')}
          className="w-full text-left flex items-center justify-between cursor-pointer"
        >
          <span className="font-bold text-sm text-fg flex items-center gap-2">
            <FileCode className="w-4 h-4 text-primary" />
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
              className="w-full min-h-[44px] px-3 py-2 rounded-lg border border-border bg-surface text-fg text-sm font-mono placeholder:text-fg-muted/60 focus:outline-hidden focus:ring-2 focus:ring-primary"
            />
          </div>
        )}
      </div>

      {/* Real Progress Box */}
      {flashProgress && (
        <div className="p-5 rounded-xl bg-panel border border-border shadow-xs space-y-3">
          <div className="flex items-center justify-between">
            <span className="text-sm font-bold text-fg flex items-center gap-2">
              {flashProgress.stage === 'done' ? (
                <CheckCircle2 className="w-4 h-4 text-emerald-600 dark:text-emerald-400" />
              ) : flashProgress.stage === 'failed' ? (
                <XCircle className="w-4 h-4 text-red-600 dark:text-red-400" />
              ) : (
                <Loader2 className="w-4 h-4 animate-spin text-primary" />
              )}
              {phaseText}
            </span>
            <span className="text-xs font-mono font-bold text-fg-muted">{barPct}%</span>
          </div>

          {/* Progress bar */}
          <div className="w-full h-2 rounded-full bg-surface overflow-hidden">
            <div
              className={`h-full transition-all duration-300 ${
                flashProgress.stage === 'failed'
                  ? 'bg-red-500'
                  : flashProgress.stage === 'done'
                    ? 'bg-emerald-500'
                    : 'bg-primary'
              }`}
              style={{ width: `${barPct}%` }}
            />
          </div>

          {/* Post-erase recovery notice if failed */}
          {flashError && flashError.includes("Kart bootloader'da kaldı") && (
            <div className="p-3 rounded-lg bg-amber-50 dark:bg-amber-950/40 border border-amber-300 dark:border-amber-700/50 text-xs text-amber-900 dark:text-amber-200">
              <span className="font-bold">Not:</span> Kartınız silinmiş durumda ancak bootloader aktiftir. Tekrar yükleme deneyebilirsiniz.
            </div>
          )}
        </div>
      )}

      {/* Action Button & Note */}
      <div className="pt-2 flex flex-col items-start gap-2">
        <button
          type="button"
          onClick={handleStartFlash}
          disabled={!canFlash}
          className="min-h-[44px] px-6 py-2.5 rounded-lg bg-primary text-primary-fg font-bold text-sm shadow-sm hover:bg-primary-hover disabled:opacity-40 disabled:cursor-not-allowed transition-all flex items-center gap-2 cursor-pointer"
        >
          {isFlashing ? (
            <>
              <Loader2 className="w-4 h-4 animate-spin" />
              <span>Yükleniyor...</span>
            </>
          ) : (
            <span>{t('setup.firmware.flashBtn')}</span>
          )}
        </button>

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
