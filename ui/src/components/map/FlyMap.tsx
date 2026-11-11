import { useEffect, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Map as MapLibreMap, Marker, ScaleControl, type GeoJSONSource } from 'maplibre-gl'
import 'maplibre-gl/dist/maplibre-gl.css'
import { Crosshair, Minus, Navigation, Plus } from 'lucide-react'
import { useConnection } from '@/store/connection'
import { useTrack } from '@/store/track'
import { useMissionStore } from '@/store/mission'
import { cmdGoto } from '@/lib/commands'
import { areMissionsEqual } from '@/lib/mission'
import { ConfirmDialog } from '@/components/fly/ConfirmDialog'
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

function createTargetMarkerElement(alt: number): HTMLElement {
  const el = document.createElement('div')
  el.className = 'relative flex flex-col items-center pointer-events-none select-none'
  el.innerHTML = `
    <div style="width: 28px; height: 28px;" class="rounded-full border-2 border-info bg-info/25 flex items-center justify-center shadow-lg animate-pulse">
      <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="#0b57d0" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round">
        <circle cx="12" cy="12" r="10"/>
        <line x1="22" y1="12" x2="18" y2="12"/>
        <line x1="6" y1="12" x2="2" y2="12"/>
        <line x1="12" y1="6" x2="12" y2="2"/>
        <line x1="12" y1="22" x2="12" y2="18"/>
      </svg>
    </div>
    <div class="mt-1 px-1.5 py-0.5 rounded bg-info text-white text-[10px] font-bold shadow-md">
      ${alt}m
    </div>
  `
  return el
}

