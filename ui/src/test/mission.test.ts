import { beforeEach, describe, expect, it, vi } from 'vitest'
import { useMissionStore } from '@/store/mission'
import { useConnection } from '@/store/connection'
import {
  areMissionsEqual,
  buildPlanJson,
  calculateFlightTime,
  calculateRouteDistance,
  haversineDistance,
  parsePlanJson,
  validateMissionLocally,
  type MissionItem,
} from '@/lib/mission'
import type { UiEvent } from '@/lib/telemetry'

let capturedOnEvent: ((e: UiEvent) => void) | null = null

vi.mock('@tauri-apps/api/core', () => {
  return {
    invoke: vi.fn(async (cmd: string, args?: Record<string, unknown>) => {
      if (cmd === 'connect') {
        const chan = args?.onEvent as { onmessage?: (e: UiEvent) => void } | undefined
        if (chan?.onmessage) {
          capturedOnEvent = chan.onmessage
        }
        return undefined
      }
      if (cmd === 'mission_download') {
        return JSON.stringify({
          fileType: 'Plan',
          version: 1,
          groundStation: 'LunarUAV',
          mission: {
            cruiseSpeed: 15,
            hoverSpeed: 5,
            vehicleType: 2,
            version: 2,
            items: [],
          },
        })
      }
      return undefined
    }),
    Channel: class MockChannel<T> {
      onmessage: ((val: T) => void) | null = null
    },
  }
})

