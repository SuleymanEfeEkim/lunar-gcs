import { useEffect, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Map as MapLibreMap, Marker, ScaleControl, type GeoJSONSource } from 'maplibre-gl'
import 'maplibre-gl/dist/maplibre-gl.css'
import { Crosshair, Minus, Plus } from 'lucide-react'
import { useConnection } from '@/store/connection'
import { useTrack } from '@/store/track'
import {
  DEFAULT_CENTER,
  DEFAULT_ZOOM,
  MAP_BASE_STYLE,
  SATELLITE_LAYER_ID,
  STREET_LAYER_ID,
  TRACK_LAYER_ID,
  TRACK_SOURCE_ID,
  VEHICLE_ZOOM,
  type MapLayerType,
} from './mapStyle'
import {
  createHomeMarkerElement,
  createVehicleMarkerElement,
  updateVehicleMarkerElement,
} from './vehicleIcon'
import { cn } from '@/lib/utils'
import { classifyWheel } from './gestures'

function isValidCoordinate(lat: number | null | undefined, lon: number | null | undefined): boolean {
  if (lat == null || lon == null) return false
  if (Math.abs(lat) < 0.0001 && Math.abs(lon) < 0.0001) return false
  return lat >= -90 && lat <= 90 && lon >= -180 && lon <= 180
}

