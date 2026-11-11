import { useState } from 'react'
import { createPortal } from 'react-dom'
import { useTranslation } from 'react-i18next'
import { AlertTriangle, Check, Loader2, Lock, X } from 'lucide-react'
import { useParamsStore } from '@/store/params'
import { cn } from '@/lib/utils'

export function ParamDiffDialog() {
  const { t } = useTranslation()

  const diffDialog = useParamsStore((s) => s.diffDialog)
  const closeDiff = useParamsStore((s) => s.closeDiff)
  const applyDiffSelection = useParamsStore((s) => s.applyDiffSelection)
  const isWriting = useParamsStore((s) => s.isWriting)

  const [selectedNames, setSelectedNames] = useState<Set<string>>(() => {
    // Select all by default
    return new Set(diffDialog.diffs.map((d) => d.name))
  })
  const [criticalConfirmed, setCriticalConfirmed] = useState(false)

  if (!diffDialog.open) return null

  const diffs = diffDialog.diffs
  const allSelected = diffs.length > 0 && selectedNames.size === diffs.length

  const toggleSelectAll = () => {
    if (allSelected) {
      setSelectedNames(new Set())
    } else {
      setSelectedNames(new Set(diffs.map((d) => d.name)))
    }
  }

  const toggleItem = (name: string) => {
    const next = new Set(selectedNames)
    if (next.has(name)) {
      next.delete(name)
    } else {
      next.add(name)
    }
    setSelectedNames(next)
  }

  // Check if any checked item is protected
  const hasProtectedSelected = diffs.some(
    (d) => selectedNames.has(d.name) && d.isProtected,
  )

  const handleApply = () => {
    const itemsToWrite = diffs
      .filter((d) => selectedNames.has(d.name))
      .map((d) => ({ name: d.name, value: d.fileValue }))

    void applyDiffSelection(itemsToWrite, criticalConfirmed)
  }

  return createPortal(
    <div
      role="dialog"
      aria-modal="true"
      aria-labelledby="diff-dialog-title"
      className="fixed inset-0 z-50 bg-black/60 flex items-center justify-center p-4 pointer-events-auto"
    >
      <div className="bg-card border border-border rounded-xl shadow-2xl max-w-2xl w-full max-h-[85vh] flex flex-col overflow-hidden text-fg">
        {/* Header */}
        <div className="flex items-center justify-between p-4 border-b border-border">
          <div>
            <h2 id="diff-dialog-title" className="text-base font-bold">
              {diffDialog.title}
            </h2>
            <p className="text-xs text-fg-muted mt-0.5">
              {t('params.diff.summary', { count: diffs.length })}
            </p>
          </div>
          <button
            type="button"
            onClick={closeDiff}
            className="p-2 text-fg-muted hover:text-fg rounded-lg hover:bg-muted min-h-[44px] min-w-[44px] flex items-center justify-center cursor-pointer"
            aria-label={t('common.close')}
          >
            <X className="w-5 h-5" />
          </button>
        </div>

        {/* Content */}
        <div className="flex-1 overflow-y-auto p-4 space-y-4">
          {diffs.length === 0 ? (
            <div className="text-center py-8 text-fg-muted text-sm">
              {t('params.diff.noDifferences')}
            </div>
          ) : (
            <div className="border border-border rounded-lg overflow-hidden divide-y divide-border text-xs">
              {/* Header row */}
              <div className="grid grid-cols-12 gap-2 p-2.5 bg-muted/40 font-semibold text-fg-muted">
                <div className="col-span-1 flex items-center">
                  <input
                    type="checkbox"
                    checked={allSelected}
                    onChange={toggleSelectAll}
                    className="w-4 h-4 rounded text-primary"
                    aria-label={t('params.diff.selectAll')}
                  />
                </div>
                <div className="col-span-5">{t('params.table.colName')}</div>
                <div className="col-span-3">{t('params.diff.currentVal')}</div>
                <div className="col-span-3">{t('params.diff.newVal')}</div>
              </div>

              {/* Rows */}
              {diffs.map((d) => {
                const isChecked = selectedNames.has(d.name)
                return (
                  <label
                    key={d.name}
                    className={cn(
                      'grid grid-cols-12 gap-2 p-2.5 items-center cursor-pointer hover:bg-muted/30 transition-colors',
                      isChecked ? 'bg-primary/5' : '',
                    )}
                  >
                    <div className="col-span-1 flex items-center">
                      <input
                        type="checkbox"
                        checked={isChecked}
                        onChange={() => toggleItem(d.name)}
                        className="w-4 h-4 rounded text-primary"
                      />
                    </div>
                    <div className="col-span-5 flex items-center gap-1.5 min-w-0 pr-1">
                      <span className="font-mono font-medium truncate">{d.name}</span>
                      {d.isProtected && (
                        <span
                          className="px-1 py-0.2 rounded text-[10px] font-semibold bg-red-500/15 text-red-600 dark:text-red-400 flex items-center gap-0.5 flex-shrink-0"
                          title={t('params.protectedBadge')}
                        >
                          <Lock className="w-2.5 h-2.5" />
                        </span>
                      )}
                    </div>
                    <div className="col-span-3 font-mono text-fg-muted truncate">
                      {d.currentValue !== null ? d.currentValue : '—'}
                    </div>
                    <div className="col-span-3 font-mono font-semibold text-primary truncate">
                      {d.fileValue}
                    </div>
                  </label>
                )
              })}
            </div>
          )}

          {/* Protected confirmation box if any selected is protected */}
          {hasProtectedSelected && (
            <div className="p-3.5 bg-red-500/10 border border-red-500/30 rounded-lg space-y-2.5">
              <div className="flex items-center gap-2 text-red-700 dark:text-red-300 font-semibold text-xs">
                <AlertTriangle className="w-4 h-4 flex-shrink-0" />
                <span>{t('params.diff.criticalWarningTitle')}</span>
              </div>
              <p className="text-xs text-red-900 dark:text-red-200 leading-relaxed">
                {t('params.diff.criticalWarningText')}
              </p>
              <label className="flex items-center gap-2 text-xs font-semibold cursor-pointer pt-1">
                <input
                  type="checkbox"
                  checked={criticalConfirmed}
                  onChange={(e) => setCriticalConfirmed(e.target.checked)}
                  className="w-4 h-4 rounded text-red-600 focus:ring-red-500"
                />
                <span>{t('params.dialog.criticalCheckbox')}</span>
              </label>
            </div>
          )}
        </div>

        {/* Footer */}
        <div className="flex items-center justify-between p-4 border-t border-border bg-muted/10">
          <span className="text-xs text-fg-muted">
            {t('params.diff.selectedCount', { count: selectedNames.size })}
          </span>
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={closeDiff}
              className="px-4 py-2 border border-border rounded-lg text-sm font-medium min-h-[44px] hover:bg-muted/50 cursor-pointer"
            >
              {t('common.cancel')}
            </button>
            <button
              type="button"
              onClick={handleApply}
              disabled={
                selectedNames.size === 0 ||
                isWriting ||
                (hasProtectedSelected && !criticalConfirmed)
              }
              className={cn(
                'flex items-center gap-2 px-4 py-2 rounded-lg text-sm font-bold min-h-[44px] cursor-pointer transition-colors',
                'bg-primary text-primary-fg hover:opacity-90 disabled:opacity-50 disabled:cursor-not-allowed',
              )}
            >
              {isWriting ? (
                <Loader2 className="w-4 h-4 animate-spin" />
              ) : (
                <Check className="w-4 h-4" />
              )}
              <span>{t('params.diff.writeSelected', { count: selectedNames.size })}</span>
            </button>
          </div>
        </div>
      </div>
    </div>,
    document.body,
  )
}
