import { beforeEach, describe, expect, it } from 'vitest'
import {
  createDefaultLayout,
  fromAnchored,
  toAnchored,
  STORAGE_KEY,
  OLD_STORAGE_KEY,
  createLayoutStore,
  type LayerSize,
  type Rect,
  type WidgetInstance,
} from './layout'

describe('Corner Anchoring Math (toAnchored and fromAnchored)', () => {
  const layer1280: LayerSize = { width: 1280, height: 800 }

  it('selects nearest horizontal and vertical edges by center', () => {
    // Top-left quadrant (center: 150, 100 < 640, 400)
    const tl: Rect = { x: 50, y: 50, w: 200, h: 100 }
    const a1 = toAnchored(tl, layer1280)
    expect(a1.anchorX).toBe('left')
    expect(a1.anchorY).toBe('top')
    expect(a1.offsetX).toBe(50)
    expect(a1.offsetY).toBe(50)

    // Top-right quadrant (center: 1100, 100 >= 640, < 400)
    const tr: Rect = { x: 1000, y: 50, w: 200, h: 100 }
    const a2 = toAnchored(tr, layer1280)
    expect(a2.anchorX).toBe('right')
    expect(a2.anchorY).toBe('top')
    expect(a2.offsetX).toBe(1280 - (1000 + 200)) // 80
    expect(a2.offsetY).toBe(50)

    // Bottom-left quadrant (center: 150, 650 < 640, >= 400)
    const bl: Rect = { x: 50, y: 600, w: 200, h: 100 }
    const a3 = toAnchored(bl, layer1280)
    expect(a3.anchorX).toBe('left')
    expect(a3.anchorY).toBe('bottom')
    expect(a3.offsetX).toBe(50)
    expect(a3.offsetY).toBe(800 - (600 + 100)) // 100

    // Bottom-right quadrant (center: 1100, 650 >= 640, >= 400)
    const br: Rect = { x: 1000, y: 600, w: 200, h: 100 }
    const a4 = toAnchored(br, layer1280)
    expect(a4.anchorX).toBe('right')
    expect(a4.anchorY).toBe('bottom')
    expect(a4.offsetX).toBe(80)
    expect(a4.offsetY).toBe(100)
  })

  it('layer resize keeps right-anchored widgets at the exact same distance from right edge', () => {
    const item: WidgetInstance = {
      id: 'test-widget',
      type: 'valueTile',
      anchorX: 'right',
      anchorY: 'top',
      offsetX: 180,
      offsetY: 56,
      w: 160,
      h: 88,
    }

    // At 1280 width
    const pos1 = fromAnchored(item, { width: 1280, height: 800 })
    expect(1280 - (pos1.x + pos1.w)).toBe(180)
    expect(pos1.y).toBe(56)

    // Resize to 1440 width
    const pos2 = fromAnchored(item, { width: 1440, height: 900 })
    expect(1440 - (pos2.x + pos2.w)).toBe(180)
    expect(pos2.y).toBe(56)

    // Resize to 1920 width
    const pos3 = fromAnchored(item, { width: 1920, height: 1080 })
    expect(1920 - (pos3.x + pos3.w)).toBe(180)
    expect(pos3.y).toBe(56)
  })

  it('layer resize keeps bottom-anchored widgets at the exact same distance from bottom edge', () => {
    const item: WidgetInstance = {
      id: 'test-bottom',
      type: 'statusText',
      anchorX: 'left',
      anchorY: 'bottom',
      offsetX: 40,
      offsetY: 60,
      w: 300,
      h: 150,
    }

    const pos1 = fromAnchored(item, { width: 1280, height: 800 })
    expect(800 - (pos1.y + pos1.h)).toBe(60)
    expect(pos1.x).toBe(40)

    const pos2 = fromAnchored(item, { width: 1280, height: 1080 })
    expect(1080 - (pos2.y + pos2.h)).toBe(60)
    expect(pos2.x).toBe(40)
  })

  it('clamps so widget remains fully visible within layer bounds', () => {
    const item: WidgetInstance = {
      id: 'overflow-test',
      type: 'security',
      anchorX: 'left',
      anchorY: 'top',
      offsetX: 1500, // exceeds layer
      offsetY: 900,
      w: 300,
      h: 200,
    }

    const pos = fromAnchored(item, { width: 1280, height: 800 })
    // x clamped to 1280 - 300 = 980
    expect(pos.x).toBe(980)
    // y clamped to 800 - 200 = 600
    expect(pos.y).toBe(600)
  })

  it('pins to anchored edge when layer is smaller than widget', () => {
    const itemRight: WidgetInstance = {
      id: 'small-layer-right',
      type: 'security',
      anchorX: 'right',
      anchorY: 'top',
      offsetX: 20,
      offsetY: 10,
      w: 300,
      h: 200,
    }

    // Layer width (200) is smaller than widget w (300)
    const posR = fromAnchored(itemRight, { width: 200, height: 400 })
    // Pinned to right edge: posR.x + posR.w = layer width 200 => posR.x = -100
    expect(posR.x + posR.w).toBe(200)

    const itemLeft: WidgetInstance = {
      id: 'small-layer-left',
      type: 'security',
      anchorX: 'left',
      anchorY: 'top',
      offsetX: 20,
      offsetY: 10,
      w: 300,
      h: 200,
    }
    const posL = fromAnchored(itemLeft, { width: 200, height: 400 })
    // Pinned to left edge: posL.x = 0
    expect(posL.x).toBe(0)
  })
})

