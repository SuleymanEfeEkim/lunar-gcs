import { create } from 'zustand'
import {
  WIDGET_CATALOG,
  type ValueTileField,
  type WidgetType,
} from '@/components/widgets/registry'

export type { ValueTileField, WidgetType }

export type ProfileId = 'default' | 'teknofest' | 'test'

export interface WidgetConfig {
  field?: ValueTileField
  [key: string]: unknown
}

export interface WidgetInstance {
  id: string
  type: WidgetType
  anchorX: 'left' | 'right'
  anchorY: 'top' | 'bottom'
  offsetX: number
  offsetY: number
  w: number
  h: number
  config?: WidgetConfig
  field?: ValueTileField
  /** Optional legacy fields */
  x?: number
  y?: number
  width?: number
  height?: number
}

export interface Rect {
  x: number
  y: number
  w: number
  h: number
}

export interface LayerSize {
  width: number
  height: number
}

export interface AnchoredRect {
  anchorX: 'left' | 'right'
  anchorY: 'top' | 'bottom'
  offsetX: number
  offsetY: number
  w: number
  h: number
}

export interface LayoutState {
  isEditing: boolean
  activeProfile: ProfileId
  profiles: Record<ProfileId, WidgetInstance[]>
  setEditing: (editing: boolean) => void
  toggleEditing: () => void
  setProfile: (profile: ProfileId) => void
  resetToDefault: (profile?: ProfileId) => void
  addWidget: (type: WidgetType, field?: ValueTileField) => void
  removeWidget: (id: string) => void
  updateWidget: (id: string, updates: Partial<WidgetInstance>) => void
  updateWidgetField: (id: string, field: ValueTileField) => void
  clampWidgets: (containerWidth: number, containerHeight: number) => void
}

export const STORAGE_KEY = 'lunaruav.layout.v2'
export const OLD_STORAGE_KEY = 'lunaruav.layout.v1'

/**
 * Pure function: converts a bounding rect (in container/layer px)
 * to corner-anchored coordinates based on the nearest edges to the widget center.
 */
export function toAnchored(rect: Rect, layerSize: LayerSize): AnchoredRect {
  const { x, y, w, h } = rect
  const { width: lw, height: lh } = layerSize

  const centerX = x + w / 2
  const centerY = y + h / 2

  const anchorX: 'left' | 'right' = centerX < lw / 2 ? 'left' : 'right'
  const anchorY: 'top' | 'bottom' = centerY < lh / 2 ? 'top' : 'bottom'

  const offsetX = anchorX === 'left' ? x : lw - (x + w)
  const offsetY = anchorY === 'top' ? y : lh - (y + h)

  return {
    anchorX,
    anchorY,
    offsetX,
    offsetY,
    w,
    h,
  }
}

/**
 * Pure function: computes render position { x, y, w, h } from anchored item and layer size.
 * Clamps so the widget is fully visible inside the layer.
 * If the layer is smaller than the widget, pins to the anchored edge.
 */
export function fromAnchored(
  item: Pick<WidgetInstance, 'anchorX' | 'anchorY' | 'offsetX' | 'offsetY' | 'w' | 'h'>,
  layerSize: LayerSize,
): Rect {
  const { anchorX, anchorY, offsetX, offsetY, w, h } = item
  const { width: lw, height: lh } = layerSize

  let x: number
  if (lw <= 0) {
    x = 0
  } else if (lw < w) {
    x = anchorX === 'right' ? lw - w : 0
  } else {
    const rawX = anchorX === 'right' ? lw - offsetX - w : offsetX
    x = Math.max(0, Math.min(rawX, lw - w))
  }

  let y: number
  if (lh <= 0) {
    y = 0
  } else if (lh < h) {
    y = anchorY === 'bottom' ? lh - h : 0
  } else {
    const rawY = anchorY === 'bottom' ? lh - offsetY - h : offsetY
    y = Math.max(0, Math.min(rawY, lh - h))
  }

  return { x, y, w, h }
}

