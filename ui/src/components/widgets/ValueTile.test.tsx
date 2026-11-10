import { beforeEach, describe, expect, it } from 'vitest'
import { render, screen } from '@testing-library/react'
import { useConnection } from '@/store/connection'
import { ValueTile } from './ValueTile'

describe('ValueTile Formats & Decimals', () => {
  beforeEach(() => {
    useConnection.setState(useConnection.getInitialState())
  })

  it('formats altRelM with 1 decimal and "m" unit', () => {
    useConnection.setState({
      telemetry: {
        ...useConnection.getState().telemetry!,
        altRelM: 42.345,
      },
    })
    render(<ValueTile field="altRelM" />)
    expect(screen.getByText('42.3')).toBeInTheDocument()
    expect(screen.getByText('m')).toBeInTheDocument()
  })

  it('formats groundspeedMs with 1 decimal and "m/s" unit', () => {
    useConnection.setState({
      telemetry: {
        ...useConnection.getState().telemetry!,
        groundspeedMs: 12.87,
      },
    })
    render(<ValueTile field="groundspeedMs" />)
    expect(screen.getByText('12.9')).toBeInTheDocument()
    expect(screen.getByText('m/s')).toBeInTheDocument()
  })

  it('formats climbMs with 1 decimal and "+" sign when positive', () => {
    useConnection.setState({
      telemetry: {
        ...useConnection.getState().telemetry!,
        climbMs: 3.42,
      },
    })
    render(<ValueTile field="climbMs" />)
    expect(screen.getByText('+3.4')).toBeInTheDocument()
  })

  it('formats headingDeg with 0 decimals', () => {
    useConnection.setState({
      telemetry: {
        ...useConnection.getState().telemetry!,
        headingDeg: 78.6,
      },
    })
    render(<ValueTile field="headingDeg" />)
    expect(screen.getByText('079')).toBeInTheDocument()
    expect(screen.getByText('°')).toBeInTheDocument()
  })

  it('formats satellites with 0 decimals and GPS fix short form RTK (not RTKED)', () => {
    useConnection.setState({
      telemetry: {
        ...useConnection.getState().telemetry!,
        satellites: 18,
        gpsFix: 'RTK_FIXED',
        hdop: 0.85,
      },
    })
    render(<ValueTile field="satellites" />)
    expect(screen.getByText('18')).toBeInTheDocument()
    // Short form RTK in unit badge
    expect(screen.getByText('RTK')).toBeInTheDocument()
    // Sublabel should also show RTK · HDOP: 0.85
    expect(screen.getByText(/RTK · HDOP: 0\.85/)).toBeInTheDocument()
    expect(screen.queryByText(/RTKED/)).not.toBeInTheDocument()
  })

  it('shows YOK for no GPS fix', () => {
    useConnection.setState({
      telemetry: {
        ...useConnection.getState().telemetry!,
        satellites: 0,
        gpsFix: 'NO_FIX',
      },
    })
    render(<ValueTile field="satellites" />)
    expect(screen.getByText('YOK')).toBeInTheDocument()
  })

  it('shows YOK for NO_GPS fix type', () => {
    useConnection.setState({
      telemetry: {
        ...useConnection.getState().telemetry!,
        satellites: 0,
        gpsFix: 'NO_GPS',
      },
    })
    render(<ValueTile field="satellites" />)
    expect(screen.getByText('YOK')).toBeInTheDocument()
  })

  it('formats hdop with 2 decimals', () => {
    useConnection.setState({
      telemetry: {
        ...useConnection.getState().telemetry!,
        hdop: 1.234,
      },
    })
    render(<ValueTile field="hdop" />)
    expect(screen.getByText('1.23')).toBeInTheDocument()
  })

  it('formats batteryVoltageV with 2 decimals', () => {
    useConnection.setState({
      telemetry: {
        ...useConnection.getState().telemetry!,
        batteryVoltageV: 15.456,
      },
    })
    render(<ValueTile field="batteryVoltageV" />)
    expect(screen.getByText('15.46')).toBeInTheDocument()
    expect(screen.getByText('V')).toBeInTheDocument()
  })

  it('formats batteryCurrentA with 1 decimal', () => {
    useConnection.setState({
      telemetry: {
        ...useConnection.getState().telemetry!,
        batteryCurrentA: 4.88,
      },
    })
    render(<ValueTile field="batteryCurrentA" />)
    expect(screen.getByText('4.9')).toBeInTheDocument()
    expect(screen.getByText('A')).toBeInTheDocument()
  })

  it('formats batteryRemainingPct with 0 decimals', () => {
    useConnection.setState({
      telemetry: {
        ...useConnection.getState().telemetry!,
        batteryRemainingPct: 84.7,
      },
    })
    render(<ValueTile field="batteryRemainingPct" />)
    expect(screen.getByText('85')).toBeInTheDocument()
    expect(screen.getByText('%')).toBeInTheDocument()
  })

  it('formats lossPercent with 1 decimal', () => {
    useConnection.setState({
      stats: {
        rxPackets: 100,
        txPackets: 100,
        lostPackets: 2,
        lossPercent: 2.12,
        rxBytesPerSec: 2048,
        rejectedUnsigned: 0,
        rejectedBadSignature: 0,
        rejectedMavlink1: 0,
      },
    })
    render(<ValueTile field="lossPercent" />)
    expect(screen.getByText('2.1')).toBeInTheDocument()
    expect(screen.getByText('%')).toBeInTheDocument()
  })

  it('formats rxBytesPerSec as kB/s with 1 decimal', () => {
    useConnection.setState({
      stats: {
        rxPackets: 100,
        txPackets: 100,
        lostPackets: 0,
        lossPercent: 0,
        rxBytesPerSec: 5120, // 5 kB/s
        rejectedUnsigned: 0,
        rejectedBadSignature: 0,
        rejectedMavlink1: 0,
      },
    })
    render(<ValueTile field="rxBytesPerSec" />)
    expect(screen.getByText('5.0')).toBeInTheDocument()
    expect(screen.getByText('kB/s')).toBeInTheDocument()
  })

  it('does not render duplicate header when framed is true', () => {
    render(<ValueTile field="altRelM" framed />)
    // Label should not be inside the framed body
    expect(screen.queryByText(/Bağıl İrtifa|Relative Altitude/i)).not.toBeInTheDocument()
  })
})