describe('Default Layout Verification', () => {
  const defaultWidgets = createDefaultLayout()
  const layer1280: LayerSize = { width: 1280, height: 800 }

  it('has all widgets anchored right/top', () => {
    for (const w of defaultWidgets) {
      expect(w.anchorX).toBe('right')
      expect(w.anchorY).toBe('top')
    }
  })

  it('does not overlap the map controls zone (bottom-right 160x260) at 1280x800', () => {
    const mapCtrlLeft = 1280 - 160 // 1120
    const mapCtrlTop = 800 - 260 // 540

    for (const w of defaultWidgets) {
      const pos = fromAnchored(w, layer1280)
      const inHorizZone = pos.x + pos.w > mapCtrlLeft
      const inVertZone = pos.y + pos.h > mapCtrlTop
      const overlapsMapControls = inHorizZone && inVertZone
      expect(overlapsMapControls).toBe(false)
    }
  })

  it('does not overlap the PFD zone (bottom-left 360x260) at 1280x800', () => {
    const pfdRight = 360
    const pfdTop = 800 - 260 // 540

    for (const w of defaultWidgets) {
      const pos = fromAnchored(w, layer1280)
      const inHorizZone = pos.x < pfdRight
      const inVertZone = pos.y + pos.h > pfdTop
      const overlapsPfd = inHorizZone && inVertZone
      expect(overlapsPfd).toBe(false)
    }
  })

  it('has no overlapping widgets in the default layout at 1280x800', () => {
    const rendered = defaultWidgets.map((w) => ({
      id: w.id,
      ...fromAnchored(w, layer1280),
    }))

    for (let i = 0; i < rendered.length; i++) {
      for (let j = i + 1; j < rendered.length; j++) {
        const a = rendered[i]
        const b = rendered[j]
        const hOverlap = a.x < b.x + b.w && a.x + a.w > b.x
        const vOverlap = a.y < b.y + b.h && a.y + a.h > b.y
        const overlaps = hOverlap && vOverlap
        expect(overlaps, `Widgets ${a.id} and ${b.id} overlap`).toBe(false)
      }
    }
  })

  it('arranges 2x2 value tiles with 12 px gaps and cards below with 12 px gaps', () => {
    const alt = defaultWidgets.find((w) => w.id === 'val-alt')!
    const spd = defaultWidgets.find((w) => w.id === 'val-spd')!
    const sat = defaultWidgets.find((w) => w.id === 'val-sat')!
    const sec = defaultWidgets.find((w) => w.id === 'sec-1')!
    const link = defaultWidgets.find((w) => w.id === 'link-1')!
    const status = defaultWidgets.find((w) => w.id === 'status-1')!

    // Gap between alt and spd in X: alt is to the left of spd
    expect(alt.offsetX - (spd.offsetX + spd.w)).toBe(12)

    // Gap between row 1 and row 2 in Y:
    expect(sat.offsetY - (alt.offsetY + alt.h)).toBe(12)

    // Gap between row 2 and security in Y:
    expect(sec.offsetY - (sat.offsetY + sat.h)).toBe(12)

    // Gap between security and link in Y:
    expect(link.offsetY - (sec.offsetY + sec.h)).toBe(12)

    // Gap between link and status in Y:
    expect(status.offsetY - (link.offsetY + link.h)).toBe(12)
  })
})

describe('Layout Store & Migration', () => {
  beforeEach(() => {
    window.localStorage.clear()
  })

  it('uses default layout when storage is empty', () => {
    const store = createLayoutStore()
    const active = store.getState().activeProfile
    const widgets = store.getState().profiles[active]
    expect(widgets.length).toBe(7)
    expect(widgets[0].anchorX).toBe('right')
  })

  it('migrates v1 layouts with absolute x/y to anchored v2 and bumps storage key', () => {
    const v1Data = {
      activeProfile: 'default',
      profiles: {
        default: [
          {
            id: 'legacy-tile',
            type: 'valueTile',
            x: 1000,
            y: 50,
            width: 160,
            height: 88,
            field: 'altRelM',
          },
        ],
      },
    }
    window.localStorage.setItem(OLD_STORAGE_KEY, JSON.stringify(v1Data))

    const store = createLayoutStore()
    const widgets = store.getState().profiles.default
    expect(widgets.length).toBe(1)
    const migrated = widgets[0]
    expect(migrated.id).toBe('legacy-tile')
    expect(migrated.anchorX).toBe('right')
    expect(migrated.anchorY).toBe('top')
    expect(migrated.w).toBe(160)
    expect(migrated.h).toBe(88)

    // Should have saved to V2
    const savedV2 = window.localStorage.getItem(STORAGE_KEY)
    expect(savedV2).not.toBeNull()
  })

  it('ignores v1 on parse errors and uses fallback default layout', () => {
    window.localStorage.setItem(OLD_STORAGE_KEY, 'not-valid-json{{{')

    const store = createLayoutStore()
    const widgets = store.getState().profiles.default
    expect(widgets.length).toBe(7)
    expect(widgets[0].id).toBe('val-alt')
  })
})
