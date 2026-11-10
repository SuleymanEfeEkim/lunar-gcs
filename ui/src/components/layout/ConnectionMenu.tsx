import { useEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { useTranslation } from 'react-i18next'
import { Lock, LockOpen, X } from 'lucide-react'
import { useConnection } from '@/store/connection'
import { ConnectionCard } from '@/components/fly/ConnectionCard'

export function ConnectionMenu() {
  const { t } = useTranslation()
  const status = useConnection((s) => s.status)
  const link = useConnection((s) => s.link)
  const signing = useConnection((s) => s.signing)
  const keyFingerprint = useConnection((s) => s.keyFingerprint)
  const stats = useConnection((s) => s.stats)
  const lastLink = useConnection((s) => s.lastLink)
  const disconnect = useConnection((s) => s.disconnect)
  const reconnect = useConnection((s) => s.reconnect)

  const [popoverOpen, setPopoverOpen] = useState(false)
  const [modalOpen, setModalOpen] = useState(false)
  const [popoverPos, setPopoverPos] = useState({ top: 0, left: 0 })

  const triggerRef = useRef<HTMLButtonElement | null>(null)
  const popoverRef = useRef<HTMLDivElement | null>(null)
  const modalRef = useRef<HTMLDivElement | null>(null)

  const updatePopoverPos = () => {
    if (!triggerRef.current) return
    const rect = triggerRef.current.getBoundingClientRect()
    const width = Math.min(300, window.innerWidth - 16)
    const left = Math.max(8, Math.min(rect.left, window.innerWidth - width - 8))
    setPopoverPos({
      top: rect.bottom + 6,
      left,
    })
  }

  // Update position on open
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
      }
    }
    window.addEventListener('mousedown', handleClickOutside)
    return () => window.removeEventListener('mousedown', handleClickOutside)
  }, [popoverOpen])

  // Esc key closes popover or modal and returns focus to trigger
  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        if (modalOpen) {
          e.preventDefault()
          setModalOpen(false)
          triggerRef.current?.focus()
        } else if (popoverOpen) {
          e.preventDefault()
          setPopoverOpen(false)
          triggerRef.current?.focus()
        }
      }
    }
    window.addEventListener('keydown', handleKeyDown)
    return () => window.removeEventListener('keydown', handleKeyDown)
  }, [popoverOpen, modalOpen])

  const renderBadge = () => {
    switch (status) {
      case 'idle':
        return (
          <span className="text-fg-muted bg-surface-2 px-2 py-0.5 rounded text-xs font-semibold">
            {t('topbar.notConnected')}
          </span>
        )
      case 'connecting':
        return (
          <span className="text-warn bg-warn-bg px-2 py-0.5 rounded text-xs font-semibold">
            {t('connection.status.connecting')}
          </span>
        )
      case 'waiting':
        return (
          <span className="text-warn bg-warn-bg px-2 py-0.5 rounded text-xs font-semibold">
            {t('connection.status.waiting')}
          </span>
        )
      case 'connected':
        return (
          <span className="text-ok bg-ok-bg px-2 py-0.5 rounded text-xs font-semibold">
            {t('connection.status.connected')}
          </span>
        )
      case 'lost':
        return (
          <span className="text-danger bg-danger-bg px-2 py-0.5 rounded text-xs font-semibold">
            {t('connection.status.lost')}
          </span>
        )
    }
  }

  const renderSigningIcon = () => {
    if (status === 'idle') return null
    if (signing) {
      return (
        <Lock
          className="w-3.5 h-3.5 text-ok shrink-0"
          aria-label={t('link.signing.signed', { fingerprint: keyFingerprint ?? '' })}
        />
      )
    }
    return (
      <LockOpen
        className="w-3.5 h-3.5 text-warn shrink-0"
        aria-label={t('link.signing.unsigned')}
      />
    )
  }

  const handleCloseModal = () => {
    setModalOpen(false)
    triggerRef.current?.focus()
  }

  return (
    <>
      <button
        ref={triggerRef}
        type="button"
        data-testid="connection-menu-trigger"
        onClick={() => setPopoverOpen((v) => !v)}
        aria-label={t('topbar.connectionMenu')}
        aria-haspopup="dialog"
        aria-expanded={popoverOpen}
        className="flex items-center gap-1.5 px-1 py-0.5 rounded hover:bg-surface-2 transition-colors cursor-pointer min-h-touch select-none focus:outline-none focus-visible:ring-2 focus-visible:ring-info"
      >
        {renderBadge()}
        {renderSigningIcon()}
      </button>

      {popoverOpen &&
        typeof document !== 'undefined' &&
        createPortal(
          <div
            ref={popoverRef}
            role="dialog"
            aria-label={t('topbar.connectionMenu')}
            data-testid="connection-menu-popover"
            style={{
              position: 'fixed',
              top: popoverPos.top,
              left: popoverPos.left,
              width: '300px',
              maxWidth: 'min(320px, calc(100vw - 16px))',
              zIndex: 50,
            }}
            className="bg-surface border border-border rounded-lg shadow-xl p-3 flex flex-col gap-3 text-xs select-none text-fg"
          >
            {/* Status Line */}
            <div className="flex items-center justify-between gap-2">
              <span className="text-[11px] font-medium uppercase tracking-wider text-fg-muted">
                {t('connection.statusLabel')}
              </span>
              {renderBadge()}
            </div>

            <div className="flex items-center justify-between gap-2 bg-surface-2/40 px-2.5 py-1.5 rounded border border-border/50">
              <span className="text-[11px] text-fg-muted font-medium">{t('connection.linkAddress')}</span>
              <span className="font-mono text-xs text-fg truncate max-w-[170px]" title={link ?? undefined}>
                {link ?? t('topbar.notConnected')}
              </span>
            </div>

            {/* Signing State */}
            <div className="flex items-center justify-between gap-2 bg-surface-2/40 px-2.5 py-1.5 rounded border border-border/50">
              <span className="text-[11px] text-fg-muted font-medium">{t('link.signing.title')}</span>
              {signing ? (
                <span className="px-2 py-0.5 rounded text-[11px] font-semibold bg-ok-bg text-ok truncate max-w-[170px]">
                  {t('link.signing.signed', { fingerprint: keyFingerprint ?? '' })}
                </span>
              ) : (
                <span className="px-2 py-0.5 rounded text-[11px] font-semibold bg-warn-bg text-warn">
                  {t('link.signing.unsigned')}
                </span>
              )}
            </div>

            {/* Packet Loss & Rate */}
            <div className="grid grid-cols-2 gap-2 bg-surface-2/40 p-2 rounded border border-border/50">
              <div className="flex flex-col">
                <span className="text-[11px] text-fg-muted font-medium">{t('link.stats.loss')}</span>
                <span className="text-xs font-mono font-semibold tabular-nums text-fg mt-0.5">
                  {stats ? `${stats.lossPercent.toFixed(1)}%` : '—'}
                </span>
              </div>
              <div className="flex flex-col">
                <span className="text-[11px] text-fg-muted font-medium">{t('link.stats.rate')}</span>
                <span className="text-xs font-mono font-semibold tabular-nums text-fg mt-0.5">
                  {stats ? `${(stats.rxBytesPerSec / 1000).toFixed(1)} kB/s` : '—'}
                </span>
              </div>
            </div>

            <div className="h-px bg-border/60" />

            {/* Actions */}
            <div className="flex flex-col gap-2">
              {status !== 'idle' && (
                <button
                  type="button"
                  data-testid="connection-disconnect-button"
                  onClick={async () => {
                    await disconnect()
                    setPopoverOpen(false)
                    triggerRef.current?.focus()
                  }}
                  className="w-full min-h-touch px-3 py-2 rounded text-xs font-semibold bg-surface-2 hover:bg-border text-fg border border-border transition-colors cursor-pointer focus:outline-none focus-visible:ring-2 focus-visible:ring-info"
                >
                  {t('connection.disconnect')}
                </button>
              )}

              {status === 'idle' && lastLink && (
                <button
                  type="button"
                  data-testid="connection-reconnect-button"
                  onClick={async () => {
                    await reconnect()
                    setPopoverOpen(false)
                    triggerRef.current?.focus()
                  }}
                  className="w-full min-h-touch px-3 py-2 rounded text-xs font-semibold bg-info text-white hover:opacity-90 transition-opacity cursor-pointer focus:outline-none focus-visible:ring-2 focus-visible:ring-info"
                >
                  {t('connection.reconnect')}
                </button>
              )}

              <button
                type="button"
                data-testid="connection-settings-button"
                onClick={() => {
                  setPopoverOpen(false)
                  setModalOpen(true)
                }}
                className="w-full min-h-touch px-3 py-2 rounded text-xs font-semibold bg-surface-2 hover:bg-border text-fg border border-border transition-colors cursor-pointer text-center focus:outline-none focus-visible:ring-2 focus-visible:ring-info"
              >
                {t('connection.settings')}
              </button>
            </div>
          </div>,
          document.body,
        )}

      {/* Connection Settings Modal */}
      {modalOpen &&
        typeof document !== 'undefined' &&
        createPortal(
          <div
            role="dialog"
            aria-modal="true"
            aria-label={t('connection.settings')}
            data-testid="connection-settings-modal"
            className="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/60 select-none"
            onClick={(e) => {
              if (e.target === e.currentTarget) {
                handleCloseModal()
              }
            }}
          >
            <div
              ref={modalRef}
              className="relative w-full max-w-lg max-h-[calc(100vh-2rem)] overflow-auto bg-surface rounded-xl shadow-2xl border border-border p-4"
            >
              <button
                type="button"
                data-testid="connection-modal-close-button"
                onClick={handleCloseModal}
                aria-label={t('common.close')}
                className="absolute top-3 right-3 z-10 p-2 rounded-md hover:bg-surface-2 text-fg-muted hover:text-fg transition-colors cursor-pointer min-h-touch min-w-[44px] flex items-center justify-center focus:outline-none focus-visible:ring-2 focus-visible:ring-info"
              >
                <X className="w-4 h-4" aria-hidden="true" />
              </button>
              <ConnectionCard />
            </div>
          </div>,
          document.body,
        )}
    </>
  )
}