describe('Mission Planning Store & Logic', () => {
  beforeEach(() => {
    useMissionStore.setState({
      items: [],
      homePosition: null,
      fencePolygons: [],
      fenceCircles: [],
      rallyPoints: [],
      selectedItemSeq: null,
      defaultAltitude: 30,
      activeTab: 'mission',
      fenceDrawMode: 'polygon',
      fenceInclusion: true,
      progress: null,
      currentSeq: null,
      reachedSeq: null,
      isTransferring: false,
      lastToast: null,
    })
  })

  describe('Store: Add, Remove, Reorder Items', () => {
    it('adds first item as TAKEOFF (22) and subsequent as WAYPOINT (16)', () => {
      const store = useMissionStore.getState()
      store.addItem(41.0, 29.0, 20)
      store.addItem(41.01, 29.01, 30)

      const state = useMissionStore.getState()
      expect(state.items).toHaveLength(2)
      expect(state.items[0].seq).toBe(1)
      expect(state.items[0].command).toBe(22) // TAKEOFF
      expect(state.items[0].z).toBe(20)

      expect(state.items[1].seq).toBe(2)
      expect(state.items[1].command).toBe(16) // WAYPOINT
      expect(state.items[1].z).toBe(30)
    })

    it('removes item and re-indexes sequence cleanly', () => {
      const store = useMissionStore.getState()
      store.addItem(41.0, 29.0)
      store.addItem(41.01, 29.01)
      store.addItem(41.02, 29.02)

      expect(useMissionStore.getState().items).toHaveLength(3)

      // Remove middle item (seq 2)
      store.removeItem(2)

      const items = useMissionStore.getState().items
      expect(items).toHaveLength(2)
      expect(items[0].seq).toBe(1)
      expect(items[1].seq).toBe(2)
      expect(items[1].x).toBe(Math.round(41.02 * 1e7))
    })

    it('reorders items and updates sequence numbers', () => {
      const store = useMissionStore.getState()
      store.addItem(41.0, 29.0)
      store.addItem(41.05, 29.05)

      // Move index 0 to index 1
      store.moveItem(0, 1)

      const items = useMissionStore.getState().items
      expect(items[0].seq).toBe(1)
      expect(items[0].x).toBe(Math.round(41.05 * 1e7))
      expect(items[1].seq).toBe(2)
      expect(items[1].x).toBe(Math.round(41.0 * 1e7))
    })
  })

  describe('Geo: Distances & Flight Times', () => {
    it('calculates haversine distance correctly', () => {
      // ~111 km per degree of latitude
      const dist = haversineDistance(0, 0, 1, 0)
      expect(dist).toBeGreaterThan(110000)
      expect(dist).toBeLessThan(112000)
    })

    it('calculates route distance and estimated flight time with hold times', () => {
      const items: MissionItem[] = [
        {
          seq: 1,
          frame: 3,
          command: 22,
          current: 0,
          autocontinue: 1,
          param1: 0,
          param2: 0,
          param3: 0,
          param4: 0,
          x: Math.round(41.0 * 1e7),
          y: Math.round(29.0 * 1e7),
          z: 20,
          missionType: 0,
        },
        {
          seq: 2,
          frame: 3,
          command: 16,
          current: 0,
          autocontinue: 1,
          param1: 15, // 15 seconds hold time
          param2: 0,
          param3: 0,
          param4: 0,
          x: Math.round(41.001 * 1e7),
          y: Math.round(29.0 * 1e7),
          z: 20,
          missionType: 0,
        },
      ]

      const dist = calculateRouteDistance(items)
      expect(dist).toBeGreaterThan(100)
      expect(dist).toBeLessThan(120)

      // At 5 m/s, ~111m takes ~22.2s + 15s hold = ~37.2s
      const time = calculateFlightTime(items, 5)
      expect(time).toBeGreaterThan(35)
      expect(time).toBeLessThan(40)
    })
  })

  describe('Local Validation', () => {
    it('rejects empty mission with danger', () => {
      const issues = validateMissionLocally([], null, [], [], false)
      expect(issues).toHaveLength(1)
      expect(issues[0].severity).toBe('danger')
      expect(issues[0].messageTr).toContain('boş')
    })

    it('rejects invalid altitudes (<= 0 or > 120m)', () => {
      const items: MissionItem[] = [
        {
          seq: 1,
          frame: 3,
          command: 22,
          current: 0,
          autocontinue: 1,
          param1: 0,
          param2: 0,
          param3: 0,
          param4: 0,
          x: Math.round(41.0 * 1e7),
          y: Math.round(29.0 * 1e7),
          z: 0, // invalid <= 0
          missionType: 0,
        },
        {
          seq: 2,
          frame: 3,
          command: 16,
          current: 0,
          autocontinue: 1,
          param1: 0,
          param2: 0,
          param3: 0,
          param4: 0,
          x: Math.round(41.001 * 1e7),
          y: Math.round(29.0 * 1e7),
          z: 150, // invalid > 120
          missionType: 0,
        },
      ]

      const issues = validateMissionLocally(items, null, [], [], false)
      const dangerIssues = issues.filter((i) => i.severity === 'danger')
      expect(dangerIssues).toHaveLength(2)
      expect(dangerIssues[0].messageTr).toContain('negatif')
      expect(dangerIssues[1].messageTr).toContain('120')
    })

    it('warns when waypoint is farther than 2 km from home', () => {
      const home: [number, number] = [41.0, 29.0]
      const items: MissionItem[] = [
        {
          seq: 1,
          frame: 3,
          command: 22,
          current: 0,
          autocontinue: 1,
          param1: 0,
          param2: 0,
          param3: 0,
          param4: 0,
          x: Math.round(41.05 * 1e7), // ~5.5 km away
          y: Math.round(29.0 * 1e7),
          z: 30,
          missionType: 0,
        },
      ]

      const issues = validateMissionLocally(items, home, [], [], false)
      const warnIssues = issues.filter((i) => i.severity === 'warn')
      expect(warnIssues.some((i) => i.messageTr.includes('2 km'))).toBe(true)
    })

    it('blocks when fence does not contain home', () => {
      const home: [number, number] = [41.0, 29.0]
      const items: MissionItem[] = [
        {
          seq: 1,
          frame: 3,
          command: 22,
          current: 0,
          autocontinue: 1,
          param1: 0,
          param2: 0,
          param3: 0,
          param4: 0,
          x: Math.round(41.001 * 1e7),
          y: Math.round(29.001 * 1e7),
          z: 30,
          missionType: 0,
        },
      ]

      // Fence polygon far away from home
      const fencePolygons: [number, number][][] = [
        [
          [41.5, 29.5],
          [41.6, 29.5],
          [41.6, 29.6],
          [41.5, 29.6],
        ],
      ]

      const issues = validateMissionLocally(items, home, fencePolygons, [], false)
      const dangerIssues = issues.filter((i) => i.severity === 'danger')
      expect(dangerIssues.some((i) => i.messageTr.includes('kapsamıyor'))).toBe(true)
    })
  })

  describe('QGC .plan Compatibility', () => {
    it('parses valid plan file and round-trips cleanly', () => {
      const samplePlan = {
        fileType: 'Plan',
        version: 1,
        groundStation: 'QGroundControl',
        mission: {
          cruiseSpeed: 15,
          hoverSpeed: 5,
          plannedHomePosition: [41.0, 29.0, 100],
          vehicleType: 2,
          version: 2,
          items: [
            {
              autoContinue: true,
              command: 16,
              frame: 3,
              params: [0, 0, 0, null, 41.001, 29.001, 30],
              type: 'SimpleItem',
            },
          ],
        },
        geoFence: {
          circles: [],
          polygons: [],
          version: 1,
        },
        rallyPoints: {
          points: [[41.002, 29.002, 100]],
          version: 1,
        },
      }

      const planJson = JSON.stringify(samplePlan)
      const parsed = parsePlanJson(planJson)

      expect(parsed.home).toEqual([41.0, 29.0, 100])
      expect(parsed.items).toHaveLength(1)
      expect(parsed.items[0].command).toBe(16)
      expect(parsed.items[0].z).toBe(30)
      expect(parsed.rallyPoints).toHaveLength(1)

      const exported = buildPlanJson(
        parsed.home,
        parsed.items,
        parsed.fencePolygons,
        parsed.fenceCircles,
        parsed.rallyPoints.map((r) => r.point),
      )
      const reParsed = parsePlanJson(exported)
      expect(reParsed.items).toHaveLength(1)
      expect(reParsed.items[0].command).toBe(16)
    })

    it('rejects unsupported complex items with descriptive error', () => {
      const complexPlan = {
        fileType: 'Plan',
        version: 1,
        groundStation: 'QGroundControl',
        mission: {
          cruiseSpeed: 15,
          hoverSpeed: 5,
          vehicleType: 2,
          version: 2,
          items: [
            {
              complexItemType: 'survey',
              type: 'ComplexItem',
            },
          ],
        },
      }

      expect(() => parsePlanJson(JSON.stringify(complexPlan))).toThrow(/desteklenmiyor|ComplexItem/i)
    })
  })

  describe('Truth Comparison: draft vs onVehicle', () => {
    const makeItem = (
      seq: number,
      command = 16,
      x = 410000000,
      y = 290000000,
      z = 30,
      params: [number, number, number, number] = [0, 0, 0, 0],
    ): MissionItem => ({
      seq,
      frame: 3,
      command,
      current: 0,
      autocontinue: 1,
      param1: params[0],
      param2: params[1],
      param3: params[2],
      param4: params[3],
      x,
      y,
      z,
      missionType: 0,
    })

    it('same: returns true when draft and onVehicle have identical mission items', () => {
      const draft = [makeItem(1, 22, 410000000, 290000000, 20), makeItem(2, 16, 410100000, 290100000, 30)]
      const onVehicle = [makeItem(1, 22, 410000000, 290000000, 20), makeItem(2, 16, 410100000, 290100000, 30)]

      expect(areMissionsEqual(draft, onVehicle)).toBe(true)
    })

    it('different alt: matches within ±0.1m, returns false when diff > 0.1m', () => {
      const draft = [makeItem(1, 16, 410000000, 290000000, 30.0)]
      const vehicleCloseAlt = [makeItem(1, 16, 410000000, 290000000, 30.08)]
      const vehicleDiffAlt = [makeItem(1, 16, 410000000, 290000000, 30.2)]

      expect(areMissionsEqual(draft, vehicleCloseAlt)).toBe(true)
      expect(areMissionsEqual(draft, vehicleDiffAlt)).toBe(false)
    })

    it('different order: returns false when waypoint order differs', () => {
      const p1 = makeItem(1, 16, 410000000, 290000000, 30)
      const p2 = makeItem(2, 16, 410500000, 290500000, 40)

      const draft = [p1, p2]
      const reversed = [{ ...p2, seq: 1 }, { ...p1, seq: 2 }]

      expect(areMissionsEqual(draft, reversed)).toBe(false)
    })

    it('home ignored: home item (seq 0) in onVehicle or draft is ignored in comparison', () => {
      const homeItem = makeItem(0, 16, 409990000, 289990000, 0)
      const p1 = makeItem(1, 16, 410000000, 290000000, 30)
      const p2 = makeItem(2, 16, 410100000, 290100000, 40)

      const draft = [p1, p2]
      const onVehicleWithHome = [homeItem, p1, p2]

      expect(areMissionsEqual(draft, onVehicleWithHome)).toBe(true)
      expect(areMissionsEqual([homeItem, p1, p2], [p1, p2])).toBe(true)
    })
  })

  describe('Auto download on vehicleConnected', () => {
    it('calls readVehicleMission once when vehicleConnected event arrives', async () => {
      ;(window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {}
      capturedOnEvent = null

      const readSpy = vi.spyOn(useMissionStore.getState(), 'readVehicleMission')
        .mockResolvedValue(true)

      // Connect to initialize the event listener
      await useConnection.getState().connect('udp:127.0.0.1:14550', null)

      expect(capturedOnEvent).not.toBeNull()

      // Send vehicleConnected event
      capturedOnEvent!({
        type: 'vehicleConnected',
        systemId: 1,
        vehicleType: 'QUADROTOR',
        autopilot: 'ARDUPILOT',
      })

      expect(readSpy).toHaveBeenCalledTimes(1)

      readSpy.mockRestore()
    })
  })

  describe('onVehicle Lifecycle & Copy to Draft', () => {
    it('copyVehicleToDraft copies onVehicle items to draft', () => {
      const store = useMissionStore.getState()
      useMissionStore.setState({
        draft: [],
        items: [],
        onVehicle: [
          {
            seq: 1,
            frame: 3,
            command: 22,
            current: 0,
            autocontinue: 1,
            param1: 0,
            param2: 0,
            param3: 0,
            param4: 0,
            x: 410000000,
            y: 290000000,
            z: 20,
            missionType: 0,
          },
          {
            seq: 2,
            frame: 3,
            command: 16,
            current: 0,
            autocontinue: 1,
            param1: 0,
            param2: 0,
            param3: 0,
            param4: 0,
            x: 410100000,
            y: 290100000,
            z: 30,
            missionType: 0,
          },
        ],
      })

      expect(useMissionStore.getState().draft).toHaveLength(0)

      store.copyVehicleToDraft()

      const draft = useMissionStore.getState().draft
      expect(draft).toHaveLength(2)
      expect(draft[0].command).toBe(22)
      expect(draft[1].command).toBe(16)
      expect(useMissionStore.getState().selectedItemSeq).toBe(1)
    })

    it('clear sets onVehicle = []', async () => {
      useMissionStore.setState({
        draft: [
          {
            seq: 1,
            frame: 3,
            command: 16,
            current: 0,
            autocontinue: 1,
            param1: 0,
            param2: 0,
            param3: 0,
            param4: 0,
            x: 410000000,
            y: 290000000,
            z: 20,
            missionType: 0,
          },
        ],
        onVehicle: [
          {
            seq: 1,
            frame: 3,
            command: 16,
            current: 0,
            autocontinue: 1,
            param1: 0,
            param2: 0,
            param3: 0,
            param4: 0,
            x: 410000000,
            y: 290000000,
            z: 20,
            missionType: 0,
          },
        ],
      })

      const ok = await useMissionStore.getState().clear()
      expect(ok).toBe(true)
      expect(useMissionStore.getState().draft).toHaveLength(0)
      expect(useMissionStore.getState().onVehicle).toEqual([])
    })
  })
})
