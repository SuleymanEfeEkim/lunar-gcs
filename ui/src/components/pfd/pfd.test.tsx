import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { fireEvent, render, screen } from '@testing-library/react'
import { useConnection } from '@/store/connection'
import { Pfd } from './Pfd'

describe('PFD (Primary Flight Display)', () => {
  const originalInnerHeight = window.innerHeight

  beforeEach(() => {
    useConnection.setState(useConnection.getInitialState())
    window.innerHeight = 800
  })

  afterEach(() => {
    useConnection.setState(useConnection.getInitialState())
    window.innerHeight = originalInnerHeight
  })

  it('renders "VERİ YOK" when telemetry is null', () => {
    useConnection.setState({ telemetry: null })
    render(<Pfd />)

    expect(screen.getByText('VERİ YOK')).toBeInTheDocument()
  })

  it('renders "VERİ YOK" when rollDeg or pitchDeg is null', () => {
    const { rerender } = render(<Pfd rollDeg={null} pitchDeg={5.0} />)
    expect(screen.getByText('VERİ YOK')).toBeInTheDocument()

    rerender(<Pfd rollDeg={2.0} pitchDeg={null} />)
    expect(screen.getByText('VERİ YOK')).toBeInTheDocument()
  })

  it('renders the boxed altitude "42.3" for altRelM 42.3', () => {
    render(<Pfd altRelM={42.3} />)

    expect(screen.getByText('42.3')).toBeInTheDocument()
  })

  it('does not render "VERİ YOK" when attitude data is valid', () => {
    render(<Pfd rollDeg={-8.0} pitchDeg={2.4} altRelM={42.3} />)

    expect(screen.queryByText('VERİ YOK')).not.toBeInTheDocument()
    expect(screen.getByText('42.3')).toBeInTheDocument()
    expect(screen.getByText(/P: \+2.4°/)).toBeInTheDocument()
  })

  it('renders armed status and modeName', () => {
    render(<Pfd armed={true} modeName="GUIDED" />)

    expect(screen.getByText('ARM: ARMED')).toBeInTheDocument()
    expect(screen.getByText('MODE: GUIDED')).toBeInTheDocument()
  })

  it('collapses to compact strip when height < 680 and allows expand/collapse', () => {
    window.innerHeight = 640
    render(<Pfd rollDeg={2.4} pitchDeg={1.5} altRelM={50.0} groundspeedMs={15.2} armed={true} modeName="AUTO" />)

    // Expand button is present
    const expandBtn = screen.getByTestId('pfd-expand-button')
    expect(expandBtn).toBeInTheDocument()
    expect(screen.getByText('50.0')).toBeInTheDocument()
    expect(screen.getByText('15.2')).toBeInTheDocument()

    // Expand to full mode
    fireEvent.click(expandBtn)
    expect(screen.queryByTestId('pfd-expand-button')).not.toBeInTheDocument()
    const collapseBtn = screen.getByTestId('pfd-collapse-button')
    expect(collapseBtn).toBeInTheDocument()

    // Collapse back
    fireEvent.click(collapseBtn)
    expect(screen.getByTestId('pfd-expand-button')).toBeInTheDocument()
  })

  it('renders heading tape with current heading readout', () => {
    render(<Pfd headingDeg={120} />)

    const tape = screen.getByTestId('pfd-heading-tape')
    expect(tape).toBeInTheDocument()
    expect(screen.getByText('120°')).toBeInTheDocument()
  })
})
