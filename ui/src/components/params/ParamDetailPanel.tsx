import { useTranslation } from 'react-i18next'
import {
  AlertTriangle,
  Check,
  CheckCircle2,
  Clock,
  Lock,
  RotateCcw,
  Shield,
  X,
} from 'lucide-react'
import { formatParamValue } from '@/lib/params'
import { useParamsStore } from '@/store/params'
import { cn } from '@/lib/utils'

export function ParamDetailPanel() {
  const { t } = useTranslation()

  const params = useParamsStore((s) => s.params)
  const selectedName = useParamsStore((s) => s.selectedParamName)
  const selectParam = useParamsStore((s) => s.selectParam)
  const draftValues = useParamsStore((s) => s.draftValues)
  const setDraftValue = useParamsStore((s) => s.setDraftValue)
  const revertDraft = useParamsStore((s) => s.revertDraft)
  const writeParam = useParamsStore((s) => s.writeParam)
  const writeResults = useParamsStore((s) => s.writeResults)

  if (!selectedName) return null

  const param = params.find((p) => p.name === selectedName)
  if (!param) return null

  const isDraft = draftValues[param.name] !== undefined
  const displayVal = isDraft ? draftValues[param.name] : param.value
  const writeRes = writeResults[param.name]

  return (
    <div
      className="w-80 md:w-96 border-l border-border bg-card flex flex-col h-full shadow-lg overflow-y-auto"
      role="complementary"
      aria-label={t('params.detail.panelTitle')}
    >
      {/* Panel header */}
      <div className="flex items-center justify-between p-4 border-b border-border sticky top-0 bg-card z-10">
        <div>
          <div className="flex items-center gap-2">
            <h2 className="font-mono font-bold text-base text-fg">{param.name}</h2>
            {param.isProtected && (
              <span className="p-1 rounded bg-red-500/15 text-red-600 dark:text-red-400" title={t('params.protectedBadge')}>
                <Lock className="w-3.5 h-3.5" />
              </span>
            )}
          </div>
          {param.metadata?.humanName && (
            <p className="text-xs text-fg-muted mt-0.5">{param.metadata.humanName}</p>
          )}
        </div>
        <button
          type="button"
          onClick={() => selectParam(null)}
          className="p-2 text-fg-muted hover:text-fg rounded-lg hover:bg-muted min-h-[44px] min-w-[44px] flex items-center justify-center cursor-pointer"
          aria-label={t('common.close')}
        >
          <X className="w-5 h-5" />
        </button>
      </div>

      <div className="p-4 space-y-5">
        {/* Value editor section */}
        <div className="p-3.5 border border-border rounded-xl bg-muted/20 space-y-3">
          <label className="block text-xs font-semibold text-fg-muted uppercase tracking-wider">
            {t('params.detail.valueLabel')}
          </label>
          <div className="flex items-center gap-2">
            <input
              type="number"
              step="any"
              value={displayVal}
              onChange={(e) => {
                const val = parseFloat(e.target.value)
                if (!Number.isNaN(val)) setDraftValue(param.name, val)
              }}
              className={cn(
                'w-full px-3 py-2 text-sm font-mono border rounded-lg bg-card min-h-[44px]',
                isDraft
                  ? 'border-amber-500 text-amber-950 dark:text-amber-200'
                  : 'border-border text-fg',
              )}
            />
            {isDraft && (
              <button
                type="button"
                onClick={() => revertDraft(param.name)}
                className="p-2 text-fg-muted hover:text-fg hover:bg-muted rounded-lg border border-border min-h-[44px] min-w-[44px] flex items-center justify-center cursor-pointer"
                title={t('params.revertHelp')}
              >
                <RotateCcw className="w-4 h-4" />
              </button>
            )}
          </div>

          {isDraft && (
            <div className="flex items-center justify-between pt-1">
              <span className="text-xs text-amber-700 dark:text-amber-300 font-medium">
                {t('params.detail.unwrittenChanges')}
              </span>
              <button
                type="button"
                onClick={() => void writeParam(param.name, param.isProtected)}
                className="px-3 py-1.5 text-xs font-bold rounded-lg bg-amber-500 text-black hover:bg-amber-600 cursor-pointer min-h-[36px]"
              >
                {t('params.detail.writeNow')}
              </button>
            </div>
          )}

          {writeRes && (
            <div
              className={cn(
                'flex items-center gap-2 p-2 rounded-lg text-xs font-medium',
                writeRes.status === 'ok' && 'bg-green-500/15 text-green-800 dark:text-green-200',
                writeRes.status === 'mismatch' && 'bg-red-500/15 text-red-800 dark:text-red-200',
                writeRes.status === 'timeout' && 'bg-amber-500/15 text-amber-800 dark:text-amber-200',
                writeRes.status === 'error' && 'bg-red-500/15 text-red-800 dark:text-red-200',
              )}
            >
              {writeRes.status === 'ok' && <CheckCircle2 className="w-4 h-4 flex-shrink-0" />}
              {writeRes.status === 'mismatch' && <AlertTriangle className="w-4 h-4 flex-shrink-0" />}
              {writeRes.status === 'timeout' && <Clock className="w-4 h-4 flex-shrink-0" />}
              <span>
                {writeRes.message ||
                  (writeRes.status === 'ok'
                    ? t('params.detail.writeOk')
                    : t('params.detail.writeFailed'))}
              </span>
            </div>
          )}
        </div>

        {/* Documentation section */}
        {param.metadata?.documentation && (
          <div className="space-y-1.5">
            <h3 className="text-xs font-semibold text-fg-muted uppercase tracking-wider">
              {t('params.detail.description')}
            </h3>
            <p className="text-sm text-fg leading-relaxed bg-muted/20 p-3 rounded-lg border border-border">
              {param.metadata.documentation}
            </p>
          </div>
        )}

        {/* Metadata attributes grid */}
        <div className="space-y-1.5">
          <h3 className="text-xs font-semibold text-fg-muted uppercase tracking-wider">
            {t('params.detail.properties')}
          </h3>
          <div className="grid grid-cols-2 gap-2 text-xs">
            <div className="p-2.5 rounded-lg border border-border bg-muted/10">
              <span className="text-fg-muted block">{t('params.detail.units')}</span>
              <span className="font-mono font-medium text-fg">{param.metadata?.units || '—'}</span>
            </div>
            <div className="p-2.5 rounded-lg border border-border bg-muted/10">
              <span className="text-fg-muted block">{t('params.detail.userLevel')}</span>
              <span className="font-medium text-fg">{param.metadata?.user || 'Standard'}</span>
            </div>
            <div className="p-2.5 rounded-lg border border-border bg-muted/10">
              <span className="text-fg-muted block">{t('params.detail.range')}</span>
              <span className="font-mono font-medium text-fg">
                {param.metadata?.range
                  ? `${param.metadata.range[0]} .. ${param.metadata.range[1]}`
                  : '—'}
              </span>
            </div>
            <div className="p-2.5 rounded-lg border border-border bg-muted/10">
              <span className="text-fg-muted block">{t('params.detail.rebootRequired')}</span>
              <span className="font-medium text-fg">
                {param.metadata?.rebootRequired ? t('common.yes') : t('common.no')}
              </span>
            </div>
          </div>
        </div>

        {/* Enum Values table if available */}
        {param.metadata?.values && param.metadata.values.length > 0 && (
          <div className="space-y-1.5">
            <h3 className="text-xs font-semibold text-fg-muted uppercase tracking-wider">
              {t('params.detail.enumValues')}
            </h3>
            <div className="border border-border rounded-lg overflow-hidden divide-y divide-border text-xs">
              {param.metadata.values.map(([code, label]) => {
                const isActive = Math.abs(code - displayVal) < 1e-6
                return (
                  <div
                    key={code}
                    onClick={() => setDraftValue(param.name, code)}
                    className={cn(
                      'flex items-center justify-between p-2 cursor-pointer transition-colors',
                      isActive ? 'bg-primary/15 font-semibold text-primary' : 'hover:bg-muted/40',
                    )}
                  >
                    <span className="font-mono">{code}</span>
                    <span className="truncate ml-2">{label}</span>
                  </div>
                )
              })}
            </div>
          </div>
        )}

        {/* Bitmask table if available */}
        {param.metadata?.bitmask && param.metadata.bitmask.length > 0 && (
          <div className="space-y-1.5">
            <h3 className="text-xs font-semibold text-fg-muted uppercase tracking-wider">
              {t('params.detail.bitmaskValues')}
            </h3>
            <div className="border border-border rounded-lg overflow-hidden divide-y divide-border text-xs">
              {param.metadata.bitmask.map(([bitCode, label]) => {
                const mask = 1 << bitCode
                const isChecked = (Math.round(displayVal) & mask) !== 0
                return (
                  <label
                    key={bitCode}
                    className="flex items-center justify-between p-2 cursor-pointer hover:bg-muted/40"
                  >
                    <div className="flex items-center gap-2">
                      <input
                        type="checkbox"
                        checked={isChecked}
                        onChange={(e) => {
                          const currentInt = Math.round(displayVal)
                          const nextInt = e.target.checked
                            ? currentInt | mask
                            : currentInt & ~mask
                          setDraftValue(param.name, nextInt)
                        }}
                        className="w-4 h-4 rounded text-primary"
                      />
                      <span className="font-mono text-fg-muted">Bit {bitCode}</span>
                    </div>
                    <span className="truncate ml-2 text-fg">{label}</span>
                  </label>
                )
              })}
            </div>
          </div>
        )}
      </div>
    </div>
  )
}
