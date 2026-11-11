import { useRef, useState, type ChangeEvent } from 'react'
import { createPortal } from 'react-dom'
import { useTranslation } from 'react-i18next'
import {
  Check,
  Database,
  Download,
  FileDown,
  FileUp,
  Lock,
  Search,
  X,
} from 'lucide-react'
import { Button } from '@/components/ui/Button'
import { useParamsStore, type ParamFilter } from '@/store/params'
import { cn } from '@/lib/utils'

export function ParamsToolbar() {
  const { t } = useTranslation()
  const fileInputRef = useRef<HTMLInputElement | null>(null)

  const pull = useParamsStore((s) => s.pull)
  const pullStatus = useParamsStore((s) => s.pullStatus)
  const isPulling = useParamsStore((s) => s.isPulling)
  const isWriting = useParamsStore((s) => s.isWriting)
  const params = useParamsStore((s) => s.params)
  const draftValues = useParamsStore((s) => s.draftValues)
  const writeAllDirty = useParamsStore((s) => s.writeAllDirty)
  const exportFile = useParamsStore((s) => s.exportFile)
  const importFile = useParamsStore((s) => s.importFile)
  const compareCache = useParamsStore((s) => s.compareCache)
  const searchQuery = useParamsStore((s) => s.searchQuery)
  const setSearchQuery = useParamsStore((s) => s.setSearchQuery)
  const activeFilter = useParamsStore((s) => s.activeFilter)
  const setActiveFilter = useParamsStore((s) => s.setActiveFilter)

  const [confirmCriticalModalOpen, setConfirmCriticalModalOpen] = useState(false)
  const [criticalConfirmed, setCriticalConfirmed] = useState(false)

  const dirtyCount = Object.keys(draftValues).length

  // Check if any of the dirty params is protected
  const hasProtectedDirty = Object.keys(draftValues).some((name) => {
    const p = params.find((item) => item.name === name)
    return p?.isProtected ?? false
  })

  const handleWriteClick = () => {
    if (hasProtectedDirty) {
      setConfirmCriticalModalOpen(true)
    } else {
      void writeAllDirty(false)
    }
  }

  const handleConfirmCriticalWrite = () => {
    setConfirmCriticalModalOpen(false)
    setCriticalConfirmed(false)
    void writeAllDirty(true)
  }

  const handleFileChange = (e: ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0]
    if (!file) return

    const reader = new FileReader()
    reader.onload = (event) => {
      const content = event.target?.result as string
      if (content) {
        void importFile(content)
      }
    }
    reader.readAsText(file)
    // Clear input so same file can be selected again
    e.target.value = ''
  }

  // Progress computation
  let progressText = ''
  let progressPercent = 0
  if (pullStatus.status === 'pulling') {
    if (pullStatus.total > 0) {
      progressText = `${pullStatus.received} / ${pullStatus.total}`
      progressPercent = Math.round((pullStatus.received / pullStatus.total) * 100)
    } else {
      progressText = `${pullStatus.received}`
      progressPercent = 10
    }
  } else if (pullStatus.status === 'complete') {
    progressText = `${pullStatus.total}`
  }

  const filterChips: { id: ParamFilter; label: string; count?: number }[] = [
    { id: 'all', label: t('params.filters.all'), count: params.length },
    { id: 'changed', label: t('params.filters.changed'), count: dirtyCount },
    {
      id: 'standard',
      label: t('params.filters.standard'),
      count: params.filter((p) => p.metadata?.user?.toLowerCase() === 'standard').length,
    },
    {
      id: 'advanced',
      label: t('params.filters.advanced'),
      count: params.filter((p) => p.metadata?.user?.toLowerCase() === 'advanced').length,
    },
    {
      id: 'protected',
      label: t('params.filters.protected'),
      count: params.filter((p) => p.isProtected).length,
    },
  ]

  return (
    <div className="space-y-3">
      {/* Top action row */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        {/* Left: Pull button and status */}
        <div className="flex items-center gap-3">
          <Button
            type="button"
            kind="primary"
            onClick={() => void pull()}
            disabled={isPulling}
            icon={!isPulling ? <Download className="w-4 h-4" /> : undefined}
            title={t('params.toolbar.pullHelp')}
          >
            <span>{isPulling ? t('params.toolbar.pulling') : t('params.toolbar.pull')}</span>
            {progressText && !isPulling && (
              <span className="ml-1 text-xs px-1.5 py-0.5 rounded-badge bg-white/20 font-mono font-medium">
                {progressText}
              </span>
            )}
          </Button>

          {isPulling && (
            <div className="flex flex-col gap-1 min-w-[140px]">
              <div className="flex items-center justify-between text-xs text-fg-muted font-mono tabular-nums">
                <span>{progressText}</span>
                <span>{progressPercent}%</span>
              </div>
              <div className="w-full h-2 bg-surface-2 rounded-ctl border border-border overflow-hidden">
                <div
                  className="h-full bg-info transition-all duration-200"
                  style={{ width: `${progressPercent}%` }}
                />
              </div>
            </div>
          )}
        </div>

        {/* Right: Actions (Write, Save, Load, Cache Diff) */}
        <div className="flex flex-wrap items-center gap-2">
          {dirtyCount > 0 && (
            <Button
              type="button"
              kind="risky"
              onClick={handleWriteClick}
              disabled={isWriting}
              icon={hasProtectedDirty ? <Lock className="w-4 h-4" /> : <Check className="w-4 h-4" />}
            >
              <span>{t('params.toolbar.writeN', { count: dirtyCount })}</span>
            </Button>
          )}

          <Button
            type="button"
            kind="secondary"
            onClick={() => void exportFile()}
            disabled={params.length === 0}
            icon={<FileDown className="w-4 h-4 text-fg-muted" />}
            title={t('params.toolbar.saveHelp')}
          >
            <span>{t('params.toolbar.save')}</span>
          </Button>

          <Button
            type="button"
            kind="secondary"
            onClick={() => fileInputRef.current?.click()}
            icon={<FileUp className="w-4 h-4 text-fg-muted" />}
            title={t('params.toolbar.loadHelp')}
          >
            <span>{t('params.toolbar.load')}</span>
          </Button>

          <input
            ref={fileInputRef}
            type="file"
            accept=".param,.txt"
            onChange={handleFileChange}
            className="hidden"
            aria-hidden="true"
          />

          <Button
            type="button"
            kind="secondary"
            onClick={() => void compareCache()}
            disabled={params.length === 0}
            icon={<Database className="w-4 h-4 text-fg-muted" />}
            title={t('params.toolbar.compareCacheHelp')}
          >
            <span>{t('params.toolbar.compareCache')}</span>
          </Button>
        </div>
      </div>

      {/* Search and Filters row */}
      <div className="flex flex-wrap items-center justify-between gap-3 pt-1">
        {/* Search input */}
        <div className="relative flex-1 min-w-[240px] max-w-md">
          <Search className="w-4 h-4 absolute left-3 top-1/2 -translate-y-1/2 text-fg-muted pointer-events-none" />
          <input
            type="text"
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            placeholder={t('params.toolbar.searchPlaceholder')}
            className="w-full pl-9 pr-8 py-2 border border-border rounded-ctl bg-surface text-sm text-fg placeholder:text-fg-muted min-h-[44px] focus:outline-hidden focus:border-info text-control"
          />
          {searchQuery && (
            <button
              type="button"
              onClick={() => setSearchQuery('')}
              className="absolute right-2.5 top-1/2 -translate-y-1/2 p-1 text-fg-muted hover:text-fg cursor-pointer rounded-ctl"
              aria-label={t('common.clear')}
            >
              <X className="w-4 h-4" />
            </button>
          )}
        </div>

        {/* Filter chips and count */}
        <div className="flex flex-wrap items-center gap-2">
          <span
            data-testid="params-count-label"
            className="text-xs font-mono tabular-nums text-fg-muted font-medium shrink-0 px-2.5 py-1.5 rounded-ctl bg-surface border border-border"
          >
            {params.length} parametre{dirtyCount > 0 ? `, ${dirtyCount} değişti` : ''}
          </span>
          <div className="flex flex-wrap items-center gap-1.5" role="radiogroup" aria-label={t('params.filters.label')}>
            {filterChips.map((chip) => {
              const isSelected = activeFilter === chip.id
              return (
                <button
                  key={chip.id}
                  type="button"
                  onClick={() => setActiveFilter(chip.id)}
                  role="radio"
                  aria-checked={isSelected}
                  className={cn(
                    'px-2.5 py-1 rounded-badge text-xs font-medium min-h-touch cursor-pointer transition-colors flex items-center gap-1.5 border',
                    isSelected
                      ? 'bg-info-bg text-info border-info font-semibold'
                      : 'bg-surface text-fg-muted hover:text-fg border-border hover:bg-surface-2',
                  )}
                >
                  <span>{chip.label}</span>
                  {chip.count !== undefined && (
                    <span
                      className={cn(
                        'px-1 py-0.2 rounded-badge text-[10px] font-mono tabular-nums',
                        isSelected ? 'bg-info text-white' : 'bg-surface-2 text-fg-muted',
                      )}
                    >
                      {chip.count}
                    </span>
                  )}
                </button>
              )
            })}
          </div>
        </div>
      </div>

      {/* Protected confirmation modal */}
      {confirmCriticalModalOpen &&
        createPortal(
          <div
            role="dialog"
            aria-modal="true"
            aria-labelledby="confirm-critical-title"
            className="fixed inset-0 z-50 bg-scrim flex items-center justify-center p-4 pointer-events-auto"
          >
            <div className="bg-surface border border-border rounded-ctl shadow-float max-w-lg w-full p-6 space-y-4 text-fg">
              <div className="flex items-center gap-2.5 text-danger">
                <Lock className="w-5 h-5 flex-shrink-0" />
                <h2 id="confirm-critical-title" className="text-base font-semibold">
                  {t('params.dialog.criticalTitle')}
                </h2>
              </div>
              <p className="text-sm text-fg-muted leading-relaxed">
                {t('params.dialog.criticalMessage')}
              </p>
              <div className="p-3 bg-danger-bg border border-danger/30 rounded-ctl text-xs text-danger">
                {t('params.dialog.criticalWarning')}
              </div>
              <label className="flex items-start gap-3 cursor-pointer pt-1">
                <input
                  type="checkbox"
                  checked={criticalConfirmed}
                  onChange={(e) => setCriticalConfirmed(e.target.checked)}
                  className="mt-0.5 w-4 h-4 rounded-ctl border-border text-danger focus:ring-0 focus:outline-hidden"
                />
                <span className="text-sm font-medium">
                  {t('params.dialog.criticalCheckbox')}
                </span>
              </label>
              <div className="flex justify-end gap-2.5 pt-2">
                <Button
                  type="button"
                  kind="secondary"
                  onClick={() => setConfirmCriticalModalOpen(false)}
                >
                  {t('common.cancel')}
                </Button>
                <Button
                  type="button"
                  kind="risky"
                  onClick={handleConfirmCriticalWrite}
                  disabled={!criticalConfirmed}
                >
                  {t('params.dialog.confirmAndWrite')}
                </Button>
              </div>
            </div>
          </div>,
          document.body,
        )}
    </div>
  )
}
