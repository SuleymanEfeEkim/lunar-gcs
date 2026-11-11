import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { fireEvent, render, screen, waitFor } from '@testing-library/react'
import i18n from '@/i18n'
import { useConnection } from '@/store/connection'
import { useSettingsStore, DEFAULT_PROFILES } from '@/store/settings'
import { useToastStore } from '@/lib/toast'
import { ConnectionBar } from './ConnectionBar'

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
  Channel: class MockChannel {
    onmessage = null
  },
}))

import { invoke } from '@tauri-apps/api/core'

const mockPorts = [
  {
    name: 'COM5',
    autopilot: 'CubePilot',
    product: 'CubePilot',
    kind: 'autopilot' as const,
    label: 'COM5 — CubePilot (USB)',
  },
  {
    name: 'COM7',
    autopilot: null,
    product: 'FTDI USB Serial',
    kind: 'radio' as const,
    label: 'COM7 — Telemetri radyosu (USB-seri)',
  },
  {
    name: 'COM9',
    autopilot: null,
    product: 'Standard Serial over Bluetooth',
    kind: 'bluetooth' as const,
    label: 'COM9 — Bluetooth',
  },
  {
    name: 'COM3',
    autopilot: null,
    product: 'ST-Link V2',
    kind: 'other' as const,
    label: 'COM3 — ST-Link V2',
  },
]

