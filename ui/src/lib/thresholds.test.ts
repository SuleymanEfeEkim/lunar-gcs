import { describe, expect, it } from 'vitest'
import {
  batteryLevel,
  ekfLevel,
  fresh,
  gpsLevel,
  linkLevel,
  worst,
} from './thresholds'

describe('worst', () => {
  it('picks the most severe, unknown only when all unknown', () => {
    expect(worst()).toBe('unknown')
    expect(worst('unknown', 'ok')).toBe('ok')
    expect(worst('ok', 'warn', 'ok')).toBe('warn')
    expect(worst('warn', 'crit')).toBe('crit')
  })
})

describe('batteryLevel', () => {
  const params = { lowVolt: 10.5, crtVolt: 10.0 }

  it('6 % is critical even with healthy voltage (user report: 6 % shown white)', () => {
    expect(batteryLevel(12.0, 6, params)).toBe('crit')
    expect(batteryLevel(null, 6, {})).toBe('crit')
  })

  it('voltage thresholds from BATT_LOW_VOLT / BATT_CRT_VOLT', () => {
    expect(batteryLevel(11.8, 80, params)).toBe('ok')
    expect(batteryLevel(10.5, 80, params)).toBe('warn')
    expect(batteryLevel(10.0, 80, params)).toBe('crit')
  })

  it('percentage fallback when params are disabled (0)', () => {
    expect(batteryLevel(11.0, 31, { lowVolt: 0, crtVolt: 0 })).toBe('ok')
    expect(batteryLevel(11.0, 30, { lowVolt: 0, crtVolt: 0 })).toBe('warn')
    expect(batteryLevel(11.0, 15, { lowVolt: 0, crtVolt: 0 })).toBe('crit')
  })

  it('mAh thresholds use capacity × remaining %', () => {
    const p = { capacityMah: 5000, lowMah: 1500, crtMah: 1000 }
    expect(batteryLevel(null, 50, p)).toBe('ok') // 2500 mAh
    expect(batteryLevel(null, 31, p)).toBe('ok') // 1550 mAh > BATT_LOW_MAH 1500
    expect(batteryLevel(null, 29, p)).toBe('warn')
    expect(batteryLevel(null, 19, p)).toBe('crit') // 950 mAh
  })

  it('no data → unknown', () => {
    expect(batteryLevel(null, null, params)).toBe('unknown')
    expect(batteryLevel(null, -1, params)).toBe('unknown')
  })
})

describe('linkLevel', () => {
  it('lost is critical; not connected is unknown', () => {
    expect(linkLevel('lost', 0, 100)).toBe('crit')
    expect(linkLevel('idle', null, null)).toBe('unknown')
  })
  it('loss thresholds and silence', () => {
    expect(linkLevel('connected', 0, 100)).toBe('ok')
    expect(linkLevel('connected', 5, 100)).toBe('warn')
    expect(linkLevel('connected', 21, 100)).toBe('crit')
    expect(linkLevel('connected', 0, 2000)).toBe('warn')
  })
})

describe('gpsLevel', () => {
  it('fix, satellites, HDOP', () => {
    expect(gpsLevel(null, null, null)).toBe('unknown')
    expect(gpsLevel('NO_FIX', 3, 9.9)).toBe('crit')
    expect(gpsLevel('2D_FIX', 6, 2)).toBe('crit')
    expect(gpsLevel('3D_FIX', 10, 0.8)).toBe('ok')
    expect(gpsLevel('RTK_FIXED', 10, 0.6)).toBe('ok')
    expect(gpsLevel('3D_FIX', 7, 0.9)).toBe('warn')
    expect(gpsLevel('3D_FIX', 10, 1.6)).toBe('warn')
    expect(gpsLevel('3D_FIX', 10, 2.5)).toBe('crit')
  })
})

describe('ekfLevel', () => {
  const good = 1 | 2 | 16
  it('variance thresholds and flags', () => {
    expect(ekfLevel(null, null)).toBe('unknown')
    expect(ekfLevel(0.1, good)).toBe('ok')
    expect(ekfLevel(0.5, good)).toBe('warn')
    expect(ekfLevel(0.8, good)).toBe('crit')
    expect(ekfLevel(0.1, 1 | 2)).toBe('crit') // no absolute horizontal position
    expect(ekfLevel(0.1, good | 1024)).toBe('crit') // uninitialized
  })
})

describe('fresh', () => {
  it('stale data never stays green', () => {
    expect(fresh('ok', 500)).toBe('ok')
    expect(fresh('ok', 3500)).toBe('unknown')
    expect(fresh('crit', null)).toBe('unknown')
  })
})
