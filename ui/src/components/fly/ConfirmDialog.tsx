import { useEffect, useRef, useState, type ReactNode } from 'react'
import { createPortal } from 'react-dom'
import { useTranslation } from 'react-i18next'
import { AlertTriangle, CheckCircle2, ChevronRight, Loader2, X } from 'lucide-react'
import { cn } from '@/lib/utils'

export interface ConfirmDialogProps {
  open: boolean
  onClose: () => void
  onConfirm: () => Promise<void> | void
  title: string
  consequence: string
  propellerWarning?: boolean
  blockers?: string[]
  allowBlockedOverride?: boolean
  requireSlide?: boolean
  loading?: boolean
  confirmText?: string
  rejectionReasons?: string[]
  children?: ReactNode
}

export function ConfirmDialog({
  open,
  onClose,
  onConfirm,
  title,
  consequence,
  propellerWarning,
  blockers = [],
  allowBlockedOverride = false,
  requireSlide = true,
  loading = false,
  confirmText,
  rejectionReasons = [],
  children,
}: ConfirmDialogProps) {
  const { t } = useTranslation()
  const [sliderValue, setSliderValue] = useState(0)
  const [enterProgress, setEnterProgress] = useState(0)
  const enterTimerRef = useRef<number | null>(null)
  const isHoldingEnterRef = useRef(false)

  const isBlocked = blockers.length > 0 && !allowBlockedOverride
  const canConfirm = !isBlocked && !loading

  const [prevOpen, setPrevOpen] = useState(open)
  if (open !== prevOpen) {
    setPrevOpen(open)
    if (!open) {
      setSliderValue(0)
      setEnterProgress(0)
    }
  }

  // Keyboard shortcut: Esc to close, Hold Enter for 1s to confirm
  useEffect(() => {
    if (!open) return

    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault()
        onClose()
        return
      }

      if (e.key === 'Enter' && !e.repeat && canConfirm && !isHoldingEnterRef.current) {
        isHoldingEnterRef.current = true
        const start = Date.now()
        const duration = 1000

        enterTimerRef.current = window.setInterval(() => {
          const elapsed = Date.now() - start
          const progress = Math.min(1, elapsed / duration)
          setEnterProgress(progress)
          if (progress >= 1) {
            if (enterTimerRef.current != null) {
              window.clearInterval(enterTimerRef.current)
              enterTimerRef.current = null
            }
            isHoldingEnterRef.current = false
            void onConfirm()
          }
        }, 30)
      }
    }

    const handleKeyUp = (e: KeyboardEvent) => {
      if (e.key === 'Enter') {
        isHoldingEnterRef.current = false
        if (enterTimerRef.current != null) {
          window.clearInterval(enterTimerRef.current)
          enterTimerRef.current = null
        }
        setEnterProgress(0)
      }
    }

    window.addEventListener('keydown', handleKeyDown)
    window.addEventListener('keyup', handleKeyUp)
    return () => {
      window.removeEventListener('keydown', handleKeyDown)
      window.removeEventListener('keyup', handleKeyUp)
      if (enterTimerRef.current != null) {
        window.clearInterval(enterTimerRef.current)
        enterTimerRef.current = null
      }
    }
  }, [open, canConfirm, onClose, onConfirm])

  if (!open) return null

  const handleSliderChange = (e: React.ChangeEvent<HTMLInputElement>) => {
    const val = Number(e.target.value)
    setSliderValue(val)
    if (val >= 92 && canConfirm) {
      setSliderValue(100)
      void onConfirm()
    }
  }

  const handleSliderRelease = () => {
    if (sliderValue < 92) {
      setSliderValue(0)
    }
  }

  // Portal to <body>: rendered inside the ActionBar, `position: fixed` was resolved against the
  // bar (it has transform/backdrop-filter), so the dialog sat at the bottom, cut off.
  return createPortal(
    <div
      role="dialog"
      aria-modal="true"
      aria-labelledby="confirm-dialog-title"
      className="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/60 pointer-events-auto"
    >
      <div className="w-full max-w-md max-h-[calc(100vh-2rem)] overflow-y-auto overscroll-contain bg-surface border border-border rounded-xl shadow-2xl p-5 space-y-3 animate-in fade-in zoom-in-95 duration-150">
        {/* Header */}
        <div className="flex items-start justify-between gap-3">
          <h2 id="confirm-dialog-title" className="text-lg font-bold text-fg flex items-center gap-2">
            {title}
          </h2>
          <button
            type="button"
            onClick={onClose}
            aria-label={t('commands.cancel')}
            className="w-8 h-8 rounded-lg flex items-center justify-center text-fg-muted hover:text-fg hover:bg-surface-2 transition-colors cursor-pointer"
          >
            <X className="w-5 h-5" aria-hidden="true" />
          </button>
        </div>

        {/* Consequence text */}
        <p className="text-sm text-fg-muted">{consequence}</p>

        {/* Propeller Warning for Arm */}
        {propellerWarning && (
          <div
            role="alert"
            data-testid="propeller-warning"
            className="p-3 rounded-lg bg-danger/10 border border-danger/30 text-danger text-sm font-semibold flex items-center gap-2.5"
          >
            <AlertTriangle className="w-5 h-5 shrink-0" aria-hidden="true" />
            <span>{t('commands.arm.propellerWarning')}</span>
          </div>
        )}

        {/* Children (e.g. altitude input) */}
        {children}

        {/* Arm Gate Blockers */}
        {blockers.length > 0 && (
          <div
            data-testid="arm-blockers-list"
            className="p-3 rounded-lg bg-danger/10 border border-danger/20 space-y-2 text-xs"
          >
            <div className="font-bold text-danger flex items-center gap-1.5">
              <AlertTriangle className="w-4 h-4 shrink-0" aria-hidden="true" />
              <span>{t('commands.dialog.blockersTitle')}</span>
            </div>
            <ul className="list-disc list-inside text-danger space-y-1">
              {blockers.map((b, i) => (
                <li key={i}>{b}</li>
              ))}
            </ul>
            {!allowBlockedOverride ? (
              <>
                <p className="text-fg-muted mt-1 italic">
                  {t('commands.dialog.blockedHint')}
                </p>
                <div className="pt-1">
                  <button
                    type="button"
                    data-testid="open-dev-settings-button"
                    onClick={() => {
                      onClose()
                      window.dispatchEvent(new CustomEvent('navigate-tab', { detail: 'settings' }))
                    }}
                    className="w-full px-3 py-2 rounded-lg bg-surface border border-border text-xs font-semibold text-fg hover:bg-surface-2 transition-colors cursor-pointer flex items-center justify-center gap-1.5"
                  >
                    <span>Geliştirici ayarlarını aç</span>
                    <ChevronRight className="w-3.5 h-3.5" />
                  </button>
                </div>
              </>
            ) : (
              <p className="text-danger font-semibold mt-1">
                {t('commands.dialog.overrideActive')}
              </p>
            )}
          </div>
        )}

        {/* Vehicle Rejection Reasons (Pre-Arm) */}
        {rejectionReasons.length > 0 && (
          <div
            data-testid="arm-rejection-reasons"
            className="p-3 rounded-lg bg-danger/10 border border-danger/30 space-y-1.5 text-xs"
          >
            <div className="font-bold text-danger flex items-center gap-1.5">
              <AlertTriangle className="w-4 h-4 shrink-0" aria-hidden="true" />
              <span>Araç reddetti (Pre-arm kontrolleri):</span>
            </div>
            <ul className="list-disc list-inside text-danger space-y-0.5">
              {rejectionReasons.map((r, i) => (
                <li key={i}>{r}</li>
              ))}
            </ul>
          </div>
        )}

        {/* Slide to Confirm Control */}
        {requireSlide ? (
          <div className="space-y-2 pt-2">
            <div
              className={cn(
                'relative w-full h-12 min-h-touch rounded-lg border overflow-hidden flex items-center select-none transition-colors',
                canConfirm
                  ? 'bg-surface-2 border-border'
                  : 'bg-surface-2/50 border-border/50 opacity-60 cursor-not-allowed',
              )}
            >
              {/* Enter Key Holding Progress Fill */}
              {enterProgress > 0 && (
                <div
                  className="absolute inset-y-0 left-0 bg-info/30 transition-all duration-75"
                  style={{ width: `${enterProgress * 100}%` }}
                />
              )}

              {/* Slider Fill Track */}
              <div
                className="absolute inset-y-0 left-0 bg-info/20"
                style={{ width: `${sliderValue}%` }}
              />

              {/* Centred Instruction Label */}
              <div className="absolute inset-0 flex items-center justify-center text-xs font-semibold text-fg-muted pointer-events-none">
                {loading ? (
                  <span className="flex items-center gap-2 text-info">
                    <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                    {t('commands.dialog.sending')}
                  </span>
                ) : isBlocked ? (
                  <span>{t('commands.dialog.blocked')}</span>
                ) : sliderValue > 70 ? (
                  <span className="text-info font-bold flex items-center gap-1">
                    <CheckCircle2 className="w-4 h-4" aria-hidden="true" />
                    {t('commands.dialog.confirmed')}
                  </span>
                ) : (
                  <span className="flex items-center gap-1">
                    {t('commands.dialog.slideToConfirm')} <ChevronRight className="w-3.5 h-3.5" aria-hidden="true" />
                  </span>
                )}
              </div>

              {/* HTML5 Range Slider for Touch & Mouse Drag */}
              <input
                type="range"
                min="0"
                max="100"
                value={sliderValue}
                disabled={!canConfirm}
                onChange={handleSliderChange}
                onMouseUp={handleSliderRelease}
                onTouchEnd={handleSliderRelease}
                aria-label={title}
                data-testid="slide-to-confirm"
                className="absolute inset-0 w-full h-full opacity-0 cursor-ew-resize disabled:cursor-not-allowed"
              />

              {/* Slider Thumb Visual Representation */}
              <div
                className="absolute left-1 w-10 h-10 rounded-md bg-info text-white flex items-center justify-center shadow-md pointer-events-none transition-all duration-75"
                style={{
                  left: `calc(${sliderValue * 0.85}% + 4px)`,
                }}
              >
                <ChevronRight className="w-5 h-5" aria-hidden="true" />
              </div>
            </div>

            {/* Keyboard alternative hint */}
            <div className="flex items-center justify-between text-[11px] text-fg-muted px-1">
              <span>{t('commands.dialog.keyboardHint')}</span>
              {enterProgress > 0 && (
                <span className="font-mono text-info font-semibold">
                  %{Math.round(enterProgress * 100)}
                </span>
              )}
            </div>
          </div>
        ) : (
          <div className="flex items-center justify-end gap-3 pt-2">
            <button
              type="button"
              onClick={onClose}
              disabled={loading}
              className="min-h-touch min-w-[80px] px-4 py-2 rounded-lg border border-border text-sm font-semibold text-fg hover:bg-surface-2 transition-colors cursor-pointer"
            >
              {t('commands.cancel')}
            </button>
            <button
              type="button"
              onClick={() => void onConfirm()}
              disabled={!canConfirm}
              className="min-h-touch min-w-[80px] px-4 py-2 rounded-lg bg-info text-white text-sm font-semibold hover:bg-info/90 disabled:opacity-50 disabled:cursor-not-allowed transition-colors cursor-pointer flex items-center gap-2"
            >
              {loading && <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />}
              {confirmText ?? t('commands.confirm')}
            </button>
          </div>
        )}

        {/* Footer cancel button for slide-required dialogs */}
        {requireSlide && (
          <div className="pt-1 flex justify-end">
            <button
              type="button"
              onClick={onClose}
              disabled={loading}
              className="min-h-touch px-4 py-2 text-xs font-semibold text-fg-muted hover:text-fg hover:bg-surface-2 rounded-lg transition-colors cursor-pointer"
            >
              {t('commands.cancel')}
            </button>
          </div>
        )}
      </div>
    </div>
  ,
    document.body,
  )
}
