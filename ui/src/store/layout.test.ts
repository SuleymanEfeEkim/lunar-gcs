import { beforeEach, describe, expect, it } from 'vitest'
import {
  clampIntoLayer,
  computeDefaultLayout,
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

    const posR = fromAnchored(itemRight, { width: 200, height: 400 })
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
    expect(posL.x).toBe(0)
  })
})

describe('clampIntoLayer Pure Function', () => {
  const layer: LayerSize = { width: 1280, height: 800 }

  it('keeps rect inside layer bounds when there are no reserved zones', () => {
    const rect: Rect = { x: 1300, y: 850, w: 200, h: 100 }
    const clamped = clampIntoLayer(rect, layer, [])
    expect(clamped.x).toBe(1280 - 200)
    expect(clamped.y).toBe(800 - 100)
    expect(clamped.w).toBe(200)
    expect(clamped.h).toBe(100)
  })

  it('pushes rect out of reserved zones when overlapping', () => {
    const pfd: Rect = { x: 0, y: 540, w: 360, h: 260 }
    // Rect placed inside PFD zone
    const overlapping: Rect = { x: 50, y: 600, w: 100, h: 100 }
    const clamped = clampIntoLayer(overlapping, layer, [pfd])

    // Overlap should be resolved
    const inX = clamped.x < pfd.x + pfd.w && clamped.x + clamped.w > pfd.x
    const inY = clamped.y < pfd.y + pfd.h && clamped.y + clamped.h > pfd.y
    expect(inX && inY).toBe(false)
  })
})

describe('computeDefaultLayout Pure Function (Responsive Layout)', () => {
  const testSizes: LayerSize[] = [
    { width: 1024, height: 560 },
    { width: 1280, height: 640 },
    { width: 1920, height: 1000 },
  ]

  for (const size of testSizes) {
    it(`returns empty array for default layout for ${size.width}x${size.height}`, () => {
      const widgets = computeDefaultLayout(size)
      expect(widgets).toEqual([])
    })
  }
})

describe('Default Layout Verification (Empty in modern QGC)', () => {
  const defaultWidgets = createDefaultLayout({ width: 1280, height: 800 })

  it('has no widgets in the default layout', () => {
    expect(defaultWidgets.length).toBe(0)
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
    expect(widgets.length).toBe(0)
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
    expect(widgets.length).toBe(0)
  })

  it('supports fitToScreen action to reflow existing widgets into right column', () => {
    const store = createLayoutStore()
    store.getState().addWidget('telemetry')
    store.getState().fitToScreen({ width: 1024, height: 560 })
    const active = store.getState().activeProfile
    const reflowed = store.getState().profiles[active]

    expect(reflowed.length).toBe(1)
    // Check they are inside 1024x560
    for (const w of reflowed) {
      const rect = fromAnchored(w, { width: 1024, height: 560 })
      expect(rect.x + rect.w).toBeLessThanOrEqual(1024)
      expect(rect.y + rect.h).toBeLessThanOrEqual(560)
    }
  })
})
