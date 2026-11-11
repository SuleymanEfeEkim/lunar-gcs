import { create } from 'zustand'
import {
  areMissionsEqual,
  buildPlanJson,
  clearMission,
  compareMissionItems,
  downloadMission,
  isUiError,
  parsePlanJson,
  uploadMission,
  validateMissionLocally,
  validateMissionTauri,
  type MissionItem,
  type MissionProgress,
  type PlanFile,
  type ValidationIssue,
} from '@/lib/mission'
import type { UiEvent } from '@/lib/telemetry'

export { areMissionsEqual, compareMissionItems }

export interface FencePolygonEntry {
  id: string
  inclusion: boolean
  points: [number, number][]
}

export interface FenceCircleEntry {
  id: string
  inclusion: boolean
  center: [number, number]
  radius: number
}

export interface RallyPointEntry {
  id: string
  point: [number, number, number]
}

export interface ToastItem {
  id: string
  type: 'success' | 'error'
  message: string
}

export interface MissionState {
  // Two separate truths: draft (edited on Plan page) and onVehicle (confirmed by vehicle)
  draft: MissionItem[]
  items: MissionItem[] // Alias kept in sync with draft for backward compatibility
  onVehicle: MissionItem[] | null // null = unknown (not read yet), [] = vehicle has no mission
  isReadingVehicle: boolean
  vehicleMissionError: string | null

  homePosition: [number, number, number] | null
  fencePolygons: FencePolygonEntry[]
  fenceCircles: FenceCircleEntry[]
  rallyPoints: RallyPointEntry[]
  activeTab: 'mission' | 'fence' | 'rally'
  fenceDrawMode: 'polygon' | 'circle'
  fenceInclusion: boolean
  selectedItemSeq: number | null
  defaultAltitude: number
  progress: MissionProgress | null
  currentSeq: number | null
  reachedSeq: number | null
  isTransferring: boolean
  lastToast: ToastItem | null
  uploadedPlan: PlanFile | null

  // Actions
  setDraft: (items: MissionItem[]) => void
  setOnVehicle: (items: MissionItem[] | null) => void
  readVehicleMission: () => Promise<boolean>
  copyVehicleToDraft: () => void

  addItem: (lat: number, lon: number, alt?: number) => void
  updateItem: (seq: number, partial: Partial<MissionItem>) => void
  removeItem: (seq: number) => void
  moveItem: (fromIdx: number, toIdx: number) => void
  selectItem: (seq: number | null) => void
  setHomePosition: (pos: [number, number, number] | null) => void
  setActiveTab: (tab: 'mission' | 'fence' | 'rally') => void
  setDefaultAltitude: (alt: number) => void
  setFenceDrawMode: (mode: 'polygon' | 'circle') => void
  setFenceInclusion: (inc: boolean) => void
  clearFences: () => void
  clearRallyPoints: () => void

  addFencePolygon: (inclusion: boolean, points: [number, number][]) => void
  removeFencePolygon: (id: string) => void
  toggleFencePolygonInclusion: (id: string) => void

  addFenceCircle: (inclusion: boolean, center: [number, number], radius: number) => void
  removeFenceCircle: (id: string) => void
  toggleFenceCircleInclusion: (id: string) => void

  addRallyPoint: (lat: number, lon: number, alt: number) => void
  removeRallyPoint: (id: string) => void

  validate: (onGround?: boolean) => Promise<ValidationIssue[]>
  upload: (
    confirmedWarn?: boolean,
    onGround?: boolean,
  ) => Promise<{ success: boolean; issues?: ValidationIssue[]; error?: string }>
  download: () => Promise<boolean>
  clear: () => Promise<boolean>
  loadPlan: (jsonStr: string) => void
  exportPlan: () => string

  handleMissionEvent: (ev: UiEvent) => void
  showToast: (type: 'success' | 'error', message: string) => void
  dismissToast: () => void
}

