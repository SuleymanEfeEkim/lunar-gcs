import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { render, screen } from '@testing-library/react'
import { InstrumentPanel } from './InstrumentPanel'
import { useConnection } from '@/store/connection'
import i18n from '@/i18n'

describe('InstrumentPanel', () => {
  beforeEach(async () => {
    await i18n.changeLanguage('tr')
    useConnection.setState({
      status: 'idle',
      telemetry: null,
      telemetryAt: null,
    })
  })

  afterEach(() => {
    useConnection.setState({
      status: 'idle',
      telemetry: null,
      telemetryAt: null,
    })
  })

  it('shows "—" without telemetry and VERİ YOK in attitude indicator', () => {
    render(<InstrumentPanel />)

    // Values in 2x2 grid are all "—"
    const altCell = screen.getByTestId('instrument-alt')
    const speedCell = screen.getByTestId('instrument-speed')
    const homeCell = screen.getByTestId('instrument-homedist')
    const flightTimeCell = screen.getByTestId('instrument-flighttime')
    const climbCell = screen.getByTestId('instrument-climb')
    const modeCell = screen.getByTestId('instrument-mode')

    expect(altCell).toHaveTextContent('—')
    expect(speedCell).toHaveTextContent('—')
    expect(homeCell).toHaveTextContent('—')
    expect(flightTimeCell).toHaveTextContent('—')
    expect(climbCell).toHaveTextContent('—')
    expect(modeCell).toHaveTextContent('—')

    // Attitude indicator shows "VERİ YOK"
    expect(screen.getByText('VERİ YOK')).toBeInTheDocument()
  })

  it('shows values with fresh telemetry', () => {
    useConnection.setState({
      status: 'connected',
      telemetryAt: Date.now(),
      telemetry: {
        systemId: 1,
        armed: true,
        customMode: 4,
        modeName: 'GUIDED',
        heartbeatSignature: 'verified' as const,
        rollDeg: 3.5,
        pitchDeg: -1.2,
        yawDeg: 120,
        lat: 41.0082,
        lon: 28.9784,
        altRelM: 30.2,
        headingDeg: 120,
        groundspeedMs: 5.1,
        climbMs: 1.2,
        gpsFix: '3D_FIX',
        satellites: 12,
        hdop: 0.9,
        batteryVoltageV: 16.0,
        batteryCurrentA: 10.0,
        batteryRemainingPct: 80,
        homeLat: 41.0090,
        homeLon: 28.9790,
        homeAltM: 0,
      },
    })

    render(<InstrumentPanel />)

    const altCell = screen.getByTestId('instrument-alt')
    const speedCell = screen.getByTestId('instrument-speed')
    const homeCell = screen.getByTestId('instrument-homedist')
    const flightTimeCell = screen.getByTestId('instrument-flighttime')
    const climbCell = screen.getByTestId('instrument-climb')
    const modeCell = screen.getByTestId('instrument-mode')

    expect(altCell).toHaveTextContent('30.2')
    expect(speedCell).toHaveTextContent('5.1')
    // Calculated home distance should be a positive number
    expect(homeCell).not.toHaveTextContent('—')
    // Flight time should be formatted (e.g. 00:00)
    expect(flightTimeCell).toHaveTextContent(/\d\d:\d\d/)
    expect(climbCell).toHaveTextContent('+1.2 m/s')
    expect(modeCell).toHaveTextContent('GUIDED')

    // Attitude indicator does not show VERİ YOK
    expect(screen.queryByText('VERİ YOK')).not.toBeInTheDocument()

    // Compass rose shows heading
    expect(screen.getByText('120°')).toBeInTheDocument()
    expect(screen.getByTestId('home-direction-arrow')).toBeInTheDocument()
  })
})
