import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { fireEvent, render, screen } from '@testing-library/react'
import { TopBar } from './TopBar'
import { useConnection } from '@/store/connection'
import { useParamsStore } from '@/store/params'
import { useLayout } from '@/store/layout'
import i18n from '@/i18n'

const healthyTelemetry = {
  systemId: 1, armed: false, customMode: 4, modeName: 'GUIDED', heartbeatSignature: 'none' as const,
  rollDeg: 0, pitchDeg: 0, yawDeg: 0, lat: -35.36, lon: 149.16, altRelM: 0, headingDeg: 0,
  groundspeedMs: 0, climbMs: 0, gpsFix: '3D_FIX', satellites: 12, hdop: 0.7,
  batteryVoltageV: 12.4, batteryCurrentA: 1, batteryRemainingPct: 90,
  homeLat: null, homeLon: null, homeAltM: null, ekfVarianceMax: 0.1, ekfFlags: 1 | 2 | 16,
}

describe('TopBar instruments (DESIGN.md §5/§6)', () => {
  beforeEach(async () => {
    await i18n.changeLanguage('tr')
    useConnection.setState(useConnection.getInitialState())
    useParamsStore.setState({ params: [] })
  })

  it('not connected: red badge, values are dashes', () => {
    render(<TopBar />)
    expect(screen.getByTestId('connection-state-badge')).toHaveAttribute('data-tone', 'danger')
    expect(screen.getByTestId('topbar-battery')).toHaveAttribute('data-level', 'unknown')
  })

  it('unsigned connected link is amber "korumasız", never green', () => {
    useConnection.setState({ status: 'connected', signing: false, telemetry: healthyTelemetry, telemetryAt: Date.now() })
    render(<TopBar />)
    const badge = screen.getByTestId('connection-state-badge')
    expect(badge).toHaveAttribute('data-tone', 'warn')
    expect(badge).toHaveTextContent('korumasız')
  })

  it('6 % battery is critical and moves to the front', () => {
    useConnection.setState({
      status: 'connected',
      signing: true,
      telemetry: { ...healthyTelemetry, batteryVoltageV: 10.4, batteryRemainingPct: 6 },
      telemetryAt: Date.now(),
    })
    render(<TopBar />)
    const cell = screen.getByTestId('topbar-battery')
    expect(cell).toHaveAttribute('data-level', 'crit')
    expect(cell).toHaveTextContent('6 %')
    const first = screen.getByTestId('topbar-cells').firstElementChild
    expect(first).toBe(cell)
  })

  it('stale telemetry (>3 s) shows dashes instead of the last value', () => {
    useConnection.setState({ status: 'connected', telemetry: healthyTelemetry, telemetryAt: Date.now() - 10_000 })
    render(<TopBar />)
    expect(screen.getByTestId('topbar-battery')).toHaveAttribute('data-level', 'unknown')
    expect(screen.getByTestId('topbar-mode')).toHaveTextContent('—')
  })
})
describe('TopBar LayoutMenu (Pencil Button)', () => {
  beforeEach(async () => {
    await i18n.changeLanguage('tr')
    useLayout.getState().setEditing(false)
  })

  afterEach(() => {
    useLayout.getState().setEditing(false)
  })

  it('pencil only visible on fly tab', () => {
    const { unmount } = render(<TopBar activeTab="plan" />)
    expect(screen.queryByLabelText('Düzeni düzenle')).not.toBeInTheDocument()
    unmount()

    const { unmount: unmountUndefined } = render(<TopBar />)
    expect(screen.queryByLabelText('Düzeni düzenle')).not.toBeInTheDocument()
    unmountUndefined()

    render(<TopBar activeTab="fly" />)
    expect(screen.getByLabelText('Düzeni düzenle')).toBeInTheDocument()
  })

  it('toggles edit mode and shows editing pill and handles Esc', () => {
    render(<TopBar activeTab="fly" />)

    const pencilBtn = screen.getByLabelText('Düzeni düzenle')
    expect(pencilBtn).toHaveAttribute('aria-pressed', 'false')
    expect(screen.queryByTestId('layout-editing-pill')).not.toBeInTheDocument()

    // Open popover
    fireEvent.click(pencilBtn)
    expect(screen.getByTestId('layout-menu-popover')).toBeInTheDocument()

    // Toggle edit mode
    const toggleBtn = screen.getByTestId('layout-toggle-edit-button')
    fireEvent.click(toggleBtn)

    expect(useLayout.getState().isEditing).toBe(true)
    expect(pencilBtn).toHaveAttribute('aria-pressed', 'true')
    expect(screen.getByTestId('layout-editing-pill')).toBeInTheDocument()

    // Esc closes popover
    fireEvent.keyDown(window, { key: 'Escape' })
    expect(screen.queryByTestId('layout-menu-popover')).not.toBeInTheDocument()
    expect(useLayout.getState().isEditing).toBe(true)

    // Second Esc exits edit mode
    fireEvent.keyDown(window, { key: 'Escape' })
    expect(useLayout.getState().isEditing).toBe(false)
    expect(pencilBtn).toHaveAttribute('aria-pressed', 'false')
    expect(screen.queryByTestId('layout-editing-pill')).not.toBeInTheDocument()
  })
})