export function snapOutOfReservedZones(
  widget: { x: number; y: number; width?: number; height?: number; w?: number; h?: number },
  containerWidth: number,
  containerHeight: number,
): { x: number; y: number } {
  let { x, y } = widget
  const width = widget.w ?? widget.width ?? 0
  const height = widget.h ?? widget.height ?? 0

  if (containerWidth <= 0 || containerHeight <= 0) {
    return { x, y }
  }

  // 1. PFD reserved zone (bottom-left: 360x260)
  const pfdTop = containerHeight - 260
  const pfdRight = 360
  if (x < pfdRight && y + height > pfdTop) {
    if (pfdTop - height >= 0) {
      y = pfdTop - height
    } else {
      x = pfdRight
    }
  }

  // 2. Controls reserved zone (bottom-right: 160x260)
  const ctrlTop = containerHeight - 260
  const ctrlLeft = containerWidth - 160
  if (x + width > ctrlLeft && y + height > ctrlTop) {
    if (ctrlTop - height >= 0) {
      y = ctrlTop - height
    } else {
      x = Math.max(0, ctrlLeft - width)
    }
  }

  // Clamp inside container bounds
  x = Math.max(0, Math.min(x, Math.max(0, containerWidth - width)))
  y = Math.max(0, Math.min(y, Math.max(0, containerHeight - height)))

  return { x, y }
}

/**
 * Default layout:
 * Everything anchored right/top, stacked from top-right with 12 px gaps:
 * - 2x2 value tiles block at top (160x88 each, 12 px gap)
 * - security, link, statusText below (332 px width matching the 2x2 block)
 * - offsetX = 180 ensures widget right edge (1280 - 180 = 1100) never overlaps
 *   the bottom-right map controls zone (160x260, x >= 1120) or PFD zone (360x260) at 1280x800.
 */
export function createDefaultLayout(): WidgetInstance[] {
  return [
    {
      id: 'val-alt',
      type: 'valueTile',
      field: 'altRelM',
      config: { field: 'altRelM' },
      anchorX: 'right',
      anchorY: 'top',
      offsetX: 352, // 180 + 160 + 12
      offsetY: 56,
      w: 160,
      h: 88,
    },
    {
      id: 'val-spd',
      type: 'valueTile',
      field: 'groundspeedMs',
      config: { field: 'groundspeedMs' },
      anchorX: 'right',
      anchorY: 'top',
      offsetX: 180,
      offsetY: 56,
      w: 160,
      h: 88,
    },
    {
      id: 'val-sat',
      type: 'valueTile',
      field: 'satellites',
      config: { field: 'satellites' },
      anchorX: 'right',
      anchorY: 'top',
      offsetX: 352,
      offsetY: 156, // 56 + 88 + 12
      w: 160,
      h: 88,
    },
    {
      id: 'val-bat',
      type: 'valueTile',
      field: 'batteryRemainingPct',
      config: { field: 'batteryRemainingPct' },
      anchorX: 'right',
      anchorY: 'top',
      offsetX: 180,
      offsetY: 156,
      w: 160,
      h: 88,
    },
    {
      id: 'sec-1',
      type: 'security',
      anchorX: 'right',
      anchorY: 'top',
      offsetX: 180,
      offsetY: 256, // 156 + 88 + 12
      w: 332,
      h: 164,
    },
    {
      id: 'link-1',
      type: 'link',
      anchorX: 'right',
      anchorY: 'top',
      offsetX: 180,
      offsetY: 432, // 256 + 164 + 12
      w: 332,
      h: 200,
    },
    {
      id: 'status-1',
      type: 'statusText',
      anchorX: 'right',
      anchorY: 'top',
      offsetX: 180,
      offsetY: 644, // 432 + 200 + 12
      w: 332,
      h: 144,
    },
  ]
}

export function getDefaultProfiles(): Record<ProfileId, WidgetInstance[]> {
  return {
    default: createDefaultLayout(),
    teknofest: createDefaultLayout(),
    test: createDefaultLayout(),
  }
}

function getInitialLayerSize(): LayerSize {
  if (typeof window !== 'undefined' && window.innerWidth && window.innerHeight) {
    return { width: window.innerWidth, height: window.innerHeight }
  }
  return { width: 1280, height: 800 }
}

interface StoredPayload {
  activeProfile?: ProfileId
  profiles?: Record<string, unknown>
}

interface LegacyWidget {
  id?: string
  type?: WidgetType
  x?: number
  y?: number
  width?: number
  height?: number
  w?: number
  h?: number
  offsetX?: number
  offsetY?: number
  anchorX?: 'left' | 'right'
  anchorY?: 'top' | 'bottom'
  field?: ValueTileField
  config?: WidgetConfig
}

