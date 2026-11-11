import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { fireEvent, render, screen } from '@testing-library/react'
import { TopBar } from './TopBar'
import { useConnection } from '@/store/connection'
import { useParamsStore } from '@/store/params'
import { useLayout } from '@/store/layout'
import i18n from '@/i18n'

describe('TopBar Responsive Layout', () => {
  const originalInnerWidth = window.innerWidth

  beforeEach(async () => {
    await i18n.changeLanguage('tr')
    useConnection.setState(useConnection.getInitialState())
    useLayout.getState().setEditing(false)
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

  it('opens connection settings modal and closes on Esc', () => {
    useConnection.setState({
      status: 'idle',
      lastLink: null,
    })

    render(<TopBar />)

    const trigger = screen.getByTestId('connection-menu-trigger')
    fireEvent.click(trigger)

    expect(screen.queryByTestId('connection-reconnect-button')).not.toBeInTheDocument()
    const settingsBtn = screen.getByTestId('connection-settings-button')
    fireEvent.click(settingsBtn)

    expect(screen.getByTestId('connection-settings-modal')).toBeInTheDocument()

    // Esc closes modal
    fireEvent.keyDown(window, { key: 'Escape' })
    expect(screen.queryByTestId('connection-settings-modal')).not.toBeInTheDocument()
  })

  it('renders parameter pulling progress pill when parameters are downloading', () => {
    useParamsStore.setState({
      isPulling: true,
      pullStatus: { status: 'pulling', received: 150, total: 1434 },
    })

    render(<TopBar />)

    expect(screen.getByTestId('topbar-param-progress')).toBeInTheDocument()
    expect(screen.getByText(/Parametreler 150\/1434/)).toBeInTheDocument()

    // Clean up
    useParamsStore.setState({
      isPulling: false,
      pullStatus: { status: 'complete', total: 1434 },
    })
  })
})
