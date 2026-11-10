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
  /** Optional legacy/convenience fields */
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

export type ReservedZones =
  | Rect[]
  | {
      pfd?: Rect
      actionBar?: Rect
      mapControls?: Rect
      topControls?: Rect
      [key: string]: Rect | undefined
    }

export interface LayoutState {
  isEditing: boolean
  activeProfile: ProfileId
  profiles: Record<ProfileId, WidgetInstance[]>
  setEditing: (editing: boolean) => void
  toggleEditing: () => void
  setProfile: (profile: ProfileId) => void
  resetToDefault: (profile?: ProfileId) => void
  fitToScreen: (layerSize?: LayerSize) => void
  addWidget: (type: WidgetType, field?: ValueTileField) => void
  removeWidget: (id: string) => void
  updateWidget: (id: string, updates: Partial<WidgetInstance>) => void
  updateWidgetField: (id: string, field: ValueTileField) => void
  clampWidgets: (containerWidth: number, containerHeight: number) => void
}

export const STORAGE_KEY = 'lunaruav.layout.v4'
// Layouts saved by v1/v2 were made before the responsive rules and can overlap: start fresh.
export const OLD_STORAGE_KEY = 'lunaruav.layout.v1-disabled'

function isRect(obj: unknown): obj is Rect {
  return (
    typeof obj === 'object' &&
    obj !== null &&
    'x' in obj &&
    'y' in obj &&
    'w' in obj &&
    'h' in obj &&
    typeof (obj as Rect).x === 'number' &&
    typeof (obj as Rect).y === 'number' &&
    typeof (obj as Rect).w === 'number' &&
    typeof (obj as Rect).h === 'number'
  )
}

export function normalizeReserved(reserved?: ReservedZones): Rect[] {
  if (!reserved) return []
  if (Array.isArray(reserved)) return reserved.filter(isRect)
  return Object.values(reserved).filter(isRect)
}

export function getDefaultReservedZones(layerSize: LayerSize): Rect[] {
  const { width, height } = layerSize
  const pfdHeight = height < 680 ? 64 : Math.round(Math.min(240, Math.max(150, height * 0.26)))
  const pfdWidth = height < 680 ? 280 : Math.round(pfdHeight * (16 / 11))
  const colW = Math.round(Math.min(380, Math.max(280, width * 0.26)))
  const maxAbRight = Math.max(pfdWidth + 120, width - colW - 192)
  const abWidth = Math.min(420, Math.max(220, maxAbRight - pfdWidth - 24))
  const abX = Math.round((pfdWidth + 12 + maxAbRight - abWidth) / 2)

  return [
    // 1. Top-right controls (profile select + edit button)
    { x: Math.max(0, width - 240), y: 0, w: 240, h: 52 },
    // 2. PFD (bottom-left)
    { x: 0, y: Math.max(0, height - pfdHeight - 16), w: pfdWidth + 16, h: pfdHeight + 16 },
    // 3. Map controls (top-left, vertical) — the widget column owns the right edge
    { x: 0, y: 0, w: 76, h: 300 },
    // 4. Action bar (bottom-center between PFD and right column)
    {
      x: abX,
      y: Math.max(0, height - 68),
      w: abWidth,
      h: 68,
    },
  ]
}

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

/**
 * Pure function: clamps a rect within layer bounds and displaces it out of reserved zones.
 */
export function clampIntoLayer(
  rect: Rect,
  layer: LayerSize,
  reserved?: ReservedZones,
): Rect {
  const gap = 8
  const maxW = Math.max(1, layer.width - 2 * gap)
  const maxH = Math.max(1, layer.height - 2 * gap)
  const w = Math.min(rect.w, maxW)
  const h = Math.min(rect.h, maxH)

  let x = Math.max(0, Math.min(rect.x, Math.max(0, layer.width - w)))
  let y = Math.max(0, Math.min(rect.y, Math.max(0, layer.height - h)))

  const reservedList =
    reserved !== undefined ? normalizeReserved(reserved) : getDefaultReservedZones(layer)

  for (const r of reservedList) {
    if (x < r.x + r.w && x + w > r.x && y < r.y + r.h && y + h > r.y) {
      const upY = r.y - h
      const downY = r.y + r.h
      const leftX = r.x - w
      const rightX = r.x + r.w

      const options: { x: number; y: number; dist: number }[] = []

      if (upY >= 0) options.push({ x, y: upY, dist: Math.abs(y - upY) })
      if (downY + h <= layer.height) options.push({ x, y: downY, dist: Math.abs(downY - y) })
      if (leftX >= 0) options.push({ x: leftX, y, dist: Math.abs(x - leftX) })
      if (rightX + w <= layer.width) options.push({ x: rightX, y, dist: Math.abs(rightX - x) })

      if (options.length > 0) {
        options.sort((a, b) => a.dist - b.dist)
        x = options[0].x
        y = options[0].y
      }
    }
  }

  x = Math.max(0, Math.min(x, Math.max(0, layer.width - w)))
  y = Math.max(0, Math.min(y, Math.max(0, layer.height - h)))

  return { x, y, w, h }
}