function migrateWidget(w: LegacyWidget, layerSize: LayerSize): WidgetInstance | null {
  if (!w || typeof w !== 'object' || !w.id || !w.type) return null

  const width = Number(w.w ?? w.width) || 160
  const height = Number(w.h ?? w.height) || 88
  const assignedField = w.field ?? (w.config?.field as ValueTileField | undefined)

  if (w.anchorX && w.anchorY && typeof w.offsetX === 'number' && typeof w.offsetY === 'number') {
    return {
      id: w.id,
      type: w.type,
      anchorX: w.anchorX,
      anchorY: w.anchorY,
      offsetX: w.offsetX,
      offsetY: w.offsetY,
      w: width,
      h: height,
      config: w.config ?? (assignedField ? { field: assignedField } : undefined),
      field: assignedField,
    }
  }

  // Convert absolute x, y to anchored
  const rect: Rect = {
    x: Number(w.x) || 0,
    y: Number(w.y) || 0,
    w: width,
    h: height,
  }
  const anchored = toAnchored(rect, layerSize)
  return {
    id: w.id,
    type: w.type,
    anchorX: anchored.anchorX,
    anchorY: anchored.anchorY,
    offsetX: anchored.offsetX,
    offsetY: anchored.offsetY,
    w: width,
    h: height,
    config: w.config ?? (assignedField ? { field: assignedField } : undefined),
    field: assignedField,
  }
}

function loadStoredState(): {
  activeProfile: ProfileId
  profiles: Record<ProfileId, WidgetInstance[]>
} {
  const fallback = {
    activeProfile: 'default' as ProfileId,
    profiles: getDefaultProfiles(),
  }
  if (typeof window === 'undefined' || !window.localStorage) {
    return fallback
  }

  const layerSize = getInitialLayerSize()

  // 1. Try V2
  try {
    const rawV2 = window.localStorage.getItem(STORAGE_KEY)
    if (rawV2) {
      const parsed = JSON.parse(rawV2) as StoredPayload
      if (parsed && typeof parsed === 'object') {
        const activeProfile: ProfileId =
          parsed.activeProfile === 'teknofest' || parsed.activeProfile === 'test'
            ? parsed.activeProfile
            : 'default'

        const profiles = getDefaultProfiles()
        if (parsed.profiles && typeof parsed.profiles === 'object') {
          for (const p of ['default', 'teknofest', 'test'] as ProfileId[]) {
            const list = parsed.profiles[p]
            if (Array.isArray(list)) {
              const migratedList: WidgetInstance[] = []
              for (const item of list) {
                const mw = migrateWidget(item as LegacyWidget, layerSize)
                if (mw) migratedList.push(mw)
              }
              if (migratedList.length > 0) {
                profiles[p] = migratedList
              }
            }
          }
        }
        return { activeProfile, profiles }
      }
    }
  } catch {
    // ignore parse error, fallback to V1 or defaults
  }

  // 2. Try V1 migration
  try {
    const rawV1 = window.localStorage.getItem(OLD_STORAGE_KEY)
    if (rawV1) {
      const parsed = JSON.parse(rawV1) as StoredPayload
      if (parsed && typeof parsed === 'object') {
        const activeProfile: ProfileId =
          parsed.activeProfile === 'teknofest' || parsed.activeProfile === 'test'
            ? parsed.activeProfile
            : 'default'

        const profiles = getDefaultProfiles()
        if (parsed.profiles && typeof parsed.profiles === 'object') {
          for (const p of ['default', 'teknofest', 'test'] as ProfileId[]) {
            const list = parsed.profiles[p]
            if (Array.isArray(list)) {
              const migratedList: WidgetInstance[] = []
              for (const item of list) {
                const mw = migrateWidget(item as LegacyWidget, layerSize)
                if (mw) migratedList.push(mw)
              }
              if (migratedList.length > 0) {
                profiles[p] = migratedList
              }
            }
          }
        }
        // Save migrated to V2
        persistState(activeProfile, profiles)
        return { activeProfile, profiles }
      }
    }
  } catch {
    // Ignore v1 on parse errors
  }

  return fallback
}

function persistState(
  activeProfile: ProfileId,
  profiles: Record<ProfileId, WidgetInstance[]>,
) {
  if (typeof window === 'undefined' || !window.localStorage) return
  try {
    window.localStorage.setItem(
      STORAGE_KEY,
      JSON.stringify({ activeProfile, profiles }),
    )
  } catch {
    // ignore quota error
  }
}

