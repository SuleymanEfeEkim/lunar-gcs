import { describe, expect, it, vi } from 'vitest'
import { act, fireEvent, render, screen } from '@testing-library/react'
import { connectionState } from '@/lib/connectionState'
import { SlideToConfirm } from './SlideToConfirm'
import { HOLD_MS, setSlideHoldMsForTests } from '@/lib/slideConfig'
import { TelemetryRow } from './TelemetryRow'
import { InstrumentCell } from './InstrumentCell'
import { Button } from './Button'

describe('connectionState (DESIGN.md §6)', () => {
  it('unsigned link is never green', () => {
    expect(connectionState('connected', false, null).tone).toBe('warn')
    expect(connectionState('connected', false, null).text).toContain('korumasız')
  })
  it('signed link is green', () => {
    expect(connectionState('connected', true, null)).toMatchObject({ tone: 'ok', text: 'Bağlı · imzalı' })
  })
  it('not connected is red; lost is critical with seconds', () => {
    expect(connectionState('idle', false, null).tone).toBe('danger')
    expect(connectionState('waiting', true, null).tone).toBe('danger')
    expect(connectionState('lost', true, 7)).toMatchObject({ tone: 'critical', text: 'Bağlantı koptu (7 s)' })
  })
})

describe('SlideToConfirm', () => {
  it('keyboard: short press does not confirm, 1.5 s hold does', async () => {
    setSlideHoldMsForTests(HOLD_MS)
    vi.useFakeTimers({ toFake: ['performance', 'requestAnimationFrame', 'cancelAnimationFrame'] })
    const onConfirm = vi.fn()
    render(<SlideToConfirm label="Arm" onConfirm={onConfirm} />)
    const slider = screen.getByTestId('slide-to-confirm')

    fireEvent.keyDown(slider, { key: 'Enter' })
    await act(async () => {
      vi.advanceTimersByTime(500)
    })
    fireEvent.keyUp(slider, { key: 'Enter' })
    expect(onConfirm).not.toHaveBeenCalled()

    fireEvent.keyDown(slider, { key: 'Enter' })
    await act(async () => {
      vi.advanceTimersByTime(1700)
    })
    expect(onConfirm).toHaveBeenCalledTimes(1)
    vi.useRealTimers()
    setSlideHoldMsForTests(15)
  })

  it('disabled does nothing', async () => {
    const onConfirm = vi.fn()
    render(<SlideToConfirm label="Arm" onConfirm={onConfirm} disabled />)
    fireEvent.keyDown(screen.getByTestId('slide-to-confirm'), { key: 'Enter' })
    expect(onConfirm).not.toHaveBeenCalled()
  })
})

describe('TelemetryRow / InstrumentCell', () => {
  it('missing value renders a muted dash, never a stale green value', () => {
    render(<TelemetryRow label="Batarya" value={null} unit="V" level="ok" data-testid="row" />)
    expect(screen.getByTestId('row')).toHaveAttribute('data-level', 'unknown')
    expect(screen.getByTestId('row')).toHaveTextContent('—')
  })
  it('critical cell carries the critical level', () => {
    render(<InstrumentCell label="Batarya" value="10.4 V · 6 %" level="crit" data-testid="cell" />)
    expect(screen.getByTestId('cell')).toHaveAttribute('data-level', 'crit')
  })
})

describe('Button', () => {
  it('disabled button explains why', () => {
    render(
      <Button disabled disabledReason="Önce bağlanın">
        Kalkış
      </Button>,
    )
    expect(screen.getByRole('button', { name: 'Kalkış' })).toHaveAttribute('title', 'Önce bağlanın')
  })
})
