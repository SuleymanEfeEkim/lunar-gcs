import { useTranslation } from 'react-i18next'
import { GripHorizontal } from 'lucide-react'
import type { WidgetCatalogItem } from './registry'
import type { WidgetInstance } from '@/store/layout'
import { cn } from '@/lib/utils'

export interface WidgetFrameProps {
  widget: WidgetInstance
  catalogItem: WidgetCatalogItem
  isEditing: boolean
  onRemove: () => void
  children: React.ReactNode
}

export function WidgetFrame({
  widget,
  catalogItem,
  isEditing,
  onRemove,
  children,
}: WidgetFrameProps) {
  const { t } = useTranslation()

  const getTitle = () => {
    switch (widget.type) {
      case 'valueTile':
        return t(catalogItem.nameKey)
      case 'telemetry':
        return t('telemetry.title')
      case 'link':
        return t('link.title')
      case 'security':
        return t('security.title')
      case 'statusText':
        return t('statustext.title')
      case 'connection':
        return t('connection.title')
    }
  }

  const title = getTitle()

  return (
    <div
      className={cn(
        'h-full w-full flex flex-col bg-surface/90 backdrop-blur rounded-[10px] shadow overflow-hidden relative transition-all',
        isEditing ? 'border-2 border-dashed border-info' : 'border border-border',
      )}
    >
      {/* Title Bar / Drag Handle */}
      <div
        className={cn(
          'flex items-center justify-between px-3 py-1.5 shrink-0 select-none border-b',
          isEditing
            ? 'bg-info-bg/30 border-info/40 cursor-grab active:cursor-grabbing widget-drag-handle'
            : 'border-border/40',
        )}
      >
        <div className="flex items-center gap-1.5 min-w-0">
          {isEditing && (
            <GripHorizontal className="w-3.5 h-3.5 text-info shrink-0" aria-hidden="true" />
          )}
          <span className="text-xs font-bold uppercase tracking-wider text-fg-muted truncate">
            {title}
          </span>
        </div>

        {isEditing && (
          <button
            type="button"
            onClick={(e) => {
              e.stopPropagation()
              onRemove()
            }}
            aria-label={t('widgets.remove')}
            title={t('widgets.remove')}
            className="w-5 h-5 rounded flex items-center justify-center bg-danger-bg text-danger hover:bg-danger hover:text-white transition-colors cursor-pointer text-xs font-bold shrink-0 min-h-0 min-w-0"
          >
            ✕
          </button>
        )}
      </div>

      {/* Widget Content Body */}
      <div className="flex-1 min-h-0 overflow-auto">{children}</div>

      {/* Resize Handle corner indicator in edit mode */}
      {isEditing && (
        <div
          className="absolute bottom-1 right-1 pointer-events-none text-info z-10"
          aria-hidden="true"
        >
          <svg className="w-3.5 h-3.5" viewBox="0 0 24 24" fill="currentColor">
            <polygon points="22 22 14 22 22 14" />
          </svg>
        </div>
      )}
    </div>
  )
}
