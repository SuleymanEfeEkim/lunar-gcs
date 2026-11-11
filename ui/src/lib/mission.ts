import { invoke } from '@tauri-apps/api/core'
import { isTauri } from '@/lib/tauri'
import { isUiError, type UiError } from '@/lib/telemetry'

export { isUiError, type UiError }

export type MissionType = 0 | 1 | 2

export interface MissionItem {
  seq: number
  frame: number
  command: number
  current: number
  autocontinue: number
  param1: number
  param2: number
  param3: number
  param4: number
  x: number // lat * 1e7
  y: number // lon * 1e7
  z: number // alt in meters
  missionType: number
}

export interface PlanSimpleItem {
  autoContinue: boolean
  command: number
  doJumpId?: number
  frame: number
  params: (number | null)[]
  type: 'SimpleItem'
  Altitude?: number
  AltitudeMode?: number
  AMSLAltAboveTerrain?: number | null
}

export interface PlanFencePolygon {
  inclusion: boolean
  polygon: [number, number][]
  version: number
}

export interface PlanFenceCircle {
  circle: {
    center: [number, number]
    radius: number
  }
  inclusion: boolean
  version: number
}

export interface PlanFile {
  fileType: string
  version: number
  groundStation: string
  mission: {
    cruiseSpeed: number
    hoverSpeed: number
    plannedHomePosition?: [number, number, number]
    vehicleType: number
    version: number
    items: unknown[]
  }
  geoFence?: {
    circles: PlanFenceCircle[]
    polygons: PlanFencePolygon[]
    version: number
  }
  rallyPoints?: {
    points: [number, number, number][]
    version: number
  }
}

export type ValidationSeverity = 'danger' | 'warn'

export interface ValidationIssue {
  severity: ValidationSeverity
  messageTr: string
}

export interface MissionProgress {
  missionType: number
  isUpload: boolean
  done: number
  total: number
}

export const MISSION_COMMANDS = [
  { id: 16, name: 'WAYPOINT', labelTr: 'Hedef Nokta (WAYPOINT)', hasLocation: true, hasAlt: true },
  { id: 22, name: 'TAKEOFF', labelTr: 'Kalkış (TAKEOFF)', hasLocation: true, hasAlt: true },
  { id: 21, name: 'LAND', labelTr: 'İniş (LAND)', hasLocation: true, hasAlt: false },
  { id: 20, name: 'RTL', labelTr: 'Kalkışa Dön (RTL)', hasLocation: false, hasAlt: false },
  { id: 19, name: 'LOITER_TIME', labelTr: 'Süreli Bekleme (LOITER_TIME)', hasLocation: true, hasAlt: true },
  { id: 178, name: 'DO_CHANGE_SPEED', labelTr: 'Hız Değiştir (DO_CHANGE_SPEED)', hasLocation: false, hasAlt: false },
  { id: 201, name: 'DO_SET_ROI', labelTr: 'Kamera Odağı (DO_SET_ROI)', hasLocation: true, hasAlt: true },
  { id: 177, name: 'DO_JUMP', labelTr: 'Komuta Atla (DO_JUMP)', hasLocation: false, hasAlt: false },
] as const

/**
 * Compare two mission item lists for truth/equality.
 * Criteria: command, frame, lat/lon (1e-7 int), alt (±0.1 m), params, in order (home item seq=0 excluded).
 */
export function areMissionsEqual(
  a: MissionItem[] | null | undefined,
  b: MissionItem[] | null | undefined,
): boolean {
  if (a == null && b == null) return true
  if (a == null || b == null) return false

  const listA = a.filter((it) => it.seq !== 0)
  const listB = b.filter((it) => it.seq !== 0)

  if (listA.length !== listB.length) return false

  for (let i = 0; i < listA.length; i++) {
    const itemA = listA[i]
    const itemB = listB[i]

    if (itemA.command !== itemB.command) return false
    if (itemA.frame !== itemB.frame) return false
    if (itemA.x !== itemB.x) return false
    if (itemA.y !== itemB.y) return false
    if (Math.abs(itemA.z - itemB.z) > 0.1) return false
    if (Math.abs((itemA.param1 ?? 0) - (itemB.param1 ?? 0)) > 0.001) return false
    if (Math.abs((itemA.param2 ?? 0) - (itemB.param2 ?? 0)) > 0.001) return false
    if (Math.abs((itemA.param3 ?? 0) - (itemB.param3 ?? 0)) > 0.001) return false
    if (Math.abs((itemA.param4 ?? 0) - (itemB.param4 ?? 0)) > 0.001) return false
  }

  return true
}

