import type { ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { GripHorizontal } from 'lucide-react'
import type { WidgetCatalogItem } from './registry'
import type { WidgetInstance } from '@/store/layout'
import { useConnection } from '@/store/connection'
import { cn } from '@/lib/utils'

export interface WidgetFrameProps {
  widget: WidgetInstance
  catalogItem?: WidgetCatalogItem
  isEditing: boolean
  onRemove: () => void
  children: ReactNode
}

export function WidgetFrame({
  widget,
  isEditing,
  onRemove,
  children,
}: WidgetFrameProps) {
  const { t } = useTranslation()
  const alerts = useConnection((s) => s.alerts)
  const clearAlerts = useConnection((s) => s.clearAlerts)

  const getTitle = () => {
    switch (widget.type) {
      case 'valueTile': {
        const field = widget.field ?? widget.config?.field ?? 'altRelM'
        return t(`widgets.fields.${field}`)
      }
      case 'telemetry':
      case 'telemetryList':
        return t('telemetry.title')
      case 'link':
        return t('link.title')
      case 'security':
        return t('security.title')
      case 'statusText':
        return t('statustext.title')
      case 'connection':
        return t('connection.title')
      case 'camera':
        return t('camera.title')
    }
  }

  const title = getTitle()

  return (
    <div
      className={cn(
        'h-full w-full flex flex-col bg-surface rounded-ctl shadow-float overflow-hidden relative transition-all',
        isEditing ? 'border-2 border-dashed border-info' : 'border border-border',
      )}
    >
      {/* Title Bar / Drag Handle */}
      <div
        className={cn(
          'flex items-center justify-between px-3 py-1.5 shrink-0 select-none border-b transition-colors',
          isEditing
            ? 'bg-info-bg/30 border-info/40 cursor-grab active:cursor-grabbing widget-drag-handle'
            : 'border-border/40 cursor-default',
        )}
      >
        <div className="flex items-center gap-1.5 min-w-0">
          {isEditing && (
            <GripHorizontal className="w-3.5 h-3.5 text-info shrink-0" aria-hidden="true" />
          )}
          <span className="text-xs font-bold uppercase tracking-wider text-fg-muted truncate">
            {title}
          </span>
          {widget.type === 'security' && (
            <span className="text-[10px] font-mono px-1.5 py-0.5 rounded bg-surface-2 text-fg-muted font-semibold ml-1 shrink-0">
              {alerts.length}
            </span>
          )}
        </div>

        <div className="flex items-center gap-1.5 shrink-0">
          {widget.type === 'security' && (
            <button
              type="button"
              onClick={clearAlerts}
              disabled={alerts.length === 0}
              className="text-[11px] font-medium text-fg-muted hover:text-danger disabled:opacity-40 transition-colors px-1 cursor-pointer"
            >
              {t('security.clear')}
            </button>
          )}

          {isEditing && (
            <button
              type="button"
              onClick={(e) => {
                e.stopPropagation()
                onRemove()
              }}
              aria-label={t('widgets.remove')}
              title={t('widgets.remove')}
              className="w-5 h-5 rounded flex items-center justify-center bg-danger-bg text-danger hover:bg-danger hover:text-white transition-colors cursor-pointer text-xs font-bold ml-1 min-h-0 min-w-0"
            >
              ✕
            </button>
          )}
        </div>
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
