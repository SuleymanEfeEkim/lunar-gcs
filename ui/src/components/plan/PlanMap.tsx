import { useEffect, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Map as MapLibreMap, Marker, ScaleControl, type GeoJSONSource } from 'maplibre-gl'
import 'maplibre-gl/dist/maplibre-gl.css'
import { Check, Minus, Plus, X } from 'lucide-react'
import { useMissionStore } from '@/store/mission'
import { haversineDistance } from '@/lib/mission'
import {
  DEFAULT_CENTER,
  DEFAULT_ZOOM,
  MAP_BASE_STYLE,
  SATELLITE_LAYER_ID,
  STREET_LAYER_ID,
  type MapLayerType,
} from '@/components/map/mapStyle'
import {
  createHomeMarkerElement,
  createVehicleMarkerElement,
  updateVehicleMarkerElement,
} from '@/components/map/vehicleIcon'
import { useConnection } from '@/store/connection'
import { classifyWheel } from '@/components/map/gestures'
import { cn } from '@/lib/utils'

function circleToPolygon(center: [number, number], radiusM: number, points = 36): [number, number][] {
  const coords: [number, number][] = []
  const lat = center[0]
  const lon = center[1]
  const dLat = (radiusM / 6371000) * (180 / Math.PI)
  const dLon = (radiusM / (6371000 * Math.cos((lat * Math.PI) / 180))) * (180 / Math.PI)

  for (let i = 0; i <= points; i++) {
    const theta = (i * 2 * Math.PI) / points
    coords.push([lon + dLon * Math.sin(theta), lat + dLat * Math.cos(theta)])
  }
  return coords
}

