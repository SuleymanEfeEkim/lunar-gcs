import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { fireEvent, render, screen } from '@testing-library/react'
import { TopBar } from './TopBar'
import { useConnection } from '@/store/connection'
import i18n from '@/i18n'

describe('TopBar Responsive Layout', () => {
  const originalInnerWidth = window.innerWidth

  beforeEach(async () => {
    await i18n.changeLanguage('tr')
    useConnection.setState(useConnection.getInitialState())
  })

  afterEach(() => {
    window.innerWidth = originalInnerWidth
  })

  it('renders all labels and logo text when width is >= 1280 px', () => {
    window.innerWidth = 1440
    render(<TopBar />)

    expect(screen.getByText('LunarUAV')).toBeInTheDocument()
    expect(screen.getByText('Bağlantı')).toBeInTheDocument()
    expect(screen.getByText('Mod')).toBeInTheDocument()
    expect(screen.getByText('Arm')).toBeInTheDocument()
    expect(screen.getByText('Batarya')).toBeInTheDocument()
    expect(screen.getByText('GPS')).toBeInTheDocument()
    expect(screen.getByText('Link kalitesi')).toBeInTheDocument()
    expect(screen.getByText('Uyarılar')).toBeInTheDocument()
    expect(screen.queryByTestId('topbar-more-button')).not.toBeInTheDocument()
  })

  it('renders with window.innerWidth = 1000 mocked and hides labels (assert via title attributes present / label text absent)', () => {
    window.innerWidth = 1000
    render(<TopBar />)

    // Logo text hidden below 1100 px
    expect(screen.queryByText('LunarUAV')).not.toBeInTheDocument()

    // Labels hidden from visible text nodes
    expect(screen.queryByText('Bağlantı')).not.toBeInTheDocument()
    expect(screen.queryByText('Mod')).not.toBeInTheDocument()
    expect(screen.queryByText('Arm')).not.toBeInTheDocument()
    expect(screen.queryByText('Batarya')).not.toBeInTheDocument()
    expect(screen.queryByText('GPS')).not.toBeInTheDocument()

    // Values remain visible with an icon + title tooltip
    expect(screen.getByTitle('Bağlantı')).toBeInTheDocument()
    expect(screen.getByTitle('Mod')).toBeInTheDocument()
    expect(screen.getByTitle('Arm')).toBeInTheDocument()
    expect(screen.getByTitle('Batarya')).toBeInTheDocument()
    expect(screen.getByTitle('GPS')).toBeInTheDocument()

    // Link % and warnings are hidden into the "…" popover
    expect(screen.queryByText('Link kalitesi')).not.toBeInTheDocument()
    const moreBtn = screen.getByTestId('topbar-more-button')
    expect(moreBtn).toBeInTheDocument()

    // Clicking popover button displays hidden fields
    fireEvent.click(moreBtn)
    expect(screen.getByTestId('topbar-popover')).toBeInTheDocument()
    expect(screen.getByText('Link kalitesi')).toBeInTheDocument()
    expect(screen.getByText('Uyarılar')).toBeInTheDocument()
  })
})
