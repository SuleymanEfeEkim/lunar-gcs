import { beforeEach, describe, expect, it, vi } from 'vitest'
import { fireEvent, render, screen } from '@testing-library/react'
import { PlanToolbar } from './PlanToolbar'
import { useMissionStore } from '@/store/mission'
import { useConnection } from '@/store/connection'
import i18n from '@/i18n'
import type { MissionItem } from '@/lib/mission'

describe('PlanToolbar Mission Truth & Status Line', () => {
  beforeEach(async () => {
    await i18n.changeLanguage('tr')
    useConnection.setState({
      status: 'connected',
      vehicle: { systemId: 1, vehicleType: 'QUADROTOR', autopilot: 'ARDUPILOT' },
    })
    useMissionStore.setState({
      draft: [],
      items: [],
      onVehicle: null,
      isReadingVehicle: false,
      vehicleMissionError: null,
      activeTab: 'mission',
      defaultAltitude: 30,
    })
  })

  const p1: MissionItem = {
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
  }

  const p2: MissionItem = {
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
  }

  it('shows reading indicator while vehicle mission is being read', () => {
    useMissionStore.setState({
      isReadingVehicle: true,
      onVehicle: null,
    })

    render(<PlanToolbar />)

    expect(screen.getByTestId('plan-status-reading')).toHaveTextContent(
      'Araçtaki görev okunuyor…',
    )
  })

  it('shows error message and retry button on read failure', () => {
    const readSpy = vi.spyOn(useMissionStore.getState(), 'readVehicleMission').mockResolvedValue(true)

    useMissionStore.setState({
      isReadingVehicle: false,
      vehicleMissionError: 'Bağlantı zaman aşımı',
      onVehicle: null,
    })

    render(<PlanToolbar />)

    expect(screen.getByTestId('plan-status-error')).toHaveTextContent(
      'Araçtaki görev okunamadı: Bağlantı zaman aşımı',
    )

    const retryBtn = screen.getByTestId('plan-retry-read-button')
    expect(retryBtn).toBeInTheDocument()
    fireEvent.click(retryBtn)
    expect(readSpy).toHaveBeenCalledTimes(1)

    readSpy.mockRestore()
  })

  it('displays status line comparing vehicle mission and draft count', () => {
    useMissionStore.setState({
      draft: [p1, p2],
      onVehicle: [p1],
    })

    render(<PlanToolbar />)

    const statusLine = screen.getByTestId('plan-status-line')
    expect(statusLine).toHaveTextContent('Araçta:1 nokta')
    expect(statusLine).toHaveTextContent('Taslak:2 nokta—yüklenmedi')
  })

  it('displays "araçtakiyle aynı" when draft matches onVehicle', () => {
    useMissionStore.setState({
      draft: [p1, p2],
      onVehicle: [p1, p2],
    })

    render(<PlanToolbar />)

    const statusLine = screen.getByTestId('plan-status-line')
    expect(statusLine).toHaveTextContent('Araçta:2 nokta')
    expect(statusLine).toHaveTextContent('Taslak:2 nokta—araçtakiyle aynı')
  })

  it('offers "Araçtaki görevi düzenlemek için aç" when draft is empty and onVehicle has items', () => {
    useMissionStore.setState({
      draft: [],
      onVehicle: [p1, p2],
    })

    render(<PlanToolbar />)

    const openBtn = screen.getByTestId('plan-open-vehicle-mission-button')
    expect(openBtn).toBeInTheDocument()
    expect(openBtn).toHaveTextContent('Araçtaki görevi düzenlemek için aç')

    fireEvent.click(openBtn)

    expect(useMissionStore.getState().draft).toHaveLength(2)
  })
})
