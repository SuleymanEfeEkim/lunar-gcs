import { describe, expect, it } from 'vitest'
import { classifyWheel } from './gestures'

describe('classifyWheel', () => {
  it('classifies as pinch when ctrlKey is true', () => {
    expect(
      classifyWheel({
        ctrlKey: true,
        deltaX: 0,
        deltaY: -10,
        deltaMode: 0,
      }),
    ).toBe('pinch')

    expect(
      classifyWheel({
        ctrlKey: true,
        deltaX: 12,
        deltaY: 50,
        deltaMode: 1,
      }),
    ).toBe('pinch')
  })

  it('classifies as mouseWheel when deltaMode is 1 (lines)', () => {
    expect(
      classifyWheel({
        ctrlKey: false,
        deltaX: 0,
        deltaY: 3,
        deltaMode: 1,
      }),
    ).toBe('mouseWheel')

    expect(
      classifyWheel({
        ctrlKey: false,
        deltaX: 0,
        deltaY: -3,
        deltaMode: 1,
      }),
    ).toBe('mouseWheel')
  })

  it('classifies as mouseWheel for large integer notch deltas without deltaX', () => {
    expect(
      classifyWheel({
        ctrlKey: false,
        deltaX: 0,
        deltaY: 100,
        deltaMode: 0,
      }),
    ).toBe('mouseWheel')

    expect(
      classifyWheel({
        ctrlKey: false,
        deltaX: 0,
        deltaY: -50,
        deltaMode: 0,
      }),
    ).toBe('mouseWheel')

    expect(
      classifyWheel({
        ctrlKey: false,
        deltaX: 0,
        deltaY: 120,
        deltaMode: 0,
      }),
    ).toBe('mouseWheel')
  })

  it('classifies as pan for continuous touchpad gestures', () => {
    // Touchpad two-finger scroll with horizontal movement
    expect(
      classifyWheel({
        ctrlKey: false,
        deltaX: 8,
        deltaY: 14,
        deltaMode: 0,
      }),
    ).toBe('pan')

    // Touchpad vertical scroll with non-integer delta
    expect(
      classifyWheel({
        ctrlKey: false,
        deltaX: 0,
        deltaY: 52.4,
        deltaMode: 0,
      }),
    ).toBe('pan')

    // Touchpad vertical scroll with magnitude < 50
    expect(
      classifyWheel({
        ctrlKey: false,
        deltaX: 0,
        deltaY: 24,
        deltaMode: 0,
      }),
    ).toBe('pan')

    expect(
      classifyWheel({
        ctrlKey: false,
        deltaX: -15,
        deltaY: 0,
        deltaMode: 0,
      }),
    ).toBe('pan')
  })
})