export function snapOutOfReservedZones(
  widget: { x: number; y: number; width?: number; height?: number; w?: number; h?: number },
  containerWidth: number,
  containerHeight: number,
): { x: number; y: number } {
  const w = widget.w ?? widget.width ?? 0
  const h = widget.h ?? widget.height ?? 0
  const clamped = clampIntoLayer(
    { x: widget.x, y: widget.y, w, h },
    { width: containerWidth, height: containerHeight },
  )
  return { x: clamped.x, y: clamped.y }
}

/**
 * Pure function: computes the responsive default layout for a given layer size and reserved zones.
 * - right column width = clamp(280px, 26vw, 380px)
 * - 2x2 value tiles at top
 * - remaining height split proportionally between security / link / statusText (min 140px each;
 *   if it does not fit, statusText is omitted).
 */
export function computeDefaultLayout(
  layerSize: LayerSize,
  reserved?: ReservedZones,
): WidgetInstance[] {
  const { width, height } = layerSize
  const gap = 12

  const reservedList =
    reserved !== undefined ? normalizeReserved(reserved) : getDefaultReservedZones(layerSize)

  // Right column width
  let colW = Math.round(Math.min(380, Math.max(280, width * 0.26)))
  const tileW = Math.floor((colW - gap) / 2)
  colW = tileW * 2 + gap

  // Find right limit avoiding bottom-right map controls in X
  const rightReserved = reservedList.filter(
    (r) => r.y + r.h > height * 0.4 && r.x > width * 0.5,
  )
  const minRightX = rightReserved.length > 0 ? Math.min(...rightReserved.map((r) => r.x)) : width

  const offsetX = rightReserved.length > 0 ? Math.max(16, width - minRightX) : 16

  // Column horizontal bounds
  let colX = width - offsetX - colW
  if (colX < 0) {
    colX = Math.max(0, width - colW - 16)
  }

  // Top offset
  const topReserved = reservedList.filter((r) => r.y < 100 && r.x + r.w > colX)
  const topOffset =
    topReserved.length > 0
      ? Math.max(56, Math.max(...topReserved.map((r) => r.y + r.h)) + gap)
      : 56

  // 2x2 Value tiles
  const tileH = height < 600 ? 76 : 88

  const tiles: WidgetInstance[] = [
    {
      id: 'val-alt',
      type: 'valueTile',
      field: 'altRelM',
      config: { field: 'altRelM' },
      anchorX: 'right',
      anchorY: 'top',
      offsetX: offsetX + tileW + gap,
      offsetY: topOffset,
      w: tileW,
      h: tileH,
      x: colX,
      y: topOffset,
      width: tileW,
      height: tileH,
    },
    {
      id: 'val-spd',
      type: 'valueTile',
      field: 'groundspeedMs',
      config: { field: 'groundspeedMs' },
      anchorX: 'right',
      anchorY: 'top',
      offsetX: offsetX,
      offsetY: topOffset,
      w: tileW,
      h: tileH,
      x: colX + tileW + gap,
      y: topOffset,
      width: tileW,
      height: tileH,
    },
    {
      id: 'val-sat',
      type: 'valueTile',
      field: 'satellites',
      config: { field: 'satellites' },
      anchorX: 'right',
      anchorY: 'top',
      offsetX: offsetX + tileW + gap,
      offsetY: topOffset + tileH + gap,
      w: tileW,
      h: tileH,
      x: colX,
      y: topOffset + tileH + gap,
      width: tileW,
      height: tileH,
    },
    {
      id: 'val-bat',
      type: 'valueTile',
      field: 'batteryRemainingPct',
      config: { field: 'batteryRemainingPct' },
      anchorX: 'right',
      anchorY: 'top',
      offsetX: offsetX,
      offsetY: topOffset + tileH + gap,
      w: tileW,
      h: tileH,
      x: colX + tileW + gap,
      y: topOffset + tileH + gap,
      width: tileW,
      height: tileH,
    },
  ]

  const tilesBottomY = topOffset + tileH * 2 + gap
  let maxBottomY = height - gap

  // Check any reserved zone below the tiles intersecting the column horizontally
  for (const r of reservedList) {
    if (r.x > width * 0.4 && colX < r.x + r.w && colX + colW > r.x && r.y > tilesBottomY) {
      maxBottomY = Math.min(maxBottomY, r.y - gap)
    }
  }

  const availableHeight = Math.max(0, maxBottomY - tilesBottomY - gap)

  interface CardSpec {
    id: string
    type: WidgetType
    baseH: number
  }

  const candidateCards: CardSpec[] = [
    { id: 'sec-1', type: 'security', baseH: 164 },
    { id: 'link-1', type: 'link', baseH: 200 },
    { id: 'status-1', type: 'statusText', baseH: 144 },
  ]

  // Decide how many cards fit (min 140 px each)
  let activeCards: CardSpec[] = []
  if (availableHeight >= 3 * 140 + 2 * gap) {
    // All 3 fit
    activeCards = candidateCards
  } else if (availableHeight >= 2 * 140 + gap) {
    // statusText is omitted
    activeCards = candidateCards.slice(0, 2)
  } else if (availableHeight >= 140) {
    // only security fits
    activeCards = candidateCards.slice(0, 1)
  }

  const cards: WidgetInstance[] = []
  if (activeCards.length > 0) {
    const totalGaps = (activeCards.length - 1) * gap
    const totalMin = activeCards.length * 140
    const netHeight = Math.max(totalMin, availableHeight - totalGaps)
    const extraH = Math.max(0, netHeight - totalMin)
    const totalBase = activeCards.reduce((acc, c) => acc + c.baseH, 0)

    let curY = tilesBottomY + gap
    let usedExtra = 0
    for (let i = 0; i < activeCards.length; i++) {
      const isLast = i === activeCards.length - 1
      const c = activeCards[i]
      let addH: number
      if (isLast) {
        addH = extraH - usedExtra
      } else {
        addH = Math.floor(extraH * (c.baseH / totalBase))
        usedExtra += addH
      }
      const h = 140 + addH

      cards.push({
        id: c.id,
        type: c.type,
        anchorX: 'right',
        anchorY: 'top',
        offsetX,
        offsetY: curY,
        w: colW,
        h,
        x: colX,
        y: curY,
        width: colW,
        height: h,
      })

      curY += h + gap
    }
  }

  const allWidgets = [...tiles, ...cards]

  return allWidgets
}