export function PlanMap() {
  const { t } = useTranslation()
  const containerRef = useRef<HTMLDivElement | null>(null)
  const mapRef = useRef<MapLibreMap | null>(null)
  const vehicleMarkerRef = useRef<Marker | null>(null)
  const centeredOnVehicleRef = useRef(false)
  const connStatus = useConnection((s) => s.status)
  const vLat = useConnection((s) => s.telemetry?.lat ?? null)
  const vLon = useConnection((s) => s.telemetry?.lon ?? null)
  const vHeading = useConnection((s) => s.telemetry?.headingDeg ?? s.telemetry?.yawDeg ?? null)

  const items = useMissionStore((s) => s.items)
  const addItem = useMissionStore((s) => s.addItem)
  const updateItem = useMissionStore((s) => s.updateItem)
  const selectedItemSeq = useMissionStore((s) => s.selectedItemSeq)
  const selectItem = useMissionStore((s) => s.selectItem)
  const homePosition = useMissionStore((s) => s.homePosition)
  const activeTab = useMissionStore((s) => s.activeTab)
  const defaultAltitude = useMissionStore((s) => s.defaultAltitude)

  const fencePolygons = useMissionStore((s) => s.fencePolygons)
  const fenceCircles = useMissionStore((s) => s.fenceCircles)
  const addFencePolygon = useMissionStore((s) => s.addFencePolygon)
  const addFenceCircle = useMissionStore((s) => s.addFenceCircle)
  const fenceDrawMode = useMissionStore((s) => s.fenceDrawMode)
  const fenceInclusion = useMissionStore((s) => s.fenceInclusion)

  const rallyPoints = useMissionStore((s) => s.rallyPoints)
  const addRallyPoint = useMissionStore((s) => s.addRallyPoint)

  const [activeLayer, setActiveLayer] = useState<MapLayerType>('satellite')

  // In-progress drawing state
  const [drawingPoly, setDrawingPoly] = useState<[number, number][]>([])
  const [drawingCircleCenter, setDrawingCircleCenter] = useState<[number, number] | null>(null)
  const [prevDrawKey, setPrevDrawKey] = useState(`${activeTab}-${fenceDrawMode}`)

  if (prevDrawKey !== `${activeTab}-${fenceDrawMode}`) {
    setPrevDrawKey(`${activeTab}-${fenceDrawMode}`)
    if (drawingPoly.length > 0) setDrawingPoly([])
    if (drawingCircleCenter !== null) setDrawingCircleCenter(null)
  }

  const waypointMarkersRef = useRef<Marker[]>([])
  const rallyMarkersRef = useRef<Marker[]>([])
  const homeMarkerRef = useRef<Marker | null>(null)
  const initialHomeRef = useRef(homePosition)

  const isTestEnv =
    typeof window === 'undefined' ||
    typeof window.WebGLRenderingContext === 'undefined' ||
    import.meta.env.MODE === 'test'

  // Ref holders so event listeners have latest state
  const activeTabRef = useRef(activeTab)
  const fenceDrawModeRef = useRef(fenceDrawMode)
  const fenceInclusionRef = useRef(fenceInclusion)
  const drawingPolyRef = useRef(drawingPoly)
  const drawingCircleCenterRef = useRef(drawingCircleCenter)
  const defaultAltitudeRef = useRef(defaultAltitude)
  const addItemRef = useRef(addItem)
  const addFencePolygonRef = useRef(addFencePolygon)
  const addFenceCircleRef = useRef(addFenceCircle)
  const addRallyPointRef = useRef(addRallyPoint)

  useEffect(() => {
    activeTabRef.current = activeTab
    fenceDrawModeRef.current = fenceDrawMode
    fenceInclusionRef.current = fenceInclusion
    drawingPolyRef.current = drawingPoly
    drawingCircleCenterRef.current = drawingCircleCenter
    defaultAltitudeRef.current = defaultAltitude
    addItemRef.current = addItem
    addFencePolygonRef.current = addFencePolygon
    addFenceCircleRef.current = addFenceCircle
    addRallyPointRef.current = addRallyPoint
  })

  // Initialize MapLibre
  useEffect(() => {
    if (isTestEnv || !containerRef.current) return

    const initialCenter = initialHomeRef.current
      ? ([initialHomeRef.current[1], initialHomeRef.current[0]] as [number, number])
      : DEFAULT_CENTER

    const map = new MapLibreMap({
      container: containerRef.current,
      style: MAP_BASE_STYLE,
      center: initialCenter,
      zoom: initialHomeRef.current ? 16 : DEFAULT_ZOOM,
      maxZoom: 21,
      scrollZoom: false,
      dragRotate: false,
      touchPitch: false,
      cooperativeGestures: false,
      attributionControl: { compact: true },
    })

    map.scrollZoom.disable()
    map.keyboard.enable()
    map.touchZoomRotate.disableRotation()
    mapRef.current = map

    const scale = new ScaleControl({ unit: 'metric', maxWidth: 100 })
    map.addControl(scale, 'bottom-left')

    const container = containerRef.current
    const handleWheel = (e: WheelEvent) => {
      e.preventDefault()
      const rect = container.getBoundingClientRect()
      const x = e.clientX - rect.left
      const y = e.clientY - rect.top
      const around = map.unproject([x, y])
      const kind = classifyWheel(e)

      if (kind === 'pinch') {
        map.zoomTo(map.getZoom() - e.deltaY * 0.01, { around, duration: 0 })
      } else if (kind === 'mouseWheel') {
        const delta = e.deltaY < 0 ? 0.5 : -0.5
        map.easeTo({ zoom: map.getZoom() + delta, around, duration: 120 })
      } else {
        map.panBy([e.deltaX, e.deltaY], { duration: 0 })
      }
    }
    container.addEventListener('wheel', handleWheel, { passive: false })

    map.on('load', () => {
      // 1. Mission route line
      if (!map.getSource('plan-route-source')) {
        map.addSource('plan-route-source', {
          type: 'geojson',
          data: {
            type: 'Feature',
            properties: {},
            geometry: { type: 'LineString', coordinates: [] },
          },
        })
        map.addLayer({
          id: 'plan-route-layer',
          type: 'line',
          source: 'plan-route-source',
          layout: { 'line-join': 'round', 'line-cap': 'round' },
          paint: {
            'line-color': '#0b57d0',
            'line-width': 3.5,
            'line-opacity': 0.9,
          },
        })
      }

      // 2. Fence polygons
      if (!map.getSource('plan-fence-poly-source')) {
        map.addSource('plan-fence-poly-source', {
          type: 'geojson',
          data: { type: 'FeatureCollection', features: [] },
        })
        map.addLayer({
          id: 'plan-fence-poly-fill',
          type: 'fill',
          source: 'plan-fence-poly-source',
          paint: {
            'fill-color': [
              'case',
              ['get', 'inclusion'],
              'rgba(34, 197, 94, 0.25)',
              'rgba(239, 68, 68, 0.25)',
            ],
          },
        })
        map.addLayer({
          id: 'plan-fence-poly-line',
          type: 'line',
          source: 'plan-fence-poly-source',
          paint: {
            'line-color': ['case', ['get', 'inclusion'], '#16a34a', '#dc2626'],
            'line-width': 2.5,
          },
        })
      }

      // 3. Fence circles
      if (!map.getSource('plan-fence-circle-source')) {
        map.addSource('plan-fence-circle-source', {
          type: 'geojson',
          data: { type: 'FeatureCollection', features: [] },
        })
        map.addLayer({
          id: 'plan-fence-circle-fill',
          type: 'fill',
          source: 'plan-fence-circle-source',
          paint: {
            'fill-color': [
              'case',
              ['get', 'inclusion'],
              'rgba(34, 197, 94, 0.25)',
              'rgba(239, 68, 68, 0.25)',
            ],
          },
        })
        map.addLayer({
          id: 'plan-fence-circle-line',
          type: 'line',
          source: 'plan-fence-circle-source',
          paint: {
            'line-color': ['case', ['get', 'inclusion'], '#16a34a', '#dc2626'],
            'line-width': 2.5,
          },
        })
      }

      // 4. In-progress drawing line
      if (!map.getSource('plan-drawing-source')) {
        map.addSource('plan-drawing-source', {
          type: 'geojson',
          data: {
            type: 'Feature',
            properties: {},
            geometry: { type: 'LineString', coordinates: [] },
          },
        })
        map.addLayer({
          id: 'plan-drawing-layer',
          type: 'line',
          source: 'plan-drawing-source',
          paint: {
            'line-color': '#f59e0b',
            'line-width': 2,
            'line-dasharray': [2, 2],
          },
        })
      }
    })

    // Map click handler for creating waypoints, fences, rally points
    map.on('click', (e) => {
      const lat = e.lngLat.lat
      const lon = e.lngLat.lng
      const tab = activeTabRef.current

      if (tab === 'mission') {
        addItemRef.current(lat, lon, defaultAltitudeRef.current)
      } else if (tab === 'fence') {
        const mode = fenceDrawModeRef.current
        const inc = fenceInclusionRef.current
        if (mode === 'polygon') {
          const currentPts = drawingPolyRef.current
          // If clicked near first point and >= 3 points -> close
          if (currentPts.length >= 3) {
            const firstPt = currentPts[0]
            const dist = haversineDistance(lat, lon, firstPt[0], firstPt[1])
            if (dist < 25) {
              addFencePolygonRef.current(inc, currentPts)
              setDrawingPoly([])
              return
            }
          }
          setDrawingPoly([...currentPts, [lat, lon]])
        } else if (mode === 'circle') {
          const center = drawingCircleCenterRef.current
          if (!center) {
            setDrawingCircleCenter([lat, lon])
          } else {
            const radius = haversineDistance(center[0], center[1], lat, lon)
            if (radius >= 5) {
              addFenceCircleRef.current(inc, center, radius)
            }
            setDrawingCircleCenter(null)
          }
        }
      } else if (tab === 'rally') {
        addRallyPointRef.current(lat, lon, defaultAltitudeRef.current)
      }
    })

    return () => {
      container.removeEventListener('wheel', handleWheel)
      waypointMarkersRef.current.forEach((m) => m.remove())
      rallyMarkersRef.current.forEach((m) => m.remove())
      homeMarkerRef.current?.remove()
      homeMarkerRef.current = null
      vehicleMarkerRef.current?.remove()
      vehicleMarkerRef.current = null
      centeredOnVehicleRef.current = false
      map.remove()
      mapRef.current = null
    }
  }, [isTestEnv])

  // Handle Layer Switch
  useEffect(() => {
    const map = mapRef.current
    if (!map) return

    const apply = (): boolean => {
      if (!map.getLayer(SATELLITE_LAYER_ID) || !map.getLayer(STREET_LAYER_ID)) return false
      map.setLayoutProperty(
        SATELLITE_LAYER_ID,
        'visibility',
        activeLayer === 'satellite' ? 'visible' : 'none',
      )
      map.setLayoutProperty(
        STREET_LAYER_ID,
        'visibility',
        activeLayer === 'street' ? 'visible' : 'none',
      )
      return true
    }
    if (apply()) return
    const onStyle = () => {
      apply()
      map.off('style.load', onStyle)
    }
    map.on('style.load', onStyle)
    return () => {
      map.off('style.load', onStyle)
    }
  }, [activeLayer])

  // Update Route Line & Waypoint Markers
  useEffect(() => {
    const map = mapRef.current
    if (!map) return

    // Clean up markers
    waypointMarkersRef.current.forEach((m) => m.remove())
    waypointMarkersRef.current = []

    const validWaypoints = items.filter((it) => it.x !== 0 && it.y !== 0)

    // Update LineString
    const source = map.getSource('plan-route-source') as GeoJSONSource | undefined
    if (source) {
      source.setData({
        type: 'Feature',
        properties: {},
        geometry: {
          type: 'LineString',
          coordinates:
            validWaypoints.length >= 2 ? validWaypoints.map((it) => [it.y / 1e7, it.x / 1e7]) : [],
        },
      })
    }

    // Create Draggable Markers
    validWaypoints.forEach((it) => {
      const isSelected = it.seq === selectedItemSeq
      const el = document.createElement('div')
      el.className = cn(
        'rounded-full font-bold shadow-float flex items-center justify-center transition-transform select-none cursor-grab active:cursor-grabbing font-mono',
        isSelected
          ? 'w-8 h-8 bg-info text-white border-2 border-white ring-4 ring-info/50 text-xs scale-110 z-20'
          : 'w-6 h-6 bg-surface text-fg border-2 border-info text-[11px] hover:scale-105 z-10',
      )
      el.textContent = String(it.seq)

      el.addEventListener('click', (e) => {
        e.stopPropagation()
        selectItem(it.seq)
      })

      const marker = new Marker({ element: el, draggable: true })
        .setLngLat([it.y / 1e7, it.x / 1e7])
        .addTo(map)

      marker.on('dragend', () => {
        const lngLat = marker.getLngLat()
        updateItem(it.seq, {
          x: Math.round(lngLat.lat * 1e7),
          y: Math.round(lngLat.lng * 1e7),
        })
      })

      waypointMarkersRef.current.push(marker)
    })
  }, [items, selectedItemSeq, selectItem, updateItem])

  // Update Home Marker
  useEffect(() => {
    const map = mapRef.current
    if (!map) return

    const homeCoords: [number, number] | null = homePosition
      ? [homePosition[1], homePosition[0]]
      : items.length > 0 && items[0].x !== 0 && items[0].y !== 0
        ? [items[0].y / 1e7, items[0].x / 1e7]
        : null

    if (!homeCoords) {
      homeMarkerRef.current?.remove()
      homeMarkerRef.current = null
      return
    }

    if (!homeMarkerRef.current) {
      const el = createHomeMarkerElement()
      homeMarkerRef.current = new Marker({ element: el }).setLngLat(homeCoords).addTo(map)
    } else {
      homeMarkerRef.current.setLngLat(homeCoords)
    }
  }, [homePosition, items])

  // Live vehicle position on the plan map (so a mission or a GUIDED target can be placed
  // relative to where the vehicle really is). Centres on the vehicle once if no waypoints exist.
  useEffect(() => {
    const map = mapRef.current
    if (!map) return
    const valid =
      connStatus !== 'idle' &&
      vLat != null &&
      vLon != null &&
      Number.isFinite(vLat) &&
      Number.isFinite(vLon) &&
      !(vLat === 0 && vLon === 0)
    if (!valid) {
      vehicleMarkerRef.current?.remove()
      vehicleMarkerRef.current = null
      return
    }
    if (!vehicleMarkerRef.current) {
      vehicleMarkerRef.current = new Marker({ element: createVehicleMarkerElement() })
        .setLngLat([vLon, vLat])
        .addTo(map)
    } else {
      vehicleMarkerRef.current.setLngLat([vLon, vLat])
    }
    updateVehicleMarkerElement(vehicleMarkerRef.current.getElement(), vHeading, connStatus === 'lost')
    if (!centeredOnVehicleRef.current) {
      centeredOnVehicleRef.current = true
      if (!items.some((it) => it.x !== 0 && it.y !== 0)) {
        map.jumpTo({ center: [vLon, vLat], zoom: 17 })
      }
    }
  }, [connStatus, vLat, vLon, vHeading, items])

  // Update Fence Layers
  useEffect(() => {
    const map = mapRef.current
    if (!map) return

    // 1. Polygon fences
    const polySource = map.getSource('plan-fence-poly-source') as GeoJSONSource | undefined
    if (polySource) {
      polySource.setData({
        type: 'FeatureCollection',
        features: fencePolygons.map((poly) => {
          const coords = poly.points.map((p) => [p[1], p[0]])
          if (coords.length > 0) {
            coords.push(coords[0]) // close ring
          }
          return {
            type: 'Feature',
            properties: { inclusion: poly.inclusion },
            geometry: {
              type: 'Polygon',
              coordinates: [coords],
            },
          }
        }),
      })
    }

    // 2. Circle fences
    const circleSource = map.getSource('plan-fence-circle-source') as GeoJSONSource | undefined
    if (circleSource) {
      circleSource.setData({
        type: 'FeatureCollection',
        features: fenceCircles.map((circle) => {
          const ring = circleToPolygon(circle.center, circle.radius)
          return {
            type: 'Feature',
            properties: { inclusion: circle.inclusion },
            geometry: {
              type: 'Polygon',
              coordinates: [ring],
            },
          }
        }),
      })
    }
  }, [fencePolygons, fenceCircles])

  // Update Drawing Line
  useEffect(() => {
    const map = mapRef.current
    if (!map) return

    const drawSource = map.getSource('plan-drawing-source') as GeoJSONSource | undefined
    if (drawSource) {
      drawSource.setData({
        type: 'Feature',
        properties: {},
        geometry: {
          type: 'LineString',
          coordinates: drawingPoly.map((p) => [p[1], p[0]]),
        },
      })
    }
  }, [drawingPoly])

  // Update Rally Markers
  useEffect(() => {
    const map = mapRef.current
    if (!map) return

    rallyMarkersRef.current.forEach((m) => m.remove())
    rallyMarkersRef.current = []

    rallyPoints.forEach((rp, idx) => {
      const el = document.createElement('div')
      el.className =
        'w-6 h-6 rounded-ctl bg-warn text-white border border-surface shadow-float flex items-center justify-center text-meta font-semibold select-none pointer-events-none tabular-nums'
      el.textContent = `R${idx + 1}`

      const marker = new Marker({ element: el })
        .setLngLat([rp.point[1], rp.point[0]])
        .addTo(map)
      rallyMarkersRef.current.push(marker)
    })
  }, [rallyPoints])

  const handleFinishDrawingPoly = () => {
    if (drawingPoly.length >= 3) {
      addFencePolygon(fenceInclusion, drawingPoly)
    }
    setDrawingPoly([])
  }

  const handleCancelDrawing = () => {
    setDrawingPoly([])
    setDrawingCircleCenter(null)
  }

  return (
    <div className="relative flex-1 h-full overflow-hidden select-none">
      {/* MapLibre Canvas Container */}
      <div
        ref={containerRef}
        data-testid="plan-map-container"
        tabIndex={0}
        style={{ touchAction: 'none', overscrollBehavior: 'contain' }}
        className="absolute inset-0 w-full h-full bg-surface-2 touch-none overscroll-contain outline-none"
      >
        {isTestEnv && (
          <div
            data-testid="plan-map-placeholder"
            className="w-full h-full flex items-center justify-center text-fg-muted text-xs font-mono"
          >
            [Plan Map Canvas]
          </div>
        )}
      </div>

      {/* Drawing In-Progress Action Floating Pill */}
      {drawingPoly.length > 0 && (
        <div className="absolute top-3 left-1/2 -translate-x-1/2 z-10 flex items-center gap-2 px-3 py-1.5 rounded-ctl bg-surface border border-border shadow-float text-meta animate-in fade-in">
          <span className="font-semibold text-fg">
            Çokgen: {drawingPoly.length} köşe belirlendi
          </span>
          {drawingPoly.length >= 3 && (
            <button
              type="button"
              onClick={handleFinishDrawingPoly}
              className="px-2 py-0.5 rounded-ctl bg-ok text-white font-semibold flex items-center gap-1 cursor-pointer hover:bg-ok/90"
            >
              <Check className="w-3.5 h-3.5" aria-hidden="true" />
              <span>Tamamla</span>
            </button>
          )}
          <button
            type="button"
            onClick={handleCancelDrawing}
            className="px-2 py-0.5 rounded-ctl bg-surface-2 text-fg font-medium flex items-center gap-1 cursor-pointer hover:bg-surface-2/80"
          >
            <X className="w-3.5 h-3.5" aria-hidden="true" />
            <span>İptal</span>
          </button>
        </div>
      )}

      {drawingCircleCenter && (
        <div className="absolute top-3 left-1/2 -translate-x-1/2 z-10 flex items-center gap-2 px-3 py-1.5 rounded-ctl bg-surface border border-border shadow-float text-meta animate-in fade-in">
          <span className="font-semibold text-fg">
            Merkez seçildi — Yarıçap için ikinci bir noktaya tıklayın
          </span>
          <button
            type="button"
            onClick={handleCancelDrawing}
            className="px-2 py-0.5 rounded-ctl bg-surface-2 text-fg font-medium flex items-center gap-1 cursor-pointer hover:bg-surface-2/80"
          >
            <X className="w-3.5 h-3.5" aria-hidden="true" />
            <span>İptal</span>
          </button>
        </div>
      )}

      {/* Floating Controls (Layers & Zoom) */}
      <div className="absolute top-3 right-3 z-10 flex flex-col items-end gap-2 pointer-events-auto">
        {/* Layer Switcher */}
        <div className="flex items-center p-0.5 rounded-ctl bg-surface border border-border shadow-float text-meta font-medium">
          <button
            type="button"
            onClick={() => setActiveLayer('satellite')}
            className={cn(
              'min-h-touch px-2.5 py-1 rounded-ctl transition-colors cursor-pointer',
              activeLayer === 'satellite'
                ? 'bg-info-bg text-info font-semibold'
                : 'text-fg-muted hover:text-fg hover:bg-surface-2',
            )}
          >
            {t('map.layers.satellite', 'Uydu')}
          </button>
          <button
            type="button"
            onClick={() => setActiveLayer('street')}
            className={cn(
              'min-h-touch px-2.5 py-1 rounded-ctl transition-colors cursor-pointer',
              activeLayer === 'street'
                ? 'bg-info-bg text-info font-semibold'
                : 'text-fg-muted hover:text-fg hover:bg-surface-2',
            )}
          >
            {t('map.layers.street', 'Sokak')}
          </button>
        </div>

        {/* Zoom Controls */}
        <div className="flex flex-col rounded-ctl bg-surface border border-border shadow-float overflow-hidden">
          <button
            type="button"
            onClick={() => mapRef.current?.zoomIn()}
            className="w-8 h-8 flex items-center justify-center text-fg hover:bg-surface-2 transition-colors cursor-pointer"
            aria-label={t('map.zoomIn', 'Yakınlaştır')}
          >
            <Plus className="w-4 h-4" aria-hidden="true" />
          </button>
          <div className="w-full h-[1px] bg-border" aria-hidden="true" />
          <button
            type="button"
            onClick={() => mapRef.current?.zoomOut()}
            className="w-8 h-8 flex items-center justify-center text-fg hover:bg-surface-2 transition-colors cursor-pointer"
            aria-label={t('map.zoomOut', 'Uzaklaştır')}
          >
            <Minus className="w-4 h-4" aria-hidden="true" />
          </button>
        </div>
      </div>
    </div>
  )
}
