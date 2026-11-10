import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { render, screen } from '@testing-library/react'
import { useConnection } from '@/store/connection'
import { Pfd } from './Pfd'

describe('PFD (Primary Flight Display)', () => {
  beforeEach(() => {
    useConnection.setState(useConnection.getInitialState())
  })

  afterEach(() => {
    useConnection.setState(useConnection.getInitialState())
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
})