/**
 * Reflows existing widgets of a profile into the responsive right column
 * keeping existing widgets and their configuration.
 */
export function reflowWidgetsToScreen(
  widgets: WidgetInstance[],
  layerSize: LayerSize,
  reserved?: ReservedZones,
): WidgetInstance[] {
  const { width, height } = layerSize
  const gap = 12

  const reservedList =
    reserved !== undefined ? normalizeReserved(reserved) : getDefaultReservedZones(layerSize)

  let colW = Math.round(Math.min(380, Math.max(280, width * 0.26)))
  const tileW = Math.floor((colW - gap) / 2)
  colW = tileW * 2 + gap

  const rightReserved = reservedList.filter(
    (r) => r.y + r.h > height * 0.4 && r.x > width * 0.5,
  )
  const minRightX = rightReserved.length > 0 ? Math.min(...rightReserved.map((r) => r.x)) : width
  const offsetX = rightReserved.length > 0 ? Math.max(16, width - minRightX) : 16
  const colX = Math.max(0, width - offsetX - colW)

  const tiles = widgets.filter((w) => w.type === 'valueTile')
  const cards = widgets.filter((w) => w.type !== 'valueTile')

  const topOffset = 56
  const tileH = height < 600 ? 76 : 88

  const updatedTiles = tiles.map((tile, i) => {
    const row = Math.floor(i / 2)
    const col = i % 2
    const offX = col === 0 ? offsetX + tileW + gap : offsetX
    const offY = topOffset + row * (tileH + gap)
    const x = col === 0 ? colX : colX + tileW + gap
    const y = offY
    return {
      ...tile,
      anchorX: 'right' as const,
      anchorY: 'top' as const,
      offsetX: offX,
      offsetY: offY,
      w: tileW,
      h: tileH,
      x,
      y,
      width: tileW,
      height: tileH,
    }
  })

  const numTileRows = Math.ceil(tiles.length / 2)
  const tilesBottomY = topOffset + numTileRows * (tileH + gap)
  let maxBottomY = height - gap
  for (const r of reservedList) {
    if (r.x > width * 0.4 && colX < r.x + r.w && colX + colW > r.x && r.y > tilesBottomY) {
      maxBottomY = Math.min(maxBottomY, r.y - gap)
    }
  }

  const availableHeight = Math.max(0, maxBottomY - tilesBottomY - gap)
  const updatedCards: WidgetInstance[] = []

  if (cards.length > 0) {
    // Split the space that actually exists. Forcing a 120 px minimum per card pushed the stack
    // past the bottom when three cards did not fit, and clamping then stacked them on each
    // other. Cards scroll internally, so a short card is fine; a title row (64 px) is the floor.
    const totalGaps = (cards.length - 1) * gap
    const usable = Math.max(cards.length * 64, availableHeight - totalGaps)
    const base = Math.floor(usable / cards.length)
    let curY = tilesBottomY + gap

    for (let i = 0; i < cards.length; i++) {
      const card = cards[i]
      const isLast = i === cards.length - 1
      const h = isLast ? usable - base * (cards.length - 1) : base
      updatedCards.push({
        ...card,
        anchorX: 'right' as const,
        anchorY: 'top' as const,
        offsetX,
        offsetY: curY,
        w: colW,
        h,
        x: colX,
        y: curY,
        width: colW,
        height: h,
      })
      curY += h + gap
    }
  }

  return [...updatedTiles, ...updatedCards]
}

