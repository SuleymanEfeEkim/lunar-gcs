import { create } from 'zustand'
import {
  buildPlanJson,
  clearMission,
  downloadMission,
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
  items: MissionItem[]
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
  items: [],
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

  addItem: (lat, lon, alt) => {
    const { items, defaultAltitude } = get()
    const targetAlt = alt ?? defaultAltitude
    const nextSeq = items.length + 1
    const command = items.length === 0 ? 22 : 16 // First item TAKEOFF (22), others WAYPOINT (16)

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

    set({
      items: [...items, newItem],
      selectedItemSeq: nextSeq,
    })
  },

  updateItem: (seq, partial) => {
    set((state) => ({
      items: state.items.map((it) => (it.seq === seq ? { ...it, ...partial } : it)),
    }))
  },

  removeItem: (seq) => {
    const { items, selectedItemSeq } = get()
    const filtered = items.filter((it) => it.seq !== seq)
    const reindexed = filtered.map((it, idx) => ({ ...it, seq: idx + 1 }))

    set({
      items: reindexed,
      selectedItemSeq: selectedItemSeq === seq ? null : selectedItemSeq,
    })
  },

  moveItem: (fromIdx, toIdx) => {
    const { items } = get()
    if (fromIdx < 0 || fromIdx >= items.length || toIdx < 0 || toIdx >= items.length) {
      return
    }

    const next = [...items]
    const [moved] = next.splice(fromIdx, 1)
    next.splice(toIdx, 0, moved)

    const reindexed = next.map((it, idx) => ({ ...it, seq: idx + 1 }))
    set({ items: reindexed })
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
    const { items, homePosition, fencePolygons, fenceCircles } = get()
    const homeCoords: [number, number] | null = homePosition
      ? [homePosition[0], homePosition[1]]
      : null

    const localIssues = validateMissionLocally(
      items,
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
      set({ uploadedPlan: parsed, isTransferring: false })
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
      set({ uploadedPlan: parsed, isTransferring: false })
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
        items: [],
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
    const { homePosition, items, fencePolygons, fenceCircles, rallyPoints } = get()
    return buildPlanJson(
      homePosition,
      items,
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