export function FlyMap() {
  const { t } = useTranslation()
  const containerRef = useRef<HTMLDivElement | null>(null)
  const mapRef = useRef<MapLibreMap | null>(null)
  const vehicleMarkerRef = useRef<Marker | null>(null)
  const homeMarkerRef = useRef<Marker | null>(null)
  const targetMarkerRef = useRef<Marker | null>(null)
  const missionMarkersRef = useRef<Marker[]>([])
  const hasFlownToVehicleRef = useRef(false)
  const activeTargetRef = useRef<{ lat: number; lon: number } | null>(null)

  const [activeLayer, setActiveLayer] = useState<MapLayerType>('satellite')
  const [userLocked, setUserLocked] = useState(true) // follow the vehicle by default (QGC-like); manual pan turns it off

  const [gotoMenu, setGotoMenu] = useState<{
    x: number
    y: number
    lat: number
    lon: number
    alt: number
  } | null>(null)
  const [gotoDialogOpen, setGotoDialogOpen] = useState(false)
  const [gotoAlt, setGotoAlt] = useState(10)

  const status = useConnection((s) => s.status)
  const telemetry = useConnection((s) => s.telemetry)
  const isIdle = status === 'idle'
  const isLost = status === 'lost'
  const isGuided = telemetry?.customMode === 4 || telemetry?.modeName === 'GUIDED'

  const isGuidedRef = useRef(isGuided)
  const statusRef = useRef(status)
  useEffect(() => {
    statusRef.current = status
  }, [status])
  useEffect(() => {
    isGuidedRef.current = isGuided
    if (!isGuided && activeTargetRef.current) {
      activeTargetRef.current = null
      targetMarkerRef.current?.remove()
      targetMarkerRef.current = null
    }
  }, [isGuided])

  const [prevIsIdle, setPrevIsIdle] = useState(isIdle)

  // Reset user lock and gotoMenu when transitioning to idle (disconnected)
  if (isIdle !== prevIsIdle) {
    setPrevIsIdle(isIdle)
    if (isIdle) {
      if (!userLocked) {
        setUserLocked(true) // next connection starts following again
      }
      if (gotoMenu !== null) {
        setGotoMenu(null)
      }
    }
  }

  const lockedToVehicle = !isIdle && userLocked

  const trackPoints = useTrack((s) => s.points)
  const home = useTrack((s) => s.home)

  const lat = telemetry?.lat ?? null
  const lon = telemetry?.lon ?? null
  const heading = telemetry?.headingDeg ?? telemetry?.yawDeg ?? null
  const altRelM = telemetry?.altRelM ?? 10

  const latRef = useRef(lat)
  const lonRef = useRef(lon)
  const altRelMRef = useRef(altRelM)
  useEffect(() => {
    latRef.current = lat
    lonRef.current = lon
    altRelMRef.current = altRelM
  }, [lat, lon, altRelM])

  // Check target distance reached (< 2 m)
  useEffect(() => {
    if (activeTargetRef.current && lat != null && lon != null) {
      const dLat = ((activeTargetRef.current.lat - lat) * Math.PI) / 180
      const dLon = ((activeTargetRef.current.lon - lon) * Math.PI) / 180
      const a =
        Math.sin(dLat / 2) ** 2 +
        Math.cos((lat * Math.PI) / 180) *
          Math.cos((activeTargetRef.current.lat * Math.PI) / 180) *
          Math.sin(dLon / 2) ** 2
      const distM = 6371000 * 2 * Math.atan2(Math.sqrt(a), Math.sqrt(1 - a))
      if (distM < 2.0) {
        activeTargetRef.current = null
        targetMarkerRef.current?.remove()
        targetMarkerRef.current = null
      }
    }
  }, [lat, lon])

  const isTestEnv =
    typeof window === 'undefined' ||
    (typeof window.WebGLRenderingContext === 'undefined' &&
      !('__MOCK_MAPLIBRE__' in window))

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
      setGotoMenu(null)
    })

    map.on('click', () => {
      setGotoMenu(null)
    })

    // Guided "go here" contextmenu handler
    map.on('contextmenu', (e) => {
      // Always open: when not in GUIDED the menu explains what is needed instead of doing nothing.
      if (statusRef.current === 'connected') {
        e.preventDefault()
        const defaultAlt = Math.max(
          1,
          Math.min(120, Math.round(altRelMRef.current > 1 ? altRelMRef.current : 10)),
        )
        setGotoMenu({
          x: e.point.x,
          y: e.point.y,
          lat: e.lngLat.lat,
          lon: e.lngLat.lng,
          alt: defaultAlt,
        })
      }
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
      setGotoMenu(null)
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
        setGotoMenu(null)
      }
    }
    container.addEventListener('keydown', handleKeyDown)

    map.on('load', () => {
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

      if (!map.getSource('fly-mission-route-source')) {
        map.addSource('fly-mission-route-source', {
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
          id: 'fly-mission-route-layer',
          type: 'line',
          source: 'fly-mission-route-source',
          layout: {
            'line-join': 'round',
            'line-cap': 'round',
          },
          paint: {
            'line-color': '#0b57d0',
            'line-width': 2.5,
            'line-opacity': 0.6,
            'line-dasharray': [2, 2],
          },
        })
      }
    })

    return () => {
      container.removeEventListener('wheel', handleWheel)
      container.removeEventListener('keydown', handleKeyDown)
      missionMarkersRef.current.forEach((m) => m.remove())
      missionMarkersRef.current = []
      // Markers belong to this map instance: drop them so the next map (page revisit, React
      // StrictMode re-mount) creates fresh ones instead of moving markers of a removed map.
      vehicleMarkerRef.current?.remove()
      vehicleMarkerRef.current = null
      homeMarkerRef.current?.remove()
      homeMarkerRef.current = null
      targetMarkerRef.current?.remove()
      targetMarkerRef.current = null
      hasFlownToVehicleRef.current = false
      map.remove()
      mapRef.current = null
    }
  }, [isTestEnv])

  // Handle Layer Switch
  useEffect(() => {
    const map = mapRef.current
    if (!map) return

    // No isStyleLoaded() guard: it stays false while tiles are still loading, which made the
    // Uydu/Sokak toggle silently do nothing. Layers exist as soon as the style is parsed.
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
      if (apply()) map.off('styledata', onStyle)
    }
    map.on('styledata', onStyle)
    return () => {
      map.off('styledata', onStyle)
    }
  }, [activeLayer])

  // Reset first-fix flag on every new connection / reconnect
  const prevStatusRef = useRef(status)
  useEffect(() => {
    if (status === 'connected' && prevStatusRef.current !== 'connected') {
      hasFlownToVehicleRef.current = false
    }
    prevStatusRef.current = status
  }, [status])

  // Reset markers on disconnect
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
      if (targetMarkerRef.current) {
        targetMarkerRef.current.remove()
        targetMarkerRef.current = null
      }
      activeTargetRef.current = null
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

    if (!hasFlownToVehicleRef.current) {
      hasFlownToVehicleRef.current = true
      // jumpTo, not flyTo: an animated flyTo issued before the style finished loading (or while
      // the window is in the background) was silently dropped, leaving the vehicle off-screen.
      const target = { center: [lon!, lat!] as [number, number], zoom: VEHICLE_ZOOM }
      map.jumpTo(target)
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

  const onVehicle = useMissionStore((s) => s.onVehicle)
  const draft = useMissionStore((s) => s.draft)
  const currentSeq = useMissionStore((s) => s.currentSeq)

  const isDraftDifferent = draft.length > 0 && !areMissionsEqual(draft, onVehicle)

  // Handle Mission Overlay Update (Truth: onVehicle only)
  useEffect(() => {
    const map = mapRef.current
    if (!map) return

    missionMarkersRef.current.forEach((m) => m.remove())
    missionMarkersRef.current = []

    const source = map.getSource('fly-mission-route-source') as GeoJSONSource | undefined

    if (onVehicle == null) {
      if (source) {
        source.setData({
          type: 'Feature',
          properties: {},
          geometry: {
            type: 'LineString',
            coordinates: [],
          },
        })
      }
      return
    }

    const validWaypoints = onVehicle.filter(
      (it) => it.seq !== 0 && it.x !== 0 && it.y !== 0 && isValidCoordinate(it.x / 1e7, it.y / 1e7),
    )

    if (source) {
      source.setData({
        type: 'Feature',
        properties: {},
        geometry: {
          type: 'LineString',
          coordinates:
            validWaypoints.length >= 2 ? validWaypoints.map((p) => [p.y / 1e7, p.x / 1e7]) : [],
        },
      })
    }

    validWaypoints.forEach((wp) => {
      const isCurrent = wp.seq === currentSeq
      const el = document.createElement('div')
      el.setAttribute('data-testid', `fly-mission-marker-${wp.seq}`)
      el.setAttribute('data-mission-marker', 'true')
      el.className = isCurrent
        ? 'w-7 h-7 rounded-full bg-warning border-2 border-white shadow-lg flex items-center justify-center text-xs font-black text-black ring-4 ring-warning/50 animate-pulse pointer-events-none select-none'
        : 'w-6 h-6 rounded-full bg-info/60 border border-white/80 shadow flex items-center justify-center text-[11px] font-bold text-white opacity-80 pointer-events-none select-none'
      el.textContent = String(wp.seq)

      const marker = new Marker({ element: el })
        .setLngLat([wp.y / 1e7, wp.x / 1e7])
        .addTo(map)
      missionMarkersRef.current.push(marker)
    })
  }, [onVehicle, currentSeq])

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

  const handleOpenGotoDialog = () => {
    if (!gotoMenu) return
    setGotoAlt(gotoMenu.alt)
    setGotoDialogOpen(true)
  }

  const handleConfirmGoto = async () => {
    if (!gotoMenu) return
    const targetLat = gotoMenu.lat
    const targetLon = gotoMenu.lon
    const targetAlt = gotoAlt

    setGotoDialogOpen(false)
    setGotoMenu(null)

    await cmdGoto(targetLat, targetLon, targetAlt)

    // Draw target marker until reached (< 2 m) or mode changes
    activeTargetRef.current = { lat: targetLat, lon: targetLon }
    const map = mapRef.current
    if (map) {
      if (targetMarkerRef.current) {
        targetMarkerRef.current.remove()
      }
      const el = createTargetMarkerElement(targetAlt)
      targetMarkerRef.current = new Marker({ element: el })
        .setLngLat([targetLon, targetLat])
        .addTo(map)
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

      {/* Adjust MapLibre Scale Control position above PFD and Attribution above map controls */}
      <style>{`
        .maplibregl-ctrl-bottom-left {
          bottom: calc(clamp(150px, 26vh, 240px) + 28px) !important;
          left: 20px !important;
          margin: 0 !important;
        }
        .maplibregl-ctrl-bottom-right {
          bottom: 8px !important;
          /* left of the right-hand widget column (same width formula as store/layout.ts) */
          right: calc(clamp(280px, 26vw, 380px) + 28px) !important;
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

      {/* Guided "Go Here" Context Menu */}
      {gotoMenu && (
        <div
          data-testid="goto-context-menu"
          style={{ left: Math.min(window.innerWidth - 200, gotoMenu.x), top: gotoMenu.y }}
          className="absolute z-40 p-1.5 rounded-xl bg-surface border border-border shadow-2xl animate-in fade-in duration-100"
        >
          {!isGuided && (
            <div className="px-3 py-1.5 text-[11px] text-warn max-w-[220px]">
              {t('commands.goto.needGuided', 'Buraya git için araç GUIDED modunda ve havada olmalı (Kalkış: GUIDED → Arm → Kalkış).')}
            </div>
          )}
          <button
            type="button"
            disabled={!isGuided}
            onClick={handleOpenGotoDialog}
            className="min-h-touch px-3 py-2 text-xs font-bold text-fg hover:text-info hover:bg-surface-2 rounded-lg flex items-center gap-2 transition-colors cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed"
          >
            <Navigation className="w-4 h-4 text-info" aria-hidden="true" />
            <span>{t('commands.goto.menu', { alt: gotoMenu.alt })}</span>
          </button>
        </div>
      )}

      {/* Confirm Dialog: Guided Go Here */}
      <ConfirmDialog
        open={gotoDialogOpen}
        onClose={() => setGotoDialogOpen(false)}
        onConfirm={handleConfirmGoto}
        title={t('commands.goto.title')}
        consequence={t('commands.goto.consequence', {
          lat: gotoMenu?.lat.toFixed(6) ?? '',
          lon: gotoMenu?.lon.toFixed(6) ?? '',
          alt: gotoAlt,
        })}
        requireSlide={true}
      >
        <div className="space-y-2 pt-1">
          <label htmlFor="goto-alt-input" className="text-xs font-semibold text-fg">
            {t('commands.goto.altLabel')}
          </label>
          <div className="flex items-center gap-3">
            <input
              id="goto-alt-input"
              type="number"
              min={1}
              max={120}
              value={gotoAlt}
              onChange={(e) => setGotoAlt(Number(e.target.value))}
              className="min-h-touch w-28 px-3 py-2 rounded-lg bg-surface-2 border border-border text-sm font-bold text-fg outline-none focus:border-info"
            />
            <span className="text-sm font-semibold text-fg-muted">{t('commands.goto.meter')}</span>
          </div>
        </div>
      </ConfirmDialog>

      {/* Top Floating Chips (Mission Truth & Draft status) */}
      <div
        data-testid="fly-map-mission-chips"
        className="absolute top-3 left-1/2 -translate-x-1/2 z-30 flex flex-col sm:flex-row items-center gap-2 pointer-events-auto select-none"
      >
        {onVehicle === null && (
          <div
            data-testid="chip-vehicle-mission-unknown"
            className="px-3 py-1 rounded-full bg-surface/95 border border-border shadow-md text-fg-muted text-xs font-semibold flex items-center gap-1.5"
          >
            <span className="w-2 h-2 rounded-full bg-fg-muted/60" aria-hidden="true" />
            <span>{t('fly.map.vehicleMissionUnknown', 'Araçtaki görev bilinmiyor')}</span>
          </div>
        )}

        {isDraftDifferent && (
          <button
            type="button"
            data-testid="chip-draft-not-uploaded"
            onClick={() => window.dispatchEvent(new CustomEvent('navigate-tab', { detail: 'plan' }))}
            className="min-h-touch px-3.5 py-1.5 rounded-full bg-warning border border-warning/60 shadow-md text-black hover:bg-warning/90 transition-all text-xs font-bold flex items-center gap-1.5 cursor-pointer"
            aria-label={t('fly.map.draftNotUploaded', 'Plan taslağı araca yüklenmedi')}
          >
            <span className="w-2 h-2 rounded-full bg-black/80" aria-hidden="true" />
            <span>{t('fly.map.draftNotUploaded', 'Plan taslağı araca yüklenmedi')}</span>
          </button>
        )}
      </div>

      {/* Floating Map Controls (Bottom-Right) */}
      <div
        aria-label="Harita kontrolleri"
        className="absolute top-3 left-3 z-30 flex flex-col gap-2 pointer-events-auto"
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