export function createDefaultLayout(
  layerSize?: LayerSize,
  reserved?: ReservedZones,
): WidgetInstance[] {
  const size = layerSize ?? getInitialLayerSize()
  return computeDefaultLayout(size, reserved)
}

export function getDefaultProfiles(layerSize?: LayerSize): Record<ProfileId, WidgetInstance[]> {
  const size = layerSize ?? getInitialLayerSize()
  return {
    default: computeDefaultLayout(size),
    teknofest: computeDefaultLayout(size),
    test: computeDefaultLayout(size),
  }
}

function getInitialLayerSize(): LayerSize {
  if (typeof window !== 'undefined' && window.innerWidth && window.innerHeight) {
    // The widget layer sits right of the 64 px icon rail and under the ~48 px top bar; using the
    // full window made the default stack ~48 px too tall, so the last card was clamped up
    // onto the one above it.
    return { width: Math.max(0, window.innerWidth - 64), height: Math.max(0, window.innerHeight - 48) }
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
    const rect = fromAnchored(
      {
        anchorX: w.anchorX,
        anchorY: w.anchorY,
        offsetX: w.offsetX,
        offsetY: w.offsetY,
        w: width,
        h: height,
      },
      layerSize,
    )
    const clamped = clampIntoLayer(rect, layerSize)
    const anchored = toAnchored(clamped, layerSize)
    return {
      id: w.id,
      type: w.type,
      anchorX: anchored.anchorX,
      anchorY: anchored.anchorY,
      offsetX: anchored.offsetX,
      offsetY: anchored.offsetY,
      w: clamped.w,
      h: clamped.h,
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
  const clamped = clampIntoLayer(rect, layerSize)
  const anchored = toAnchored(clamped, layerSize)
  return {
    id: w.id,
    type: w.type,
    anchorX: anchored.anchorX,
    anchorY: anchored.anchorY,
    offsetX: anchored.offsetX,
    offsetY: anchored.offsetY,
    w: clamped.w,
    h: clamped.h,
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

        const profiles = getDefaultProfiles(layerSize)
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

        const profiles = getDefaultProfiles(layerSize)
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
    fitToScreen: (customLayerSize) => {
      const layer = customLayerSize ?? getInitialLayerSize()
      set((s) => {
        const currentWidgets = s.profiles[s.activeProfile]
        const nextWidgets = reflowWidgetsToScreen(currentWidgets, layer)
        const nextProfiles = {
          ...s.profiles,
          [s.activeProfile]: nextWidgets,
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
      const layer: LayerSize = { width: containerWidth, height: containerHeight }
      set((s) => {
        let changed = false
        const next = s.profiles[s.activeProfile].map((widget) => {
          const currentRect = fromAnchored(widget, layer)
          const clamped = clampIntoLayer(currentRect, layer)
          const anchorX = widget.anchorX ?? 'right'
          const anchorY = widget.anchorY ?? 'top'
          const newOffsetX =
            anchorX === 'left' ? clamped.x : Math.max(0, layer.width - (clamped.x + clamped.w))
          const newOffsetY =
            anchorY === 'top' ? clamped.y : Math.max(0, layer.height - (clamped.y + clamped.h))
          if (
            newOffsetX !== widget.offsetX ||
            newOffsetY !== widget.offsetY ||
            clamped.w !== widget.w ||
            clamped.h !== widget.h
          ) {
            changed = true
            return {
              ...widget,
              anchorX,
              anchorY,
              offsetX: newOffsetX,
              offsetY: newOffsetY,
              w: clamped.w,
              h: clamped.h,
              x: clamped.x,
              y: clamped.y,
              width: clamped.w,
              height: clamped.h,
            }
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
