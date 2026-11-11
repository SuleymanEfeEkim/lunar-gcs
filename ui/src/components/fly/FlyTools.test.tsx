import { beforeEach, describe, expect, it, vi } from 'vitest'
import { fireEvent, render, screen, waitFor } from '@testing-library/react'
import { FlyTools } from './FlyTools'
import { useConnection } from '@/store/connection'
import i18n from '@/i18n'

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
  Channel: vi.fn(),
}))

import { invoke } from '@tauri-apps/api/core'

describe('FlyTools', () => {
  beforeEach(async () => {
    await i18n.changeLanguage('tr')
    vi.clearAllMocks()
    ;(window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {}
    useConnection.setState({
      status: 'idle',
      vehicle: null,
      telemetry: null,
      allowBlockedArm: false,
    })
  })

  it('renders the 6 buttons + mode button and each disabled button has a tooltip reason when not connected', () => {
    render(<FlyTools />)

    const armBtn = screen.getByTestId('cmd-arm-button')
    const takeoffBtn = screen.getByTestId('cmd-takeoff-button')
    const landBtn = screen.getByTestId('cmd-land-button')
    const rtlBtn = screen.getByTestId('cmd-rtl-button')
    const startMissionBtn = screen.getByTestId('cmd-start-mission-button')
    const pauseBtn = screen.getByTestId('cmd-pause-button')
    const modeSelect = screen.getByTestId('cmd-mode-select')
    const modeBtn = screen.getByTestId('cmd-mode-button')

    // All 6 buttons + mode button are rendered
    expect(armBtn).toBeInTheDocument()
    expect(takeoffBtn).toBeInTheDocument()
    expect(landBtn).toBeInTheDocument()
    expect(rtlBtn).toBeInTheDocument()
    expect(startMissionBtn).toBeInTheDocument()
    expect(pauseBtn).toBeInTheDocument()
    expect(modeBtn).toBeInTheDocument()
    expect(modeSelect).toBeInTheDocument()

    // Each disabled button has a tooltip reason when not connected
    expect(armBtn).toBeDisabled()
    expect(takeoffBtn).toBeDisabled()
    expect(landBtn).toBeDisabled()
    expect(rtlBtn).toBeDisabled()
    expect(startMissionBtn).toBeDisabled()
    expect(pauseBtn).toBeDisabled()
    expect(modeSelect).toBeDisabled()

    expect(armBtn).toHaveAttribute('title', 'Önce araca bağlanın')
    expect(takeoffBtn).toHaveAttribute('title', 'Önce araca bağlanın')
    expect(landBtn).toHaveAttribute('title', 'Önce araca bağlanın')
    expect(rtlBtn).toHaveAttribute('title', 'Önce araca bağlanın')
    expect(startMissionBtn).toHaveAttribute('title', 'Önce araca bağlanın')
    expect(pauseBtn).toHaveAttribute('title', 'Önce araca bağlanın')
    expect(modeSelect).toHaveAttribute('title', 'Önce araca bağlanın')
  })

  it('Duraklat button is disabled with reason when connected but not armed', () => {
    useConnection.setState({
      status: 'connected',
      vehicle: { systemId: 1, vehicleType: 'QUADROTOR', autopilot: 'ARDUPILOT' },
      telemetry: {
        armed: false,
        customMode: 0,
        modeName: 'STABILIZE',
        systemId: 1,
        heartbeatSignature: 'none' as const,
        rollDeg: null,
        pitchDeg: null,
        yawDeg: null,
        lat: null,
        lon: null,
        altRelM: 0,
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

    render(<FlyTools />)

    const pauseBtn = screen.getByTestId('cmd-pause-button')
    expect(pauseBtn).toBeDisabled()
    expect(pauseBtn).toHaveAttribute('title', 'Araç arm değil')
  })

  it('Duraklat sends mode 17 via the existing path after confirm (mock invoke)', async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'cmd_set_mode') return undefined
      return undefined
    })

    useConnection.setState({
      status: 'connected',
      vehicle: { systemId: 1, vehicleType: 'QUADROTOR', autopilot: 'ARDUPILOT' },
      telemetry: {
        armed: true,
        customMode: 4,
        modeName: 'GUIDED',
        systemId: 1,
        heartbeatSignature: 'verified' as const,
        rollDeg: null,
        pitchDeg: null,
        yawDeg: null,
        lat: null,
        lon: null,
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

    render(<FlyTools />)

    const pauseBtn = screen.getByTestId('cmd-pause-button')
    expect(pauseBtn).not.toBeDisabled()

    fireEvent.click(pauseBtn)

    await waitFor(() => {
      expect(screen.getByRole('dialog')).toBeInTheDocument()
      expect(screen.getByRole('heading', { name: 'Aracı Duraklat (BRAKE)' })).toBeInTheDocument()
    })

    // Non-slide confirm button
    const confirmBtn = screen.getByRole('button', { name: 'Onayla' })
    expect(confirmBtn).toBeInTheDocument()

    fireEvent.click(confirmBtn)

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith('cmd_set_mode', { mode: 17 })
      expect(screen.getByTestId('action-bar-toast')).toHaveTextContent('Kabul edildi')
    })
  })
})
