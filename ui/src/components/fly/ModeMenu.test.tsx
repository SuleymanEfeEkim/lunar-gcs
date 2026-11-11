import { describe, expect, it, vi } from 'vitest'
import { fireEvent, render, screen } from '@testing-library/react'
import { ModeMenu } from './ModeMenu'

const MODES = [
  { id: 0, name: 'STABILIZE' },
  { id: 4, name: 'GUIDED' },
  { id: 5, name: 'LOITER' },
  { id: 14, name: 'FLIP' },
]

describe('ModeMenu', () => {
  it('opens a themed menu with explanations and selects a mode', () => {
    const onSelect = vi.fn()
    render(<ModeMenu modes={MODES} current={4} currentName="GUIDED" disabled={false} onSelect={onSelect} />)
    fireEvent.click(screen.getByTestId('cmd-mode-select'))
    expect(screen.getByTestId('mode-menu')).toBeInTheDocument()
    expect(screen.getByText('Konumu ve irtifayı GPS ile tutar')).toBeInTheDocument()
    expect(screen.getByTestId('mode-option-4')).toHaveAttribute('aria-checked', 'true')
    fireEvent.click(screen.getByTestId('mode-option-5'))
    expect(onSelect).toHaveBeenCalledWith(5)
    expect(screen.queryByTestId('mode-menu')).not.toBeInTheDocument()
  })

  it('selecting the current mode sends nothing; disabled explains why', () => {
    const onSelect = vi.fn()
    const { rerender } = render(
      <ModeMenu modes={MODES} current={4} currentName="GUIDED" disabled={false} onSelect={onSelect} />,
    )
    fireEvent.click(screen.getByTestId('cmd-mode-select'))
    fireEvent.click(screen.getByTestId('mode-option-4'))
    expect(onSelect).not.toHaveBeenCalled()
    rerender(
      <ModeMenu modes={MODES} current={null} currentName="—" disabled disabledReason="Önce araca bağlanın" onSelect={onSelect} />,
    )
    expect(screen.getByTestId('cmd-mode-select')).toHaveAttribute('title', 'Önce araca bağlanın')
  })
})
