import { useEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { useTranslation } from 'react-i18next'
import { Check, Pencil } from 'lucide-react'
import { useLayout, type ProfileId } from '@/store/layout'
import { cn } from '@/lib/utils'

const PROFILES: readonly { id: ProfileId; labelKey: string }[] = [
  { id: 'default', labelKey: 'widgets.profiles.default' },
  { id: 'teknofest', labelKey: 'widgets.profiles.teknofest' },
  { id: 'test', labelKey: 'widgets.profiles.test' },
] as const

export function LayoutMenu() {
  const { t } = useTranslation()
  const isEditing = useLayout((s) => s.isEditing)
  const setEditing = useLayout((s) => s.setEditing)
  const toggleEditing = useLayout((s) => s.toggleEditing)
  const activeProfile = useLayout((s) => s.activeProfile)
  const setProfile = useLayout((s) => s.setProfile)
  const fitToScreen = useLayout((s) => s.fitToScreen)
  const resetToDefault = useLayout((s) => s.resetToDefault)

  const [popoverOpen, setPopoverOpen] = useState(false)
  const [confirmReset, setConfirmReset] = useState(false)
  const [popoverPos, setPopoverPos] = useState({ top: 0, right: 0 })

  const triggerRef = useRef<HTMLButtonElement | null>(null)
  const popoverRef = useRef<HTMLDivElement | null>(null)

  const updatePopoverPos = () => {
    if (!triggerRef.current) return
    const rect = triggerRef.current.getBoundingClientRect()
    setPopoverPos({
      top: rect.bottom + 6,
      right: Math.max(8, window.innerWidth - rect.right),
    })
  }

  // Position popover on open / resize
  useEffect(() => {
    if (popoverOpen) {
      updatePopoverPos()
      const handleResize = () => updatePopoverPos()
      window.addEventListener('resize', handleResize)
      return () => window.removeEventListener('resize', handleResize)
    }
  }, [popoverOpen])

  // Click outside to close popover
  useEffect(() => {
    if (!popoverOpen) return
    const handleClickOutside = (e: MouseEvent) => {
      const target = e.target as Node
      if (
        popoverRef.current &&
        !popoverRef.current.contains(target) &&
        triggerRef.current &&
        !triggerRef.current.contains(target)
      ) {
        setPopoverOpen(false)
        setConfirmReset(false)
      }
    }
    window.addEventListener('mousedown', handleClickOutside)
    return () => window.removeEventListener('mousedown', handleClickOutside)
  }, [popoverOpen])

  // Escape key: closes popover if open, or exits edit mode if not
  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        if (popoverOpen) {
          e.preventDefault()
          setPopoverOpen(false)
          setConfirmReset(false)
          triggerRef.current?.focus()
        } else if (isEditing) {
          e.preventDefault()
          setEditing(false)
        }
      }
    }
    window.addEventListener('keydown', handleKeyDown)
    return () => window.removeEventListener('keydown', handleKeyDown)
  }, [popoverOpen, isEditing, setEditing])

  return (
    <div className="flex items-center gap-2 shrink-0">
      {isEditing && (
        <span
          data-testid="layout-editing-pill"
          className="text-[11px] font-semibold text-info bg-info/15 border border-info/30 px-2 py-0.5 rounded-full select-none shrink-0"
        >
          {t('widgets.editingPill')}
        </span>
      )}

      <button
        ref={triggerRef}
        type="button"
        data-testid="layout-menu-button"
        onClick={() => setPopoverOpen((v) => !v)}
        aria-label={t('topbar.editLayout')}
        aria-pressed={isEditing}
        aria-haspopup="dialog"
        aria-expanded={popoverOpen}
        title={t('topbar.editLayout')}
        className={cn(
          'w-11 h-11 min-h-[44px] min-w-[44px] flex items-center justify-center rounded-ctl transition-colors cursor-pointer focus:outline-none focus-visible:ring-2 focus-visible:ring-info',
          isEditing
            ? 'text-info bg-info/10 border border-info hover:bg-info/20'
            : 'text-fg-muted hover:text-fg hover:bg-surface-2 border border-transparent',
        )}
      >
        <Pencil className="w-4 h-4 shrink-0" aria-hidden="true" />
      </button>

      {popoverOpen &&
        typeof document !== 'undefined' &&
        createPortal(
          <div
            ref={popoverRef}
            role="dialog"
            aria-label={t('topbar.editLayout')}
            data-testid="layout-menu-popover"
            style={{
              position: 'fixed',
              top: popoverPos.top,
              right: popoverPos.right,
              width: '280px',
              maxWidth: 'min(320px, calc(100vw - 16px))',
              zIndex: 50,
            }}
            className="bg-surface border border-border rounded-ctl shadow-float p-3 flex flex-col gap-3 text-xs select-none text-fg"
          >
            {/* Profiles Radio List */}
            <div className="flex flex-col gap-1.5">
              <span className="text-[11px] font-semibold uppercase tracking-wider text-fg-muted">
                {t('widgets.profiles.title')}
              </span>
              <div className="flex flex-col gap-1">
                {PROFILES.map((p) => {
                  const isSelected = activeProfile === p.id
                  return (
                    <label
                      key={p.id}
                      className={cn(
                        'flex items-center gap-2.5 px-2.5 py-2 rounded cursor-pointer transition-colors min-h-touch',
                        isSelected
                          ? 'bg-surface-2 text-fg font-semibold'
                          : 'text-fg-muted hover:text-fg hover:bg-surface-2/60',
                      )}
                    >
                      <input
                        type="radio"
                        name="layout-profile"
                        value={p.id}
                        checked={isSelected}
                        onChange={() => setProfile(p.id)}
                        className="text-info focus:ring-info w-4 h-4 cursor-pointer"
                      />
                      <span className="text-xs">{t(p.labelKey)}</span>
                    </label>
                  )
                })}
              </div>
            </div>

            <div className="h-px bg-border/60" />

            {/* Actions */}
            <div className="flex flex-col gap-2">
              {/* Düzenle / Bitti */}
              <button
                type="button"
                data-testid="layout-toggle-edit-button"
                onClick={() => {
                  toggleEditing()
                }}
                className={cn(
                  'w-full min-h-touch px-3 py-2 rounded text-xs font-semibold flex items-center justify-center gap-1.5 transition-colors cursor-pointer focus:outline-none focus-visible:ring-2 focus-visible:ring-info',
                  isEditing
                    ? 'bg-info text-white hover:opacity-90'
                    : 'bg-surface-2 hover:bg-border text-fg border border-border',
                )}
              >
                {isEditing ? (
                  <>
                    <Check className="w-3.5 h-3.5" aria-hidden="true" />
                    <span>{t('widgets.done')}</span>
                  </>
                ) : (
                  <>
                    <Pencil className="w-3.5 h-3.5" aria-hidden="true" />
                    <span>{t('widgets.edit')}</span>
                  </>
                )}
              </button>

              {/* Ekrana sığdır */}
              <button
                type="button"
                data-testid="layout-fit-screen-button"
                onClick={() => {
                  fitToScreen()
                  setPopoverOpen(false)
                  triggerRef.current?.focus()
                }}
                className="w-full min-h-touch px-3 py-2 rounded text-xs font-semibold bg-surface-2 hover:bg-border text-fg border border-border transition-colors cursor-pointer flex items-center justify-center gap-1.5 focus:outline-none focus-visible:ring-2 focus-visible:ring-info"
              >
                <span>{t('widgets.fitToScreen')}</span>
              </button>

              {/* Varsayılana sıfırla with in-app confirm */}
              {confirmReset ? (
                <div
                  data-testid="layout-reset-confirm-box"
                  className="flex flex-col gap-2 p-2.5 bg-warn-bg/20 border border-warn/40 rounded text-xs"
                >
                  <span className="text-fg leading-tight">{t('widgets.resetConfirm')}</span>
                  <div className="flex items-center gap-2">
                    <button
                      type="button"
                      data-testid="layout-reset-confirm-yes"
                      onClick={() => {
                        resetToDefault()
                        setConfirmReset(false)
                        setPopoverOpen(false)
                        triggerRef.current?.focus()
                      }}
                      className="flex-1 min-h-touch px-2.5 py-1.5 rounded text-xs font-semibold bg-danger text-white hover:opacity-90 transition-opacity cursor-pointer focus:outline-none focus-visible:ring-2 focus-visible:ring-info"
                    >
                      {t('common.yes')}
                    </button>
                    <button
                      type="button"
                      data-testid="layout-reset-confirm-cancel"
                      onClick={() => setConfirmReset(false)}
                      className="flex-1 min-h-touch px-2.5 py-1.5 rounded text-xs font-semibold bg-surface-2 hover:bg-border text-fg border border-border transition-colors cursor-pointer focus:outline-none focus-visible:ring-2 focus-visible:ring-info"
                    >
                      {t('common.cancel')}
                    </button>
                  </div>
                </div>
              ) : (
                <button
                  type="button"
                  data-testid="layout-reset-button"
                  onClick={() => setConfirmReset(true)}
                  className="w-full min-h-touch px-3 py-2 rounded text-xs font-medium text-fg-muted hover:text-danger hover:bg-danger-bg/20 transition-colors cursor-pointer text-center focus:outline-none focus-visible:ring-2 focus-visible:ring-info"
                >
                  {t('widgets.profiles.reset')}
                </button>
              )}
            </div>
          </div>,
          document.body,
        )}
    </div>
  )
}
