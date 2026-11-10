import { create } from 'zustand'
import { useConnection } from './connection'

export interface TrackPoint {
  lat: number
  lon: number
  timestamp: number
}

export interface HomePosition {
  lat: number
  lon: number
  altM: number | null
}

export interface TrackState {
  points: TrackPoint[]
  home: HomePosition | null
  addPosition: (lat: number, lon: number, now?: number) => void
  setHome: (home: HomePosition | null) => void
  clear: () => void
}

const TWO_MINUTES_MS = 2 * 60 * 1000

/**
 * Calculates surface distance between two WGS-84 coordinates in meters
 * using the equirectangular projection approximation (accurate for short distances).
 */
export function calculateDistanceMeters(
  lat1: number,
  lon1: number,
  lat2: number,
  lon2: number,
): number {
  const R = 6371000
  const dLat = ((lat2 - lat1) * Math.PI) / 180
  const dLon = ((lon2 - lon1) * Math.PI) / 180
  const meanLat = (((lat1 + lat2) / 2) * Math.PI) / 180
  const x = dLon * Math.cos(meanLat)
  const y = dLat
  return Math.sqrt(x * x + y * y) * R
}

export const useTrack = create<TrackState>((set, get) => ({
  points: [],
  home: null,

  addPosition: (lat: number, lon: number, now = Date.now()) => {
    const cutoff = now - TWO_MINUTES_MS
    const currentPoints = get().points.filter((p) => p.timestamp >= cutoff)

    if (currentPoints.length > 0) {
      const lastPoint = currentPoints[currentPoints.length - 1]
      const dist = calculateDistanceMeters(lastPoint.lat, lastPoint.lon, lat, lon)
      if (dist < 0.5) {
        if (currentPoints.length !== get().points.length) {
          set({ points: currentPoints })
        }
        return
      }
    }

    set({
      points: [...currentPoints, { lat, lon, timestamp: now }],
    })
  },

  setHome: (home: HomePosition | null) => set({ home }),

  clear: () => set({ points: [], home: null }),
}))

// Auto-sync with useConnection store
useConnection.subscribe((state, prevState) => {
  if (state.status === 'idle' && prevState.status !== 'idle') {
    useTrack.getState().clear()
    return
  }

  const tel = state.telemetry
  if (tel) {
    if (tel.lat != null && tel.lon != null) {
      useTrack.getState().addPosition(tel.lat, tel.lon)
    }

    const homeLat = tel.homeLat ?? state.homeLat
    const homeLon = tel.homeLon ?? state.homeLon
    const homeAltM = tel.homeAltM ?? state.homeAltM ?? null

    if (homeLat != null && homeLon != null) {
      const currentHome = useTrack.getState().home
      if (
        !currentHome ||
        currentHome.lat !== homeLat ||
        currentHome.lon !== homeLon ||
        currentHome.altM !== homeAltM
      ) {
        useTrack.getState().setHome({
          lat: homeLat,
          lon: homeLon,
          altM: homeAltM,
        })
      }
    }
  }
})