describe('TopBar ConnectionMenu', () => {
  beforeEach(async () => {
    await i18n.changeLanguage('tr')
    useConnection.setState(useConnection.getInitialState())
  })

  afterEach(() => {
    useConnection.setState(useConnection.getInitialState())
  })

  it('connection menu shows disconnect when connected', () => {
    useConnection.setState({
      status: 'connected',
      link: 'udp:0.0.0.0:14550',
      stats: {
        rxPackets: 100,
        txPackets: 50,
        lostPackets: 2,
        lossPercent: 2.0,
        rxBytesPerSec: 1500,
        rejectedUnsigned: 0,
        rejectedBadSignature: 0,
        rejectedMavlink1: 0,
      },
    })

    render(<TopBar />)

    const trigger = screen.getByTestId('connection-menu-trigger')
    fireEvent.click(trigger)

    expect(screen.getByTestId('connection-menu-popover')).toBeInTheDocument()
    expect(screen.getByTestId('connection-disconnect-button')).toBeInTheDocument()
    expect(screen.queryByTestId('connection-reconnect-button')).not.toBeInTheDocument()
  })

  it('connection menu shows reconnect when idle with a last link', () => {
    useConnection.setState({
      status: 'idle',
      lastLink: 'udp:0.0.0.0:14550',
      lastKeyName: null,
    })

    render(<TopBar />)

    const trigger = screen.getByTestId('connection-menu-trigger')
    fireEvent.click(trigger)

    expect(screen.getByTestId('connection-menu-popover')).toBeInTheDocument()
    expect(screen.getByTestId('connection-reconnect-button')).toBeInTheDocument()
    expect(screen.queryByTestId('connection-disconnect-button')).not.toBeInTheDocument()
  })

  it('connection menu opens and closes on Esc, modal is removed', () => {
    useConnection.setState({
      status: 'idle',
      lastLink: null,
    })

    render(<TopBar />)

    const trigger = screen.getByTestId('connection-menu-trigger')
    fireEvent.click(trigger)

    expect(screen.getByTestId('connection-menu-popover')).toBeInTheDocument()
    // "Bağlantı ayarları" modal is removed per 017
    expect(screen.queryByTestId('connection-settings-button')).not.toBeInTheDocument()

    // Esc closes popover
    fireEvent.keyDown(window, { key: 'Escape' })
    expect(screen.queryByTestId('connection-menu-popover')).not.toBeInTheDocument()
  })

  it('renders parameter pulling progress pill when parameters are downloading', () => {
    useParamsStore.setState({
      isPulling: true,
      pullStatus: { status: 'pulling', received: 150, total: 1434 },
    })

    render(<TopBar />)

    expect(screen.getByTestId('topbar-param-progress')).toBeInTheDocument()
    expect(screen.getByText(/Parametreler 10 %/)).toBeInTheDocument()

    // Clean up
    useParamsStore.setState({
      isPulling: false,
      pullStatus: { status: 'complete', total: 1434 },
    })
  })
})