describe('ConnectionBar (Mission Planner style)', () => {
  const originalInnerWidth = window.innerWidth

  beforeEach(async () => {
    vi.clearAllMocks()
    localStorage.clear()
    ;(window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {}
    await i18n.changeLanguage('tr')
    useToastStore.getState().clear()
    useConnection.setState(useConnection.getInitialState())
    useSettingsStore.setState({
      profiles: [...DEFAULT_PROFILES],
    })

    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'list_serial_ports') {
        return mockPorts
      }
      if (cmd === 'list_signing_keys') {
        return [{ name: 'test-key', fingerprint: 'a1b2c3d4' }]
      }
      if (cmd === 'connect') {
        return undefined
      }
      if (cmd === 'disconnect') {
        return undefined
      }
      return null
    })
  })

  afterEach(() => {
    window.innerWidth = originalInnerWidth
    useConnection.setState(useConnection.getInitialState())
  })

  it('port list renders friendly labels for all classified ports', async () => {
    window.innerWidth = 1440
    render(<ConnectionBar />)

    await waitFor(() => {
      expect(screen.getByText('COM5 — CubePilot (USB)')).toBeInTheDocument()
    })

    expect(screen.getByText('COM7 — Telemetri radyosu (USB-seri)')).toBeInTheDocument()
    expect(screen.getByText('COM9 — Bluetooth')).toBeInTheDocument()
    expect(screen.getByText('COM3 — ST-Link V2')).toBeInTheDocument()
  })

  it('selecting TCP shows the address field with default 127.0.0.1:5760', async () => {
    window.innerWidth = 1440
    render(<ConnectionBar />)

    const portSelect = screen.getByTestId('port-select')
    fireEvent.change(portSelect, { target: { value: 'tcp' } })

    // Baud dropdown should be gone, address input should appear
    expect(screen.queryByTestId('baud-select')).not.toBeInTheDocument()
    const addressInput = screen.getByTestId('address-input') as HTMLInputElement
    expect(addressInput).toBeInTheDocument()
    expect(addressInput.value).toBe('127.0.0.1:5760')
  })

  it('baud default switches to 57600 for a radio', async () => {
    window.innerWidth = 1440
    render(<ConnectionBar />)

    await waitFor(() => {
      expect(screen.getByText('COM7 — Telemetri radyosu (USB-seri)')).toBeInTheDocument()
    })

    const portSelect = screen.getByTestId('port-select')

    // Select COM7 (radio)
    fireEvent.change(portSelect, { target: { value: 'COM7' } })

    const baudSelect = screen.getByTestId('baud-select') as HTMLSelectElement
    expect(baudSelect.value).toBe('57600')

    // Select COM5 (autopilot) -> defaults to 115200
    fireEvent.change(portSelect, { target: { value: 'COM5' } })
    expect(baudSelect.value).toBe('115200')
  })

  it('Bağlan calls connect with right link strings: serial, udp, udpout, tcp', async () => {
    window.innerWidth = 1440
    const connectSpy = vi.spyOn(useConnection.getState(), 'connect')

    render(<ConnectionBar />)
    await waitFor(() => {
      expect(screen.getByText('COM5 — CubePilot (USB)')).toBeInTheDocument()
    })

    const portSelect = screen.getByTestId('port-select')
    const connectBtn = screen.getByTestId('connection-bar-connect-button')

    // 1. serial:COM5:115200
    fireEvent.change(portSelect, { target: { value: 'COM5' } })
    fireEvent.click(connectBtn)
    expect(connectSpy).toHaveBeenLastCalledWith('serial:COM5:115200', null)
    useConnection.setState({ status: 'idle' })

    // 2. udp:0.0.0.0:14550
    fireEvent.change(portSelect, { target: { value: 'udp' } })
    fireEvent.click(connectBtn)
    expect(connectSpy).toHaveBeenLastCalledWith('udp:0.0.0.0:14550', null)
    useConnection.setState({ status: 'idle' })

    // 3. udpout:192.168.4.1:14550
    fireEvent.change(portSelect, { target: { value: 'udpout' } })
    fireEvent.click(connectBtn)
    expect(connectSpy).toHaveBeenLastCalledWith('udpout:192.168.4.1:14550', null)
    useConnection.setState({ status: 'idle' })

    // 4. tcp:127.0.0.1:5760
    fireEvent.change(portSelect, { target: { value: 'tcp' } })
    fireEvent.click(connectBtn)
    expect(connectSpy).toHaveBeenLastCalledWith('tcp:127.0.0.1:5760', null)
  })

  it('OTOMATİK with no autopilot/radio shows the toast', async () => {
    window.innerWidth = 1440
    // Mock no ports available
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'list_serial_ports') return []
      if (cmd === 'list_signing_keys') return []
      return null
    })

    const connectSpy = vi.spyOn(useConnection.getState(), 'connect')
    render(<ConnectionBar />)

    const portSelect = screen.getByTestId('port-select')
    fireEvent.change(portSelect, { target: { value: 'auto' } })

    const connectBtn = screen.getByTestId('connection-bar-connect-button')
    fireEvent.click(connectBtn)

    // Should NOT call connect
    expect(connectSpy).not.toHaveBeenCalled()

    // Should show Turkish toast
    await waitFor(() => {
      expect(screen.getByText('Araç bulunamadı')).toBeInTheDocument()
    })
  })

  it('collapsed layout below 1200 px hides inline baud/address into a popover', async () => {
    window.innerWidth = 1000
    render(<ConnectionBar />)

    await waitFor(() => {
      expect(screen.getByTestId('port-select')).toBeInTheDocument()
    })

    // Inline baud-select is NOT directly in document
    expect(screen.queryByTestId('baud-select')).not.toBeInTheDocument()

    // Collapsed config trigger is present
    const trigger = screen.getByTestId('connection-collapsed-config-trigger')
    expect(trigger).toBeInTheDocument()

    // Clicking trigger opens popover
    fireEvent.click(trigger)
    expect(screen.getByTestId('connection-config-popover')).toBeInTheDocument()
    expect(screen.getByTestId('baud-select')).toBeInTheDocument()
  })

  it('shows signing toggle button when keys exist and passes key when toggled on', async () => {
    window.innerWidth = 1440
    const connectSpy = vi.spyOn(useConnection.getState(), 'connect')

    render(<ConnectionBar />)
    await waitFor(() => {
      expect(screen.getByTestId('signing-lock-toggle')).toBeInTheDocument()
    })

    const lockToggle = screen.getByTestId('signing-lock-toggle')
    // Click toggle to enable signing
    fireEvent.click(lockToggle)

    const portSelect = screen.getByTestId('port-select')
    fireEvent.change(portSelect, { target: { value: 'COM5' } })

    const connectBtn = screen.getByTestId('connection-bar-connect-button')
    fireEvent.click(connectBtn)

    expect(connectSpy).toHaveBeenCalledWith('serial:COM5:115200', 'test-key')
  })

  it('renders connected state with link summary and a confirmed disconnect', () => {
    useConnection.setState({
      status: 'connected',
      link: 'serial:COM5:115200',
      signing: true,
      vehicle: {
        systemId: 1,
        vehicleType: 'ArduCopter',
        autopilot: 'ArduPilot',
      },
    })

    render(<ConnectionBar />)

    expect(screen.getByTestId('connection-bar-connected')).toBeInTheDocument()
    const badge = screen.getByTestId('connected-badge')
    expect(badge).toHaveAttribute('title', 'ArduCopter · SysID 1')
    expect(screen.getByText('COM5 · 115200')).toBeInTheDocument()
    // Signing state lives in the single connection badge (DESIGN.md §6), not here.
    const disconnectBtn = screen.getByTestId('connection-bar-disconnect-button')
    // Disconnect asks first (DESIGN.md §8).
    fireEvent.click(disconnectBtn)
    expect(screen.getByText('Bağlantı kesilsin mi?')).toBeInTheDocument()
  })

  it('renders waiting state with elapsed seconds and cancel button', () => {
    useConnection.setState({
      status: 'waiting',
      link: 'serial:COM5:115200',
    })

    render(<ConnectionBar />)

    expect(screen.getByTestId('connection-bar-waiting')).toBeInTheDocument()
    expect(screen.getByText(/Araç bekleniyor…/)).toBeInTheDocument()
    expect(screen.getByTestId('connection-bar-cancel-button')).toBeInTheDocument()
  })
})
