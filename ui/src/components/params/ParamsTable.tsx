import { useEffect, useRef, useState, type UIEvent } from 'react'
import { useTranslation } from 'react-i18next'
import {
  AlertCircle,
  AlertTriangle,
  Check,
  CheckCircle2,
  Clock,
  Lock,
  RotateCcw,
  Sparkles,
} from 'lucide-react'
import { formatParamValue } from '@/lib/params'
import { useParamsStore } from '@/store/params'
import { cn } from '@/lib/utils'

const ROW_HEIGHT = 56
const OVERSCAN = 6

export function ParamsTable() {
  const { t } = useTranslation()
  const containerRef = useRef<HTMLDivElement | null>(null)
  const [now, setNow] = useState(() => Date.now())

  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 1000)
    return () => clearInterval(timer)
  }, [])

  const params = useParamsStore((s) => s.params)
  const draftValues = useParamsStore((s) => s.draftValues)
  const externalChanges = useParamsStore((s) => s.externalChanges)
  const rebootRequiredParams = useParamsStore((s) => s.rebootRequiredParams)
  const writeResults = useParamsStore((s) => s.writeResults)
  const searchQuery = useParamsStore((s) => s.searchQuery)
  const activeFilter = useParamsStore((s) => s.activeFilter)
  const selectedParamName = useParamsStore((s) => s.selectedParamName)
  const selectParam = useParamsStore((s) => s.selectParam)
  const setDraftValue = useParamsStore((s) => s.setDraftValue)
  const revertDraft = useParamsStore((s) => s.revertDraft)
  const writeParam = useParamsStore((s) => s.writeParam)

  const [scrollTop, setScrollTop] = useState(0)
  const [containerHeight, setContainerHeight] = useState(600)
  const [bitmaskOpen, setBitmaskOpen] = useState<string | null>(null)

  // Measure container height on mount/resize
  useEffect(() => {
    const updateHeight = () => {
      if (containerRef.current) {
        setContainerHeight(containerRef.current.clientHeight || 600)
      }
    }
    updateHeight()
    window.addEventListener('resize', updateHeight)
    return () => window.removeEventListener('resize', updateHeight)
  }, [])

  const handleScroll = (e: UIEvent<HTMLDivElement>) => {
    setScrollTop(e.currentTarget.scrollTop)
  }

  // Filter parameters
  const filteredParams = params.filter((p) => {
    // 1. Search query filter
    if (searchQuery.trim()) {
      const q = searchQuery.toLowerCase().trim()
      const matchName = p.name.toLowerCase().includes(q)
      const matchHuman = p.metadata?.humanName?.toLowerCase().includes(q) ?? false
      const matchDoc = p.metadata?.documentation?.toLowerCase().includes(q) ?? false
      if (!matchName && !matchHuman && !matchDoc) return false
    }

    // 2. Active filter chip
    switch (activeFilter) {
      case 'changed':
        return draftValues[p.name] !== undefined
      case 'standard':
        return p.metadata?.user?.toLowerCase() === 'standard'
      case 'advanced':
        return p.metadata?.user?.toLowerCase() === 'advanced'
      case 'protected':
        return p.isProtected
      case 'all':
      default:
        return true
    }
  })

  const totalCount = filteredParams.length
  const totalHeight = totalCount * ROW_HEIGHT

  const startIndex = Math.max(0, Math.floor(scrollTop / ROW_HEIGHT) - OVERSCAN)
  const endIndex = Math.min(
    totalCount,
    Math.ceil((scrollTop + containerHeight) / ROW_HEIGHT) + OVERSCAN,
  )

  const visibleParams = filteredParams.slice(startIndex, endIndex)
  const offsetY = startIndex * ROW_HEIGHT

  if (totalCount === 0) {
    return (
      <div className="flex flex-col items-center justify-center p-12 border border-border rounded-xl bg-card text-center">
        <p className="text-fg-muted text-sm">{t('params.table.empty')}</p>
      </div>
    )
  }

  return (
    <div className="border border-border rounded-xl bg-card overflow-hidden flex flex-col h-full">
      {/* Table header */}
      <div className="grid grid-cols-12 gap-3 px-4 py-3 bg-muted/40 border-b border-border text-xs font-semibold text-fg-muted uppercase tracking-wider">
        <div className="col-span-4 sm:col-span-3">{t('params.table.colName')}</div>
        <div className="col-span-4 sm:col-span-3">{t('params.table.colValue')}</div>
        <div className="col-span-2 sm:col-span-2">{t('params.table.colUnits')}</div>
        <div className="col-span-2 sm:col-span-4">{t('params.table.colDescription')}</div>
      </div>

      {/* Virtualized scrollable rows */}
      <div
        ref={containerRef}
        onScroll={handleScroll}
        className="flex-1 overflow-y-auto relative divide-y divide-border/50"
        role="table"
        aria-rowcount={totalCount}
      >
        <div style={{ height: totalHeight, position: 'relative' }}>
          <div
            style={{
              transform: `translateY(${offsetY}px)`,
              position: 'absolute',
              left: 0,
              right: 0,
              top: 0,
            }}
          >
            {visibleParams.map((p, i) => {
              const rowIndex = startIndex + i + 1
              const isSelected = selectedParamName === p.name
              const isDraft = draftValues[p.name] !== undefined
              const displayVal = isDraft ? draftValues[p.name] : p.value
              const writeRes = writeResults[p.name]
              const needsReboot =
                rebootRequiredParams.includes(p.name) || p.metadata?.rebootRequired
              const externalChangeAt = externalChanges[p.name]
              const isRecentExternal =
                Boolean(externalChangeAt && now - externalChangeAt < 5000)

              const hasEnum = (p.metadata?.values?.length ?? 0) > 0
              const hasBitmask = (p.metadata?.bitmask?.length ?? 0) > 0

              return (
                <div
                  key={p.name}
                  role="row"
                  aria-rowindex={rowIndex}
                  aria-selected={isSelected}
                  onClick={() => selectParam(p.name)}
                  style={{ height: ROW_HEIGHT }}
                  className={cn(
                    'grid grid-cols-12 gap-3 px-4 items-center text-sm transition-colors cursor-pointer',
                    isSelected
                      ? 'bg-primary/10 border-l-4 border-l-primary'
                      : 'hover:bg-muted/40 border-l-4 border-l-transparent',
                    isDraft && 'bg-amber-500/10 dark:bg-amber-500/15',
                    isRecentExternal && 'animate-pulse bg-blue-500/20',
                  )}
                >
                  {/* Name column */}
                  <div className="col-span-4 sm:col-span-3 min-w-0 pr-2">
                    <div className="flex items-center gap-1.5 flex-wrap">
                      <span className="font-mono font-bold text-fg truncate" title={p.name}>
                        {p.name}
                      </span>
                      {p.isProtected && (
                        <span
                          className="px-1.5 py-0.2 rounded text-[10px] font-semibold bg-red-500/15 text-red-700 dark:text-red-300 flex items-center gap-0.5"
                          title={t('params.protectedBadge')}
                        >
                          <Lock className="w-2.5 h-2.5" />
                          <span>{t('params.protectedShort')}</span>
                        </span>
                      )}
                      {isRecentExternal && (
                        <span className="px-1.5 py-0.2 rounded text-[10px] font-semibold bg-blue-500/20 text-blue-700 dark:text-blue-300 flex items-center gap-0.5">
                          <Sparkles className="w-2.5 h-2.5" />
                          <span>{t('params.externalChangeBadge')}</span>
                        </span>
                      )}
                      {needsReboot && (
                        <span className="px-1.5 py-0.2 rounded text-[10px] font-semibold bg-purple-500/20 text-purple-700 dark:text-purple-300">
                          {t('params.rebootBadge')}
                        </span>
                      )}
                    </div>
                    {p.metadata?.humanName && (
                      <p className="text-xs text-fg-muted truncate">{p.metadata.humanName}</p>
                    )}
                  </div>

                  {/* Value column (inline editable) */}
                  <div
                    className="col-span-4 sm:col-span-3 min-w-0"
                    onClick={(e) => e.stopPropagation()} // Prevent selecting row on value edit
                  >
                    <div className="flex items-center gap-1.5">
                      {hasEnum ? (
                        <select
                          value={displayVal}
                          onChange={(e) => setDraftValue(p.name, parseFloat(e.target.value))}
                          className={cn(
                            'w-full px-2 py-1 text-xs border rounded-lg bg-card min-h-[36px] font-mono cursor-pointer',
                            isDraft
                              ? 'border-amber-500 text-amber-950 dark:text-amber-200'
                              : 'border-border text-fg',
                          )}
                        >
                          {p.metadata?.values?.map(([code, label]) => (
                            <option key={code} value={code}>
                              {code}: {label}
                            </option>
                          ))}
                          {!p.metadata?.values?.some(([c]) => Math.abs(c - displayVal) < 1e-6) && (
                            <option value={displayVal}>{displayVal} (Özel / Custom)</option>
                          )}
                        </select>
                      ) : hasBitmask ? (
                        <div className="relative w-full">
                          <button
                            type="button"
                            onClick={() =>
                              setBitmaskOpen(bitmaskOpen === p.name ? null : p.name)
                            }
                            className={cn(
                              'w-full px-2 py-1 text-xs border rounded-lg bg-card min-h-[36px] font-mono text-left truncate flex items-center justify-between cursor-pointer',
                              isDraft
                                ? 'border-amber-500 text-amber-950 dark:text-amber-200'
                                : 'border-border text-fg',
                            )}
                          >
                            <span>{formatParamValue(displayVal, p.paramType)}</span>
                            <span className="text-[10px] text-fg-muted ml-1">Bitmask ▾</span>
                          </button>

                          {bitmaskOpen === p.name && (
                            <div className="absolute z-30 left-0 top-full mt-1 w-64 bg-card border border-border shadow-xl rounded-lg p-2.5 space-y-1.5 text-xs">
                              <div className="flex items-center justify-between font-bold pb-1 border-b border-border">
                                <span>{p.name} Bits</span>
                                <span className="font-mono">{displayVal}</span>
                              </div>
                              <div className="max-h-48 overflow-y-auto space-y-1">
                                {p.metadata?.bitmask?.map(([bitCode, bitLabel]) => {
                                  const mask = 1 << bitCode
                                  const isChecked = ((Math.round(displayVal) & mask) !== 0)
                                  return (
                                    <label
                                      key={bitCode}
                                      className="flex items-center gap-2 px-1.5 py-1 hover:bg-muted/50 rounded cursor-pointer"
                                    >
                                      <input
                                        type="checkbox"
                                        checked={isChecked}
                                        onChange={(e) => {
                                          const currentInt = Math.round(displayVal)
                                          const nextInt = e.target.checked
                                            ? currentInt | mask
                                            : currentInt & ~mask
                                          setDraftValue(p.name, nextInt)
                                        }}
                                        className="w-3.5 h-3.5 rounded text-primary"
                                      />
                                      <span className="font-mono text-fg-muted">{bitCode}:</span>
                                      <span className="truncate">{bitLabel}</span>
                                    </label>
                                  )
                                })}
                              </div>
                              <button
                                type="button"
                                onClick={() => setBitmaskOpen(null)}
                                className="w-full text-center py-1 mt-1 bg-muted/60 hover:bg-muted rounded text-[11px] font-medium"
                              >
                                {t('common.done')}
                              </button>
                            </div>
                          )}
                        </div>
                      ) : (
                        <input
                          type="number"
                          step="any"
                          value={displayVal}
                          onChange={(e) => {
                            const val = parseFloat(e.target.value)
                            if (!Number.isNaN(val)) {
                              setDraftValue(p.name, val)
                            }
                          }}
                          className={cn(
                            'w-full px-2 py-1 text-xs border rounded-lg bg-card min-h-[36px] font-mono',
                            isDraft
                              ? 'border-amber-500 text-amber-950 dark:text-amber-200'
                              : 'border-border text-fg',
                          )}
                        />
                      )}

                      {/* Dirty row actions: Revert and Single Write */}
                      {isDraft && (
                        <div className="flex items-center gap-1">
                          <button
                            type="button"
                            onClick={() => revertDraft(p.name)}
                            className="p-1.5 text-fg-muted hover:text-fg hover:bg-muted rounded min-h-[32px] min-w-[32px] flex items-center justify-center cursor-pointer"
                            title={t('params.revertHelp')}
                          >
                            <RotateCcw className="w-3.5 h-3.5" />
                          </button>
                          <button
                            type="button"
                            onClick={() => void writeParam(p.name, p.isProtected)}
                            className="p-1.5 text-amber-700 dark:text-amber-300 hover:bg-amber-500/20 rounded min-h-[32px] min-w-[32px] flex items-center justify-center cursor-pointer font-bold"
                            title={t('params.writeSingleHelp')}
                          >
                            <Check className="w-3.5 h-3.5" />
                          </button>
                        </div>
                      )}

                      {/* Write status indicator */}
                      {writeRes && (
                        <div className="flex-shrink-0" title={writeRes.message}>
                          {writeRes.status === 'ok' && (
                            <CheckCircle2 className="w-4 h-4 text-green-600 dark:text-green-400" />
                          )}
                          {writeRes.status === 'mismatch' && (
                            <AlertCircle className="w-4 h-4 text-red-600 dark:text-red-400" />
                          )}
                          {writeRes.status === 'timeout' && (
                            <Clock className="w-4 h-4 text-amber-600 dark:text-amber-400" />
                          )}
                          {writeRes.status === 'error' && (
                            <AlertTriangle className="w-4 h-4 text-red-600 dark:text-red-400" />
                          )}
                        </div>
                      )}
                    </div>
                  </div>

                  {/* Units column */}
                  <div className="col-span-2 sm:col-span-2 min-w-0 font-mono text-xs text-fg-muted truncate">
                    {p.metadata?.units || '—'}
                  </div>

                  {/* Description column */}
                  <div
                    className="col-span-2 sm:col-span-4 min-w-0 text-xs text-fg-muted truncate"
                    title={p.metadata?.documentation ?? undefined}
                  >
                    {p.metadata?.documentation || '—'}
                  </div>
                </div>
              )
            })}
          </div>
        </div>
      </div>
    </div>
  )
}
