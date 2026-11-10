import { useEffect } from 'react'
import { useTranslation } from 'react-i18next'
import { AlertCircle, X } from 'lucide-react'
import {
  ParamDetailPanel,
  ParamDiffDialog,
  ParamsFailsafePanel,
  ParamsTable,
  ParamsToolbar,
} from '@/components/params'
import { useParamsStore } from '@/store/params'

export function ParamsPage() {
  const { t } = useTranslation()
  const refresh = useParamsStore((s) => s.refresh)
  const error = useParamsStore((s) => s.error)
  const resetError = () => useParamsStore.setState({ error: null })

  useEffect(() => {
    void refresh()
  }, [refresh])

  return (
    <div className="flex flex-col h-full space-y-4">
      {/* Page Header */}
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-2xl font-bold tracking-tight text-fg">
            {t('pages.params.title')}
          </h1>
          <p className="text-sm text-fg-muted mt-0.5">
            {t('params.subtitle')}
          </p>
        </div>
      </div>

      {/* Error alert banner */}
      {error && (
        <div
          role="alert"
          className="flex items-center justify-between gap-3 p-3.5 bg-red-500/10 border border-red-500/30 rounded-lg text-red-900 dark:text-red-200 text-sm"
        >
          <div className="flex items-center gap-2.5">
            <AlertCircle className="w-5 h-5 text-red-600 dark:text-red-400 flex-shrink-0" />
            <div>
              <span className="font-semibold mr-1.5">{error.messageTr}</span>
              {error.detail && <span className="text-xs opacity-75 font-mono">({error.detail})</span>}
            </div>
          </div>
          <button
            type="button"
            onClick={resetError}
            className="p-1 text-fg-muted hover:text-fg cursor-pointer rounded"
            aria-label={t('common.close')}
          >
            <X className="w-4 h-4" />
          </button>
        </div>
      )}

      {/* Failsafe pre-arm issues panel */}
      <ParamsFailsafePanel />

      {/* Toolbar */}
      <ParamsToolbar />

      {/* Main content: Table + Detail side panel */}
      <div className="flex-1 min-h-0 flex gap-4 overflow-hidden">
        <div className="flex-1 min-w-0 h-full overflow-hidden">
          <ParamsTable />
        </div>
        <ParamDetailPanel />
      </div>

      {/* Diff Dialog (.param file / cache) */}
      <ParamDiffDialog />
    </div>
  )
}