export const compareMissionItems = areMissionsEqual

const EARTH_RADIUS_M = 6371000.0

export function haversineDistance(
  lat1: number,
  lon1: number,
  lat2: number,
  lon2: number,
): number {
  const dLat = ((lat2 - lat1) * Math.PI) / 180
  const dLon = ((lon2 - lon1) * Math.PI) / 180
  const a =
    Math.sin(dLat / 2) ** 2 +
    Math.cos((lat1 * Math.PI) / 180) *
      Math.cos((lat2 * Math.PI) / 180) *
      Math.sin(dLon / 2) ** 2
  const c = 2 * Math.atan2(Math.sqrt(a), Math.sqrt(1 - a))
  return EARTH_RADIUS_M * c
}

export function itemLat(item: MissionItem): number {
  return item.x / 1e7
}

export function itemLon(item: MissionItem): number {
  return item.y / 1e7
}

export function itemHasLocation(item: MissionItem): boolean {
  return (
    [16, 19, 21, 22, 201, 5001, 5002, 5003, 5004, 5100].includes(item.command) &&
    (item.x !== 0 || item.y !== 0)
  )
}

export function calculateRouteTotals(
  items: MissionItem[],
  speedMs = 5.0,
): { distanceM: number; timeS: number; count: number } {
  let distanceM = 0
  let prev: [number, number] | null = null
  let loiterS = 0

  for (const item of items) {
    if (itemHasLocation(item)) {
      const cur: [number, number] = [itemLat(item), itemLon(item)]
      if (prev) {
        distanceM += haversineDistance(prev[0], prev[1], cur[0], cur[1])
      }
      prev = cur
    }
    if ((item.command === 19 || item.command === 16) && item.param1 > 0) {
      loiterS += item.param1
    }
  }

  const speed = speedMs > 0 ? speedMs : 5.0
  const timeS = distanceM / speed + loiterS

  return {
    distanceM: Math.round(distanceM),
    timeS: Math.round(timeS),
    count: items.filter((it) => it.seq > 0).length,
  }
}

export function calculateRouteDistance(items: MissionItem[]): number {
  return calculateRouteTotals(items).distanceM
}

export function calculateFlightTime(items: MissionItem[], speedMs = 5.0): number {
  return calculateRouteTotals(items, speedMs).timeS
}

export function polygonContains(
  polygon: [number, number][],
  point: [number, number],
): boolean {
  const n = polygon.length
  if (n < 3) return false
  let inside = false
  const [py, px] = point // py = lat, px = lon
  let j = n - 1
  for (let i = 0; i < n; i++) {
    const [yi, xi] = polygon[i]
    const [yj, xj] = polygon[j]
    const intersect =
      yi > py !== yj > py && px < ((xj - xi) * (py - yi)) / (yj - yi) + xi
    if (intersect) inside = !inside
    j = i
  }
  return inside
}

export function circleContains(
  center: [number, number],
  radiusM: number,
  point: [number, number],
): boolean {
  return haversineDistance(center[0], center[1], point[0], point[1]) <= radiusM
}

