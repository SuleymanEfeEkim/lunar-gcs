import { setWorkerUrl, type StyleSpecification } from 'maplibre-gl'
import maplibreWorkerUrl from 'maplibre-gl/dist/maplibre-gl-worker.mjs?url'

if (typeof window !== 'undefined') {
  setWorkerUrl(maplibreWorkerUrl)
}

export type MapLayerType = 'satellite' | 'street'

export const SATELLITE_SOURCE_ID = 'satellite-source'
export const SATELLITE_LAYER_ID = 'satellite-layer'
export const STREET_SOURCE_ID = 'street-source'
export const STREET_LAYER_ID = 'street-layer'

export const TRACK_SOURCE_ID = 'vehicle-track-source'
export const TRACK_LAYER_ID = 'vehicle-track-layer'

// Initial view: centre on Türkiye (39.0 lat, 35.0 lon) zoom 5
export const DEFAULT_CENTER: [number, number] = [35.0, 39.0]
export const DEFAULT_ZOOM = 5
export const VEHICLE_ZOOM = 17

export const MAP_BASE_STYLE: StyleSpecification = {
  version: 8,
  sources: {
    [SATELLITE_SOURCE_ID]: {
      type: 'raster',
      tiles: [
        'https://server.arcgisonline.com/ArcGIS/rest/services/World_Imagery/MapServer/tile/{z}/{y}/{x}',
      ],
      tileSize: 256,
      maxzoom: 17,
      attribution: 'Esri, Maxar, Earthstar Geographics',
    },
    [STREET_SOURCE_ID]: {
      type: 'raster',
      tiles: [
        'https://tile.openstreetmap.org/{z}/{x}/{y}.png',
      ],
      tileSize: 256,
      maxzoom: 19,
      attribution: '© OpenStreetMap contributors',
    },
  },
  layers: [
    {
      id: SATELLITE_LAYER_ID,
      type: 'raster',
      source: SATELLITE_SOURCE_ID,
      minzoom: 0,
      layout: {
        visibility: 'visible',
      },
    },
    {
      id: STREET_LAYER_ID,
      type: 'raster',
      source: STREET_SOURCE_ID,
      minzoom: 0,
      layout: {
        visibility: 'none',
      },
    },
  ],
}
