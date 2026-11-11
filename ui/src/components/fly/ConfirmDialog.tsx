import { useEffect, type ReactNode } from 'react'
import { createPortal } from 'react-dom'
import { useTranslation } from 'react-i18next'
import { AlertTriangle, ChevronRight, Loader2, X } from 'lucide-react'
import { SlideToConfirm } from '@/components/ui/SlideToConfirm'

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
  const isBlocked = blockers.length > 0 && !allowBlockedOverride
  const canConfirm = !isBlocked && !loading

  // Esc closes. Confirmation itself only via the focused slide control (drag, or hold
  // Enter/Space 1.5 s) — no window-wide Enter shortcut for critical actions.
  useEffect(() => {
    if (!open) return
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault()
        onClose()
      }
    }
    window.addEventListener('keydown', handleKeyDown)
    return () => window.removeEventListener('keydown', handleKeyDown)
  }, [open, onClose])

  if (!open) return null
  // Portal to <body>: rendered inside the ActionBar, `position: fixed` was resolved against the
  // bar (it has transform/backdrop-filter), so the dialog sat at the bottom, cut off.
  return createPortal(
    <div
      role="dialog"
      aria-modal="true"
      aria-labelledby="confirm-dialog-title"
      className="fixed inset-0 z-50 flex items-center justify-center p-4 bg-scrim pointer-events-auto"
    >
      <div className="w-full max-w-md max-h-[calc(100vh-2rem)] overflow-y-auto overscroll-contain bg-surface border border-border rounded-ctl shadow-float p-5 space-y-3 animate-in fade-in zoom-in-95 duration-150">
        {/* Header */}
        <div className="flex items-start justify-between gap-3">
          <h2 id="confirm-dialog-title" className="text-lg font-bold text-fg flex items-center gap-2">
            {title}
          </h2>
          <button
            type="button"
            onClick={onClose}
            aria-label={t('commands.cancel')}
            className="w-8 h-8 rounded-ctl flex items-center justify-center text-fg-muted hover:text-fg hover:bg-surface-2 transition-colors cursor-pointer"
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
            className="p-3 rounded-ctl bg-danger/10 border border-danger/30 text-danger text-sm font-semibold flex items-center gap-2.5"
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
            className="p-3 rounded-ctl bg-danger/10 border border-danger/20 space-y-2 text-xs"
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
                    className="w-full px-3 py-2 rounded-ctl bg-surface border border-border text-xs font-semibold text-fg hover:bg-surface-2 transition-colors cursor-pointer flex items-center justify-center gap-1.5"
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
            className="p-3 rounded-ctl bg-danger/10 border border-danger/30 space-y-1.5 text-xs"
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

        {/* Slide to Confirm Control (DESIGN.md §8) */}
        {requireSlide ? (
          <div className="space-y-2 pt-2">
            {loading ? (
              <div className="h-11 flex items-center justify-center gap-2 text-control text-info">
                <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />
                {t('commands.dialog.sending')}
              </div>
            ) : (
              <SlideToConfirm
                label={isBlocked ? t('commands.dialog.blocked') : t('commands.dialog.slideToConfirm')}
                onConfirm={() => void onConfirm()}
                disabled={!canConfirm}
              />
            )}
            <p className="text-meta text-fg-muted px-1">{t('commands.dialog.keyboardHint')}</p>
          </div>        ) : (
          <div className="flex items-center justify-end gap-3 pt-2">
            <button
              type="button"
              onClick={onClose}
              disabled={loading}
              className="min-h-touch min-w-[80px] px-4 py-2 rounded-ctl border border-border text-sm font-semibold text-fg hover:bg-surface-2 transition-colors cursor-pointer"
            >
              {t('commands.cancel')}
            </button>
            <button
              type="button"
              onClick={() => void onConfirm()}
              disabled={!canConfirm}
              className="min-h-touch min-w-[80px] px-4 py-2 rounded-ctl bg-info text-white text-sm font-semibold hover:bg-info/90 disabled:opacity-50 disabled:cursor-not-allowed transition-colors cursor-pointer flex items-center gap-2"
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
              className="min-h-touch px-4 py-2 text-xs font-semibold text-fg-muted hover:text-fg hover:bg-surface-2 rounded-ctl transition-colors cursor-pointer"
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
