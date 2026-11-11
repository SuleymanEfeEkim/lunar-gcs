import { beforeEach, describe, expect, it, vi } from 'vitest'
import { confirmSlide } from '@/test/slide'
import { fireEvent, render, screen, waitFor } from '@testing-library/react'
import { ActionBar } from './ActionBar'
import { useConnection } from '@/store/connection'
import { useMissionStore } from '@/store/mission'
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

    expect(armBtn).toHaveAttribute('title', 'Önce araca bağlanın')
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

    render(<ActionBar />)

    const armBtn = screen.getByTestId('cmd-arm-button')
    fireEvent.click(armBtn)

    await waitFor(() => {
      expect(screen.getByTestId('arm-blockers-list')).toBeInTheDocument()
    })

    expect(screen.getByText('İmzasız bağlantı (link signing kapalı)')).toBeInTheDocument()
    expect(screen.getByText('Araç imzalamıyor (doğrulanmış imza yok)')).toBeInTheDocument()

    const slider = screen.getByTestId('slide-to-confirm')
    expect(slider).toHaveAttribute('aria-disabled', 'true')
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

    render(<ActionBar />)

    fireEvent.click(screen.getByTestId('cmd-arm-button'))

    await waitFor(() => {
      expect(screen.getByTestId('slide-to-confirm')).toBeInTheDocument()
    })

    await confirmSlide(screen.getByTestId('slide-to-confirm'))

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

    render(<ActionBar />)

    fireEvent.click(screen.getByTestId('cmd-arm-button'))

    await waitFor(() => {
      expect(screen.getByTestId('slide-to-confirm')).toBeInTheDocument()
    })

    await confirmSlide(screen.getByTestId('slide-to-confirm'))

    await waitFor(() => {
      expect(screen.getByTestId('action-bar-toast')).toHaveTextContent(
        'Komut reddedildi: PreArm: Compass not calibrated',
      )
      expect(screen.queryByText('Kabul edildi')).not.toBeInTheDocument()
    })
  })

  describe('Start Mission Guard', () => {
    const connectedArmedState = {
      status: 'connected' as const,
      vehicle: { systemId: 1, vehicleType: 'QUADROTOR', autopilot: 'ARDUPILOT' },
      telemetry: {
        armed: true,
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
    }

    const emptyPlanJson = JSON.stringify({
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

    const twoWpPlanJson = JSON.stringify({
      fileType: 'Plan',
      version: 1,
      groundStation: 'LunarUAV',
      mission: {
        cruiseSpeed: 15,
        hoverSpeed: 5,
        vehicleType: 2,
        version: 2,
        items: [
          {
            autoContinue: true,
            command: 16,
            frame: 3,
            params: [0, 0, 0, 0, 41.0, 29.0, 20],
            type: 'SimpleItem',
          },
          {
            autoContinue: true,
            command: 16,
            frame: 3,
            params: [0, 0, 0, 0, 41.01, 29.01, 30],
            type: 'SimpleItem',
          },
        ],
      },
    })

    it('empty vehicle: refused with toast, no start call', async () => {
      vi.mocked(invoke).mockImplementation(async (cmd: string) => {
        if (cmd === 'mission_download') return emptyPlanJson
        return undefined
      })

      useConnection.setState(connectedArmedState)
      useMissionStore.setState({ draft: [], items: [] })

      render(<ActionBar />)

      const startBtn = screen.getByTestId('cmd-start-mission-button')
      expect(startBtn).not.toBeDisabled()

      fireEvent.click(startBtn)

      await waitFor(() => {
        expect(screen.getByTestId('action-bar-toast')).toHaveTextContent(
          'Araçta görev yok. Önce Plan sayfasından yükleyin.',
        )
      })

      expect(invoke).toHaveBeenCalledWith('mission_download')
      expect(invoke).not.toHaveBeenCalledWith('mission_start')
    })

    it('download failure: refused with toast, no start call', async () => {
      vi.mocked(invoke).mockImplementation(async (cmd: string) => {
        if (cmd === 'mission_download') {
          return Promise.reject(new Error('Connection timed out'))
        }
        return undefined
      })

      useConnection.setState(connectedArmedState)

      render(<ActionBar />)

      fireEvent.click(screen.getByTestId('cmd-start-mission-button'))

      await waitFor(() => {
        expect(screen.getByTestId('action-bar-toast')).toHaveTextContent(
          'Araçtaki görev okunamadı, başlatılmadı',
        )
      })

      expect(invoke).not.toHaveBeenCalledWith('mission_start')
    })

    it('different: dialog shown, "İptal" calls nothing', async () => {
      vi.mocked(invoke).mockImplementation(async (cmd: string) => {
        if (cmd === 'mission_download') return twoWpPlanJson
        return undefined
      })

      useConnection.setState(connectedArmedState)
      useMissionStore.setState({
        draft: [
          { seq: 1, frame: 3, command: 16, current: 0, autocontinue: 1, param1: 0, param2: 0, param3: 0, param4: 0, x: 410000000, y: 290000000, z: 20, missionType: 0 },
          { seq: 2, frame: 3, command: 16, current: 0, autocontinue: 1, param1: 0, param2: 0, param3: 0, param4: 0, x: 410100000, y: 290100000, z: 30, missionType: 0 },
          { seq: 3, frame: 3, command: 16, current: 0, autocontinue: 1, param1: 0, param2: 0, param3: 0, param4: 0, x: 410200000, y: 290200000, z: 30, missionType: 0 },
        ],
      })

      render(<ActionBar />)

      fireEvent.click(screen.getByTestId('cmd-start-mission-button'))

      await waitFor(() => {
        expect(screen.getByRole('dialog')).toBeInTheDocument()
        expect(screen.getByText('Araçtaki görev farklı')).toBeInTheDocument()
      })

      fireEvent.click(screen.getByTestId('start-mission-cancel'))

      await waitFor(() => {
        expect(screen.queryByText('Araçtaki görev farklı')).not.toBeInTheDocument()
      })

      expect(invoke).not.toHaveBeenCalledWith('mission_start')
      expect(invoke).not.toHaveBeenCalledWith('mission_upload', expect.anything())
    })

    it('different: "Araçtakini başlat" calls start without upload', async () => {
      vi.mocked(invoke).mockImplementation(async (cmd: string) => {
        if (cmd === 'mission_download') return twoWpPlanJson
        return undefined
      })

      useConnection.setState(connectedArmedState)
      useMissionStore.setState({
        draft: [
          { seq: 1, frame: 3, command: 16, current: 0, autocontinue: 1, param1: 0, param2: 0, param3: 0, param4: 0, x: 410000000, y: 290000000, z: 20, missionType: 0 },
          { seq: 2, frame: 3, command: 16, current: 0, autocontinue: 1, param1: 0, param2: 0, param3: 0, param4: 0, x: 410100000, y: 290100000, z: 30, missionType: 0 },
          { seq: 3, frame: 3, command: 16, current: 0, autocontinue: 1, param1: 0, param2: 0, param3: 0, param4: 0, x: 410200000, y: 290200000, z: 30, missionType: 0 },
        ],
      })

      render(<ActionBar />)

      fireEvent.click(screen.getByTestId('cmd-start-mission-button'))

      await waitFor(() => {
        expect(screen.getByTestId('start-mission-start-vehicle')).toBeInTheDocument()
      })

      fireEvent.click(screen.getByTestId('start-mission-start-vehicle'))

      await waitFor(() => {
        expect(invoke).toHaveBeenCalledWith('mission_start')
        expect(invoke).not.toHaveBeenCalledWith('mission_upload', expect.anything())
      })
    })

    it('different: "Taslağı yükle ve başlat" calls upload then start in that order', async () => {
      const callOrder: string[] = []
      vi.mocked(invoke).mockImplementation(async (cmd: string) => {
        if (cmd === 'mission_download') return twoWpPlanJson
        if (cmd === 'mission_upload') {
          callOrder.push('upload')
          return undefined
        }
        if (cmd === 'mission_start') {
          callOrder.push('start')
          return undefined
        }
        return undefined
      })

      useConnection.setState(connectedArmedState)
      useMissionStore.setState({
        draft: [
          { seq: 1, frame: 3, command: 16, current: 0, autocontinue: 1, param1: 0, param2: 0, param3: 0, param4: 0, x: 410000000, y: 290000000, z: 20, missionType: 0 },
          { seq: 2, frame: 3, command: 16, current: 0, autocontinue: 1, param1: 0, param2: 0, param3: 0, param4: 0, x: 410100000, y: 290100000, z: 30, missionType: 0 },
          { seq: 3, frame: 3, command: 16, current: 0, autocontinue: 1, param1: 0, param2: 0, param3: 0, param4: 0, x: 410200000, y: 290200000, z: 30, missionType: 0 },
        ],
      })

      render(<ActionBar />)

      fireEvent.click(screen.getByTestId('cmd-start-mission-button'))

      await waitFor(() => {
        expect(screen.getByTestId('start-mission-upload-and-start')).toBeInTheDocument()
      })

      fireEvent.click(screen.getByTestId('start-mission-upload-and-start'))

      await waitFor(() => {
        expect(callOrder).toEqual(['upload', 'start'])
      })
    })
  })
})
