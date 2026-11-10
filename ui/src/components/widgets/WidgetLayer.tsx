import { useEffect, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Rnd } from 'react-rnd'
import { Check, Edit3 } from 'lucide-react'
import {
  clampIntoLayer,
  fromAnchored,
  toAnchored,
  useLayout,
  type LayerSize,
  type ProfileId,
} from '@/store/layout'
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
  const fitToScreen = useLayout((s) => s.fitToScreen)
  const profiles = useLayout((s) => s.profiles)
  const removeWidget = useLayout((s) => s.removeWidget)
  const updateWidget = useLayout((s) => s.updateWidget)
  const updateWidgetField = useLayout((s) => s.updateWidgetField)
  const status = useConnection((s) => s.status)
  const isIdle = status === 'idle'

  const [layerSize, setLayerSize] = useState<LayerSize>(() => ({
    width: typeof window !== 'undefined' && window.innerWidth ? window.innerWidth : 1280,
    height: typeof window !== 'undefined' && window.innerHeight ? window.innerHeight : 800,
  }))

  // Track layer size for anchored layout math
  useEffect(() => {
    const updateSize = () => {
      if (!containerRef.current) return
      const w = containerRef.current.clientWidth
      const h = containerRef.current.clientHeight
      if (w > 0 && h > 0) {
        setLayerSize({ width: w, height: h })
      }
    }

    window.addEventListener('resize', updateSize)
    updateSize()

    let ro: ResizeObserver | null = null
    if (typeof ResizeObserver !== 'undefined' && containerRef.current) {
      ro = new ResizeObserver((entries) => {
        for (const entry of entries) {
          const { width, height } = entry.contentRect
          if (width > 0 && height > 0) {
            setLayerSize({ width, height })
            const layout = useLayout.getState()
            layout.clampWidgets(width, height)
            // Shrinking the window can push widgets onto each other: re-flow instead.
            const layer = { width, height }
            const rects = useLayout
              .getState()
              .profiles[useLayout.getState().activeProfile].map((w) => fromAnchored(w, layer))
            const overlaps = rects.some((a, i) =>
              rects.slice(i + 1).some(
                (b) => a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h,
              ),
            )
            if (overlaps) layout.fitToScreen(layer)
          }
        }
      })
      ro.observe(containerRef.current)
    }

    return () => {
      window.removeEventListener('resize', updateSize)
      ro?.disconnect()
    }
  }, [])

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

  const widgets = profiles[activeProfile] || []

  const handleProfileChange = (val: string) => {
    if (val === '__fit__') {
      fitToScreen(layerSize)
    } else if (val === '__reset__') {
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
          <option value="__fit__">Ekrana sığdır</option>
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

      {/* Render Widgets via Rnd with Anchored Positioning */}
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

        const rect = fromAnchored(widget, layerSize)

        return (
          <Rnd
            key={widget.id}
            bounds="parent"
            dragGrid={[8, 8]}
            resizeGrid={[8, 8]}
            // Never let a min size push the box past the layout rect (that made cards overlap on
            // small windows); content scrolls inside the frame instead.
            minWidth={Math.min(catalogItem.minWidth, rect.w)}
            minHeight={Math.min(catalogItem.minHeight, rect.h)}
            style={{ overflow: 'hidden' }}
            position={{ x: rect.x, y: rect.y }}
            size={{ width: rect.w, height: rect.h }}
            disableDragging={!isEditing}
            enableResizing={isEditing ? { bottomRight: true } : false}
            dragHandleClassName="widget-drag-handle"
            onDragStop={(_e, d) => {
              const clamped = clampIntoLayer(
                { x: d.x, y: d.y, w: widget.w, h: widget.h },
                layerSize,
              )
              const anchored = toAnchored(clamped, layerSize)
              updateWidget(widget.id, {
                ...anchored,
                w: clamped.w,
                h: clamped.h,
                x: clamped.x,
                y: clamped.y,
              })
            }}
            onResizeStop={(_e, _dir, ref, _delta, pos) => {
              const newW = ref.offsetWidth
              const newH = ref.offsetHeight
              const clamped = clampIntoLayer(
                { x: pos.x, y: pos.y, w: newW, h: newH },
                layerSize,
              )
              const anchored = toAnchored(clamped, layerSize)
              updateWidget(widget.id, {
                ...anchored,
                w: clamped.w,
                h: clamped.h,
                x: clamped.x,
                y: clamped.y,
              })
            }}
            className={cn('pointer-events-auto', isEditing ? 'z-25' : 'z-20')}
          >
            <WidgetFrame
              widget={widget}
              catalogItem={catalogItem}
              isEditing={isEditing}
              onRemove={() => removeWidget(widget.id)}
            >
              {widget.type === 'valueTile' && (
                <ValueTile
                  field={widget.field ?? widget.config?.field}
                  isEditing={isEditing}
                  framed
                  onFieldChange={(f) => updateWidgetField(widget.id, f)}
                />
              )}
              {widget.type === 'telemetry' && <TelemetryCard framed hideTitle />}
              {widget.type === 'link' && <LinkCard framed hideTitle />}
              {widget.type === 'security' && <SecurityAlerts framed hideTitle />}
              {widget.type === 'statusText' && <StatusTextLog framed hideTitle />}
              {widget.type === 'connection' && <ConnectionCard framed hideTitle />}
            </WidgetFrame>
          </Rnd>
        )
      })}

      {/* Catalog Drawer in Edit Mode */}
      {isEditing && <WidgetCatalog onClose={() => setEditing(false)} />}
    </div>
  )
}
