import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { fireEvent, render, screen } from '@testing-library/react'
import i18n from '@/i18n'
import tr from '@/i18n/locales/tr.json'
import { useConnection } from '@/store/connection'
import { createLayoutStore, useLayout, STORAGE_KEY } from '@/store/layout'
import { WidgetLayer } from './WidgetLayer'
import { ValueTile } from './ValueTile'

describe('Widget system', () => {
  beforeEach(async () => {
    await i18n.changeLanguage('tr')
    window.localStorage.clear()
    useConnection.setState(useConnection.getInitialState())
    useLayout.getState().resetToDefault('default')
    useLayout.getState().setProfile('default')
    useLayout.getState().setEditing(false)
  })

  afterEach(() => {
    window.localStorage.clear()
    useConnection.setState(useConnection.getInitialState())
    useLayout.getState().resetToDefault('default')
    useLayout.getState().setEditing(false)
  })

  it('default layout renders 4 value tiles + security + link + statusText titles', () => {
    render(<WidgetLayer />)

    expect(screen.getByText(tr.widgets.fields.altRelM)).toBeInTheDocument()
    expect(screen.getByText(tr.widgets.fields.groundspeedMs)).toBeInTheDocument()
    expect(screen.getByText(tr.widgets.fields.satellites)).toBeInTheDocument()
    expect(screen.getByText(tr.widgets.fields.batteryRemainingPct)).toBeInTheDocument()

    expect(screen.getByText(tr.security.title)).toBeInTheDocument()
    expect(screen.getByText(tr.link.title)).toBeInTheDocument()
    expect(screen.getByText(tr.statustext.title)).toBeInTheDocument()
  })

  it('edit mode shows the catalog and adding a valueTile increases tile count', () => {
    useLayout.getState().setEditing(true)
    render(<WidgetLayer />)

    const catalog = screen.getByRole('dialog', { name: tr.widgets.catalog.title })
    expect(catalog).toBeInTheDocument()

    const initialTiles = screen.getAllByLabelText('Değer Kutucuğu Alanı')
    expect(initialTiles).toHaveLength(4)

    const addButtons = screen.getAllByRole('button', { name: tr.widgets.catalog.add })
    fireEvent.click(addButtons[0])

    const updatedTiles = screen.getAllByLabelText('Değer Kutucuğu Alanı')
    expect(updatedTiles).toHaveLength(5)
  })

  it('removing a widget hides it', () => {
    useLayout.getState().setEditing(true)
    render(<WidgetLayer />)

    const catalog = screen.getByRole('dialog', { name: tr.widgets.catalog.title })
    expect(catalog).toBeInTheDocument()

    const initialTiles = screen.getAllByLabelText('Değer Kutucuğu Alanı')
    expect(initialTiles).toHaveLength(4)

    const removeButtons = screen.getAllByRole('button', { name: tr.widgets.remove })
    expect(removeButtons.length).toBeGreaterThan(0)
    fireEvent.click(removeButtons[0])

    const updatedTiles = screen.getAllByLabelText('Değer Kutucuğu Alanı')
    expect(updatedTiles).toHaveLength(3)
  })

  it('a valueTile shows "—" for null and "42.3" for altRelM 42.3', () => {
    useConnection.setState({
      telemetry: {
        systemId: 1,
        armed: false,
        customMode: null,
        modeName: null,
        heartbeatSignature: null,
        rollDeg: null,
        pitchDeg: null,
        yawDeg: null,
        lat: null,
        lon: null,
        altRelM: null,
        headingDeg: null,
        groundspeedMs: null,
        climbMs: null,
        gpsFix: null,
        satellites: null,
        hdop: null,
        batteryVoltageV: null,
        batteryCurrentA: null,
        batteryRemainingPct: null,
        homeLat: null,
        homeLon: null,
        homeAltM: null,
      },
    })

    const { unmount } = render(<ValueTile field="altRelM" />)
    expect(screen.getByText('—')).toBeInTheDocument()
    unmount()

    useConnection.setState({
      telemetry: {
        systemId: 1,
        armed: false,
        customMode: null,
        modeName: null,
        heartbeatSignature: null,
        rollDeg: null,
        pitchDeg: null,
        yawDeg: null,
        lat: 41.0,
        lon: 28.0,
        altRelM: 42.3,
        headingDeg: null,
        groundspeedMs: null,
        climbMs: null,
        gpsFix: null,
        satellites: null,
        hdop: null,
        batteryVoltageV: null,
        batteryCurrentA: null,
        batteryRemainingPct: null,
        homeLat: null,
        homeLon: null,
        homeAltM: null,
      },
    })

    render(<ValueTile field="altRelM" />)
    expect(screen.getByText('42.3')).toBeInTheDocument()
  })

  it('layout persists: after add, a new store instance reading localStorage has the widget', () => {
    window.localStorage.clear()
    const store1 = createLayoutStore()
    const initialCount = store1.getState().profiles.default.length

    store1.getState().addWidget('valueTile')
    expect(store1.getState().profiles.default.length).toBe(initialCount + 1)

    const raw = window.localStorage.getItem(STORAGE_KEY)
    expect(raw).toBeTruthy()
    const parsed = JSON.parse(raw!)
    expect(parsed.profiles.default.length).toBe(initialCount + 1)

    const store2 = createLayoutStore()
    expect(store2.getState().profiles.default.length).toBe(initialCount + 1)
  })

  it('adding camera widget from catalog renders the camera frame and widget', () => {
    useLayout.getState().setEditing(true)
    render(<WidgetLayer />)

    const cameraTitle = screen.getByText(tr.widgets.catalog.camera.name)
    expect(cameraTitle).toBeInTheDocument()

    const cameraCard = cameraTitle.closest('div')!
    const addBtn = cameraCard.parentElement!.querySelector('button')!
    fireEvent.click(addBtn)

    // Camera widget is now added to the layer
    expect(screen.getAllByText(tr.camera.title).length).toBeGreaterThanOrEqual(1)
    expect(screen.getByPlaceholderText(tr.camera.urlPlaceholder)).toBeInTheDocument()
  })
})
