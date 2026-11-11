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
    it(`returns non-overlapping rects fully inside the layer and outside reserved zones for ${size.width}x${size.height}`, () => {
      const widgets = computeDefaultLayout(size)
      expect(widgets.length).toBeGreaterThan(0)

      const rects = widgets.map((w) => ({
        id: w.id,
        ...fromAnchored(w, size),
      }))

      // 1. Fully inside layer bounds
      for (const r of rects) {
        expect(r.x).toBeGreaterThanOrEqual(0)
        expect(r.y).toBeGreaterThanOrEqual(0)
        expect(r.x + r.w).toBeLessThanOrEqual(size.width)
        expect(r.y + r.h).toBeLessThanOrEqual(size.height)
      }

      // 2. Non-overlapping widgets
      for (let i = 0; i < rects.length; i++) {
        for (let j = i + 1; j < rects.length; j++) {
          const a = rects[i]
          const b = rects[j]
          const hOverlap = a.x < b.x + b.w && a.x + a.w > b.x
          const vOverlap = a.y < b.y + b.h && a.y + a.h > b.y
          const overlaps = hOverlap && vOverlap
          expect(overlaps, `Widgets ${a.id} and ${b.id} overlap at ${size.width}x${size.height}`).toBe(false)
        }
      }

      // 3. Outside reserved zones
      const pfdRight = 280
      const pfdTop = size.height - 200
      for (const r of rects) {
        const inPfdX = r.x < pfdRight
        const inPfdY = r.y + r.h > pfdTop
        expect(inPfdX && inPfdY, `Widget ${r.id} overlaps PFD`).toBe(false)
      }
    })
  }

  it('omits statusText when remaining height does not fit it at 1024x560 and keeps it in 1920x1000', () => {
    const layoutSmall = computeDefaultLayout({ width: 1024, height: 560 })
    expect(layoutSmall.some((w) => w.type === 'statusText')).toBe(false)

    const layoutLarge = computeDefaultLayout({ width: 1920, height: 1000 })
    expect(layoutLarge.some((w) => w.type === 'statusText')).toBe(true)
  })
})

describe('Default Layout Verification (1280x800 backward compatibility)', () => {
  const defaultWidgets = createDefaultLayout({ width: 1280, height: 800 })
  const layer1280: LayerSize = { width: 1280, height: 800 }

  it('has all widgets anchored right/top', () => {
    for (const w of defaultWidgets) {
      expect(w.anchorX).toBe('right')
      expect(w.anchorY).toBe('top')
    }
  })

  it('does not overlap the map controls zone (top-left 76x300) and hugs the right edge at 1280x800', () => {
    const rightmost = Math.max(...defaultWidgets.map((w) => { const p = fromAnchored(w, layer1280); return p.x + p.w }))
    expect(1280 - rightmost).toBe(16)
    // Map controls moved top-left so the widget column can sit flush right.
    for (const w of defaultWidgets) {
      const pos = fromAnchored(w, layer1280)
      const inHorizZone = pos.x < 76
      const inVertZone = pos.y < 300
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

  it('arranges telemetry, security, link and status cards in a single column with 12 px vertical gaps', () => {
    const telem = defaultWidgets.find((w) => w.id === 'telemetry-1')!
    const sec = defaultWidgets.find((w) => w.id === 'sec-1')!
    const link = defaultWidgets.find((w) => w.id === 'link-1')!
    const status = defaultWidgets.find((w) => w.id === 'status-1')!

    expect(telem).toBeDefined()
    expect(sec).toBeDefined()
    expect(link).toBeDefined()
    expect(status).toBeDefined()

    // No value tiles in default layout
    expect(defaultWidgets.some((w) => w.type === 'valueTile')).toBe(false)

    // Gap between telemetry and security in Y:
    expect(sec.offsetY - (telem.offsetY + telem.h)).toBe(12)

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
    expect(widgets.length).toBe(4)
    expect(widgets.some((w) => w.type === 'valueTile')).toBe(false)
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
    expect(widgets.length).toBe(4)
    expect(widgets[0].id).toBe('telemetry-1')
  })

  it('supports fitToScreen action to reflow existing widgets into right column', () => {
    const store = createLayoutStore()
    store.getState().fitToScreen({ width: 1024, height: 560 })
    const active = store.getState().activeProfile
    const reflowed = store.getState().profiles[active]

    expect(reflowed.length).toBe(4)
    // Check they are inside 1024x560
    for (const w of reflowed) {
      const rect = fromAnchored(w, { width: 1024, height: 560 })
      expect(rect.x + rect.w).toBeLessThanOrEqual(1024)
      expect(rect.y + rect.h).toBeLessThanOrEqual(560)
    }
  })
})