export function validateMissionLocally(
  items: MissionItem[],
  home: [number, number] | null,
  fencePolys: [number, number][][],
  fenceCircles: { center: [number, number]; radius: number }[],
  onGround: boolean,
): ValidationIssue[] {
  const issues: ValidationIssue[] = []

  const userItems = items.filter((it) => it.seq > 0)
  if (userItems.length === 0) {
    issues.push({
      severity: 'danger',
      messageTr: 'Görev boş, en az bir nokta ekleyin.',
    })
    return issues
  }

  for (const item of userItems) {
    if (itemHasLocation(item) && item.command !== 21) {
      if (item.z <= 0) {
        issues.push({
          severity: 'danger',
          messageTr: `İrtifa 0 veya negatif olamaz (Nokta #${item.seq}: ${item.z.toFixed(1)} m).`,
        })
      } else if (item.z > 120) {
        issues.push({
          severity: 'danger',
          messageTr: `İrtifa azami yasal sınır olan 120 m üzerinde olamaz (Nokta #${item.seq}: ${item.z.toFixed(1)} m).`,
        })
      }
    }
  }

  if (home) {
    for (const item of userItems) {
      if (itemHasLocation(item)) {
        const dist = haversineDistance(home[0], home[1], itemLat(item), itemLon(item))
        if (dist > 2000) {
          issues.push({
            severity: 'warn',
            messageTr: `Nokta #${item.seq} kalkış noktasından (Home) 2 km'den daha uzak (${Math.round(dist)} m).`,
          })
        }
      }
    }
  }

  if (onGround && userItems.length > 0) {
    if (userItems[0].command !== 22) {
      issues.push({
        severity: 'warn',
        messageTr: 'Araç yerdeyken ilk görev öğesi kalkış (TAKEOFF) olmalıdır.',
      })
    }
  }

  if (home && (fencePolys.length > 0 || fenceCircles.length > 0)) {
    const inPoly = fencePolys.some((poly) => polygonContains(poly, home))
    const inCircle = fenceCircles.some((c) => circleContains(c.center, c.radius, home))
    if (!inPoly && !inCircle) {
      issues.push({
        severity: 'danger',
        messageTr: 'Geofence güvenli alanı kalkış noktasını (Home) kapsamıyor.',
      })
    }
  }

  return issues
}

