import { beforeEach, describe, expect, it, vi } from 'vitest'
import { fireEvent, render, screen, waitFor } from '@testing-library/react'
import { ActionBar } from './ActionBar'
import { useConnection } from '@/store/connection'
import i18n from '@/i18n'

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
  Channel: vi.fn(),
}))

import { invoke } from '@tauri-apps/api/core'

describe('ActionBar', () => {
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

  it('is disabled when idle with tooltip', () => {
    render(<ActionBar />)

    const armBtn = screen.getByTestId('cmd-arm-button')
    const takeoffBtn = screen.getByTestId('cmd-takeoff-button')
    const landBtn = screen.getByTestId('cmd-land-button')
    const rtlBtn = screen.getByTestId('cmd-rtl-button')
    const modeSelect = screen.getByTestId('cmd-mode-select')

    expect(armBtn).toBeDisabled()
    expect(takeoffBtn).toBeDisabled()
    expect(landBtn).toBeDisabled()
    expect(rtlBtn).toBeDisabled()
    expect(modeSelect).toBeDisabled()

    expect(armBtn).toHaveAttribute('title', 'Bağlı değil')
  })

  it('arm opens dialog with propeller warning', async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'get_arm_blockers') return []
      return undefined
    })

    useConnection.setState({
      status: 'connected',
      vehicle: { systemId: 1, vehicleType: 'QUADROTOR', autopilot: 'ARDUPILOT' },
      telemetry: {
        armed: false,
        customMode: 0,
        modeName: 'STABILIZE',
        systemId: 1,
        heartbeatSignature: 'none',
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

    render(<ActionBar />)

    const armBtn = screen.getByTestId('cmd-arm-button')
    expect(armBtn).not.toBeDisabled()

    fireEvent.click(armBtn)

    await waitFor(() => {
      expect(screen.getByRole('dialog')).toBeInTheDocument()
    })

    expect(screen.getByRole('heading', { name: 'Aracı Arm Et' })).toBeInTheDocument()
    expect(screen.getByTestId('propeller-warning')).toBeInTheDocument()
    expect(
      screen.getByText('Pervanelerin çevresinde kimse olmadığından emin olun'),
    ).toBeInTheDocument()
  })

  it('blocked arm shows blocker list and disabled confirm', async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'get_arm_blockers') {
        return [
          'İmzasız bağlantı (link signing kapalı)',
          'Araç imzalamıyor (doğrulanmış imza yok)',
        ]
      }
      return undefined
    })

    useConnection.setState({
      status: 'connected',
      allowBlockedArm: false,
      telemetry: {
        armed: false,
        customMode: 0,
        modeName: 'STABILIZE',
        systemId: 1,
        heartbeatSignature: 'none',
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

    render(<ActionBar />)

    const armBtn = screen.getByTestId('cmd-arm-button')
    fireEvent.click(armBtn)

    await waitFor(() => {
      expect(screen.getByTestId('arm-blockers-list')).toBeInTheDocument()
    })

    expect(screen.getByText('İmzasız bağlantı (link signing kapalı)')).toBeInTheDocument()
    expect(screen.getByText('Araç imzalamıyor (doğrulanmış imza yok)')).toBeInTheDocument()

    const slider = screen.getByTestId('slide-to-confirm')
    expect(slider).toBeDisabled()
  })

  it('toast only on accepted result (mock invoke)', async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'get_arm_blockers') return []
      if (cmd === 'cmd_arm') return undefined
      return undefined
    })

    useConnection.setState({
      status: 'connected',
      allowBlockedArm: true,
      telemetry: {
        armed: false,
        customMode: 0,
        modeName: 'STABILIZE',
        systemId: 1,
        heartbeatSignature: 'none',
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

    render(<ActionBar />)

    fireEvent.click(screen.getByTestId('cmd-arm-button'))

    await waitFor(() => {
      expect(screen.getByTestId('slide-to-confirm')).toBeInTheDocument()
    })

    fireEvent.change(screen.getByTestId('slide-to-confirm'), { target: { value: '100' } })

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith('cmd_arm', { force: false })
      expect(screen.getByTestId('action-bar-toast')).toHaveTextContent('Kabul edildi')
    })
  })

  it('shows error toast when command is rejected', async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'get_arm_blockers') return []
      if (cmd === 'cmd_arm') {
        return Promise.reject({
          code: 'rejected',
          messageTr: 'Komut reddedildi: PreArm: Compass not calibrated',
          detail: 'DENIED',
        })
      }
      return undefined
    })

    useConnection.setState({
      status: 'connected',
      allowBlockedArm: true,
      telemetry: {
        armed: false,
        customMode: 0,
        modeName: 'STABILIZE',
        systemId: 1,
        heartbeatSignature: 'none',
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

    render(<ActionBar />)

    fireEvent.click(screen.getByTestId('cmd-arm-button'))

    await waitFor(() => {
      expect(screen.getByTestId('slide-to-confirm')).toBeInTheDocument()
    })

    fireEvent.change(screen.getByTestId('slide-to-confirm'), { target: { value: '100' } })

    await waitFor(() => {
      expect(screen.getByTestId('action-bar-toast')).toHaveTextContent(
        'Komut reddedildi: PreArm: Compass not calibrated',
      )
      expect(screen.queryByText('Kabul edildi')).not.toBeInTheDocument()
    })
  })
})
