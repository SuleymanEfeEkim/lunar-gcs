import { useTranslation } from 'react-i18next'
import { X, Plus } from 'lucide-react'
import { WIDGET_CATALOG } from './registry'
import { useLayout } from '@/store/layout'

export interface WidgetCatalogProps {
  onClose: () => void
}

export function WidgetCatalog({ onClose }: WidgetCatalogProps) {
  const { t } = useTranslation()
  const activeProfile = useLayout((s) => s.activeProfile)
  const currentWidgets = useLayout((s) => s.profiles[activeProfile])
  const addWidget = useLayout((s) => s.addWidget)

  const items = Object.values(WIDGET_CATALOG)

  return (
    <aside
      role="dialog"
      aria-label={t('widgets.catalog.title')}
      className="absolute top-0 right-0 bottom-0 w-80 bg-surface/95 backdrop-blur-md border-l border-border shadow-2xl z-50 flex flex-col pointer-events-auto"
    >
      <div className="flex items-center justify-between p-4 border-b border-border">
        <h2 className="text-sm font-bold uppercase tracking-wider text-fg">
          {t('widgets.catalog.title')}
        </h2>
        <button
          type="button"
          onClick={onClose}
          aria-label={t('widgets.closeCatalog')}
          className="w-8 h-8 rounded-md flex items-center justify-center text-fg-muted hover:text-fg hover:bg-surface-2 transition-colors cursor-pointer min-h-touch min-w-[44px]"
        >
          <X className="w-4 h-4" />
        </button>
      </div>

      <div className="flex-1 overflow-y-auto p-4 flex flex-col gap-3">
        {items.map((item) => {
          const alreadyIn = !item.multiple && currentWidgets.some((w) => w.type === item.type)
          return (
            <div
              key={item.type}
              className="p-3 bg-surface border border-border rounded-lg flex flex-col gap-2 shadow-xs"
            >
              <div className="flex items-center justify-between">
                <span className="text-xs font-semibold text-fg">
                  {t(item.nameKey)}
                </span>
                <span className="text-[10px] font-mono text-fg-muted bg-surface-2 px-1.5 py-0.5 rounded">
                  {item.defaultWidth}×{item.defaultHeight}
                </span>
              </div>
              <p className="text-[11px] text-fg-muted leading-relaxed">
                {t(item.descKey)}
              </p>
              <button
                type="button"
                onClick={() => addWidget(item.type)}
                disabled={alreadyIn}
                className="mt-1 flex items-center justify-center gap-1.5 px-3 py-1.5 rounded text-xs font-semibold bg-surface-2 hover:bg-info hover:text-white border border-border transition-colors disabled:opacity-50 disabled:cursor-not-allowed cursor-pointer min-h-touch"
              >
                <Plus className="w-3.5 h-3.5" />
                <span>{alreadyIn ? t('widgets.catalog.added') : t('widgets.catalog.add')}</span>
              </button>
            </div>
          )
        })}
      </div>
    </aside>
  )
}
