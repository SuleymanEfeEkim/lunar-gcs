import { create } from 'zustand'
import {
  WIDGET_CATALOG,
  type ValueTileField,
  type WidgetType,
} from '@/components/widgets/registry'

export type { ValueTileField, WidgetType }

export type ProfileId = 'default' | 'teknofest' | 'test'

export interface WidgetInstance {
  id: string
  type: WidgetType
  x: number
  y: number
  width: number
  height: number
  field?: ValueTileField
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

export const STORAGE_KEY = 'lunaruav.layout.v1'

export function snapOutOfReservedZones(
  widget: { x: number; y: number; width: number; height: number },
  containerWidth: number,
  containerHeight: number,
): { x: number; y: number } {
  let { x, y } = widget
  const { width, height } = widget

  if (containerWidth <= 0 || containerHeight <= 0) {
    return { x, y }
  }

  // 1. PFD reserved zone (bottom-left: 340x240)
  const pfdTop = containerHeight - 240
  const pfdRight = 340
  if (x < pfdRight && y + height > pfdTop) {
    if (pfdTop - height >= 0) {
      y = pfdTop - height
    } else {
      x = pfdRight
    }
  }

  // 2. Controls reserved zone (bottom-right: 160x220)
  const ctrlTop = containerHeight - 220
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

export function createDefaultLayout(): WidgetInstance[] {
  return [
    {
      id: 'val-alt',
      type: 'valueTile',
      field: 'altRelM',
      x: 688,
      y: 56,
      width: 160,
      height: 88,
    },
    {
      id: 'val-spd',
      type: 'valueTile',
      field: 'groundspeedMs',
      x: 856,
      y: 56,
      width: 160,
      height: 88,
    },
    {
      id: 'val-sat',
      type: 'valueTile',
      field: 'satellites',
      x: 688,
      y: 152,
      width: 160,
      height: 88,
    },
    {
      id: 'val-bat',
      type: 'valueTile',
      field: 'batteryRemainingPct',
      x: 856,
      y: 152,
      width: 160,
      height: 88,
    },
    {
      id: 'sec-1',
      type: 'security',
      x: 688,
      y: 248,
      width: 328,
      height: 216,
    },
    {
      id: 'link-1',
      type: 'link',
      x: 688,
      y: 472,
      width: 328,
      height: 216,
    },
    {
      id: 'status-1',
      type: 'statusText',
      x: 688,
      y: 696,
      width: 328,
      height: 184,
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
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY)
    if (!raw) return fallback
    const parsed = JSON.parse(raw)
    if (!parsed || typeof parsed !== 'object') return fallback

    const activeProfile: ProfileId =
      parsed.activeProfile === 'teknofest' || parsed.activeProfile === 'test'
        ? parsed.activeProfile
        : 'default'

    const profiles = getDefaultProfiles()
    if (parsed.profiles && typeof parsed.profiles === 'object') {
      for (const p of ['default', 'teknofest', 'test'] as ProfileId[]) {
        if (Array.isArray(parsed.profiles[p])) {
          profiles[p] = parsed.profiles[p]
        }
      }
    }

    return { activeProfile, profiles }
  } catch {
    return fallback
  }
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
    // ignore quota or security error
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
        const newWidget: WidgetInstance = {
          id: `${type}-${Date.now()}-${Math.random().toString(36).substring(2, 6)}`,
          type,
          x: Math.max(0, 688 - cascadeOffset),
          y: Math.max(0, 56 + cascadeOffset),
          width: catalogItem?.defaultWidth ?? 200,
          height: catalogItem?.defaultHeight ?? 120,
          field:
            type === 'valueTile'
              ? field ?? catalogItem?.defaultField ?? 'altRelM'
              : undefined,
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
        const next = s.profiles[s.activeProfile].map((w) =>
          w.id === id ? { ...w, ...updates } : w,
        )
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
          w.id === id ? { ...w, field } : w,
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
        const next = s.profiles[s.activeProfile].map((w) => {
          const snapped = snapOutOfReservedZones(w, containerWidth, containerHeight)
          if (snapped.x !== w.x || snapped.y !== w.y) {
            changed = true
            return { ...w, x: snapped.x, y: snapped.y }
          }
          return w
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
