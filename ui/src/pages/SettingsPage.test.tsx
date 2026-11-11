import { beforeEach, describe, expect, it, vi } from 'vitest'
import { fireEvent, render, screen, waitFor } from '@testing-library/react'
import { SettingsPage } from './SettingsPage'
import { useSettingsStore, DEFAULT_PROFILES } from '@/store/settings'
import { useConnection } from '@/store/connection'
import i18n from '@/i18n'

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
  Channel: vi.fn(),
}))

import { invoke } from '@tauri-apps/api/core'

describe('SettingsPage', () => {
  beforeEach(async () => {
    vi.clearAllMocks()
    ;(window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {}
    await i18n.changeLanguage('tr')
    useSettingsStore.setState({
      altUnit: 'm',
      speedUnit: 'm/s',
      profiles: [...DEFAULT_PROFILES],
      defaultLayer: 'satellite',
      followVehicleDefault: true,
    })
    useConnection.setState({
      allowBlockedArm: false,
    })

    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'app_info') {
        return { app_version: '0.1.0-test', core_version: '0.1.0-core' }
      }
      if (cmd === 'list_signing_keys') {
        return [
          { name: 'sitl-key', fingerprint: 'a1b2c3d4' },
          { name: 'field-key', fingerprint: 'e5f6g7h8' },
        ]
      }
      if (cmd === 'create_signing_key') {
        return { name: 'new-key', fingerprint: '11223344' }
      }
      if (cmd === 'delete_signing_key') {
        return undefined
      }
      return null
    })
  })

  it('renders all settings navigation tabs', () => {
    render(<SettingsPage />)
    expect(screen.getByRole('button', { name: 'Genel' })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Bağlantı Profilleri' })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'İmza Anahtarları' })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Harita' })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Geliştirici' })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Hakkında' })).toBeInTheDocument()
  })

  it('updates unit preferences in store from General tab', () => {
    render(<SettingsPage />)

    const altSelect = screen.getByLabelText('İrtifa Birimi') as HTMLSelectElement
    fireEvent.change(altSelect, { target: { value: 'ft' } })
    expect(useSettingsStore.getState().altUnit).toBe('ft')

    const speedSelect = screen.getByLabelText('Hız Birimi') as HTMLSelectElement
    fireEvent.change(speedSelect, { target: { value: 'km/h' } })
    expect(useSettingsStore.getState().speedUnit).toBe('km/h')
  })

  it('manages connection profiles in Profiles tab', async () => {
    render(<SettingsPage />)

    fireEvent.click(screen.getByText('Bağlantı Profilleri'))
    expect(screen.getByText('SITL (UDP)')).toBeInTheDocument()
    expect(screen.getByText('SITL (TCP)')).toBeInTheDocument()

    // Click Add New Profile
    fireEvent.click(screen.getByText('Yeni Profil Ekle'))
    const nameInput = screen.getByLabelText('Profil Adı')
    const addrInput = screen.getByLabelText('Bağlantı Adresi')

    fireEvent.change(nameInput, { target: { value: 'Test Radio' } })
    fireEvent.change(addrInput, { target: { value: 'serial:COM3:57600' } })

    fireEvent.click(screen.getByText('Profili Kaydet'))

    await waitFor(() => {
      expect(screen.getByText('Test Radio')).toBeInTheDocument()
    })
    expect(useSettingsStore.getState().profiles.some((p) => p.name === 'Test Radio')).toBe(true)
  })

  it('lists and creates signing keys in Keys tab', async () => {
    render(<SettingsPage />)

    fireEvent.click(screen.getByText('İmza Anahtarları'))

    await waitFor(() => {
      expect(screen.getByText('sitl-key')).toBeInTheDocument()
      expect(screen.getByText('field-key')).toBeInTheDocument()
    })

    // Open create form
    fireEvent.click(screen.getByText('Yeni Anahtar Oluştur'))
    const nameInput = screen.getByLabelText('Anahtar Adı')
    fireEvent.change(nameInput, { target: { value: 'new-key' } })

    fireEvent.click(screen.getByRole('button', { name: 'Yeni Anahtar Oluştur' }))

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith('create_signing_key', expect.objectContaining({ name: 'new-key' }))
    })
  })

  it('updates map settings in Map tab', () => {
    render(<SettingsPage />)

    fireEvent.click(screen.getByText('Harita'))

    const layerSelect = screen.getByLabelText('Varsayılan Harita Katmanı') as HTMLSelectElement
    fireEvent.change(layerSelect, { target: { value: 'street' } })
    expect(useSettingsStore.getState().defaultLayer).toBe('street')

    const followToggle = screen.getByLabelText('Aracı Otomatik Takip Et') as HTMLInputElement
    fireEvent.click(followToggle)
    expect(useSettingsStore.getState().followVehicleDefault).toBe(false)
  })

  it('updates allowBlockedArm developer override in Developer tab', () => {
    render(<SettingsPage />)

    fireEvent.click(screen.getByText('Geliştirici'))

    const toggle = screen.getByTestId('allow-blocked-arm-toggle') as HTMLInputElement
    expect(toggle.checked).toBe(false)

    fireEvent.click(toggle)
    expect(useConnection.getState().allowBlockedArm).toBe(true)
  })

  it('displays app and core version in About tab', async () => {
    render(<SettingsPage />)

    fireEvent.click(screen.getByText('Hakkında'))

    await waitFor(() => {
      expect(screen.getByText('0.1.0-test')).toBeInTheDocument()
      expect(screen.getByText('0.1.0-core')).toBeInTheDocument()
    })
  })
})