export const createLayoutStore = () => {
  const initial = loadStoredState()
  return create<LayoutState>((set, get) => ({
    isEditing: false,
    activeProfile: initial.activeProfile,
    profiles: initial.profiles,
    setEditing: (isEditing) => set({ isEditing }),
    toggleEditing: () => set((s) => ({ isEditing: !s.isEditing })),
    setProfile: (activeProfile) => {
      set({ activeProfile })
      persistState(activeProfile, get().profiles)
    },
    resetToDefault: (profile) => {
      const target = profile ?? get().activeProfile
      set((s) => {
        const nextProfiles = {
          ...s.profiles,
          [target]: createDefaultLayout(),
        }
        persistState(s.activeProfile, nextProfiles)
        return { profiles: nextProfiles }
      })
    },
    addWidget: (type, field) => {
      set((s) => {
        const current = s.profiles[s.activeProfile]
        // Singletons check
        if (type !== 'valueTile' && current.some((w) => w.type === type)) {
          return {}
        }
        const catalogItem = WIDGET_CATALOG[type]
        const count = current.length
        const cascadeOffset = (count % 6) * 24
        const w = catalogItem?.defaultWidth ?? 200
        const h = catalogItem?.defaultHeight ?? 120
        const assignedField =
          type === 'valueTile'
            ? field ?? catalogItem?.defaultField ?? 'altRelM'
            : undefined

        const newWidget: WidgetInstance = {
          id: `${type}-${Date.now()}-${Math.random().toString(36).substring(2, 6)}`,
          type,
          anchorX: 'right',
          anchorY: 'top',
          offsetX: 180 + cascadeOffset,
          offsetY: 56 + cascadeOffset,
          w,
          h,
          field: assignedField,
          config: assignedField ? { field: assignedField } : undefined,
        }
        const nextProfiles = {
          ...s.profiles,
          [s.activeProfile]: [...current, newWidget],
        }
        persistState(s.activeProfile, nextProfiles)
        return { profiles: nextProfiles }
      })
    },
    removeWidget: (id) => {
      set((s) => {
        const next = s.profiles[s.activeProfile].filter((w) => w.id !== id)
        const nextProfiles = {
          ...s.profiles,
          [s.activeProfile]: next,
        }
        persistState(s.activeProfile, nextProfiles)
        return { profiles: nextProfiles }
      })
    },
    updateWidget: (id, updates) => {
      set((s) => {
        const next = s.profiles[s.activeProfile].map((w) => {
          if (w.id !== id) return w
          const merged = { ...w, ...updates }
          if (updates.width !== undefined && updates.w === undefined) {
            merged.w = updates.width
          }
          if (updates.height !== undefined && updates.h === undefined) {
            merged.h = updates.height
          }
          return merged
        })
        const nextProfiles = {
          ...s.profiles,
          [s.activeProfile]: next,
        }
        persistState(s.activeProfile, nextProfiles)
        return { profiles: nextProfiles }
      })
    },
    updateWidgetField: (id, field) => {
      set((s) => {
        const next = s.profiles[s.activeProfile].map((w) =>
          w.id === id ? { ...w, field, config: { ...w.config, field } } : w,
        )
        const nextProfiles = {
          ...s.profiles,
          [s.activeProfile]: next,
        }
        persistState(s.activeProfile, nextProfiles)
        return { profiles: nextProfiles }
      })
    },
    clampWidgets: (containerWidth, containerHeight) => {
      if (containerWidth <= 0 || containerHeight <= 0) return
      set((s) => {
        let changed = false
        const next = s.profiles[s.activeProfile].map((widget) => {
          const maxOffX = Math.max(0, containerWidth - widget.w)
          const maxOffY = Math.max(0, containerHeight - widget.h)
          const clampedX = Math.max(0, Math.min(widget.offsetX, maxOffX))
          const clampedY = Math.max(0, Math.min(widget.offsetY, maxOffY))
          if (clampedX !== widget.offsetX || clampedY !== widget.offsetY) {
            changed = true
            return { ...widget, offsetX: clampedX, offsetY: clampedY }
          }
          return widget
        })
        if (!changed) return {}
        const nextProfiles = {
          ...s.profiles,
          [s.activeProfile]: next,
        }
        persistState(s.activeProfile, nextProfiles)
        return { profiles: nextProfiles }
      })
    },
  }))
}

export const useLayout = createLayoutStore()
