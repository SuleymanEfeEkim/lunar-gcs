import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { confirmSlide } from '@/test/slide'
import { act, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { FirmwareStep } from './FirmwareStep'
import { useConnection } from '@/store/connection'
import i18n from '@/i18n'

vi.mock('@tauri-apps/api/core', () => {
  return {
    invoke: vi.fn(),
    Channel: class MockChannel {
      onmessage = vi.fn()
    },
  }
})

import { invoke } from '@tauri-apps/api/core'

describe('FirmwareStep Component', () => {
  beforeEach(async () => {
    await i18n.changeLanguage('tr')
    vi.clearAllMocks()
    ;(window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {}

    // Default mock invoke behavior
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'firmware_detect_board') {
        return {
          boardId: 9,
          name: 'CubeOrange',
          port: 'COM4',
          isBootloader: false,
        }
      }
      if (cmd === 'firmware_list') {
        return [
          {
            version: '4.5.1',
            releaseType: 'official',
            url: 'https://firmware.ardupilot.org/Copter/stable/CubeOrange/arducopter.apj',
            gitSha: 'abcdef12',
            boardId: 9,
            platform: 'CubeOrange',
          },
          {
            version: '4.6.0-beta1',
            releaseType: 'beta',
            url: 'https://firmware.ardupilot.org/Copter/beta/CubeOrange/arducopter.apj',
            gitSha: '12345678',
            boardId: 9,
            platform: 'CubeOrange',
          },
          {
            version: '4.7.0-dev',
            releaseType: 'dev',
            url: 'https://firmware.ardupilot.org/Copter/latest/CubeOrange/arducopter.apj',
            gitSha: '99887766',
            boardId: 9,
            platform: 'CubeOrange',
          },
        ]
      }
      return undefined
    })

    useConnection.setState({
      status: 'connected',
      link: 'serial:COM4:115200',
    })
  })

  afterEach(() => {
    vi.clearAllMocks()
  })

  it('renders header, propeller warning and hardware pending note', async () => {
    render(<FirmwareStep />)

    // Heading
    expect(screen.getByRole('heading', { level: 3, name: /Firmware Yükleme/i })).toBeInTheDocument()

    // Propeller warning
    expect(screen.getByText(/Pervaneleri çıkarın ve bataryayı ayırın/i)).toBeInTheDocument()

    // Hardware pending note
    expect(
      screen.getByText(/Donanım bekliyor — gerçek kartta henüz denenmedi/i)
    ).toBeInTheDocument()

    // Wait for board detection to populate
    await waitFor(() => {
      expect(screen.getByText('CubeOrange')).toBeInTheDocument()
      expect(screen.getByText('ID: 9')).toBeInTheDocument()
      expect(screen.getByText('Port: COM4')).toBeInTheDocument()
    })
  })

  it('shows releases from manifest and allows selecting official, beta, dev', async () => {
    render(<FirmwareStep />)

    await waitFor(() => {
      expect(screen.getByText('v4.5.1')).toBeInTheDocument()
      expect(screen.getByText('v4.6.0-beta1')).toBeInTheDocument()
      expect(screen.getByText('v4.7.0-dev')).toBeInTheDocument()
    })

    // Click Beta card
    const betaCard = screen.getByText('Beta').closest('button')
    expect(betaCard).toBeInTheDocument()
    fireEvent.click(betaCard!)

    // Click Dev card
    const devCard = screen.getByText('En Son (Dev)').closest('button')
    expect(devCard).toBeInTheDocument()
    fireEvent.click(devCard!)
  })

  it('supports selecting custom .apj file and typing path', async () => {
    render(<FirmwareStep />)

    const customBtn = screen.getByRole('button', { name: /Dosyadan yükle \(\.apj\)/i })
    fireEvent.click(customBtn)

    const input = screen.getByPlaceholderText(/\/yol\/firmware\.apj/i)
    expect(input).toBeInTheDocument()

    fireEvent.change(input, { target: { value: 'C:\\custom_firmware.apj' } })
    expect(input).toHaveValue('C:\\custom_firmware.apj')
  })

  it('warns when connected over UDP/TCP instead of USB cable', async () => {
    useConnection.setState({
      status: 'connected',
      link: 'udp:0.0.0.0:14550',
    })

    render(<FirmwareStep />)

    expect(
      screen.getByText('Firmware yüklemek için kartı USB kablo ile bağlayın')
    ).toBeInTheDocument()

    // Flash button should be disabled when non-USB
    const flashBtn = screen.getByRole('button', { name: /Firmware Yükle/i })
    expect(flashBtn).toBeDisabled()
  })

  it('triggers confirm dialog with slide to confirm and starts flash workflow', async () => {
    render(<FirmwareStep />)

    await waitFor(() => {
      expect(screen.getByText('CubeOrange')).toBeInTheDocument()
      expect(screen.getByText('v4.5.1')).toBeInTheDocument()
    })

    const flashBtn = screen.getByRole('button', { name: /Firmware Yükle/i })
    expect(flashBtn).toBeEnabled()

    // Click flash -> open ConfirmDialog
    fireEvent.click(flashBtn)
    expect(screen.getByRole('dialog')).toBeInTheDocument()
    expect(screen.getByText('Firmware Yükleme Onayı')).toBeInTheDocument()

    // Slide to confirm
    const slider = screen.getByTestId('slide-to-confirm')
    await confirmSlide(slider)

    await act(async () => {
      await Promise.resolve()
    })

    // Dialog should be closed, flash should have invoked firmware_flash
    expect(invoke).toHaveBeenCalledWith('firmware_flash', expect.any(Object))
  })
})
