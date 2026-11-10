import { useEffect, useRef } from 'react'
import { useTranslation } from 'react-i18next'
import { Rnd } from 'react-rnd'
import { Check, Edit3 } from 'lucide-react'
import { useLayout, snapOutOfReservedZones, type ProfileId } from '@/store/layout'
import { WIDGET_CATALOG } from './registry'
import { WidgetFrame } from './WidgetFrame'
import { WidgetCatalog } from './WidgetCatalog'
import { ValueTile } from './ValueTile'
import { TelemetryCard } from '@/components/fly/TelemetryCard'
import { LinkCard } from '@/components/fly/LinkCard'
import { SecurityAlerts } from '@/components/fly/SecurityAlerts'
import { StatusTextLog } from '@/components/fly/StatusTextLog'
import { ConnectionCard } from '@/components/fly/ConnectionCard'
import { useConnection } from '@/store/connection'
import { cn } from '@/lib/utils'

export function WidgetLayer() {
  const { t } = useTranslation()
  const containerRef = useRef<HTMLDivElement | null>(null)

  const isEditing = useLayout((s) => s.isEditing)
  const setEditing = useLayout((s) => s.setEditing)
  const toggleEditing = useLayout((s) => s.toggleEditing)
  const activeProfile = useLayout((s) => s.activeProfile)
  const setProfile = useLayout((s) => s.setProfile)
  const resetToDefault = useLayout((s) => s.resetToDefault)
  const profiles = useLayout((s) => s.profiles)
  const removeWidget = useLayout((s) => s.removeWidget)
  const updateWidget = useLayout((s) => s.updateWidget)
  const updateWidgetField = useLayout((s) => s.updateWidgetField)
  const clampWidgets = useLayout((s) => s.clampWidgets)

  const status = useConnection((s) => s.status)
  const isIdle = status === 'idle'

  // Escape key exits edit mode
  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && isEditing) {
        setEditing(false)
      }
    }
    window.addEventListener('keydown', handleKeyDown)
    return () => window.removeEventListener('keydown', handleKeyDown)
  }, [isEditing, setEditing])

  // Window resize: clamp widgets
  useEffect(() => {
    const handleResize = () => {
      if (!containerRef.current) return
      const width = containerRef.current.clientWidth
      const height = containerRef.current.clientHeight
      if (width > 0 && height > 0) {
        clampWidgets(width, height)
      }
    }

    window.addEventListener('resize', handleResize)
    handleResize()
    return () => window.removeEventListener('resize', handleResize)
  }, [clampWidgets])

  const widgets = profiles[activeProfile] || []

  const handleProfileChange = (val: string) => {
    if (val === '__reset__') {
      if (window.confirm(t('widgets.resetConfirm'))) {
        resetToDefault()
      }
    } else {
      setProfile(val as ProfileId)
    }
  }

  return (
    <div
      ref={containerRef}
      className="absolute inset-0 pointer-events-none overflow-hidden select-none z-20"
    >
      {/* Top-Right Profile Selector + Edit Mode Toggle */}
      <div className="absolute top-3 right-3 z-40 flex items-center gap-2 pointer-events-auto">
        <select
          value={activeProfile}
          onChange={(e) => handleProfileChange(e.target.value)}
          aria-label="Widget Profili"
          className="h-9 px-3 rounded-md text-xs font-semibold bg-surface/90 backdrop-blur-md border border-border shadow-md text-fg focus:outline-none focus:ring-2 focus:ring-info cursor-pointer min-h-touch"
        >
          <option value="default">{t('widgets.profiles.default')}</option>
          <option value="teknofest">{t('widgets.profiles.teknofest')}</option>
          <option value="test">{t('widgets.profiles.test')}</option>
          <option value="__reset__">── {t('widgets.profiles.reset')} ──</option>
        </select>

        <button
          type="button"
          onClick={toggleEditing}
          aria-pressed={isEditing}
          title={isEditing ? t('widgets.done') : t('widgets.edit')}
          className={cn(
            'h-9 px-3.5 rounded-md text-xs font-semibold flex items-center gap-1.5 shadow-md border transition-colors cursor-pointer min-h-touch focus-visible:ring-2 focus-visible:ring-info',
            isEditing
              ? 'bg-info text-white border-info'
              : 'bg-surface/90 backdrop-blur-md text-fg border-border hover:bg-surface-2 hover:text-info',
          )}
        >
          {isEditing ? (
            <>
              <Check className="w-3.5 h-3.5" aria-hidden="true" />
              <span>{t('widgets.done')}</span>
            </>
          ) : (
            <>
              <Edit3 className="w-3.5 h-3.5" aria-hidden="true" />
              <span>{t('widgets.edit')}</span>
            </>
          )}
        </button>
      </div>

      {/* Render Widgets via Rnd */}
      {widgets.map((widget) => {
        // connection widget shown only while not connected
        // (when idle, render ConnectionCard centred as today instead of as a widget)
        if (
          widget.type === 'connection' &&
          (isIdle || status === 'connected') &&
          !isEditing
        ) {
          return null
        }

        const catalogItem = WIDGET_CATALOG[widget.type]
        if (!catalogItem) return null

        return (
          <Rnd
            key={widget.id}
            bounds="parent"
            dragGrid={[8, 8]}
            resizeGrid={[8, 8]}
            minWidth={catalogItem.minWidth}
            minHeight={catalogItem.minHeight}
            position={{ x: widget.x, y: widget.y }}
            size={{ width: widget.width, height: widget.height }}
            disableDragging={!isEditing}
            enableResizing={isEditing ? { bottomRight: true } : false}
            dragHandleClassName="widget-drag-handle"
            onDragStop={(_e, d) => {
              const el = containerRef.current
              const w = el?.clientWidth ?? 0
              const h = el?.clientHeight ?? 0
              const snapped = snapOutOfReservedZones(
                { x: d.x, y: d.y, width: widget.width, height: widget.height },
                w,
                h,
              )
              updateWidget(widget.id, { x: snapped.x, y: snapped.y })
            }}
            onResizeStop={(_e, _dir, ref, _delta, pos) => {
              const el = containerRef.current
              const cw = el?.clientWidth ?? 0
              const ch = el?.clientHeight ?? 0
              const newW = ref.offsetWidth
              const newH = ref.offsetHeight
              const snapped = snapOutOfReservedZones(
                { x: pos.x, y: pos.y, width: newW, height: newH },
                cw,
                ch,
              )
              updateWidget(widget.id, {
                width: newW,
                height: newH,
                x: snapped.x,
                y: snapped.y,
              })
            }}
            className={cn('pointer-events-auto', isEditing ? 'z-30' : 'z-20')}
          >
            <WidgetFrame
              widget={widget}
              catalogItem={catalogItem}
              isEditing={isEditing}
              onRemove={() => removeWidget(widget.id)}
            >
              {widget.type === 'valueTile' && (
                <ValueTile
                  field={widget.field}
                  isEditing={isEditing}
                  onFieldChange={(f) => updateWidgetField(widget.id, f)}
                />
              )}
              {widget.type === 'telemetry' && <TelemetryCard hideTitle />}
              {widget.type === 'link' && <LinkCard hideTitle />}
              {widget.type === 'security' && <SecurityAlerts hideTitle />}
              {widget.type === 'statusText' && <StatusTextLog hideTitle />}
              {widget.type === 'connection' && <ConnectionCard hideTitle />}
            </WidgetFrame>
          </Rnd>
        )
      })}

      {/* Catalog Drawer in Edit Mode */}
      {isEditing && <WidgetCatalog onClose={() => setEditing(false)} />}
    </div>
  )
}
