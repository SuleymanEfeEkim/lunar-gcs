import { beforeEach, describe, expect, it, vi } from 'vitest'
import { render, screen } from '@testing-library/react'
import { FlyMap } from './FlyMap'
import { useMissionStore } from '@/store/mission'
import { useConnection } from '@/store/connection'
import type { MissionItem } from '@/lib/mission'
import i18n from '@/i18n'

vi.mock('maplibre-gl', () => {
  class MockMap {
    _container: HTMLElement
    constructor(options: { container: HTMLElement }) {
      this._container = options.container
    }
    scrollZoom = { disable: vi.fn() }
    keyboard = { enable: vi.fn() }
    touchZoomRotate = { disableRotation: vi.fn() }
    addControl = vi.fn()
    on = vi.fn()
    off = vi.fn()
    getSource = vi.fn(() => ({ setData: vi.fn() }))
    addSource = vi.fn()
    addLayer = vi.fn()
    getLayer = vi.fn(() => ({ id: 'layer' }))
    setLayoutProperty = vi.fn()
    remove = vi.fn()
    getCanvasContainer = vi.fn(() => this._container)
    getContainer = vi.fn(() => this._container)
    zoomIn = vi.fn()
    zoomOut = vi.fn()
    easeTo = vi.fn()
    jumpTo = vi.fn()
  }

  class MockMarker {
    _el: HTMLElement
    constructor(options: { element: HTMLElement }) {
      this._el = options.element
    }
    setLngLat = vi.fn().mockReturnThis()
    addTo = vi.fn((map: MockMap) => {
      map.getContainer().appendChild(this._el)
      return this
    })
    remove = vi.fn(() => {
      this._el.remove()
    })
    getElement = vi.fn(() => this._el)
  }

  class MockScaleControl {
    constructor() {}
  }

  return {
    Map: MockMap,
    Marker: MockMarker,
    ScaleControl: MockScaleControl,
    setWorkerUrl: vi.fn(),
  }
})

describe('FlyMap Mission Truth Overlay', () => {
  beforeEach(async () => {
    await i18n.changeLanguage('tr')
    ;(window as unknown as Record<string, unknown>).__MOCK_MAPLIBRE__ = true
    useConnection.setState({
      status: 'connected',
      vehicle: { systemId: 1, vehicleType: 'QUADROTOR', autopilot: 'ARDUPILOT' },
      telemetry: {
        armed: true,
        customMode: 0,
        modeName: 'STABILIZE',
        systemId: 1,
        heartbeatSignature: 'none',
        rollDeg: null,
        pitchDeg: null,
        yawDeg: null,
        lat: 41.0,
        lon: 29.0,
        altRelM: 10,
        headingDeg: null,
        groundspeedMs: null,
        climbMs: null,
        gpsFix: null,
        satellites: null,
        hdop: null,
        batteryVoltageV: null,
        batteryCurrentA: null,
        batteryRemainingPct: null,
        homeLat: null,
        homeLon: null,
        homeAltM: null,
      },
    })
  })

  it('draws onVehicle only, not draft (draft != onVehicle, marker count = onVehicle)', () => {
    const vehiclePoints: MissionItem[] = [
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
        z: 30,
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
    ]

    const draftPoints: MissionItem[] = [
      ...vehiclePoints,
      {
        seq: 3,
        frame: 3,
        command: 16,
        current: 0,
        autocontinue: 1,
        param1: 0,
        param2: 0,
        param3: 0,
        param4: 0,
        x: 410200000,
        y: 290200000,
        z: 30,
        missionType: 0,
      },
      {
        seq: 4,
        frame: 3,
        command: 16,
        current: 0,
        autocontinue: 1,
        param1: 0,
        param2: 0,
        param3: 0,
        param4: 0,
        x: 410300000,
        y: 290300000,
        z: 30,
        missionType: 0,
      },
      {
        seq: 5,
        frame: 3,
        command: 16,
        current: 0,
        autocontinue: 1,
        param1: 0,
        param2: 0,
        param3: 0,
        param4: 0,
        x: 410400000,
        y: 290400000,
        z: 30,
        missionType: 0,
      },
    ]

    useMissionStore.setState({
      onVehicle: vehiclePoints,
      draft: draftPoints,
    })

    render(<FlyMap />)

    // Markers must match onVehicle count (2), NOT draft count (5)
    const markers = screen.getAllByTestId(/^fly-mission-marker-/)
    expect(markers).toHaveLength(vehiclePoints.length)
    expect(screen.getByTestId('fly-mission-marker-1')).toBeInTheDocument()
    expect(screen.getByTestId('fly-mission-marker-2')).toBeInTheDocument()
    expect(screen.queryByTestId('fly-mission-marker-3')).not.toBeInTheDocument()
    expect(screen.queryByTestId('fly-mission-marker-4')).not.toBeInTheDocument()
    expect(screen.queryByTestId('fly-mission-marker-5')).not.toBeInTheDocument()

    // Chip indicating draft not uploaded must be visible
    expect(screen.getByTestId('chip-draft-not-uploaded')).toBeInTheDocument()
    expect(screen.queryByTestId('chip-vehicle-mission-unknown')).not.toBeInTheDocument()
  })

  it('when onVehicle is null: draws nothing and shows unknown chip', () => {
    useMissionStore.setState({
      onVehicle: null,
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
          z: 30,
          missionType: 0,
        },
      ],
    })

    render(<FlyMap />)

    // 0 waypoint markers
    expect(screen.queryAllByTestId(/^fly-mission-marker-/)).toHaveLength(0)

    // Unknown chip is displayed
    expect(screen.getByTestId('chip-vehicle-mission-unknown')).toBeInTheDocument()
  })
})
