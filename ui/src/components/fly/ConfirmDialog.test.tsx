import { beforeEach, describe, expect, it, vi } from 'vitest'
import { fireEvent, render, screen, act } from '@testing-library/react'
import { ConfirmDialog } from './ConfirmDialog'
import i18n from '@/i18n'

describe('ConfirmDialog', () => {
  beforeEach(async () => {
    await i18n.changeLanguage('tr')
    vi.clearAllMocks()
  })

  it('renders nothing when open is false', () => {
    render(
      <ConfirmDialog
        open={false}
        onClose={vi.fn()}
        onConfirm={vi.fn()}
        title="Test Title"
        consequence="Test consequence"
      />,
    )
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
  })

  it('renders title, consequence, and propeller warning when open', () => {
    render(
      <ConfirmDialog
        open={true}
        onClose={vi.fn()}
        onConfirm={vi.fn()}
        title="Aracı Arm Et"
        consequence="Motorlar dönmeye başlayacak"
        propellerWarning={true}
      />,
    )
    expect(screen.getByRole('dialog')).toBeInTheDocument()
    expect(screen.getByRole('heading', { name: 'Aracı Arm Et' })).toBeInTheDocument()
    expect(screen.getByText('Motorlar dönmeye başlayacak')).toBeInTheDocument()
    expect(screen.getByTestId('propeller-warning')).toBeInTheDocument()
    expect(
      screen.getByText('Pervanelerin çevresinde kimse olmadığından emin olun'),
    ).toBeInTheDocument()
  })

  it('shows blockers and disables slider when blocked and no override', () => {
    render(
      <ConfirmDialog
        open={true}
        onClose={vi.fn()}
        onConfirm={vi.fn()}
        title="Aracı Arm Et"
        consequence="Motorlar dönmeye başlayacak"
        blockers={['İmzasız bağlantı']}
        allowBlockedOverride={false}
      />,
    )
    expect(screen.getByTestId('arm-blockers-list')).toBeInTheDocument()
    expect(screen.getByText('İmzasız bağlantı')).toBeInTheDocument()
    const slider = screen.getByTestId('slide-to-confirm')
    expect(slider).toBeDisabled()
  })

  it('enables slider when blockers exist but allowBlockedOverride is true', () => {
    const onConfirm = vi.fn()
    render(
      <ConfirmDialog
        open={true}
        onClose={vi.fn()}
        onConfirm={onConfirm}
        title="Aracı Arm Et"
        consequence="Motorlar dönmeye başlayacak"
        blockers={['İmzasız bağlantı']}
        allowBlockedOverride={true}
      />,
    )
    expect(screen.getByTestId('arm-blockers-list')).toBeInTheDocument()
    const slider = screen.getByTestId('slide-to-confirm')
    expect(slider).not.toBeDisabled()

    fireEvent.change(slider, { target: { value: '100' } })
    expect(onConfirm).toHaveBeenCalled()
  })

  it('calls onClose on Escape key', () => {
    const onClose = vi.fn()
    render(
      <ConfirmDialog
        open={true}
        onClose={onClose}
        onConfirm={vi.fn()}
        title="Kalkış Yap"
        consequence="10 metreye kalkış"
      />,
    )
    fireEvent.keyDown(window, { key: 'Escape' })
    expect(onClose).toHaveBeenCalled()
  })

  it('holding Enter key triggers confirmation after 1s', () => {
    vi.useFakeTimers()
    const onConfirm = vi.fn()
    render(
      <ConfirmDialog
        open={true}
        onClose={vi.fn()}
        onConfirm={onConfirm}
        title="Kalkış Yap"
        consequence="10 metreye kalkış"
      />,
    )

    fireEvent.keyDown(window, { key: 'Enter' })
    act(() => {
      vi.advanceTimersByTime(1100)
    })
    expect(onConfirm).toHaveBeenCalled()
    vi.useRealTimers()
  })
})