export const useMissionStore = create<MissionState>((set, get) => ({
  draft: [],
  items: [],
  onVehicle: null,
  isReadingVehicle: false,
  vehicleMissionError: null,

  homePosition: null,
  fencePolygons: [],
  fenceCircles: [],
  rallyPoints: [],
  activeTab: 'mission',
  fenceDrawMode: 'polygon',
  fenceInclusion: true,
  selectedItemSeq: null,
  defaultAltitude: 30,
  progress: null,
  currentSeq: null,
  reachedSeq: null,
  isTransferring: false,
  lastToast: null,
  uploadedPlan: null,

  setDraft: (nextDraft) => set({ draft: nextDraft, items: nextDraft }),

  setOnVehicle: (nextVehicle) => set({ onVehicle: nextVehicle }),

  readVehicleMission: async () => {
    set({ isReadingVehicle: true, vehicleMissionError: null })
    try {
      const json = await downloadMission()
      const { items: downloadedItems } = parsePlanJson(json)
      set({
        onVehicle: downloadedItems,
        isReadingVehicle: false,
        vehicleMissionError: null,
      })
      return true
    } catch (err) {
      const msg = isUiError(err) ? err.messageTr : err instanceof Error ? err.message : String(err)
      set({
        onVehicle: null,
        isReadingVehicle: false,
        vehicleMissionError: msg,
      })
      return false
    }
  },

  copyVehicleToDraft: () => {
    const { onVehicle } = get()
    if (!onVehicle || onVehicle.length === 0) return
    const cloned = onVehicle.map((it, idx) => ({ ...it, seq: idx + 1 }))
    set({
      draft: cloned,
      items: cloned,
      selectedItemSeq: cloned.length > 0 ? cloned[0].seq : null,
    })
  },

  addItem: (lat, lon, alt) => {
    const { draft, defaultAltitude } = get()
    const targetAlt = alt ?? defaultAltitude
    const nextSeq = draft.length + 1
    const command = draft.length === 0 ? 22 : 16 // First item TAKEOFF (22), others WAYPOINT (16)

    const newItem: MissionItem = {
      seq: nextSeq,
      frame: 3, // GLOBAL_RELATIVE_ALT
      command,
      current: 0,
      autocontinue: 1,
      param1: 0,
      param2: 0,
      param3: 0,
      param4: 0,
      x: Math.round(lat * 1e7),
      y: Math.round(lon * 1e7),
      z: targetAlt,
      missionType: 0,
    }

    const nextDraft = [...draft, newItem]
    set({
      draft: nextDraft,
      items: nextDraft,
      selectedItemSeq: nextSeq,
    })
  },

  updateItem: (seq, partial) => {
    const nextDraft = get().draft.map((it) => (it.seq === seq ? { ...it, ...partial } : it))
    set({
      draft: nextDraft,
      items: nextDraft,
    })
  },

  removeItem: (seq) => {
    const { draft, selectedItemSeq } = get()
    const filtered = draft.filter((it) => it.seq !== seq)
    const reindexed = filtered.map((it, idx) => ({ ...it, seq: idx + 1 }))

    set({
      draft: reindexed,
      items: reindexed,
      selectedItemSeq: selectedItemSeq === seq ? null : selectedItemSeq,
    })
  },

  moveItem: (fromIdx, toIdx) => {
    const { draft } = get()
    if (fromIdx < 0 || fromIdx >= draft.length || toIdx < 0 || toIdx >= draft.length) {
      return
    }

    const next = [...draft]
    const [moved] = next.splice(fromIdx, 1)
    next.splice(toIdx, 0, moved)

    const reindexed = next.map((it, idx) => ({ ...it, seq: idx + 1 }))
    set({ draft: reindexed, items: reindexed })
  },

  selectItem: (seq) => set({ selectedItemSeq: seq }),

  setHomePosition: (pos) => set({ homePosition: pos }),

  setActiveTab: (tab) => set({ activeTab: tab }),

  setDefaultAltitude: (alt) => set({ defaultAltitude: Math.max(1, Math.min(120, alt)) }),

  setFenceDrawMode: (mode) => set({ fenceDrawMode: mode }),

  setFenceInclusion: (inc) => set({ fenceInclusion: inc }),

  clearFences: () => set({ fencePolygons: [], fenceCircles: [] }),

  clearRallyPoints: () => set({ rallyPoints: [] }),

  addFencePolygon: (inclusion, points) => {
    if (points.length < 3) return
    const id = `poly-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`
    set((state) => ({
      fencePolygons: [...state.fencePolygons, { id, inclusion, points }],
    }))
  },

  removeFencePolygon: (id) => {
    set((state) => ({
      fencePolygons: state.fencePolygons.filter((p) => p.id !== id),
    }))
  },

  toggleFencePolygonInclusion: (id) => {
    set((state) => ({
      fencePolygons: state.fencePolygons.map((p) =>
        p.id === id ? { ...p, inclusion: !p.inclusion } : p,
      ),
    }))
  },

  addFenceCircle: (inclusion, center, radius) => {
    const id = `circ-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`
    set((state) => ({
      fenceCircles: [...state.fenceCircles, { id, inclusion, center, radius }],
    }))
  },

  removeFenceCircle: (id) => {
    set((state) => ({
      fenceCircles: state.fenceCircles.filter((c) => c.id !== id),
    }))
  },

  toggleFenceCircleInclusion: (id) => {
    set((state) => ({
      fenceCircles: state.fenceCircles.map((c) =>
        c.id === id ? { ...c, inclusion: !c.inclusion } : c,
      ),
    }))
  },

  addRallyPoint: (lat, lon, alt) => {
    const id = `rally-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`
    set((state) => ({
      rallyPoints: [...state.rallyPoints, { id, point: [lat, lon, alt] }],
    }))
  },

  removeRallyPoint: (id) => {
    set((state) => ({
      rallyPoints: state.rallyPoints.filter((r) => r.id !== id),
    }))
  },

  validate: async (onGround = false) => {
    const { draft, homePosition, fencePolygons, fenceCircles } = get()
    const homeCoords: [number, number] | null = homePosition
      ? [homePosition[0], homePosition[1]]
      : null

    const localIssues = validateMissionLocally(
      draft,
      homeCoords,
      fencePolygons.map((p) => p.points),
      fenceCircles.map((c) => ({ center: c.center, radius: c.radius })),
      onGround,
    )

    // Run tauri validation if available
    const planJson = get().exportPlan()
    try {
      const tauriIssues = await validateMissionTauri(planJson, onGround)
      if (tauriIssues.length > 0) {
        return tauriIssues
      }
    } catch {
      // Fallback to local issues
    }

    return localIssues
  },

  upload: async (confirmedWarn = false, onGround = false) => {
    const { validate, exportPlan, showToast } = get()
    set({ isTransferring: true })

    try {
      const issues = await validate(onGround)
      const hasDanger = issues.some((i) => i.severity === 'danger')
      const hasWarn = issues.some((i) => i.severity === 'warn')

      if (hasDanger) {
        set({ isTransferring: false })
        return { success: false, issues }
      }

      if (hasWarn && !confirmedWarn) {
        set({ isTransferring: false })
        return { success: false, issues }
      }

      const planJson = exportPlan()
      await uploadMission(planJson, confirmedWarn)

      const parsed = JSON.parse(planJson) as PlanFile
      const { items: uploadedItems } = parsePlanJson(planJson)
      set({ uploadedPlan: parsed, onVehicle: uploadedItems, isTransferring: false })
      showToast('success', 'Görev araca başarıyla yüklendi.')
      return { success: true }
    } catch (err) {
      set({ isTransferring: false })
      const msg = err instanceof Error ? err.message : String(err)
      showToast('error', `Yükleme başarısız: ${msg}`)
      return { success: false, error: msg }
    }
  },

  download: async () => {
    const { loadPlan, showToast } = get()
    set({ isTransferring: true })
    try {
      const json = await downloadMission()
      loadPlan(json)
      const parsed = JSON.parse(json) as PlanFile
      const { items: downloadedItems } = parsePlanJson(json)
      set({ uploadedPlan: parsed, onVehicle: downloadedItems, isTransferring: false })
      showToast('success', 'Görev araçtan başarıyla indirildi.')
      return true
    } catch (err) {
      set({ isTransferring: false })
      const msg = err instanceof Error ? err.message : String(err)
      showToast('error', `İndirme başarısız: ${msg}`)
      return false
    }
  },

  clear: async () => {
    const { showToast } = get()
    set({ isTransferring: true })
    try {
      await clearMission()
      set({
        draft: [],
        items: [],
        onVehicle: [], // Requirement 6: after "Görevi temizle" success, onVehicle = []
        fencePolygons: [],
        fenceCircles: [],
        rallyPoints: [],
        selectedItemSeq: null,
        uploadedPlan: null,
        isTransferring: false,
      })
      showToast('success', 'Araçtaki görev ve geofence temizlendi.')
      return true
    } catch (err) {
      set({ isTransferring: false })
      const msg = err instanceof Error ? err.message : String(err)
      showToast('error', `Temizleme başarısız: ${msg}`)
      return false
    }
  },

  loadPlan: (jsonStr) => {
    const { items, home, fencePolygons, fenceCircles, rallyPoints } = parsePlanJson(jsonStr)
    const plan = JSON.parse(jsonStr) as PlanFile
    set({
      draft: items,
      items,
      homePosition: home,
      fencePolygons,
      fenceCircles,
      rallyPoints,
      selectedItemSeq: items.length > 0 ? items[0].seq : null,
      uploadedPlan: plan,
    })
  },

  exportPlan: () => {
    const { homePosition, draft, fencePolygons, fenceCircles, rallyPoints } = get()
    return buildPlanJson(
      homePosition,
      draft,
      fencePolygons,
      fenceCircles,
      rallyPoints.map((r) => r.point),
    )
  },

  handleMissionEvent: (ev) => {
    if (ev.type === 'missionProgress') {
      set({
        progress: {
          missionType: ev.missionType,
          isUpload: ev.isUpload,
          done: ev.done,
          total: ev.total,
        },
      })
      if (ev.done === ev.total) {
        setTimeout(() => set({ progress: null }), 1000)
      }
    } else if (ev.type === 'missionCurrent') {
      set({ currentSeq: ev.seq })
    } else if (ev.type === 'missionItemReached') {
      set({ reachedSeq: ev.seq })
    }
  },

  showToast: (type, message) => {
    const id = `${Date.now()}-${Math.random().toString(36).slice(2, 6)}`
    set({ lastToast: { id, type, message } })
    const duration = type === 'error' ? 8000 : 5000
    window.setTimeout(() => {
      if (get().lastToast?.id === id) {
        set({ lastToast: null })
      }
    }, duration)
  },

  dismissToast: () => set({ lastToast: null }),
}))

// Synchronize external setState calls so draft and items are always identical
const origSetState = useMissionStore.setState
useMissionStore.setState = ((
  partial: Parameters<typeof origSetState>[0],
  replace?: boolean,
) => {
  if (typeof partial === 'function') {
    return (origSetState as (updater: (s: MissionState) => Partial<MissionState>) => void)((state) => {
      const next = (partial as (state: MissionState) => Partial<MissionState>)(state)
      if (next && 'items' in next && !('draft' in next)) {
        return { ...next, draft: next.items }
      }
      if (next && 'draft' in next && !('items' in next)) {
        return { ...next, items: next.draft }
      }
      return next
    })
  }
  if (partial && typeof partial === 'object') {
    const p = partial as Partial<MissionState>
    if ('items' in p && !('draft' in p)) {
      return (origSetState as (p: Partial<MissionState>) => void)({ ...p, draft: p.items })
    }
    if ('draft' in p && !('items' in p)) {
      return (origSetState as (p: Partial<MissionState>) => void)({ ...p, items: p.draft })
    }
  }
  return (origSetState as (p: unknown, r?: boolean) => void)(partial, replace)
}) as typeof origSetState