export function parsePlanJson(jsonStr: string): {
  items: MissionItem[]
  home: [number, number, number] | null
  fencePolygons: { id: string; inclusion: boolean; points: [number, number][] }[]
  fenceCircles: { id: string; inclusion: boolean; center: [number, number]; radius: number }[]
  rallyPoints: { id: string; point: [number, number, number] }[]
} {
  const plan = JSON.parse(jsonStr) as PlanFile
  if (plan.fileType !== 'Plan') {
    throw new Error(`Desteklenmeyen dosya türü: ${plan.fileType}`)
  }
  if (plan.version !== 1) {
    throw new Error(`Desteklenmeyen sürüm: ${plan.version}`)
  }

  // Check for unknown or complex items
  for (let idx = 0; idx < plan.mission.items.length; idx++) {
    const raw = plan.mission.items[idx] as Record<string, unknown>
    if (raw.type !== 'SimpleItem') {
      throw new Error(`Öğe #${idx + 1}: '${raw.type ?? 'Bilinmiyor'}' desteklenmiyor`)
    }
  }

  const items: MissionItem[] = []
  const home: [number, number, number] | null = plan.mission.plannedHomePosition ?? null

  for (let idx = 0; idx < plan.mission.items.length; idx++) {
    const raw = plan.mission.items[idx] as PlanSimpleItem
    const p = raw.params ?? []
    const lat = Number(p[4] ?? 0)
    const lon = Number(p[5] ?? 0)
    const alt = Number(p[6] ?? raw.Altitude ?? 0)

    items.push({
      seq: idx + 1,
      frame: raw.frame ?? 3,
      command: raw.command,
      current: 0,
      autocontinue: raw.autoContinue ? 1 : 0,
      param1: Number(p[0] ?? 0),
      param2: Number(p[1] ?? 0),
      param3: Number(p[2] ?? 0),
      param4: Number(p[3] ?? 0),
      x: Math.round(lat * 1e7),
      y: Math.round(lon * 1e7),
      z: alt,
      missionType: 0,
    })
  }

  const fencePolygons: { id: string; inclusion: boolean; points: [number, number][] }[] = []
  const fenceCircles: { id: string; inclusion: boolean; center: [number, number]; radius: number }[] = []

  if (plan.geoFence) {
    if (Array.isArray(plan.geoFence.polygons)) {
      for (const poly of plan.geoFence.polygons) {
        fencePolygons.push({
          id: `poly-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
          inclusion: poly.inclusion,
          points: poly.polygon,
        })
      }
    }
    if (Array.isArray(plan.geoFence.circles)) {
      for (const c of plan.geoFence.circles) {
        fenceCircles.push({
          id: `circ-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
          inclusion: c.inclusion,
          center: c.circle.center,
          radius: c.circle.radius,
        })
      }
    }
  }

  const rallyPoints: { id: string; point: [number, number, number] }[] = []
  if (plan.rallyPoints && Array.isArray(plan.rallyPoints.points)) {
    for (const pt of plan.rallyPoints.points) {
      rallyPoints.push({
        id: `rally-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
        point: pt,
      })
    }
  }

  return { items, home, fencePolygons, fenceCircles, rallyPoints }
}

export function buildPlanJson(
  homePos: [number, number, number] | null,
  items: MissionItem[],
  fencePolygons: { inclusion: boolean; points: [number, number][] }[],
  fenceCircles: { inclusion: boolean; center: [number, number]; radius: number }[],
  rallyPoints: [number, number, number][],
): string {
  const userItems = items.filter((it) => it.seq > 0)
  const planItems: PlanSimpleItem[] = userItems.map((it, idx) => ({
    autoContinue: it.autocontinue !== 0,
    command: it.command,
    doJumpId: idx + 1,
    frame: it.frame,
    params: [
      it.param1,
      it.param2,
      it.param3,
      it.param4,
      itemLat(it),
      itemLon(it),
      it.z,
    ],
    type: 'SimpleItem',
    Altitude: it.z,
    AltitudeMode: 1,
    AMSLAltAboveTerrain: null,
  }))

  const plan: PlanFile = {
    fileType: 'Plan',
    version: 1,
    groundStation: 'LunarUAV',
    mission: {
      cruiseSpeed: 15,
      hoverSpeed: 5,
      plannedHomePosition: homePos ?? undefined,
      vehicleType: 2,
      version: 2,
      items: planItems,
    },
    geoFence:
      fencePolygons.length > 0 || fenceCircles.length > 0
        ? {
            polygons: fencePolygons.map((p) => ({
              inclusion: p.inclusion,
              polygon: p.points,
              version: 1,
            })),
            circles: fenceCircles.map((c) => ({
              circle: {
                center: c.center,
                radius: c.radius,
              },
              inclusion: c.inclusion,
              version: 1,
            })),
            version: 2,
          }
        : undefined,
    rallyPoints:
      rallyPoints.length > 0
        ? {
            points: rallyPoints,
            version: 2,
          }
        : undefined,
  }

  return JSON.stringify(plan, null, 2)
}

export async function uploadMission(planJson: string, confirmFar = false): Promise<void> {
  if (!isTauri()) return
  await invoke('mission_upload', { plan: planJson, confirmFar })
}

export async function downloadMission(): Promise<string> {
  if (!isTauri()) {
    return JSON.stringify({
      fileType: 'Plan',
      version: 1,
      groundStation: 'LunarUAV',
      mission: { cruiseSpeed: 15, hoverSpeed: 5, vehicleType: 2, version: 2, items: [] },
    })
  }
  return invoke<string>('mission_download')
}

export async function clearMission(): Promise<void> {
  if (!isTauri()) return
  await invoke('mission_clear')
}

export async function startMission(): Promise<void> {
  if (!isTauri()) return
  await invoke('mission_start')
}

export async function validateMissionTauri(
  planJson: string,
  onGround = false,
): Promise<ValidationIssue[]> {
  if (!isTauri()) return []
  return invoke<ValidationIssue[]>('mission_validate', { plan: planJson, onGround })
}