export function FlyMap() {
  const { t } = useTranslation()
  const containerRef = useRef<HTMLDivElement | null>(null)
  const mapRef = useRef<MapLibreMap | null>(null)
  const vehicleMarkerRef = useRef<Marker | null>(null)
  const homeMarkerRef = useRef<Marker | null>(null)
  const hasFlownToVehicleRef = useRef(false)

  const [activeLayer, setActiveLayer] = useState<MapLayerType>('satellite')
  const [userLocked, setUserLocked] = useState(false)

  const status = useConnection((s) => s.status)
  const telemetry = useConnection((s) => s.telemetry)
  const isIdle = status === 'idle'
  const isLost = status === 'lost'

  const [prevIsIdle, setPrevIsIdle] = useState(isIdle)

  // Reset user lock when transitioning to idle (disconnected)
  if (isIdle !== prevIsIdle) {
    setPrevIsIdle(isIdle)
    if (isIdle && userLocked) {
      setUserLocked(false)
    }
  }

  const lockedToVehicle = !isIdle && userLocked

  const trackPoints = useTrack((s) => s.points)
  const home = useTrack((s) => s.home)

  const lat = telemetry?.lat ?? null
  const lon = telemetry?.lon ?? null
  const heading = telemetry?.headingDeg ?? telemetry?.yawDeg ?? null

  const latRef = useRef(lat)
  const lonRef = useRef(lon)
  useEffect(() => {
    latRef.current = lat
    lonRef.current = lon
  }, [lat, lon])

  const isTestEnv =
    typeof window === 'undefined' ||
    typeof window.WebGLRenderingContext === 'undefined' ||
    import.meta.env.MODE === 'test'

  // Initialize MapLibre
  useEffect(() => {
    if (isTestEnv || !containerRef.current) return

    const map = new MapLibreMap({
      container: containerRef.current,
      style: MAP_BASE_STYLE,
      center: DEFAULT_CENTER,
      zoom: DEFAULT_ZOOM,
      maxZoom: 21,
      scrollZoom: false,
      dragRotate: false,
      touchPitch: false,
      cooperativeGestures: false,
      maxTileCacheSize: 512,
      fadeDuration: 100,
      refreshExpiredTiles: false,
      attributionControl: { compact: true },
    })

    map.scrollZoom.disable()
    map.keyboard.enable()
    map.touchZoomRotate.disableRotation()

    mapRef.current = map

    // Scale control metric
    const scale = new ScaleControl({ unit: 'metric', maxWidth: 100 })
    map.addControl(scale, 'bottom-left')

    // Dragging turns off vehicle lock
    map.on('dragstart', () => {
      setUserLocked(false)
    })

    // Warn once on tile error, keep showing parent tiles
    let tileWarned = false
    map.on('error', (e) => {
      const isTileErr =
        Boolean((e as { sourceId?: string }).sourceId) ||
        Boolean(e.error && /tile|source|404|fetch|load/i.test(e.error.message))
      if (isTileErr && !tileWarned) {
        tileWarned = true
        console.warn('Map tile error, keeping parent tiles:', e.error?.message ?? e.error)
      }
    })

    const container = containerRef.current
    const handleWheel = (e: WheelEvent) => {
      e.preventDefault()
      setUserLocked(false)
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

    const handleKeyDown = (e: KeyboardEvent) => {
      if (
        ['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight', '+', '=', '-', '_'].includes(e.key)
      ) {
        setUserLocked(false)
      }
    }
    container.addEventListener('keydown', handleKeyDown)

    map.on('load', () => {
      // First position zoom if telemetry arrived before map load
      if (!hasFlownToVehicleRef.current && isValidCoordinate(latRef.current, lonRef.current)) {
        hasFlownToVehicleRef.current = true
        map.flyTo({ center: [lonRef.current!, latRef.current!], zoom: VEHICLE_ZOOM })
      }

      if (!map.getSource(TRACK_SOURCE_ID)) {
        map.addSource(TRACK_SOURCE_ID, {
          type: 'geojson',
          data: {
            type: 'Feature',
            properties: {},
            geometry: {
              type: 'LineString',
              coordinates: [],
            },
          },
        })

        map.addLayer({
          id: TRACK_LAYER_ID,
          type: 'line',
          source: TRACK_SOURCE_ID,
          layout: {
            'line-join': 'round',
            'line-cap': 'round',
          },
          paint: {
            'line-color': '#0b57d0',
            'line-width': 3,
            'line-opacity': 0.85,
          },
        })
      }
    })

    return () => {
      container.removeEventListener('wheel', handleWheel)
      container.removeEventListener('keydown', handleKeyDown)
      map.remove()
      mapRef.current = null
    }
  }, [isTestEnv])

  // Handle Layer Switch
  useEffect(() => {
    const map = mapRef.current
    if (!map || !map.isStyleLoaded()) return

    if (map.getLayer(SATELLITE_LAYER_ID) && map.getLayer(STREET_LAYER_ID)) {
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
    }
  }, [activeLayer])

  // Reset first-position-flown on disconnect
  useEffect(() => {
    if (isIdle) {
      hasFlownToVehicleRef.current = false
      if (vehicleMarkerRef.current) {
        vehicleMarkerRef.current.remove()
        vehicleMarkerRef.current = null
      }
      if (homeMarkerRef.current) {
        homeMarkerRef.current.remove()
        homeMarkerRef.current = null
      }
    }
  }, [isIdle])

  // Handle Vehicle Position, Rotation & First Fly
  useEffect(() => {
    const map = mapRef.current
    if (!map) return

    if (!isValidCoordinate(lat, lon)) {
      if (vehicleMarkerRef.current) {
        vehicleMarkerRef.current.remove()
        vehicleMarkerRef.current = null
      }
      return
    }

    if (!vehicleMarkerRef.current) {
      const el = createVehicleMarkerElement()
      vehicleMarkerRef.current = new Marker({ element: el }).setLngLat([lon!, lat!]).addTo(map)
    } else {
      vehicleMarkerRef.current.setLngLat([lon!, lat!])
    }

    updateVehicleMarkerElement(vehicleMarkerRef.current.getElement(), heading, isLost)

    // First position fly-to zoom 17 (only once per connection)
    if (!hasFlownToVehicleRef.current) {
      hasFlownToVehicleRef.current = true
      map.flyTo({ center: [lon!, lat!], zoom: VEHICLE_ZOOM })
    } else if (lockedToVehicle) {
      map.easeTo({ center: [lon!, lat!] })
    }
  }, [lat, lon, heading, isLost, lockedToVehicle])

  // Handle Home Position Marker
  useEffect(() => {
    const map = mapRef.current
    if (!map) return

    if (!home || home.lat == null || home.lon == null) {
      if (homeMarkerRef.current) {
        homeMarkerRef.current.remove()
        homeMarkerRef.current = null
      }
      return
    }

    if (!homeMarkerRef.current) {
      const el = createHomeMarkerElement()
      homeMarkerRef.current = new Marker({ element: el })
        .setLngLat([home.lon, home.lat])
        .addTo(map)
    } else {
      homeMarkerRef.current.setLngLat([home.lon, home.lat])
    }
  }, [home])

  // Handle Track Line Update
  useEffect(() => {
    const map = mapRef.current
    if (!map) return

    const source = map.getSource(TRACK_SOURCE_ID) as GeoJSONSource | undefined
    if (source) {
      source.setData({
        type: 'Feature',
        properties: {},
        geometry: {
          type: 'LineString',
          coordinates: trackPoints.length >= 2 ? trackPoints.map((p) => [p.lon, p.lat]) : [],
        },
      })
    }
  }, [trackPoints])

  const handleZoomIn = () => {
    setUserLocked(false)
    mapRef.current?.zoomIn()
  }

  const handleZoomOut = () => {
    setUserLocked(false)
    mapRef.current?.zoomOut()
  }

  const handleToggleLock = () => {
    if (isIdle) return
    const nextLocked = !lockedToVehicle
    setUserLocked(nextLocked)
    if (nextLocked && lat != null && lon != null) {
      mapRef.current?.easeTo({ center: [lon, lat] })
    }
  }

  return (
    <div className="relative w-full h-full overflow-hidden select-none pointer-events-auto">
      {/* MapLibre Canvas Container */}
      <div
        ref={containerRef}
        data-testid="fly-map-container"
        tabIndex={0}
        style={{ touchAction: 'none', overscrollBehavior: 'contain' }}
        className="absolute inset-0 w-full h-full bg-[#e2ecd9] dark:bg-[#151b1f] touch-none overscroll-contain outline-none"
      >
        {isTestEnv && (
          <div
            data-testid="fly-map-placeholder"
            className="w-full h-full flex items-center justify-center text-fg-muted text-xs font-mono"
          >
            [Map Canvas]
          </div>
        )}
      </div>

      {/* Adjust MapLibre Scale Control position above PFD */}
      <style>{`
        .maplibregl-ctrl-bottom-left {
          bottom: 240px !important;
          left: 20px !important;
          margin: 0 !important;
        }
        .maplibregl-ctrl-scale {
          background-color: rgba(255, 255, 255, 0.85) !important;
          border: 1px solid #c9ced6 !important;
          font-family: var(--font-mono, monospace) !important;
          font-size: 10px !important;
          font-weight: 600 !important;
          color: #0b0f14 !important;
          padding: 2px 6px !important;
          border-radius: 4px !important;
        }
        [data-theme='dark'] .maplibregl-ctrl-scale {
          background-color: rgba(33, 36, 40, 0.85) !important;
          border: 1px solid #2b2e33 !important;
          color: #eceef1 !important;
        }
      `}</style>

      {/* Floating Map Controls (Bottom-Right) */}
      <div
        aria-label="Harita kontrolleri"
        className="absolute bottom-6 right-6 z-30 flex flex-col gap-2 pointer-events-auto"
      >
        {/* Zoom In */}
        <button
          type="button"
          onClick={handleZoomIn}
          title={t('map.zoomIn')}
          aria-label={t('map.zoomIn')}
          className="w-11 h-11 min-h-touch min-w-[44px] rounded-lg bg-surface/90 backdrop-blur-md border border-border shadow-md flex items-center justify-center text-fg hover:bg-surface-2 hover:text-info transition-colors cursor-pointer outline-none focus-visible:ring-2 focus-visible:ring-info"
        >
          <Plus className="w-5 h-5" aria-hidden="true" />
        </button>

        {/* Zoom Out */}
        <button
          type="button"
          onClick={handleZoomOut}
          title={t('map.zoomOut')}
          aria-label={t('map.zoomOut')}
          className="w-11 h-11 min-h-touch min-w-[44px] rounded-lg bg-surface/90 backdrop-blur-md border border-border shadow-md flex items-center justify-center text-fg hover:bg-surface-2 hover:text-info transition-colors cursor-pointer outline-none focus-visible:ring-2 focus-visible:ring-info"
        >
          <Minus className="w-5 h-5" aria-hidden="true" />
        </button>

        {/* Araca Kilitle (Lock to vehicle) */}
        <button
          type="button"
          onClick={handleToggleLock}
          title={t('map.lockVehicle')}
          aria-label={t('map.lockVehicle')}
          aria-pressed={lockedToVehicle}
          className={cn(
            'w-11 h-11 min-h-touch min-w-[44px] rounded-lg border shadow-md flex items-center justify-center transition-colors cursor-pointer outline-none focus-visible:ring-2 focus-visible:ring-info',
            lockedToVehicle
              ? 'bg-info text-white border-info shadow-info/20'
              : 'bg-surface/90 backdrop-blur-md border-border text-fg hover:bg-surface-2 hover:text-info',
          )}
        >
          <Crosshair className="w-5 h-5" aria-hidden="true" />
        </button>

        {/* Layer Switcher Pill */}
        <div
          role="radiogroup"
          aria-label="Harita Katmanı"
          className="flex items-center p-1 rounded-lg bg-surface/90 backdrop-blur-md border border-border shadow-md gap-1"
        >
          <button
            type="button"
            role="radio"
            aria-checked={activeLayer === 'satellite'}
            onClick={() => setActiveLayer('satellite')}
            className={cn(
              'h-9 px-3 rounded-md text-xs font-semibold min-h-touch flex items-center justify-center transition-colors cursor-pointer outline-none focus-visible:ring-2 focus-visible:ring-info',
              activeLayer === 'satellite'
                ? 'bg-info text-white'
                : 'text-fg-muted hover:text-fg hover:bg-surface-2',
            )}
          >
            {t('map.layers.satellite')}
          </button>
          <button
            type="button"
            role="radio"
            aria-checked={activeLayer === 'street'}
            onClick={() => setActiveLayer('street')}
            className={cn(
              'h-9 px-3 rounded-md text-xs font-semibold min-h-touch flex items-center justify-center transition-colors cursor-pointer outline-none focus-visible:ring-2 focus-visible:ring-info',
              activeLayer === 'street'
                ? 'bg-info text-white'
                : 'text-fg-muted hover:text-fg hover:bg-surface-2',
            )}
          >
            {t('map.layers.street')}
          </button>
        </div>
      </div>
    </div>
  )
}
