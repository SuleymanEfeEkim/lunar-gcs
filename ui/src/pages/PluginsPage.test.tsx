import { beforeEach, describe, expect, it, vi } from 'vitest'
import { fireEvent, render, screen, waitFor } from '@testing-library/react'
import { PluginsPage } from './PluginsPage'
import type { PluginDetail } from '@/lib/plugins'
import i18n from '@/i18n'

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
  Channel: vi.fn(),
}))

import { invoke } from '@tauri-apps/api/core'

const mockPlugins: PluginDetail[] = [
  {
    id: 'ornek-a',
    name: 'Örnek Eklenti A',
    version: '0.1.0',
    description: 'demo-source yeteneği sunan örnek eklenti',
    authors: ['LUNAR UAV'],
    capabilities: ['demo-source'],
    dependencies: [],
    dependents: ['ornek-b'],
    permissions: ['telemetry_read'],
    state: { type: 'ready' },
    enabled: true,
    path: '/path/to/plugins/ornek-a',
  },
  {
    id: 'ornek-b',
    name: 'Örnek Eklenti B',
    version: '0.1.0',
    description: 'demo-source yeteneğine bağımlı örnek eklenti',
    authors: ['LUNAR UAV'],
    capabilities: [],
    dependencies: ['ornek-a'],
    dependents: [],
    permissions: ['telemetry_read', 'vehicle_command'],
    state: { type: 'ready' },
    enabled: true,
    path: '/path/to/plugins/ornek-b',
  },
]

describe('PluginsPage', () => {
  beforeEach(async () => {
    vi.clearAllMocks()
    ;(window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {}
    await i18n.changeLanguage('tr')
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'plugins_list') {
        return mockPlugins
      }
      if (cmd === 'plugin_enable') {
        return ['ornek-b']
      }
      return null
    })
  })

  it('renders plugin list with badges and detail panel', async () => {
    render(<PluginsPage />)

    await waitFor(() => {
      expect(screen.getAllByText('Örnek Eklenti A')[0]).toBeInTheDocument()
      expect(screen.getAllByText('Örnek Eklenti B')[0]).toBeInTheDocument()
    })

    // Details panel for selected plugin (first one by default)
    expect(screen.getByText('demo-source yeteneği sunan örnek eklenti')).toBeInTheDocument()
    expect(screen.getByText('telemetry_read')).toBeInTheDocument()
  })

  it('switches detail panel when another plugin is clicked', async () => {
    render(<PluginsPage />)

    await waitFor(() => {
      expect(screen.getAllByText('Örnek Eklenti B')[0]).toBeInTheDocument()
    })

    fireEvent.click(screen.getAllByText('Örnek Eklenti B')[0])

    await waitFor(() => {
      expect(screen.getByText('demo-source yeteneğine bağımlı örnek eklenti')).toBeInTheDocument()
      expect(screen.getByText('vehicle_command')).toBeInTheDocument()
    })
  })

  it('warns with confirm dialog when disabling plugin with dependents', async () => {
    render(<PluginsPage />)

    await waitFor(() => {
      expect(screen.getAllByText('Örnek Eklenti A')[0]).toBeInTheDocument()
    })

    // Find disable buttons (Power icon button for ornek-a)
    const disableButtons = screen.getAllByTitle('Devre Dışı Bırak')
    fireEvent.click(disableButtons[0]) // click ornek-a toggle

    // Since ornek-a has dependent 'ornek-b', ConfirmDialog must open
    await waitFor(() => {
      expect(screen.getByText('Eklentiyi Devre Dışı Bırak')).toBeInTheDocument()
      expect(
        screen.getByText(/Bu eklentiyi kapatırsanız ona bağımlı olan şu eklentiler de etkilenecektir: ornek-b/),
      ).toBeInTheDocument()
    })

    // Confirm disable
    const confirmButtons = screen.getAllByRole('button', { name: 'Devre Dışı Bırak' })
    fireEvent.click(confirmButtons[confirmButtons.length - 1])

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith('plugin_enable', { id: 'ornek-a', enable: false })
    })
  })

  it('filters plugins list using search input', async () => {
    render(<PluginsPage />)

    await waitFor(() => {
      expect(screen.getAllByText('Örnek Eklenti A')[0]).toBeInTheDocument()
      expect(screen.getAllByText('Örnek Eklenti B')[0]).toBeInTheDocument()
    })

    const searchInput = screen.getByPlaceholderText('Eklenti ara…')
    fireEvent.change(searchInput, { target: { value: 'Eklenti B' } })

    expect(screen.queryByRole('heading', { level: 3, name: 'Örnek Eklenti A' })).not.toBeInTheDocument()
    expect(screen.getByRole('heading', { level: 3, name: 'Örnek Eklenti B' })).toBeInTheDocument()
  })
})
